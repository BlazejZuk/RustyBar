//! Port of test/probe.cpp
// probe list            every visible top-level window: class|title|rect|state|monitor
// probe click X Y [r|m] real mouse input;  probe drag X1 Y1 X2 Y2;  probe mons
// probe post CLASS MESSAGE WPARAM LPARAM: a message from a stranger to the first window of that class, and to message-only ones
// probe crash CLASS     lets the program of that window run into memory that is not there, as a real fault does
// probe during X Y TITLE A B: a click while that window comes to the front (below)
// probe keys CODE ...    presses keys one after the other, by their number; s, c, w, a before it for Shift, Ctrl, Windows, Alt
// probe play STEP ...    holds and presses keys as a hand does, all in one go (below)
// probe pid CLASS       the number of the program that window belongs to
// probe access CLASS [N]  what a screen reader gets to know about the first window of that class, or the Nth from 0: number|role|state|name|value|about|rect
// probe press CLASS N NAME  presses the button with that name there, as a screen reader does;  probe reach ... brings the keyboard to it
// probe where TITLE     what a program hears that asks the taskbar where the icon of that window of our test app is: left,top,right,bottom
#![allow(non_snake_case)]
use rb::common::*;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use windows::core::{w as wz, Interface, BOOL, BSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, CUIAutomation, IAccessible, IUIAutomation, IUIAutomationSelectionItemPattern, TreeScope_Descendants, UIA_ListItemControlTypeId, UIA_SelectionItemPatternId, SELFLAG_TAKEFOCUS};
use windows::Win32::System::Threading::{CreateRemoteThread, OpenProcess, Sleep, PROCESS_ALL_ACCESS};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// One line for the output, in UTF-8
struct Line(String);
impl Line {
    fn new() -> Line { Line(String::new()) }
    fn t(mut self, t: &str) -> Line { self.0 += t; self }
    fn ls(self, t: &WString) -> Line { self.t(&t.text()) }
    fn print(self) { let _ = std::io::stdout().write_all(self.0.as_bytes()); }
}
fn to(x: i32, y: i32) { unsafe { let _ = SetCursorPos(x, y); Sleep(60); } }
fn mouse(f: MOUSE_EVENT_FLAGS) { unsafe { mouse_event(f, 0, 0, 0, 0); } }
unsafe extern "system" fn list(h: HWND, _: LPARAM) -> BOOL {
    if !IsWindowVisible(h).as_bool() { return BOOL(1); }
    let (mut k, mut t, mut r) = ([0u16; 99], [0u16; 99], RECT::default());
    GetClassNameW(h, &mut k); GetWindowTextW(h, &mut t); let _ = GetWindowRect(h, &mut r);
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
    Line::new().ls(&WString::upTo0(&k)).t("|").ls(&WString::upTo0(&t)).t(&format!("|{},{},{},{}|{}{}{}|mon@{}\r\n", r.left, r.top, r.right, r.bottom,
        if IsIconic(h).as_bool() { "min" } else if IsZoomed(h).as_bool() { "max" } else { "normal" },
        if GetForegroundWindow() == h { " fg" } else { "" }, if GetWindowLongW(h, GWL_EXSTYLE) & 8 != 0 { " top" } else { "" }, mi.rcMonitor.left)).print();
    BOOL(1)
}
unsafe extern "system" fn mons(h: HMONITOR, _: HDC, _: *mut RECT, _: LPARAM) -> BOOL {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(h, &mut i);
    Line::new().t(&format!("{},{},{},{} work bottom {}\r\n", i.rcMonitor.left, i.rcMonitor.top, i.rcMonitor.right, i.rcMonitor.bottom, i.rcWork.bottom)).print();
    BOOL(1)
}
/// The window a screen reader would ask, among all of that class
unsafe fn speaker(class: &WString, nth: i32) -> Option<(HWND, IAccessible)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut h = HWND::default();
        let mut left = nth;
        loop {
            h = FindWindowExW(None, Some(h), &class.h(), PCWSTR::null()).ok()?;
            if IsWindowVisible(h).as_bool() { if left == 0 { break; } left -= 1; }
        }
        let mut p = std::ptr::null_mut();
        if let Err(e) = AccessibleObjectFromWindow(h, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p) { Line::new().t(&format!("no object: {e}\r\n")).print(); return None; }
        if p.is_null() { None } else { Some((h, IAccessible::from_raw(p))) }
    }
}
unsafe fn access(v: &[WString]) {
    unsafe {
        let Some((_, a)) = speaker(&v[2], v.get(3).map_or(0, |n| n.toi())) else { return };
        let text = |t: windows::core::Result<BSTR>| WString(t.map(|t| t.to_vec()).unwrap_or_default());
        let count = a.accChildCount().unwrap_or(-1);
        let on = a.accFocus().ok().and_then(|f| wholeOf(&f)).unwrap_or(0);
        Line::new().ls(&text(a.get_accName(&VARIANT::from(0)))).t(&format!(" has {count}, the keyboard is at {on}\r\n")).print();
        for i in 1..=count {
            let c = VARIANT::from(i);
            let n = |t: windows::core::Result<VARIANT>| t.ok().and_then(|t| wholeOf(&t)).unwrap_or(-1);
            let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
            let _ = a.accLocation(&mut x, &mut y, &mut w, &mut h, &c);
            let clean = |t: WString| WString(t.iter().map(|&c| if c < 32 { b' ' as u16 } else { c }).collect());
            Line::new().t(&format!("{i}|{}|{:x}|", n(a.get_accRole(&c)), n(a.get_accState(&c)))).ls(&clean(text(a.get_accName(&c)))).t("|").ls(&clean(text(a.get_accValue(&c)))).t("|").ls(&clean(text(a.get_accDescription(&c))))
                .t(&format!("|{x},{y},{w},{h}\r\n")).print();
        }
    }
}
unsafe fn ask(v: &[WString], press: bool) {
    unsafe {
        let Some((_, a)) = speaker(&v[2], v[3].toi()) else { return };
        for i in 1..=a.accChildCount().unwrap_or(0) {
            let c = VARIANT::from(i);
            if !a.get_accName(&c).is_ok_and(|n| n.to_vec() == *v[4]) { continue; }
            let done = if press { a.accDoDefaultAction(&c) } else { a.accSelect(SELFLAG_TAKEFOCUS as i32, &c) };
            Line::new().t(&match done { Ok(()) => "done\r\n".to_string(), Err(e) => format!("refused: {e}\r\n") }).print();
            return;
        }
        Line::new().t("not there\r\n").print();
    }
}
/// What Windows' own window for Alt + Tab lists, the chosen one with a star
unsafe fn windowsList(h: HWND) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let mut names = vec![];
        for _ in 0..12 { // they come one after the other
          let all = u.ElementFromHandle(h)?.FindAll(TreeScope_Descendants, &u.CreateTrueCondition()?)?;
          let had = names.len();
          names.clear();
          for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            if e.CurrentControlType()? != UIA_ListItemControlTypeId { continue; }
            let on = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).and_then(|p| p.CurrentIsSelected()).is_ok_and(|b| b.as_bool());
            let r = e.CurrentBoundingRectangle()?;
            names.push(format!("{}{} at {},{} {}x{}", if on { "*" } else { "" }, e.CurrentName()?, r.left, r.top, r.right - r.left, r.bottom - r.top));
          }
          if had > 0 && names.len() == had { break; }
          Sleep(150);
        }
        Line::new().t(&format!("  {}\r\n", names.join(" | "))).print();
        Ok(())
    }
}
/// play STEP ...: +a and -a hold and let go a key (a Alt, g the right one, s Shift, c Ctrl, w Windows), a number presses the key with that code, .300 waits,
/// @X,Y moves the mouse, l and m click there, ? says what is in front and what the window for Alt + Tab lists, =CLASS waits for a window and says how long it took,
/// % says the same shortly: RustyBar's window with its monitor and its list, that of Windows, or the title of the one in front and its state
unsafe fn play(steps: &[WString]) {
    unsafe {
        let mut last = std::time::Instant::now();
        for t in steps {
            let (c, rest) = (t[0] as u8, t.substr(1));
            match c {
                b'+' | b'-' => {
                    let k = match rest[0] as u8 { b'a' => VK_LMENU, b'g' => VK_RMENU, b's' => VK_SHIFT, b'c' => VK_CONTROL, _ => VK_LWIN };
                    keybd_event(k.0 as u8, 0, if c == b'-' { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, 0);
                    Sleep(15);
                }
                b'.' => Sleep(rest.toi() as u32),
                b'@' => { let y = rest.findc(',', 0) + 1; to(rest.toi(), rest.substr(y).toi()); }
                b'l' | b'm' => { let d = if c == b'm' { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_LEFTDOWN }; mouse(d); Sleep(30); mouse(MOUSE_EVENT_FLAGS(d.0 * 2)); }
                b'=' => {
                    let there = || shown(&rest);
                    while there().is_none() && last.elapsed().as_millis() < 3000 { Sleep(1); }
                    Line::new().ls(&rest).t(&format!(" after {} ms\r\n", if there().is_some() { last.elapsed().as_millis() as i32 } else { -1 })).print();
                }
                b'%' => {
                    let said = if let Some((h, a)) = shown(&w("RustyBar.Switch")).and_then(|_| speaker(&w("RustyBar.Switch"), 0)) {
                        let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r);
                        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }, MONITOR_DEFAULTTONEAREST), &mut i);
                        let on = a.accFocus().ok().and_then(|f| wholeOf(&f)).unwrap_or(0);
                        let names: Vec<String> = (1..=a.accChildCount().unwrap_or(0)).map(|n| format!("{}{}", if n == on { "*" } else { "" }, a.get_accName(&VARIANT::from(n)).unwrap_or_default())).collect();
                        let m = i.rcMonitor;
                        let off = (r.left - m.left - (m.right - r.right)).abs() + (r.top - m.top - (m.bottom - r.bottom)).abs(); // it belongs into the middle
                        format!("{}{}: {}", if m.left == 0 { "left" } else { "right" }, if off > 4 { format!(" ({},{},{},{} on {},{},{},{})", r.left, r.top, r.right, r.bottom, m.left, m.top, m.right, m.bottom) } else { String::new() }, names.join(" "))
                    } else {
                        let h = GetForegroundWindow();
                        let mut title = [0u16; 99]; GetWindowTextW(h, &mut title);
                        match className(h) {
                            c if c.isAt(0, 7, "TestApp") => format!("{}{}", WString::upTo0(&title), if IsZoomed(h).as_bool() { " max" } else if IsIconic(h).as_bool() { " min" } else { "" }),
                            c if c == "XamlExplorerHostIslandWindow" => "Windows".into(),
                            c => c.to_string(),
                        }
                    };
                    Line::new().t(&format!("{said}\r\n")).print();
                }
                b'?' => {
                    let h = GetForegroundWindow();
                    let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r);
                    let mut title = [0u16; 99]; GetWindowTextW(h, &mut title);
                    Line::new().t("front: ").ls(&className(h)).t("|").ls(&WString::upTo0(&title)).t(&format!("|{},{},{},{}\r\n", r.left, r.top, r.right, r.bottom)).print();
                    if className(h) == "RustyBar.Switch" { access(&[w(""), w(""), w("RustyBar.Switch")]); }
                    else if !className(h).isAt(0, 7, "TestApp") { if let Err(e) = windowsList(h) { Line::new().t(&format!("  no list: {e}\r\n")).print(); } }
                }
                _ => { let k = t.toi() as u8; last = std::time::Instant::now(); keybd_event(k, 0, KEYBD_EVENT_FLAGS(0), 0); Sleep(20); keybd_event(k, 0, KEYEVENTF_KEYUP, 0); Sleep(20); }
            }
        }
    }
}
/// A window of that class that can be seen
unsafe fn shown(class: &WString) -> Option<HWND> {
    unsafe {
        let mut h = HWND::default();
        loop { h = FindWindowExW(None, Some(h), &class.h(), PCWSTR::null()).ok()?; if IsWindowVisible(h).as_bool() { return Some(h); } }
    }
}
fn main() {
    let v: Vec<WString> = std::env::args_os().map(|a| WString(a.encode_wide().collect())).collect();
    let c = v.len();
    let m = &v[1];
    let n = |i: usize| v[i].toi();
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if *m == "list" { let _ = EnumWindows(Some(list), LPARAM(0)); }
        if *m == "access" { access(&v); }
        if *m == "play" { play(&v[2..]); }
        if *m == "hide" { for t in &v[2..] { while let Some(h) = shown(t) { let _ = ShowWindow(h, SW_HIDE); } } } // hide CLASS ...: every window of these classes
        if *m == "min" { let _ = ShowWindow(FindWindowW(wz!("TestApp"), &v[2].h()).unwrap_or_default(), SW_MINIMIZE); }
        if *m == "where" { // as Windows asks: the size first, then the corner
            let h = FindWindowW(wz!("TestApp"), &v[2].h()).unwrap_or_default();
            let bar = FindWindowW(wz!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            let ask = |what: u32| {
                let q = [0x34753423u32, what, 32, 0, h.0 as usize as u32, 7, 0, 0, 0, 0];
                let c = COPYDATASTRUCT { dwData: 3, cbData: 40, lpData: q.as_ptr() as *mut _ };
                let r = SendMessageW(bar, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize))).0 as u32;
                (r as i16 as i32, (r >> 16) as i16 as i32)
            };
            let (size, at) = (ask(2), ask(1));
            Line::new().t(&format!("{},{},{},{}\r\n", at.0, at.1, at.0 + size.0, at.1 + size.1)).print();
        }
        if *m == "press" || *m == "reach" { ask(&v, *m == "press"); }
        if *m == "mons" { let _ = EnumDisplayMonitors(None, None, Some(mons), LPARAM(0)); }
        if *m == "put" { // put <title> <x> <y> <1 normal, 3 maximized, 6 minimized>: moves a window as Windows does when a monitor goes
            let h = FindWindowW(wz!("TestApp"), &v[2].h()).unwrap_or_default();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(h, None, n(3), n(4), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            if n(5) != 1 { let _ = ShowWindow(h, if n(5) == 3 { SW_MAXIMIZE } else { SW_MINIMIZE }); }
        }
        if *m == "post" || *m == "crash" || *m == "pid" {
            let mut h = FindWindowW(&v[2].h(), PCWSTR::null()).unwrap_or_default();
            if h.0.is_null() { h = FindWindowExW(Some(HWND_MESSAGE), None, &v[2].h(), PCWSTR::null()).unwrap_or_default(); }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if *m == "post" { Line::new().t(if !h.0.is_null() && PostMessageW(Some(h), if n(3) != 0 { n(3) as u32 } else { RegisterWindowMessageW(&v[3].h()) }, WPARAM(n(4) as usize), LPARAM(n(5) as isize)).is_ok() { "sent\r\n" } else { "not sent\r\n" }).print(); }
            if *m == "pid" { Line::new().t(&format!("{}\r\n", pid)).print(); }
            if *m == "crash" {
                if let Ok(p) = OpenProcess(PROCESS_ALL_ACCESS, false, pid) {
                    let nowhere: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 = std::mem::transmute(16usize);
                    let _ = CreateRemoteThread(p, None, 0, Some(nowhere), None, 0, None);
                    let _ = CloseHandle(p);
                }
            }
        }
        if *m == "keys" { // keys CODE ...: to the window in front, also where the display gives them to another. s, c, w or a before the number: with Shift, Ctrl, Windows, Alt
            for t in &v[2..] {
                let held: Vec<u8> = t.iter().take_while(|&&c| c >= b'a' as u16).map(|&c| match c as u8 { b's' => VK_SHIFT.0, b'c' => VK_CONTROL.0, b'w' => VK_LWIN.0, _ => VK_MENU.0 } as u8).collect();
                let k = t.substr(held.len()).toi() as u8;
                for &h in &held { keybd_event(h, 0, KEYBD_EVENT_FLAGS(0), 0); }
                keybd_event(k, 0, KEYBD_EVENT_FLAGS(0), 0);
                Sleep(30);
                keybd_event(k, 0, KEYEVENTF_KEYUP, 0);
                for &h in held.iter().rev() { keybd_event(h, 0, KEYEVENTF_KEYUP, 0); }
                Sleep(250);
            }
        }
        if *m == "wheel" { to(n(2), n(3)); mouse_event(MOUSEEVENTF_WHEEL, 0, 0, n(4), 0); Sleep(100); } // wheel X Y <120 is one step up>
        if *m == "move" { to(n(2) - 3, n(3)); to(n(2), n(3)); }
        if *m == "click" {
            to(n(2), n(3));
            let is = |k: u8| c > 4 && v[4].first() == Some(&(k as u16));
            let d = if is(b'r') { MOUSEEVENTF_RIGHTDOWN } else if is(b'm') { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_LEFTDOWN };
            mouse(d); Sleep(50); mouse(MOUSE_EVENT_FLAGS(d.0 * 2)); Sleep(100);
        }
        if *m == "during" { // during <x> <y> <title> <ms> <ms>: brings that window to the front, clicks the first time later and holds the button for the second time; before 0 the button goes down first
            to(n(2), n(3));
            let front = || { let _ = SetForegroundWindow(FindWindowW(wz!("TestApp"), &v[4].h()).unwrap_or_default()); };
            if n(5) > 0 { front(); Sleep(n(5) as u32); }
            mouse(MOUSEEVENTF_LEFTDOWN);
            if n(5) <= 0 { front(); }
            Sleep(n(6) as u32); mouse(MOUSEEVENTF_LEFTUP); Sleep(100);
        }
        if *m == "drag" {
            let (a, b, x, y) = (n(2), n(3), n(4), n(5));
            to(a, b); mouse(MOUSEEVENTF_LEFTDOWN);
            for i in 1..=10 { to(a + (x - a) * i / 10, b + (y - b) * i / 10); }
            mouse(MOUSEEVENTF_LEFTUP); Sleep(100);
        }
    }
}
