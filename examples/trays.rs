// Icons beside the clock and Windows' own panels, for tests on real Windows (test/windows/trays.ps1).
// trays icon TITLE VERSION LOG [aware|system] [menu]  a program with an icon: writes down what it is told about clicks, where the mouse was and where Windows says that the
//                       icon is. VERSION: 0, 3 or 4, as programs ask for. menu: on a right click it shows a window of its own at the icon, as programs without Windows' menus do
// trays spy LOG MS      stands in for the taskbar for that long, writes down what programs ask it and what Explorer answers
// trays panels          Windows' own panels: class|program|rect|can be seen or not, and whether one is in front
// trays front           what is in front
// trays pad MODE Y LOG  a window for clicks that stays in the back, as our bars are, at 300,Y. Written down with every click: what is in front before and after it, and once the
//                       test app was asked to the front. MODE: 0 like that, 1 it says that a click may bring it to the front, 2 and has no style that forbids it, 3 and loses that style just before, 4 it presses Escape
// trays bar             where programs find the taskbar when they ask Windows, and when they look for its window
#![allow(non_snake_case, non_upper_case_globals)]
use rb::common::*;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use windows::core::w as wz;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, DPI_AWARENESS_CONTEXT_SYSTEM_AWARE};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_KEYBOARD, KEYEVENTF_KEYUP, VK_ESCAPE};
use windows::Win32::UI::Shell::*;

static g_log: L<WString> = L::new(WString::new);
static g_version: G<u32> = G::new(0);
static g_menu: G<HWND> = G::new(HWND(std::ptr::null_mut()));
static g_real: G<HWND> = G::new(HWND(std::ptr::null_mut()));
const ICON: u32 = WM_APP + 9;

fn note(t: String) {
    println!("{t}");
    if g_log.get().empty() { return; }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(g_log.get().text()) { let _ = f.write_all((t + "\r\n").as_bytes()); }
}
fn titleOf(h: HWND) -> String { let mut t = [0u16; 99]; unsafe { GetWindowTextW(h, &mut t); } WString::upTo0(&t).text() }
fn said(r: &RECT) -> String { format!("{},{},{},{}", r.left, r.top, r.right, r.bottom) }
fn place(h: HWND) -> String {
    let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: h, uID: 7, ..Default::default() };
    unsafe { Shell_NotifyIconGetRect(&id) }.map_or_else(|e| format!("error {:08x}", e.code().0), |r| said(&r))
}
fn add(h: HWND, what: NOTIFY_ICON_MESSAGE) -> bool {
    unsafe {
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 7, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, uCallbackMessage: ICON, hIcon: LoadIconW(None, IDI_WARNING).unwrap_or_default(), ..Default::default() };
        for (a, b) in n.szTip.iter_mut().zip(format!("Icon of {}", titleOf(h)).encode_utf16()) { *a = b; }
        let ok = Shell_NotifyIconW(what, &n).as_bool();
        n.Anonymous.uVersion = g_version.v();
        if g_version.v() != 0 { let v = Shell_NotifyIconW(NIM_SETVERSION, &n).as_bool(); note(format!("version {}: {v}", g_version.v())); }
        ok
    }
}
unsafe extern "system" fn iconProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    static again: L<u32> = L::new(|| unsafe { RegisterWindowMessageW(wz!("TaskbarCreated")) });
    if m == *again.get() { note(format!("the taskbar is new, added again: {}", add(h, NIM_ADD))); }
    if m == ICON {
        let e = l.0 as u32 & 0xFFFF;
        if e == WM_MOUSEMOVE { return LRESULT(0); }
        let name = match e { WM_LBUTTONDOWN => "left down".into(), WM_LBUTTONUP => "left up".into(), WM_RBUTTONDOWN => "right down".into(), WM_RBUTTONUP => "right up".into(), WM_CONTEXTMENU => "menu".into(), NIN_SELECT => "select".into(), NIN_POPUPOPEN => "popup".into(), NIN_POPUPCLOSE => "popup away".into(), _ => format!("{e:x}") };
        let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
        let at = place(h);
        note(format!("{name}: wp {},{} lp high {} mouse {},{} icon {at}", wp.0 as i16, (wp.0 >> 16) as i16, l.0 as u32 >> 16, p.x, p.y));
        if e == WM_RBUTTONUP && !g_menu.v().0.is_null() {
            let r: Vec<i32> = at.split(',').map(|n| n.parse().unwrap_or(0)).collect();
            if r.len() == 4 { // its lower right corner at the middle of the icon, and all of it on that monitor
                let (x, y) = ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2);
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut i);
                let _ = SetWindowPos(g_menu.v(), Some(HWND_TOPMOST), x.min(i.rcMonitor.right) - 200, y.min(i.rcMonitor.bottom) - 200, 200, 200, SWP_SHOWWINDOW);
                let _ = SetForegroundWindow(g_menu.v());
            }
        }
    }
    DefWindowProcW(h, m, wp, l)
}
static g_mode: G<i32> = G::new(0);
unsafe fn forbid(h: HWND, on: bool) { unsafe { let x = GetWindowLongPtrW(h, GWL_EXSTYLE); let n = WS_EX_NOACTIVATE.0 as isize; if (x & n != 0) != on { SetWindowLongPtrW(h, GWL_EXSTYLE, if on { x | n } else { x & !n }); } } }
unsafe fn escape() { unsafe { for up in [false, true] { let mut i = INPUT { r#type: INPUT_KEYBOARD, ..Default::default() }; i.Anonymous.ki.wVk = VK_ESCAPE; if up { i.Anonymous.ki.dwFlags = KEYEVENTF_KEYUP; } SendInput(&[i], size_of::<INPUT>() as i32); } } }
unsafe extern "system" fn padProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    let front = || about(GetForegroundWindow()).split('|').next().unwrap_or("").to_string();
    let mode = g_mode.v();
    if m == WM_NCHITTEST && mode == 3 { forbid(h, false); }
    if m == WM_MOUSEACTIVATE { note(format!("  asked: {}", front())); return LRESULT(if [1, 2, 3].contains(&mode) { MA_ACTIVATE } else { MA_NOACTIVATE } as isize); }
    if m == WM_LBUTTONDOWN {
        let was = front();
        if mode == 4 { escape(); }
        let ok = mode != 4 && SetForegroundWindow(FindWindowW(wz!("TestApp"), PCWSTR::null()).unwrap_or_default()).as_bool();
        note(format!("  down: {was}, app asked: {ok} {}", front()));
        if mode == 3 { forbid(h, true); }
    }
    if m == WM_LBUTTONUP { note(format!("  up: {}", front())); }
    DefWindowProcW(h, m, wp, l)
}
unsafe extern "system" fn menuProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_ACTIVATE && wp.0 & 0xFFFF == 0 { note("the menu closes".into()); let _ = ShowWindow(h, SW_HIDE); }
    DefWindowProcW(h, m, wp, l)
}
unsafe extern "system" fn spyProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_COPYDATA && l.0 != 0 {
        let c = &*(l.0 as *const COPYDATASTRUCT);
        let mut r = 0usize;
        SendMessageTimeoutW(g_real.v(), m, wp, l, SMTO_ABORTIFHUNG, 3000, Some(&mut r));
        let n = (c.cbData as usize).min(64) / 4;
        let words: Vec<String> = (0..n).map(|i| format!("{:x}", (c.lpData as *const u32).add(i).read_unaligned())).collect();
        note(format!("asked {} with {} bytes: {} -> {:x} = {},{}", c.dwData, c.cbData, words.join(" "), r, r as i16, (r >> 16) as i16));
        return LRESULT(r as isize);
    }
    if m >= WM_USER || m == WM_COMMAND { note(format!("message {m:x} {:x} {:x}", wp.0, l.0)); return SendMessageW(g_real.v(), m, Some(wp), Some(l)); }
    DefWindowProcW(h, m, wp, l)
}
unsafe fn make(class: PCWSTR, title: &WString, f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT, ex: WINDOW_EX_STYLE) -> HWND {
    unsafe {
        let inst = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: inst, lpszClassName: class, hbrBackground: HBRUSH(6 as _), ..Default::default() });
        CreateWindowExW(ex, class, &title.h(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None).unwrap_or_default()
    }
}
unsafe fn pump() { unsafe { let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); } } }
fn about(h: HWND) -> String {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(h, &mut r); }
    format!("{}|{}|{}|{}{}", className(h).text(), baseName(&appOf(h).target).text(), said(&r), if unsafe { IsWindowVisible(h) }.as_bool() && !isCloaked(h) { "seen" } else { "hidden" }, if unsafe { GetForegroundWindow() } == h { " front" } else { "" })
}
unsafe extern "system" fn panel(h: HWND, _: LPARAM) -> windows::core::BOOL {
    let c = className(h);
    if ["Windows.UI.Core.CoreWindow", "ControlCenterWindow", "XamlExplorerHostIslandWindow", "TopLevelWindowForOverflowXamlIsland", "WindowsDashboard", "RustyBar.Tray"].iter().any(|n| c == *n) { println!("{}", about(h)); }
    TRUE
}
fn main() {
    let v: Vec<WString> = std::env::args_os().map(|a| WString(a.encode_wide().collect())).collect();
    let has = |t: &str| v.iter().any(|a| *a == t);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(if has("system") { DPI_AWARENESS_CONTEXT_SYSTEM_AWARE } else { DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 });
        if v[1] == "panels" { let _ = EnumWindows(Some(panel), LPARAM(0)); }
        if v[1] == "bar" {
            let (mut d, mut r) = (APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() }, RECT::default());
            SHAppBarMessage(ABM_GETTASKBARPOS, &mut d);
            let _ = GetWindowRect(FindWindowW(wz!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default(), &mut r);
            println!("asked: {} at edge {}, its window: {}", said(&d.rc), d.uEdge, said(&r));
        }
        if v[1] == "front" { println!("{}", about(GetForegroundWindow())); }
        if v[1] == "icon" {
            g_version.set(v[3].toi() as u32); *g_log.get() = v[4].clone();
            if has("menu") { g_menu.set(make(wz!("TrayMenu"), &v[2], menuProc, WS_EX_TOOLWINDOW)); }
            let h = make(wz!("TrayIcon"), &v[2], iconProc, WS_EX_TOOLWINDOW);
            note(format!("window {:x}, added: {}, icon {}", h.0 as usize, add(h, NIM_ADD), place(h)));
            pump();
        }
        if v[1] == "pad" {
            g_mode.set(v[2].toi()); *g_log.get() = v[4].clone();
            let h = make(wz!("TrayPad"), &v[2], padProc, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | if g_mode.v() == 2 { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE });
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 300, v[3].toi(), 300, 100, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            pump();
        }
        if v[1] == "spy" {
            *g_log.get() = v[2].clone();
            g_real.set(FindWindowW(wz!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default());
            let h = make(wz!("Shell_TrayWnd"), &WString::new(), spyProc, WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            note(format!("in front: {}", FindWindowW(wz!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default() == h));
            SetTimer(None, 0, v[3].toi() as u32, Some(ends));
            pump();
        }
    }
}
unsafe extern "system" fn ends(_: HWND, _: u32, _: usize, _: u32) { std::process::exit(0); }
