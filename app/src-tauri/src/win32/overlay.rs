use chaos_link_core::effects::{Message, OverlayHandle};
use chaos_link_core::footsteps::{mix_footsteps, FOOTSTEP_RATE};
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, RgbaImage};
use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, Sink, Source};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CombineRgn, CreateEllipticRgn, CreateFontW, CreatePolygonRgn, CreateRectRgn,
    CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW, InvalidateRect,
    MonitorFromWindow, SelectObject, SetBkMode, SetStretchBltMode, SetTextColor, SetWindowRgn,
    StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER,
    DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_BOLD, HALFTONE, HDC,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, RGN_DIFF, RGN_OR, SRCCOPY, TRANSPARENT,
    WINDING,
};
use windows_sys::Win32::System::Diagnostics::Debug::Beep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, KillTimer, PostMessageW, PostQuitMessage,
    RegisterClassExW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA,
    MA_NOACTIVATE, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WM_TIMER,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::win32::audio;
use crate::win32::fullscreen::{refuse_in_exclusive_fullscreen, take_foreground, GameSuspension};
use crate::win32::system::to_wide;

/// The built-in parody: two pictures that take turns, and a voice.
const AD_PICTURES: [&[u8]; 2] = [
    include_bytes!("../../media/ad-a.png"),
    include_bytes!("../../media/ad-b.png"),
];
const AD_VOICE: &[u8] = include_bytes!("../../media/ad.ogg");
const AD_BLINK_MS: u32 = 700;

/// Single steps from Counter-Strike 2 grouped by surface, see `THIRD_PARTY_NOTICES.md`.
const FOOTSTEPS: &[&[&[u8]]] = &[
    &[
        include_bytes!("../../media/cs2-step-01.ogg"),
        include_bytes!("../../media/cs2-step-02.ogg"),
        include_bytes!("../../media/cs2-step-03.ogg"),
        include_bytes!("../../media/cs2-step-04.ogg"),
        include_bytes!("../../media/cs2-step-05.ogg"),
        include_bytes!("../../media/cs2-step-06.ogg"),
        include_bytes!("../../media/cs2-step-07.ogg"),
        include_bytes!("../../media/cs2-step-08.ogg"),
        include_bytes!("../../media/cs2-step-09.ogg"),
        include_bytes!("../../media/cs2-step-10.ogg"),
        include_bytes!("../../media/cs2-step-11.ogg"),
        include_bytes!("../../media/cs2-step-12.ogg"),
        include_bytes!("../../media/cs2-step-13.ogg"),
        include_bytes!("../../media/cs2-step-14.ogg"),
        include_bytes!("../../media/cs2-step-15.ogg"),
        include_bytes!("../../media/cs2-step-16.ogg"),
        include_bytes!("../../media/cs2-step-17.ogg"),
    ],
    &[
        include_bytes!("../../media/cs2-metal-01.ogg"),
        include_bytes!("../../media/cs2-metal-02.ogg"),
        include_bytes!("../../media/cs2-metal-03.ogg"),
        include_bytes!("../../media/cs2-metal-04.ogg"),
        include_bytes!("../../media/cs2-metal-05.ogg"),
        include_bytes!("../../media/cs2-metal-06.ogg"),
        include_bytes!("../../media/cs2-metal-07.ogg"),
        include_bytes!("../../media/cs2-metal-08.ogg"),
    ],
    &[
        include_bytes!("../../media/cs2-wood-01.ogg"),
        include_bytes!("../../media/cs2-wood-02.ogg"),
        include_bytes!("../../media/cs2-wood-03.ogg"),
        include_bytes!("../../media/cs2-wood-04.ogg"),
        include_bytes!("../../media/cs2-wood-05.ogg"),
        include_bytes!("../../media/cs2-wood-06.ogg"),
        include_bytes!("../../media/cs2-wood-07.ogg"),
        include_bytes!("../../media/cs2-wood-08.ogg"),
    ],
    &[
        include_bytes!("../../media/cs2-gravel-01.ogg"),
        include_bytes!("../../media/cs2-gravel-02.ogg"),
        include_bytes!("../../media/cs2-gravel-03.ogg"),
        include_bytes!("../../media/cs2-gravel-04.ogg"),
        include_bytes!("../../media/cs2-gravel-05.ogg"),
        include_bytes!("../../media/cs2-gravel-06.ogg"),
        include_bytes!("../../media/cs2-gravel-07.ogg"),
        include_bytes!("../../media/cs2-gravel-08.ogg"),
    ],
];
/// Longer than the longest setting; the effect stops the sound itself.
const FOOTSTEPS_SECONDS: f32 = 21.0;

/// Colours as 0x00BBGGRR: muted gold, paper and night of the app.
const GOLD: u32 = 0x004C_B4E0;
const PAPER: u32 = 0x00C2_E3EF;
const NIGHT: u32 = 0x0033_1D22;
/// The game shimmers through the message a little.
const MESSAGE_ALPHA: u8 = 232;

pub(super) const OVERLAY_CLASS_NAME: &str = "ChaosLinkOverlayWindow_v1";
const ANIMATION_TIMER_ID: usize = 1;
const MAX_ANIM_FRAMES: usize = 90;
const MAX_RENDER_WIDTH: u32 = 1920;
const MAX_RENDER_HEIGHT: u32 = 1080;
/// Animations keep every frame in memory next to a running game: 90 frames at this size need
/// about 120 MB, at full HD they would need 750 MB.
const MAX_ANIM_WIDTH: u32 = 768;
const MAX_ANIM_HEIGHT: u32 = 432;

static REGISTER_CLASS_ONCE: Once = Once::new();
pub(super) static ACTIVE_OVERLAY_HWNDS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

pub(super) fn register_overlay_class() {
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
pub(super) fn foreground_monitor_rect() -> RECT {
    // SAFETY: `GetForegroundWindow` and `MonitorFromWindow` accept null and return the
    // primary monitor fallback (`MONITOR_DEFAULTTOPRIMARY`).
    unsafe {
        monitor_rect(MonitorFromWindow(
            GetForegroundWindow(),
            MONITOR_DEFAULTTOPRIMARY,
        ))
    }
}

fn monitor_rect(monitor: *mut core::ffi::c_void) -> RECT {
    // SAFETY: A stale monitor handle makes the call fail, which the fallback covers.
    unsafe {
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

/// Where to draw and how the window behaves there.
struct Stage {
    screen: RECT,
    /// Set while the game is minimized. The overlay then owns the screen and the keyboard, so
    /// that key presses and clicks do not reach the desktop.
    suspension: Option<GameSuspension>,
}

impl Stage {
    fn prepare() -> Self {
        let suspension = GameSuspension::begin();
        let screen = suspension
            .as_ref()
            .map_or_else(foreground_monitor_rect, |game| monitor_rect(game.monitor()));
        Self { screen, suspension }
    }
}

struct DecodedFrame {
    width: i32,
    height: i32,
    /// Top-down 32-bit BGRA pixels suitable for `StretchDIBits`.
    bgra: Vec<u8>,
    delay_ms: u32,
}

/// Pictures of an animation. The first one is there from the start, the others follow while it
/// is already on the screen.
type Frames = Arc<Mutex<Vec<Arc<DecodedFrame>>>>;

fn frame_at(frames: &Frames, index: usize) -> Option<Arc<DecodedFrame>> {
    let frames = frames.lock().unwrap_or_else(|e| e.into_inner());
    frames.get(index).cloned()
}

fn as_frames(frames: Vec<DecodedFrame>) -> Frames {
    Arc::new(Mutex::new(frames.into_iter().map(Arc::new).collect()))
}

enum OverlayContent {
    Flash,
    ScreamerFallback,
    ScreamerFrames {
        frames: Frames,
        current: usize,
    },
    Ad {
        frames: Frames,
        current: usize,
        remaining: Arc<AtomicU32>,
    },
    Keyhole,
    Message(Message),
}

/// What a window owns: read by its window procedure through `GWLP_USERDATA`.
struct WindowState {
    content: OverlayContent,
    solid: bool,
    /// The picture inside a larger window, in window coordinates.
    inner: Option<RECT>,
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

/// Cuts a small animation frame to the shape of the screen. Windows enlarges it while drawing,
/// which costs far less time than doing it here.
fn animation_frame(img: &RgbaImage, delay_ms: u32, screen_w: u32, screen_h: u32) -> DecodedFrame {
    let (w, h) = (u64::from(img.width()), u64::from(img.height()));
    let (sw, sh) = (u64::from(screen_w.max(1)), u64::from(screen_h.max(1)));
    let crop_w = w.min(h * sw / sh).max(1) as u32;
    let crop_h = h.min(w * sh / sw).max(1) as u32;
    let mut frame = if crop_w > MAX_ANIM_WIDTH || crop_h > MAX_ANIM_HEIGHT {
        let shrink = (f64::from(MAX_ANIM_WIDTH) / f64::from(crop_w))
            .min(f64::from(MAX_ANIM_HEIGHT) / f64::from(crop_h));
        rgba_to_cover_bgra(
            img,
            (f64::from(crop_w) * shrink) as u32,
            (f64::from(crop_h) * shrink) as u32,
        )
    } else {
        let left = (img.width() - crop_w) as usize / 2 * 4;
        let top = (img.height() - crop_h) as usize / 2;
        let mut bgra = Vec::with_capacity(crop_w as usize * crop_h as usize * 4);
        for row in img
            .as_raw()
            .chunks_exact(img.width() as usize * 4)
            .skip(top)
            .take(crop_h as usize)
        {
            for px in row[left..left + crop_w as usize * 4].as_chunks::<4>().0 {
                bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
        }
        DecodedFrame {
            width: crop_w as i32,
            height: crop_h as i32,
            bgra,
            delay_ms,
        }
    };
    frame.delay_ms = delay_ms;
    frame
}

/// The frames of an animated GIF or WebP, decoded one by one. `None` for a still picture.
fn open_animation(path: &Path) -> Option<image::Frames<'static>> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let file = BufReader::new(File::open(path).ok()?);
    match ext.as_str() {
        "gif" => Some(GifDecoder::new(file).ok()?.into_frames()),
        "webp" => {
            let decoder = WebPDecoder::new(file).ok()?;
            decoder.has_animation().then(|| decoder.into_frames())
        }
        _ => None,
    }
}

/// Returns as soon as the first picture is ready.
fn load_frames(
    path: &Path,
    screen_w: u32,
    screen_h: u32,
    stop_flag: &Arc<AtomicBool>,
) -> Option<Frames> {
    let frames = Frames::default();
    let (first_tx, first_rx) = std::sync::mpsc::channel::<()>();
    let (file, output, stop) = (
        path.to_path_buf(),
        Arc::clone(&frames),
        Arc::clone(stop_flag),
    );
    let decoder = std::thread::Builder::new()
        .name("chaos-frames".to_string())
        .spawn(move || {
            // Leaving early drops the sender, which ends the wait below.
            let Some(animation) = open_animation(&file) else {
                return;
            };
            for frame in animation.take(MAX_ANIM_FRAMES).map_while(Result::ok) {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                let (num, den) = frame.delay().numer_denom_ms();
                let delay = num.checked_div(den).unwrap_or(80).clamp(20, 2000);
                let picture = animation_frame(&frame.into_buffer(), delay, screen_w, screen_h);
                output
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(Arc::new(picture));
                let _ = first_tx.send(());
            }
        });
    if decoder.is_ok() && first_rx.recv().is_ok() {
        return Some(frames);
    }
    let dynamic: DynamicImage = image::open(path).ok()?;
    Some(as_frames(vec![rgba_to_cover_bgra(
        &dynamic.to_rgba8(),
        screen_w,
        screen_h,
    )]))
}

fn draw_frame(hdc: HDC, frame: &DecodedFrame, rect: &RECT) {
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
        // SAFETY: `RGBQUAD` is plain data and unused for 32-bit pictures.
        bmiColors: [unsafe { zeroed() }],
    };
    // SAFETY: `frame.bgra` holds exactly `width * height * 4` bytes.
    unsafe {
        SetStretchBltMode(hdc, HALFTONE);
        StretchDIBits(
            hdc,
            rect.left,
            rect.top,
            (rect.right - rect.left).max(1),
            (rect.bottom - rect.top).max(1),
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

fn draw_close_hint(hdc: HDC, rect: &mut RECT, remaining: u32) {
    let mut text = to_wide(&format!("ПРОБЕЛ (SPACE) × {remaining}"));
    let font_name = to_wide("Segoe UI");
    // SAFETY: Every GDI object created here is deselected and deleted before returning, and
    // `text` is NUL-terminated, as the length -1 requires.
    unsafe {
        let brush = CreateSolidBrush(NIGHT);
        FillRect(hdc, rect, brush);
        DeleteObject(brush.cast());
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, GOLD);
        let height = (rect.bottom - rect.top).max(20) * 6 / 10;
        let font = CreateFontW(
            -height,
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
        DrawTextW(
            hdc,
            text.as_mut_ptr(),
            -1,
            rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old);
        DeleteObject(font.cast());
    }
}

/// Draws text in the largest size that fits and returns nothing: `font_px` is the upper limit.
fn draw_fitted(hdc: HDC, text: &str, area: &RECT, font_px: i32, color: u32, one_line: bool) {
    let mut wide = to_wide(text);
    let font_name = to_wide("Segoe UI");
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let mut size = font_px.max(16);
    // SAFETY: Fonts are deselected and deleted in every turn of the loop, `wide` is
    // NUL-terminated, as the length -1 requires.
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        loop {
            let font = CreateFontW(
                -size,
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
            // User text must not turn "&" into an underline.
            let format = DT_CENTER
                | DT_NOPREFIX
                | if one_line {
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS
                } else {
                    DT_WORDBREAK
                };
            let mut needed = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: 0,
            };
            DrawTextW(
                hdc,
                wide.as_mut_ptr(),
                -1,
                &mut needed,
                format | DT_CALCRECT,
            );
            let fits = needed.right <= width && needed.bottom <= height;
            let done = fits || size <= 16;
            if done {
                let mut target = *area;
                if !one_line {
                    target.top += ((height - needed.bottom) / 2).max(0);
                }
                DrawTextW(hdc, wide.as_mut_ptr(), -1, &mut target, format);
            }
            SelectObject(hdc, old);
            DeleteObject(font.cast());
            if done {
                return;
            }
            size = (size * 9 / 10).max(16);
        }
    }
}

fn fill(hdc: HDC, rect: &RECT, color: u32) {
    // SAFETY: Creates and immediately deletes a solid brush.
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, rect, brush);
        DeleteObject(brush.cast());
    }
}

/// Cuts a keyhole out of the middle of the window. Around it nothing is visible.
fn cut_keyhole(hwnd: HWND, width: i32, height: i32) {
    let (cx, cy) = (width / 2, height / 2);
    let radius = height * 13 / 100;
    let foot = [
        (cx - radius * 40 / 100, cy + radius * 70 / 100),
        (cx + radius * 40 / 100, cy + radius * 70 / 100),
        (cx + radius * 85 / 100, cy + radius * 260 / 100),
        (cx - radius * 85 / 100, cy + radius * 260 / 100),
    ]
    .map(|(x, y)| POINT { x, y });
    // SAFETY: The helper regions are deleted here. The window owns `whole` after
    // `SetWindowRgn` succeeds; otherwise it is deleted as well.
    unsafe {
        let whole = CreateRectRgn(0, 0, width, height);
        let hole = CreateEllipticRgn(cx - radius, cy - radius, cx + radius, cy + radius);
        let leg = CreatePolygonRgn(foot.as_ptr(), foot.len() as i32, WINDING);
        CombineRgn(hole, hole, leg, RGN_OR);
        CombineRgn(whole, whole, hole, RGN_DIFF);
        DeleteObject(leg.cast());
        DeleteObject(hole.cast());
        if SetWindowRgn(hwnd, whole, 1) == 0 {
            DeleteObject(whole.cast());
        }
    }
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
        WM_NCHITTEST if !is_solid(hwnd) => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // The desktop got its own resolution back after the game had left the screen.
        WM_DISPLAYCHANGE if is_solid(hwnd) => {
            // SAFETY: Moves our own window over the monitor it is on.
            unsafe {
                let screen = monitor_rect(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY));
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    screen.left,
                    screen.top,
                    screen.right - screen.left,
                    screen.bottom - screen.top,
                    SWP_NOACTIVATE,
                );
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_PAINT => {
            // SAFETY: Standard Win32 `BeginPaint` / `EndPaint` pair inside `WM_PAINT`.
            let mut ps: PAINTSTRUCT = unsafe { zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowState;
            // Always draw the whole window: scaling the picture into a partial update region would
            // squash it.
            let mut rect: RECT = ps.rcPaint;
            unsafe {
                GetClientRect(hwnd, &mut rect);
            }

            if !ptr.is_null() {
                // SAFETY: `GWLP_USERDATA` stores a valid pointer to `WindowState` owned by
                // this window thread for the entire lifetime of `hwnd` until `WM_DESTROY`.
                let state = unsafe { &*ptr };
                if let Some(inner) = state.inner {
                    fill(hdc, &rect, NIGHT);
                    rect = inner;
                }
                match &state.content {
                    OverlayContent::Flash => fill(hdc, &rect, 0x00FF_FFFF),
                    OverlayContent::Keyhole => fill(hdc, &rect, 0),
                    OverlayContent::Message(message) => {
                        fill(hdc, &rect, NIGHT);
                        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
                        let area = |top: i32, bottom: i32| RECT {
                            left: rect.left + w * 8 / 100,
                            top: rect.top + h * top / 100,
                            right: rect.right - w * 8 / 100,
                            bottom: rect.top + h * bottom / 100,
                        };
                        draw_fitted(
                            hdc,
                            &message.text,
                            &area(12, 72),
                            h * 20 / 100,
                            PAPER,
                            false,
                        );
                        draw_fitted(hdc, &message.author, &area(76, 86), h * 6 / 100, GOLD, true);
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
                        if let Some(frame) = frame_at(frames, *current) {
                            draw_frame(hdc, &frame, &rect);
                        }
                    }
                    OverlayContent::Ad {
                        frames,
                        current,
                        remaining,
                    } => {
                        let bar = (rect.bottom - rect.top) / 8;
                        let mut picture = rect;
                        picture.bottom -= bar;
                        if let Some(frame) = frame_at(frames, *current) {
                            draw_frame(hdc, &frame, &picture);
                        }
                        let mut strip = rect;
                        strip.top = picture.bottom;
                        draw_close_hint(hdc, &mut strip, remaining.load(Ordering::Acquire));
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
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
            if !ptr.is_null() {
                let content = unsafe { &mut (*ptr).content };
                if let OverlayContent::ScreamerFrames { frames, current }
                | OverlayContent::Ad {
                    frames, current, ..
                } = content
                {
                    let next = frame_at(frames, *current + 1)
                        .map(|frame| (*current + 1, frame.delay_ms))
                        .or_else(|| frame_at(frames, 0).map(|frame| (0, frame.delay_ms)));
                    if let Some((index, delay)) = next {
                        *current = index;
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

fn is_solid(hwnd: HWND) -> bool {
    // SAFETY: See `WM_PAINT`: the pointer is null or valid while the window exists.
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState;
        !ptr.is_null() && (*ptr).solid
    }
}

pub struct Win32OverlayHandle {
    suspension: Option<GameSuspension>,
    remaining: Option<Arc<AtomicU32>>,
    hwnd: Arc<AtomicUsize>,
    stop_flag: Arc<AtomicBool>,
    ui_thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
}

impl Win32OverlayHandle {
    fn shutdown(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        // The game comes back first: while our window is the active one, Windows allows that.
        drop(self.suspension.take());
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

    fn set_remaining(&self, presses: u32) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as HWND;
        if let Some(remaining) = &self.remaining {
            remaining.store(presses, Ordering::Release);
            if !hwnd.is_null() {
                // SAFETY: Asking a window of this process to repaint is thread-safe.
                unsafe {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
        }
    }
}

impl Drop for Win32OverlayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn spawn_overlay_window(
    content: OverlayContent,
    stage: Stage,
    rect: RECT,
    stop_flag: Arc<AtomicBool>,
    audio_thread: Option<JoinHandle<()>>,
) -> Result<Box<dyn OverlayHandle>, String> {
    register_overlay_class();
    let remaining = match &content {
        OverlayContent::Ad { remaining, .. } => Some(Arc::clone(remaining)),
        _ => None,
    };
    let Stage { screen, suspension } = stage;
    let solid = suspension.is_some();
    let alpha = match &content {
        OverlayContent::Message(_) if !solid => MESSAGE_ALPHA,
        _ => 255,
    };
    // Without the game behind it a small picture gets the whole dark screen.
    let covers_screen = rect.left == screen.left
        && rect.top == screen.top
        && rect.right == screen.right
        && rect.bottom == screen.bottom;
    let inner = (solid && !covers_screen).then_some(RECT {
        left: rect.left - screen.left,
        top: rect.top - screen.top,
        right: rect.right - screen.left,
        bottom: rect.bottom - screen.top,
    });
    let rect = if solid { screen } else { rect };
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
                let passive = if solid {
                    0
                } else {
                    WS_EX_NOACTIVATE | WS_EX_TRANSPARENT
                };
                CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | passive,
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

            let is_keyhole = matches!(content, OverlayContent::Keyhole);
            let boxed = Box::new(WindowState {
                content,
                solid,
                inner,
            });
            let raw_content = Box::into_raw(boxed);

            // SAFETY: Attaches `raw_content` to `hwnd` before showing; freed strictly after
            // `GetMessageW` finishes so `WM_PAINT` / `WM_TIMER` never observe a dangling pointer.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_content as isize);
                // Only layered windows let clicks through to other programs. 255 is fully opaque.
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
                if is_keyhole {
                    cut_keyhole(hwnd, width, height);
                }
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
                if let OverlayContent::ScreamerFrames { frames, .. }
                | OverlayContent::Ad { frames, .. } = &(*raw_content).content
                {
                    if let Some(first) = frame_at(frames, 0) {
                        SetTimer(hwnd, ANIMATION_TIMER_ID, first.delay_ms, None);
                    }
                }
                if solid {
                    take_foreground(hwnd);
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
        suspension,
        remaining,
        hwnd: hwnd_slot,
        stop_flag,
        ui_thread: Some(ui_thread),
        audio_thread,
    }))
}

pub fn show_flash_overlay() -> Result<Box<dyn OverlayHandle>, String> {
    let stage = Stage::prepare();
    let rect = stage.screen;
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
    spawn_overlay_window(OverlayContent::Flash, stage, rect, stop_flag, audio)
}

pub fn show_screamer_overlay(
    image_path: Option<PathBuf>,
    sound_path: Option<PathBuf>,
) -> Result<Box<dyn OverlayHandle>, String> {
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stage = Stage::prepare();
    let rect = stage.screen;
    let w = (rect.right - rect.left).max(1) as u32;
    let h = (rect.bottom - rect.top).max(1) as u32;

    // The sound gets ready on its own thread while the first picture is decoded here.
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

    let content = match image_path.and_then(|p| load_frames(&p, w, h, &stop_flag)) {
        Some(frames) => OverlayContent::ScreamerFrames { frames, current: 0 },
        None => OverlayContent::ScreamerFallback,
    };
    let shown = spawn_overlay_window(content, stage, rect, Arc::clone(&stop_flag), audio);
    if shown.is_err() {
        stop_flag.store(true, Ordering::SeqCst);
    }
    shown
}

/// A banner in the middle of the game's monitor. The game stays visible around it.
pub fn show_ad_overlay(
    image_path: Option<PathBuf>,
    sound_path: Option<PathBuf>,
    remaining: u32,
) -> Result<Box<dyn OverlayHandle>, String> {
    let stage = Stage::prepare();
    let screen = stage.screen;
    let (screen_w, screen_h) = (screen.right - screen.left, screen.bottom - screen.top);
    // The picture is 16:9 and the bar with the counter takes one eighth of the whole height.
    let height = (screen_h * 62 / 100)
        .min(screen_w * 70 / 100 * 9 / 14)
        .max(8);
    let picture_h = height - height / 8;
    let width = picture_h * 16 / 9;
    let left = screen.left + (screen_w - width) / 2;
    let top = screen.top + (screen_h - height) / 2;
    let rect = RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };

    let stop_flag = Arc::new(AtomicBool::new(false));
    let own = image_path.and_then(|p| load_frames(&p, width as u32, picture_h as u32, &stop_flag));
    let is_own = own.is_some();
    let frames = own.unwrap_or_else(|| {
        let pictures = AD_PICTURES
            .iter()
            .filter_map(|png| image::load_from_memory(png).ok())
            .map(|picture| {
                let mut frame =
                    rgba_to_cover_bgra(&picture.to_rgba8(), width as u32, picture_h as u32);
                frame.delay_ms = AD_BLINK_MS;
                frame
            })
            .collect();
        as_frames(pictures)
    });

    let audio_stop = Arc::clone(&stop_flag);
    let audio = std::thread::Builder::new()
        .name("chaos-ad-audio".to_string())
        .spawn(move || match sound_path {
            Some(path) => {
                play_sound_file_until_stopped(&path, &audio_stop);
            }
            // The built-in voice belongs to the built-in picture.
            None if !is_own => {
                play_until_stopped(Cursor::new(AD_VOICE), &audio_stop);
            }
            None => {}
        })
        .ok();
    spawn_overlay_window(
        OverlayContent::Ad {
            frames,
            current: 0,
            remaining: Arc::new(AtomicU32::new(remaining)),
        },
        stage,
        rect,
        stop_flag,
        audio,
    )
}

/// Darkness with a hole in the middle: the player sees only what is around the crosshair.
pub fn show_keyhole_overlay() -> Result<Box<dyn OverlayHandle>, String> {
    refuse_in_exclusive_fullscreen()?;
    let stage = Stage::prepare();
    let rect = stage.screen;
    let stop_flag = Arc::new(AtomicBool::new(false));
    spawn_overlay_window(OverlayContent::Keyhole, stage, rect, stop_flag, None)
}

/// What a friend wrote, over the whole screen.
pub fn show_message_overlay(message: &Message) -> Result<Box<dyn OverlayHandle>, String> {
    let stage = Stage::prepare();
    let rect = stage.screen;
    let stop_flag = Arc::new(AtomicBool::new(false));
    let content = OverlayContent::Message(message.clone());
    spawn_overlay_window(content, stage, rect, stop_flag, None)
}

/// A sound without a window.
struct SoundHandle {
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl OverlayHandle for SoundHandle {
    fn close(self: Box<Self>) {}
}

impl Drop for SoundHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Somebody walks up from behind.
pub fn play_footsteps(seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
    static DECODED: std::sync::OnceLock<Vec<Vec<Vec<f32>>>> = std::sync::OnceLock::new();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&stop_flag);
    let thread = std::thread::Builder::new()
        .name("chaos-footsteps".to_string())
        .spawn(move || {
            let surfaces = DECODED.get_or_init(|| {
                FOOTSTEPS
                    .iter()
                    .map(|surface| {
                        surface
                            .iter()
                            .filter_map(|ogg| Decoder::new(Cursor::new(*ogg)).ok())
                            .map(|step| step.convert_samples::<f32>().collect())
                            .collect()
                    })
                    .collect()
            });
            let mixed = mix_footsteps(surfaces, FOOTSTEPS_SECONDS, seed);
            play_source_until_stopped(SamplesBuffer::new(2, FOOTSTEP_RATE, mixed), &stop);
        })
        .map_err(|e| format!("Failed to spawn footsteps thread: {e}"))?;
    Ok(Box::new(SoundHandle {
        stop_flag,
        thread: Some(thread),
    }))
}

fn play_sound_file_until_stopped(path: &Path, stop_flag: &AtomicBool) -> bool {
    match File::open(path) {
        Ok(file) => play_until_stopped(BufReader::new(file), stop_flag),
        Err(_) => false,
    }
}

fn play_until_stopped<S: Read + Seek + Send + Sync + 'static>(
    sound: S,
    stop_flag: &AtomicBool,
) -> bool {
    match Decoder::new(sound) {
        Ok(source) => play_source_until_stopped(source.convert_samples::<f32>(), stop_flag),
        Err(_) => false,
    }
}

fn play_source_until_stopped<S: Source<Item = f32> + Send + 'static>(
    source: S,
    stop_flag: &AtomicBool,
) -> bool {
    let Some((stream_handle, _in_use)) = audio::output() else {
        // Headless machines / VMs without an audio device must not fail the effect.
        return true;
    };
    let Ok(sink) = Sink::try_new(&stream_handle) else {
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
