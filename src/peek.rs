//! While the mouse rests on a small picture in a preview, its window shows in full size at its real place.
// Windows' own way (number 113 in dwmapi.dll, which its taskbar uses) turns all other windows into glass, on every monitor. So we lay a live picture of
// the window, as in the preview but as large as the window itself, over what is there. Nothing else changes: no window is moved, activated or restored.
use crate::common::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_TRANSITIONS_FORCEDISABLED, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;

const NONE: HWND = HWND(std::ptr::null_mut());
const kClear: COLORREF = COLORREF(0x00FE01FE); // what has this colour is see-through: behind round corners, and all of it until the picture is there
static g_large: G<HWND> = G::new(NONE); // our window with the picture that is up; the window remembers the handle of its picture

/// Where one sees the window, without the invisible edges of its frame, and whether it fills its monitor. A minimized one: where it will come back.
/// full: the size of its picture, which has no invisible edges either
fn placeOf(h: HWND, full: SIZE) -> Option<(RECT, bool)> {
    unsafe {
        if !IsIconic(h).as_bool() {
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _, size_of::<RECT>() as u32).is_err() || isEmpty(&r) { GetWindowRect(h, &mut r).ok()?; }
            return (!isEmpty(&r)).then_some((r, IsZoomed(h).as_bool()));
        }
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(h, &mut wp).ok()?;
        let mon = MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut m).as_bool() { return None; }
        if wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0 { return Some((m.rcWork, true)); }
        let mut r = wp.rcNormalPosition;
        if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 { let _ = OffsetRect(&mut r, m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top); } // that place is counted from the work area
        if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 { r = withoutEdges(&r, full, dpiOf(mon)); }
        (!isEmpty(&r)).then_some((r, false))
    }
}
/// The invisible edges are left, right and below. The size of the picture tells how wide they are, unless Windows scales it or gives another size.
pub fn withoutEdges(r: &RECT, full: SIZE, dpi: u32) -> RECT {
    let (x, y) = (r.right - r.left - full.cx, r.bottom - r.top - full.cy);
    let most = 16 * dpi as i32 / 96;
    let (x, y) = if (0..=2 * most).contains(&x) && (0..=most).contains(&y) { (x / 2, y) } else {
        let e = unsafe { GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } - 1;
        (e, e)
    };
    rc(r.left + x, r.top, r.right - x, r.bottom - y)
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        WM_TIMER => { let _ = DestroyWindow(h); return LRESULT(0); } // see peekStays
        WM_DESTROY => { let picture = GetWindowLongPtrW(h, GWLP_USERDATA); if picture != 0 { let _ = DwmUnregisterThumbnail(picture); } return LRESULT(0); }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}
fn put(h: HWND) { // it takes the place of the one before, which goes only now, so nothing shows through in between
    let was = g_large.v();
    g_large.set(h);
    if !was.0.is_null() { let _ = unsafe { DestroyWindow(was) }; }
}
fn show(window: HWND, preview: HWND) -> Option<HWND> {
    static class: L<bool> = L::new(|| unsafe {
        let back = CreateSolidBrush(if cfg!(RUSTYBAR_TEST) { COLORREF(0x0000C8FF) } else { kClear }); // Wine has no live pictures: the tests look for this colour
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), hbrBackground: back, lpszClassName: windows::core::w!("RustyBar.FullSize"), ..Default::default() };
        RegisterClassW(&wc) != 0
    });
    if !*class.get() { return None; }
    unsafe {
        let wnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, windows::core::w!("RustyBar.FullSize"), &w(APP_TITLE).h(), WS_POPUP | WS_DISABLED,
            0, 0, 1, 1, None, None, Some(GetModuleHandleW(None).unwrap_or_default().into()), None).ok()?;
        let picture = DwmRegisterThumbnail(wnd, window).unwrap_or(0);
        SetWindowLongPtrW(wnd, GWLP_USERDATA, picture);
        let full = if picture != 0 { DwmQueryThumbnailSourceSize(picture).unwrap_or_default() } else { SIZE::default() };
        let place = if picture != 0 || cfg!(RUSTYBAR_TEST) { placeOf(window, full) } else { None };
        let Some((r, fills)) = place else { let _ = DestroyWindow(wnd); return None; };
        let _ = SetLayeredWindowAttributes(wnd, kClear, 255, LWA_COLORKEY | LWA_ALPHA);
        let yes = windows::core::BOOL::from(true);
        let _ = DwmSetWindowAttribute(wnd, DWMWA_TRANSITIONS_FORCEDISABLED, &yes as *const _ as *const _, size_of_val(&yes) as u32);
        if !fills { roundCorners(wnd); }
        if picture != 0 {
            let t = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: rc(0, 0, r.right - r.left, r.bottom - r.top), fVisible: true.into(), opacity: 255, ..Default::default() };
            let _ = DwmUpdateThumbnailProperties(picture, &t);
        }
        // Below the preview and the bar there, if that lies above windows at all
        let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        let bar = bars().iter().map(|b| { let b = b.get(); (b.mon, b.wnd) }).find(|b| b.0 == mon).map_or(preview, |b| b.1);
        let above = if GetWindowLongPtrW(bar, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 && IsWindowVisible(bar).as_bool() && isBelow(bar, preview) { bar } else { preview };
        let _ = SetWindowPos(wnd, Some(above), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = UpdateWindow(wnd);
        Some(wnd)
    }
}
fn isBelow(h: HWND, other: HWND) -> bool {
    let mut w = other;
    for _ in 0..1000 { // the order can change meanwhile
        w = unsafe { GetWindow(w, GW_HWNDNEXT) }.unwrap_or_default();
        if w.0.is_null() || w == h { break; }
    }
    w == h
}

const kTimer: usize = 81;
const kRest: u32 = 500;  // ms until the first one shows
const kNext: u32 = 60;   // from one picture to the next
const kLeave: u32 = 150; // after the mouse has left, to cross a gap without a flash
const kStay: u32 = 200;  // after a click, until the window itself is there
static g_now: G<HWND> = G::new(NONE);  // shown in full size
static g_next: G<HWND> = G::new(NONE); // shown when the timer is due; null: none
pub fn peeked() -> HWND { g_now.v() }
/// The mouse is on the picture of that window, or on none
pub fn peekAt(preview: HWND, window: HWND) {
    if window == g_next.v() { return; }
    g_next.set(window);
    let wait = if window.0.is_null() { kLeave } else if g_now.v().0.is_null() { kRest } else { kNext };
    unsafe {
        if window == g_now.v() { let _ = KillTimer(Some(preview), kTimer); }
        else { SetTimer(Some(preview), kTimer, wait, None); }
    }
}
/// For WM_TIMER of the preview; false: it is not ours
pub fn peekDue(preview: HWND, timer: usize) -> bool {
    if timer != kTimer { return false; }
    let _ = unsafe { KillTimer(Some(preview), kTimer) };
    let w = g_next.v();
    if w == g_now.v() { return true; }
    let there = !w.0.is_null() && unsafe { IsWindow(Some(w)) }.as_bool();
    g_now.set(if there { w } else { NONE });
    put(if there { show(w, preview) } else { None }.unwrap_or(NONE));
    true
}
pub fn peekEnd(preview: HWND) {
    if !preview.0.is_null() { let _ = unsafe { KillTimer(Some(preview), kTimer) }; }
    g_next.set(NONE);
    g_now.set(NONE);
    put(NONE);
}
/// A click: the picture stays for a moment, until the window itself has come to the front
pub fn peekStays() {
    let h = g_large.v();
    if h.0.is_null() { return; }
    g_large.set(NONE);
    unsafe { if SetTimer(Some(h), 1, kStay, None) == 0 { let _ = DestroyWindow(h); } }
}
