use chaos_link_core::effects::OverlayHandle;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, RgbaImage};
use rodio::{Decoder, OutputStream, Sink};
use std::fs::File;
use std::io::BufReader;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetMonitorInfoW, InvalidateRect, MonitorFromWindow, SelectObject, SetBkMode, SetStretchBltMode,
    SetTextColor, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, FW_BOLD, HALFTONE, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::Diagnostics::Debug::Beep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, KillTimer, PostMessageW, PostQuitMessage,
    RegisterClassExW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA,
    MA_NOACTIVATE, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::win32::system::to_wide;

const OVERLAY_CLASS_NAME: &str = "ChaosLinkOverlayWindow_v1";
const ANIMATION_TIMER_ID: usize = 1;
const MAX_ANIM_FRAMES: usize = 90;
const MAX_RENDER_WIDTH: u32 = 1920;
const MAX_RENDER_HEIGHT: u32 = 1080;
/// Animations keep every frame in memory next to a running game: 90 frames at this size need
/// about 120 MB, at full HD they would need 750 MB.
const MAX_ANIM_WIDTH: u32 = 768;
const MAX_ANIM_HEIGHT: u32 = 432;

static REGISTER_CLASS_ONCE: Once = Once::new();
static ACTIVE_OVERLAY_HWNDS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn register_overlay_class() {
    REGISTER_CLASS_ONCE.call_once(|| {
        // SAFETY: Registers our process-local Win32 overlay window class once.
        unsafe {
            let hinstance = GetModuleHandleW(ptr::null());
            let class_name = to_wide(OVERLAY_CLASS_NAME);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(overlay_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: ptr::null_mut(),
                hCursor: ptr::null_mut(),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: ptr::null_mut(),
            };
            RegisterClassExW(&wc);
        }
    });
}

/// Closes every active overlay window synchronously (used by `release_all` / emergency stop).
pub fn close_all_overlays() {
    let hwnds = match ACTIVE_OVERLAY_HWNDS.lock() {
        Ok(mut list) => std::mem::take(&mut *list),
        Err(p) => std::mem::take(&mut *p.into_inner()),
    };
    for raw in hwnds {
        let hwnd = raw as HWND;
        if !hwnd.is_null() {
            // SAFETY: Posting `WM_CLOSE` to our own overlay window is thread-safe.
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
}

/// Returns the full monitor rectangle hosting the current foreground window.
fn foreground_monitor_rect() -> RECT {
    // SAFETY: `GetForegroundWindow` and `MonitorFromWindow` accept null and return the
    // primary monitor fallback (`MONITOR_DEFAULTTOPRIMARY`).
    unsafe {
        let fg = GetForegroundWindow();
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            info.rcMonitor
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

struct DecodedFrame {
    width: i32,
    height: i32,
    /// Top-down 32-bit BGRA pixels suitable for `StretchDIBits`.
    bgra: Vec<u8>,
    delay_ms: u32,
}

enum OverlayContent {
    Flash,
    ScreamerFallback,
    ScreamerFrames {
        frames: Vec<DecodedFrame>,
        current: usize,
    },
}

fn rgba_to_cover_bgra(img: &RgbaImage, target_w: u32, target_h: u32) -> DecodedFrame {
    let src_w = img.width().max(1);
    let src_h = img.height().max(1);
    let tw = target_w.clamp(1, MAX_RENDER_WIDTH);
    let th = target_h.clamp(1, MAX_RENDER_HEIGHT);

    // Aspect-cover scale (matches `object-fit: cover` in `Effects.ahk`).
    let scale = (tw as f64 / src_w as f64).max(th as f64 / src_h as f64);
    let scaled_w = ((src_w as f64 * scale).round() as u32).max(tw);
    let scaled_h = ((src_h as f64 * scale).round() as u32).max(th);

    let resized = image::imageops::resize(img, scaled_w, scaled_h, FilterType::Triangle);
    let offset_x = (scaled_w - tw) / 2;
    let offset_y = (scaled_h - th) / 2;

    let mut bgra = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        for x in 0..tw {
            let px = resized.get_pixel(x + offset_x, y + offset_y).0;
            bgra.push(px[2]); // B
            bgra.push(px[1]); // G
            bgra.push(px[0]); // R
            bgra.push(px[3]); // A
        }
    }

    DecodedFrame {
        width: tw as i32,
        height: th as i32,
        bgra,
        delay_ms: 80,
    }
}

fn decode_screamer_frames(path: &Path, target_w: u32, target_h: u32) -> Option<Vec<DecodedFrame>> {
    let shrink = (f64::from(MAX_ANIM_WIDTH) / f64::from(target_w))
        .min(f64::from(MAX_ANIM_HEIGHT) / f64::from(target_h))
        .min(1.0);
    let anim_w = (f64::from(target_w) * shrink) as u32;
    let anim_h = (f64::from(target_h) * shrink) as u32;

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "gif" {
        if let Ok(file) = File::open(path) {
            if let Ok(decoder) = GifDecoder::new(BufReader::new(file)) {
                let mut frames = Vec::new();
                for frame in decoder.into_frames().take(MAX_ANIM_FRAMES).flatten() {
                    let (num, den) = frame.delay().numer_denom_ms();
                    let delay = num.checked_div(den).unwrap_or(80).clamp(20, 2000);
                    let rgba = frame.into_buffer();
                    let mut converted = rgba_to_cover_bgra(&rgba, anim_w, anim_h);
                    converted.delay_ms = delay;
                    frames.push(converted);
                }
                if !frames.is_empty() {
                    return Some(frames);
                }
            }
        }
    }

    if ext == "webp" {
        if let Ok(file) = File::open(path) {
            if let Ok(decoder) = WebPDecoder::new(BufReader::new(file)) {
                if decoder.has_animation() {
                    let mut frames = Vec::new();
                    for frame in decoder.into_frames().take(MAX_ANIM_FRAMES).flatten() {
                        let (num, den) = frame.delay().numer_denom_ms();
                        let delay = num.checked_div(den).unwrap_or(80).clamp(20, 2000);
                        let rgba = frame.into_buffer();
                        let mut converted = rgba_to_cover_bgra(&rgba, anim_w, anim_h);
                        converted.delay_ms = delay;
                        frames.push(converted);
                    }
                    if !frames.is_empty() {
                        return Some(frames);
                    }
                }
            }
        }
    }

    let dynamic: DynamicImage = image::open(path).ok()?;
    let rgba = dynamic.to_rgba8();
    Some(vec![rgba_to_cover_bgra(&rgba, target_w, target_h)])
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        // Clicks go to the game underneath, and the overlay never takes the focus.
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_PAINT => {
            // SAFETY: Standard Win32 `BeginPaint` / `EndPaint` pair inside `WM_PAINT`.
            let mut ps: PAINTSTRUCT = unsafe { zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const OverlayContent;
            // Always draw the whole window: scaling the picture into a partial update region would
            // squash it.
            let mut rect: RECT = ps.rcPaint;
            unsafe {
                GetClientRect(hwnd, &mut rect);
            }

            if !ptr.is_null() {
                // SAFETY: `GWLP_USERDATA` stores a valid pointer to `OverlayContent` owned by
                // this window thread for the entire lifetime of `hwnd` until `WM_DESTROY`.
                let content = unsafe { &*ptr };
                match content {
                    OverlayContent::Flash => {
                        // SAFETY: Creates and immediately deletes a solid white brush.
                        unsafe {
                            let brush = CreateSolidBrush(0x00FF_FFFF);
                            FillRect(hdc, &rect, brush);
                            DeleteObject(brush.cast());
                        }
                    }
                    OverlayContent::ScreamerFallback => {
                        // SAFETY: Fills #090909 background and draws bold red "!" centered.
                        unsafe {
                            let brush = CreateSolidBrush(0x0009_0909);
                            FillRect(hdc, &rect, brush);
                            DeleteObject(brush.cast());

                            SetBkMode(hdc, TRANSPARENT as i32);
                            // COLORREF is 0x00BBGGRR -> #F03A47 = 0x00473AF0
                            SetTextColor(hdc, 0x0047_3AF0);
                            let font_name = to_wide("Segoe UI");
                            let h = ((rect.bottom - rect.top).max(200)) / 2;
                            let font = CreateFontW(
                                -h,
                                0,
                                0,
                                0,
                                FW_BOLD as i32,
                                0,
                                0,
                                0,
                                0,
                                0,
                                0,
                                0,
                                0,
                                font_name.as_ptr(),
                            );
                            let old = SelectObject(hdc, font.cast());
                            let mut text = to_wide("!");
                            let mut draw_rect = rect;
                            DrawTextW(
                                hdc,
                                text.as_mut_ptr(),
                                1,
                                &mut draw_rect,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            );
                            SelectObject(hdc, old);
                            DeleteObject(font.cast());
                        }
                    }
                    OverlayContent::ScreamerFrames { frames, current } => {
                        if let Some(frame) = frames.get(*current) {
                            let bmi = BITMAPINFO {
                                bmiHeader: BITMAPINFOHEADER {
                                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                                    biWidth: frame.width,
                                    biHeight: -frame.height, // top-down DIB
                                    biPlanes: 1,
                                    biBitCount: 32,
                                    biCompression: BI_RGB,
                                    biSizeImage: 0,
                                    biXPelsPerMeter: 0,
                                    biYPelsPerMeter: 0,
                                    biClrUsed: 0,
                                    biClrImportant: 0,
                                },
                                bmiColors: [unsafe { zeroed() }],
                            };
                            let dst_w = (rect.right - rect.left).max(1);
                            let dst_h = (rect.bottom - rect.top).max(1);
                            // SAFETY: `frame.bgra` holds exactly `width * height * 4` bytes.
                            unsafe {
                                SetStretchBltMode(hdc, HALFTONE);
                                StretchDIBits(
                                    hdc,
                                    rect.left,
                                    rect.top,
                                    dst_w,
                                    dst_h,
                                    0,
                                    0,
                                    frame.width,
                                    frame.height,
                                    frame.bgra.as_ptr().cast(),
                                    &bmi,
                                    DIB_RGB_COLORS,
                                    SRCCOPY,
                                );
                            }
                        }
                    }
                }
            }

            // SAFETY: Matches `BeginPaint`.
            unsafe {
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_TIMER if wparam == ANIMATION_TIMER_ID => {
            // SAFETY: Mutable access is confined to this single GUI thread.
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut OverlayContent;
            if !ptr.is_null() {
                let content = unsafe { &mut *ptr };
                if let OverlayContent::ScreamerFrames { frames, current } = content {
                    if frames.len() > 1 {
                        *current = (*current + 1) % frames.len();
                        let delay = frames[*current].delay_ms;
                        // SAFETY: Updates timer delay and schedules repaint on this window.
                        unsafe {
                            SetTimer(hwnd, ANIMATION_TIMER_ID, delay, None);
                            InvalidateRect(hwnd, ptr::null(), 0);
                        }
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            // SAFETY: Destroying this overlay window triggers `WM_DESTROY` and ends the thread.
            unsafe {
                KillTimer(hwnd, ANIMATION_TIMER_ID);
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            // SAFETY: Exits this overlay thread's message loop.
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        // SAFETY: Standard Win32 default window procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub struct Win32OverlayHandle {
    hwnd: Arc<AtomicUsize>,
    stop_flag: Arc<AtomicBool>,
    ui_thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
}

impl Win32OverlayHandle {
    fn shutdown(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let raw = self.hwnd.swap(0, Ordering::AcqRel);
        if raw != 0 {
            if let Ok(mut list) = ACTIVE_OVERLAY_HWNDS.lock() {
                list.retain(|&h| h != raw);
            }
            // SAFETY: Posting `WM_CLOSE` to our overlay HWND is thread-safe.
            unsafe {
                PostMessageW(raw as HWND, WM_CLOSE, 0, 0);
            }
        }
        if let Some(handle) = self.ui_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.audio_thread.take() {
            let _ = handle.join();
        }
    }
}

impl OverlayHandle for Win32OverlayHandle {
    fn close(mut self: Box<Self>) {
        self.shutdown();
    }
}

impl Drop for Win32OverlayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn spawn_overlay_window(
    content: OverlayContent,
    rect: RECT,
    stop_flag: Arc<AtomicBool>,
    audio_thread: Option<JoinHandle<()>>,
) -> Result<Box<dyn OverlayHandle>, String> {
    register_overlay_class();
    let hwnd_slot = Arc::new(AtomicUsize::new(0));
    let hwnd_slot_thread = Arc::clone(&hwnd_slot);
    let stop_check = Arc::clone(&stop_flag);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<usize, String>>();

    let ui_thread = std::thread::Builder::new()
        .name("chaos-overlay".to_string())
        .spawn(move || {
            let width = (rect.right - rect.left).max(1);
            let height = (rect.bottom - rect.top).max(1);
            let class_name = to_wide(OVERLAY_CLASS_NAME);
            let title = to_wide("Chaos Link Overlay");

            // SAFETY: Creates a topmost, no-activate, click-through popup window on the
            // foreground monitor so the game never loses focus.
            let hwnd = unsafe {
                let hinstance = GetModuleHandleW(ptr::null());
                CreateWindowExW(
                    WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE
                        | WS_EX_TRANSPARENT
                        | WS_EX_LAYERED,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    rect.left,
                    rect.top,
                    width,
                    height,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    hinstance,
                    ptr::null(),
                )
            };
            if hwnd.is_null() {
                let _ = ready_tx.send(Err("CreateWindowExW failed for overlay".to_string()));
                return;
            }

            let boxed = Box::new(content);
            let raw_content = Box::into_raw(boxed);

            // SAFETY: Attaches `raw_content` to `hwnd` before showing; freed strictly after
            // `GetMessageW` finishes so `WM_PAINT` / `WM_TIMER` never observe a dangling pointer.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_content as isize);
                // Only layered windows let clicks through to other programs. 255 is fully opaque.
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    rect.left,
                    rect.top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if let OverlayContent::ScreamerFrames { frames, .. } = &*raw_content {
                    if frames.len() > 1 {
                        SetTimer(hwnd, ANIMATION_TIMER_ID, frames[0].delay_ms, None);
                    }
                }
            }

            let raw_hwnd = hwnd as usize;
            hwnd_slot_thread.store(raw_hwnd, Ordering::Release);
            if let Ok(mut list) = ACTIVE_OVERLAY_HWNDS.lock() {
                list.push(raw_hwnd);
            }
            let _ = ready_tx.send(Ok(raw_hwnd));

            if stop_check.load(Ordering::SeqCst) {
                // SAFETY: Close immediately if cancelled before showing completed.
                unsafe {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }

            // SAFETY: Standard Win32 message loop for this overlay window.
            let mut msg: MSG = unsafe { zeroed() };
            loop {
                let ret = unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) };
                if ret <= 0 {
                    break;
                }
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            if let Ok(mut list) = ACTIVE_OVERLAY_HWNDS.lock() {
                list.retain(|&h| h != raw_hwnd);
            }
            hwnd_slot_thread.store(0, Ordering::Release);

            // SAFETY: Window is destroyed and message loop exited; reclaim boxed content once.
            unsafe {
                drop(Box::from_raw(raw_content));
            }
        })
        .map_err(|e| format!("Failed to spawn overlay thread: {e}"))?;

    ready_rx
        .recv()
        .map_err(|_| "Overlay thread exited prematurely".to_string())??;

    Ok(Box::new(Win32OverlayHandle {
        hwnd: hwnd_slot,
        stop_flag,
        ui_thread: Some(ui_thread),
        audio_thread,
    }))
}

pub fn show_flash_overlay() -> Result<Box<dyn OverlayHandle>, String> {
    let rect = foreground_monitor_rect();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let beep_stop = Arc::clone(&stop_flag);
    let audio = std::thread::Builder::new()
        .name("chaos-flash-beep".to_string())
        .spawn(move || {
            if !beep_stop.load(Ordering::SeqCst) {
                // SAFETY: Win32 `Beep` takes frequency (Hz) and duration (ms).
                unsafe {
                    Beep(1400, 120);
                }
            }
        })
        .ok();
    spawn_overlay_window(OverlayContent::Flash, rect, stop_flag, audio)
}

pub fn show_screamer_overlay(
    image_path: Option<PathBuf>,
    sound_path: Option<PathBuf>,
) -> Result<Box<dyn OverlayHandle>, String> {
    let rect = foreground_monitor_rect();
    let w = (rect.right - rect.left).max(1) as u32;
    let h = (rect.bottom - rect.top).max(1) as u32;

    let content = match image_path.and_then(|p| decode_screamer_frames(&p, w, h)) {
        Some(frames) => OverlayContent::ScreamerFrames { frames, current: 0 },
        None => OverlayContent::ScreamerFallback,
    };

    let stop_flag = Arc::new(AtomicBool::new(false));
    let audio_stop = Arc::clone(&stop_flag);
    let audio = std::thread::Builder::new()
        .name("chaos-screamer-audio".to_string())
        .spawn(move || {
            let played_file = sound_path
                .as_deref()
                .is_some_and(|path| play_sound_file_until_stopped(path, &audio_stop));
            if !played_file && !audio_stop.load(Ordering::SeqCst) {
                // Built-in fallback alert tone matching Effects.ahk.
                // SAFETY: Win32 `Beep` takes frequency and duration only.
                unsafe {
                    Beep(350, 300);
                }
                if !audio_stop.load(Ordering::SeqCst) {
                    // SAFETY: Second tone of built-in fallback alert.
                    unsafe {
                        Beep(1700, 240);
                    }
                }
            }
        })
        .ok();

    spawn_overlay_window(content, rect, stop_flag, audio)
}

fn play_sound_file_until_stopped(path: &Path, stop_flag: &AtomicBool) -> bool {
    let Ok((_stream, stream_handle)) = OutputStream::try_default() else {
        // Headless machines / VMs without an audio device must not fail the effect.
        return true;
    };
    let Ok(sink) = Sink::try_new(&stream_handle) else {
        return false;
    };
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok(source) = Decoder::new(BufReader::new(file)) else {
        return false;
    };
    sink.append(source);
    while !sink.empty() {
        if stop_flag.load(Ordering::SeqCst) {
            sink.stop();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    true
}
