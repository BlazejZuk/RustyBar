// What real Windows does when a window of another program is moved, made invisible or asked for, while that program is too busy to answer.
//   lab            does all of it and prints a table
#![allow(non_snake_case, non_upper_case_globals, unused_must_use)]
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};
use std::time::Duration;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Performance::*, Threading::*};
use windows::Win32::UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*};

fn now() -> i64 { let (mut c, mut f) = (0, 0); unsafe { QueryPerformanceCounter(&mut c); QueryPerformanceFrequency(&mut f); } (c as i128 * 1_000_000 / f as i128) as i64 }
#[derive(Clone, Copy)] struct H(HWND);
unsafe impl Send for H {}
unsafe impl Sync for H {}
fn rect(h: HWND) -> RECT { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r); } r }
fn dpi(h: HWND) -> u32 { unsafe { GetDpiForWindow(h) } }

unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DESTROY { PostQuitMessage(0); }
    DefWindowProcW(h, m, a, l)
}
// lab child <how>: h(idden), s(hown), m(aximized), p(laced by SetWindowPlacement in one go), v(isible from birth); then busy, shows itself, busy, answers
unsafe fn child(how: &str) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let inst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
    let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("Lab"), hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0), ..Default::default() };
    RegisterClassW(&c);
    let born = now();
    let style = WS_OVERLAPPEDWINDOW | if how == "v" { WS_VISIBLE } else { WINDOW_STYLE(0) };
    let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Lab"), w!("Lab"), style, 100, 100, 800, 600, None, None, Some(inst), None).unwrap();
    let made = now();
    if how == "s" { ShowWindow(h, SW_SHOW); }
    if how == "v" || how == "p0" { } else { Sleep(300); }
    let mut shown = now();
    if how == "h" { ShowWindow(h, SW_SHOW); }
    if how == "m" { ShowWindow(h, SW_MAXIMIZE); }
    if how.starts_with('p') {
        let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_SHOWNORMAL.0 as u32, rcNormalPosition: RECT { left: 100, top: 100, right: 900, bottom: 700 }, ..Default::default() };
        shown = now();
        SetWindowPlacement(h, &p);
    }
    let after = now();
    Sleep(300);
    let at = rect(h);
    let mut m = MSG::default();
    let until = now() + 400_000;
    while now() < until { while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } Sleep(2); }
    let end = rect(h);
    println!("child born {} made {} shown {} after {} | at {},{} {}x{} then {},{} {}x{} dpi {} max {}", born, made, shown, after, at.left, at.top, at.right - at.left, at.bottom - at.top, end.left, end.top, end.right - end.left, end.bottom - end.top, dpi(h), IsZoomed(h).as_bool());
}

static MOVED: AtomicI64 = AtomicI64::new(0);
static DONE: AtomicI64 = AtomicI64::new(0);
static STOP: AtomicBool = AtomicBool::new(false);

unsafe fn act(h: HWND, op: &str, x: i32) -> String {
    let f = SWP_NOZORDER | SWP_NOACTIVATE;
    let r = rect(h);
    let to = |more: SET_WINDOW_POS_FLAGS| format!("{:?}", SetWindowPos(h, None, x, r.top, 700, 500, f | more).is_ok());
    match op {
        "plain" => to(SWP_NOSIZE),
        "async" => to(SWP_NOSIZE | SWP_ASYNCWINDOWPOS),
        "quiet" => to(SWP_NOSIZE | SWP_NOSENDCHANGING),
        "quiet+size" => to(SWP_NOSENDCHANGING),
        "quiet+noredraw" => to(SWP_NOSIZE | SWP_NOSENDCHANGING | SWP_NOREDRAW | SWP_NOCOPYBITS | SWP_DEFERERASE),
        "quiet+async" => to(SWP_NOSIZE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS),
        "defer" => { let d = BeginDeferWindowPos(1).unwrap(); let d = DeferWindowPos(d, h, None, x, r.top, 0, 0, f | SWP_NOSIZE | SWP_NOSENDCHANGING).unwrap(); format!("{:?}", EndDeferWindowPos(d).is_ok()) }
        "movewindow" => format!("{:?}", MoveWindow(h, x, r.top, 800, 600, false).is_ok()),
        "placement" | "placement+async" => {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(h, &mut p);
            p.rcNormalPosition = RECT { left: x, top: 100, right: x + 800, bottom: 700 };
            if !IsWindowVisible(h).as_bool() { p.showCmd = SW_HIDE.0 as u32; }
            if op == "placement+async" { p.flags = WPF_ASYNCWINDOWPLACEMENT; }
            format!("{:?}", SetWindowPlacement(h, &p).is_ok())
        }
        "hide" => format!("{:?}", SetWindowPos(h, None, 0, 0, 0, 0, f | SWP_NOMOVE | SWP_NOSIZE | SWP_NOSENDCHANGING | SWP_HIDEWINDOW).is_ok()),
        "layered" => {
            let was = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, was | WS_EX_LAYERED.0 as isize);
            format!("{:?} {:?}", SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA).is_ok(), GetLastError())
        }
        "region" => { let g = CreateRectRgn(0, 0, 0, 0); format!("{} {:?}", SetWindowRgn(h, Some(g), false), GetLastError()) }
        "cloak" => { let on = BOOL(1); format!("{:?}", DwmSetWindowAttribute(h, DWMWA_CLOAK, &on as *const _ as *const _, 4)) }
        "notransition" => { let on = BOOL(1); format!("{:?}", DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as *const _, 4)) }
        _ => String::from("?"),
    }
}
fn state(h: HWND) -> (i32, i32, isize, i32) { unsafe {
    let r = rect(h); let mut g = RECT::default();
    let mut c = 0u32; DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as *mut _, 4);
    (r.left, r.right - r.left, GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize, GetWindowRgnBox(h, &mut g).0 * 16 + c as i32 + IsWindowVisible(h).as_bool() as i32 * 256)
} }

static EV: std::sync::Mutex<Vec<(u32, i64, i64, i32, bool, u32)>> = std::sync::Mutex::new(Vec::new()); // event, when it came, its own time, left edge, visible, style
unsafe extern "system" fn event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, t: u32) {
    if obj != 0 || child != 0 { return; }
    let n = now();
    let mut c = [0u16; 16]; let l = GetClassNameW(h, &mut c);
    if &c[..l as usize] != &[76, 97, 98] { return; }
    let q = QUIET.load(SeqCst);
    if q != 0 && rect(h).left < 1000 && (q & 1 != 0 || ev != EVENT_OBJECT_CREATE) { let g = H(h); std::thread::spawn(move || { let g = g; SetWindowPos(g.0, None, 2300, 200, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOSENDCHANGING); }); }
    EV.lock().unwrap().push((ev, n, t as i64, rect(h).left, IsWindowVisible(h).as_bool(), GetWindowLongPtrW(h, GWL_STYLE) as u32));
}
static QUIET: AtomicI64 = AtomicI64::new(0);

fn main() { unsafe {
    let a: Vec<String> = std::env::args().collect();
    if a.len() > 2 && a[1] == "child" { child(&a[2]); return; }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let me = std::env::current_exe().unwrap();
    println!("---- what works at once on a program that does not answer (ms after the call)");
    for how in ["h", "s"] { for op in ["plain", "async", "quiet", "quiet+size", "quiet+noredraw", "quiet+async", "defer", "movewindow", "placement", "placement+async", "hide", "layered", "region", "cloak", "notransition"] {
        let c = std::process::Command::new(&me).args(["child", how]).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let h = loop { if let Ok(h) = FindWindowW(w!("Lab"), PCWSTR::null()) { if how == "h" || IsWindowVisible(h).as_bool() { break h; } } Sleep(1); };
        Sleep(60); // it sleeps for 300 now
        MOVED.store(0, SeqCst); DONE.store(0, SeqCst); STOP.store(false, SeqCst);
        let before = state(h);
        let g = H(h);
        let w = std::thread::spawn(move || { let g = g; while !STOP.load(SeqCst) { if state(g.0) != before { MOVED.store(now(), SeqCst); return; } std::thread::sleep(Duration::from_micros(50)); } });
        let from = now();
        let op2 = op.to_string();
        let g = H(h);
        let d = std::thread::spawn(move || { let g = g; let r = act(g.0, &op2, 2300); DONE.store(now(), SeqCst); r });
        while now() < from + 150_000 { Sleep(5); }
        let early = MOVED.load(SeqCst); let st = state(h);
        STOP.store(true, SeqCst); w.join();
        let out = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
        let r = d.join().unwrap();
        let ms = |t: i64| if t == 0 { "never".to_string() } else { format!("{:.2}", (t - from) as f64 / 1000.0) };
        println!("{} {:16} changed {:>7}  returned {:>8}  {}  state {:?} -> {:?}\n      {}", if how == "h" { "hidden " } else { "visible" }, op, ms(early), ms(DONE.load(SeqCst)), r, before, st, out.trim().split('|').nth(1).unwrap_or(""));
    } }
    println!("---- events, and what a thread that moves at once can do");
    std::thread::spawn(|| {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        for e in [EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_NAMECHANGE] { SetWinEventHook(e, e, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT); }
        let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    Sleep(300);
    for q in [0, 1, 2] { for how in ["h", "m", "p", "p0", "v"] { for _ in 0..2 {
        QUIET.store(q, SeqCst); EV.lock().unwrap().clear();
        let c = std::process::Command::new(&me).args(["child", how]).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let out = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
        let t: Vec<i64> = out.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        println!("moves {} how {:3} made +{} show +{} until +{} |{}", q, how, t[1] - t[0], t[2] - t[0], t[3] - t[0], out.trim().split('|').nth(1).unwrap_or(""));
        for (e, n, _, x, v, s) in EV.lock().unwrap().iter().take(14) { println!("      {:>9} us  {}  x {} {} caption {}", n - t[0], match *e { EVENT_OBJECT_CREATE => "create", EVENT_OBJECT_SHOW => "show", EVENT_OBJECT_LOCATIONCHANGE => "moved", EVENT_SYSTEM_FOREGROUND => "front", _ => "name" }, x, if *v { "visible" } else { "hidden" }, s & WS_CAPTION.0 == WS_CAPTION.0); }
    } } }
} }
