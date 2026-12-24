//! A cockroach that runs over the game in a small see-through window of its own.

use chaos_link_core::effects::OverlayHandle;
use chaos_link_core::roach::RoachWalk;
use image::RgbaImage;
use std::mem::{size_of, zeroed};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, IsWindow, PeekMessageW, ShowWindow,
    TranslateMessage, UpdateLayeredWindow, MSG, PM_REMOVE, SW_SHOWNOACTIVATE, ULW_ALPHA,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::win32::fullscreen::refuse_in_exclusive_fullscreen;
use crate::win32::overlay::{
    foreground_monitor_rect, register_overlay_class, ACTIVE_OVERLAY_HWNDS, OVERLAY_CLASS_NAME,
};
use crate::win32::system::to_wide;

/// Seen from above, head to the right, legs in two positions.
const SPRITES: [&[u8]; 2] = [
    include_bytes!("../../media/roach-a.png"),
    include_bytes!("../../media/roach-b.png"),
];
const FRAME: Duration = Duration::from_millis(16);
const LEG_FRAME_SECONDS: f32 = 0.05;

struct RoachHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl RoachHandle {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl OverlayHandle for RoachHandle {
    fn close(mut self: Box<Self>) {
        self.shutdown();
    }
}

impl Drop for RoachHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A square picture in memory that the window shows. Freed when dropped.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: *mut core::ffi::c_void,
    pixels: *mut u8,
    side: usize,
}

impl Canvas {
    fn new(side: usize) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side as i32,
                biHeight: -(side as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            // SAFETY: `RGBQUAD` is plain data and unused for 32-bit pictures.
            bmiColors: [unsafe { zeroed() }],
        };
        let mut pixels = ptr::null_mut();
        // SAFETY: All pointers are valid for these calls; every failure path frees what exists.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let bitmap =
                CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, ptr::null_mut(), 0);
            if bitmap.is_null() || pixels.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap.cast());
            Some(Self {
                dc,
                bitmap,
                previous,
                pixels: pixels.cast(),
                side,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: `CreateDIBSection` allocated `side * side` pixels of four bytes, which live
        // until the bitmap is deleted in `drop`. Only this thread touches them.
        unsafe { std::slice::from_raw_parts_mut(self.pixels, self.side * self.side * 4) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: Handles were created in `new` and are released exactly once.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap.cast());
            DeleteDC(self.dc);
        }
    }
}

/// Draws `sprite` turned by `heading` into a square of premultiplied BGRA pixels.
fn draw_turned(sprite: &RgbaImage, heading: f32, side: usize, out: &mut [u8]) {
    let (sin, cos) = heading.sin_cos();
    let source = sprite.width() as f32;
    let scale = source / side as f32;
    let middle = side as f32 / 2.0;
    let at = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= sprite.width() as i32 || y >= sprite.height() as i32 {
            return [0.0; 4];
        }
        let [r, g, b, a] = sprite.get_pixel(x as u32, y as u32).0;
        let alpha = f32::from(a) / 255.0;
        [
            f32::from(b) * alpha,
            f32::from(g) * alpha,
            f32::from(r) * alpha,
            f32::from(a),
        ]
    };
    for (index, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let dx = (index % side) as f32 + 0.5 - middle;
        let dy = (index / side) as f32 + 0.5 - middle;
        let sx = (dx * cos + dy * sin) * scale + source / 2.0 - 0.5;
        let sy = (dy * cos - dx * sin) * scale + source / 2.0 - 0.5;
        let (x, y) = (sx.floor(), sy.floor());
        let (fx, fy) = (sx - x, sy - y);
        let (x, y) = (x as i32, y as i32);
        let corners = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
        for (channel, value) in pixel.iter_mut().enumerate() {
            let top = corners[0][channel] * (1.0 - fx) + corners[1][channel] * fx;
            let bottom = corners[2][channel] * (1.0 - fx) + corners[3][channel] * fx;
            *value = (top * (1.0 - fy) + bottom * fy).round() as u8;
        }
    }
}

pub fn show_roach_overlay(seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
    refuse_in_exclusive_fullscreen()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let (ready_tx, ready_rx) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("chaos-roach".to_string())
        .spawn(move || run(seed, &stop_thread, &ready_tx))
        .map_err(|e| format!("Failed to spawn roach thread: {e}"))?;
    let handle = RoachHandle {
        stop,
        thread: Some(thread),
    };
    ready_rx
        .recv()
        .map_err(|_| "Roach thread exited prematurely".to_string())??;
    Ok(Box::new(handle))
}

fn run(seed: u64, stop: &AtomicBool, ready: &mpsc::Sender<Result<(), String>>) {
    let screen = foreground_monitor_rect();
    let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
    let side = (height / 5).clamp(64, 420) as usize;
    let sprites: Vec<RgbaImage> = SPRITES
        .iter()
        .filter_map(|png| image::load_from_memory(png).ok())
        .map(|picture| {
            // Shrink once with a good filter, so turning it every frame stays cheap and smooth.
            image::imageops::resize(
                &picture.to_rgba8(),
                side as u32,
                side as u32,
                image::imageops::FilterType::Triangle,
            )
        })
        .collect();
    let (Some(mut canvas), false) = (Canvas::new(side), sprites.is_empty()) else {
        let _ = ready.send(Err("Could not prepare the cockroach".to_string()));
        return;
    };

    register_overlay_class();
    let class_name = to_wide(OVERLAY_CLASS_NAME);
    let title = to_wide("Chaos Link Overlay");
    // SAFETY: Creates a topmost, click-through popup that never takes the focus from the game.
    let hwnd: HWND = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            screen.left,
            screen.top,
            side as i32,
            side as i32,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        let _ = ready.send(Err("CreateWindowExW failed for the cockroach".to_string()));
        return;
    }
    if let Ok(mut list) = ACTIVE_OVERLAY_HWNDS.lock() {
        list.push(hwnd as usize);
    }
    let _ = ready.send(Ok(()));

    let mut walk = RoachWalk::new(width as f32, height as f32, seed);
    let mut last = Instant::now();
    let mut legs = 0.0_f32;
    let mut shown = false;
    while !stop.load(Ordering::SeqCst) {
        // SAFETY: Pumps messages of this thread. `WM_CLOSE` from an emergency stop destroys the
        // window, after which `IsWindow` ends the loop.
        unsafe {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if IsWindow(hwnd) == 0 {
                break;
            }
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        let pose = walk.step(dt);
        if pose.running {
            legs += dt;
        }
        let sprite = &sprites[(legs / LEG_FRAME_SECONDS) as usize % sprites.len()];
        draw_turned(sprite, pose.heading, side, canvas.pixels());

        let position = POINT {
            x: screen.left + pose.x as i32 - side as i32 / 2,
            y: screen.top + pose.y as i32 - side as i32 / 2,
        };
        let size = SIZE {
            cx: side as i32,
            cy: side as i32,
        };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: The window and the canvas belong to this thread and outlive the call.
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                ptr::null_mut(),
                &position,
                &size,
                canvas.dc,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            );
            if !shown {
                shown = true;
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        std::thread::sleep(FRAME);
    }

    if let Ok(mut list) = ACTIVE_OVERLAY_HWNDS.lock() {
        list.retain(|&h| h != hwnd as usize);
    }
    // SAFETY: Destroys our own window from the thread that created it, if it still exists.
    unsafe {
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
}
