// How a program notices that a mouse button was pressed somewhere else, and what that costs. For machines that are thrown away afterwards.
//   press send <n>             clicks n times where the pointer is, each 30 to 110 ms long
//   press move <seconds> <us>  moves the mouse all the time, with a pause of so many microseconds
//   press look <seconds> <ms>  asks every so many ms, as RustyBar does (GetAsyncKeyState), and counts the presses
//   press two <seconds> <ms>   the same, while another part of the program asks as well, every 40 ms
//   press raw <seconds>        has Windows tell it (raw input)
//   press batch <seconds> <ms> the same, but reads what has come only every so many ms, all at once
//   press hook <seconds>       has Windows ask it (WH_MOUSE_LL)
//   press down | up            holds the left button, lets it go
//   press keydown | keyup <n>  the same with a key
//   press front <title>        brings that window to the front
#![allow(non_snake_case, non_upper_case_globals)]
use rb::common::*;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows::core::w as wz;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
static s_downs: AtomicU32 = AtomicU32::new(0);
static s_all: AtomicU32 = AtomicU32::new(0);
unsafe fn mouse(f: MOUSE_EVENT_FLAGS, x: i32) { let mut i = INPUT { r#type: INPUT_MOUSE, ..Default::default() }; i.Anonymous.mi = MOUSEINPUT { dwFlags: f, dx: x, ..Default::default() }; SendInput(&[i], size_of::<INPUT>() as i32); }
unsafe fn used() -> f64 { let mut t = [FILETIME::default(); 4]; let [a, b, c, d] = &mut t; let _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d); [t[2], t[3]].iter().map(|f| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e4).sum() }
unsafe extern "system" fn rawProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_INPUT {
        let (mut r, mut n) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
        GetRawInputData(HRAWINPUT(l.0 as *mut _), RID_INPUT, Some(&mut r as *mut _ as *mut _), &mut n, size_of::<RAWINPUTHEADER>() as u32);
        s_all.fetch_add(1, SeqCst);
        if r.header.dwType == RIM_TYPEMOUSE.0 && r.data.mouse.Anonymous.Anonymous.usButtonFlags as u32 & 1 != 0 { s_downs.fetch_add(1, SeqCst); }
    }
    DefWindowProcW(h, m, wp, l)
}
unsafe extern "system" fn hookProc(n: i32, wp: WPARAM, l: LPARAM) -> LRESULT { s_all.fetch_add(1, SeqCst); if wp.0 as u32 == WM_LBUTTONDOWN { s_downs.fetch_add(1, SeqCst); } CallNextHookEx(None, n, wp, l) }
unsafe fn until(end: u64) { SetTimer(None, 0, 200, None); let mut m = MSG::default(); while GetTickCount64() < end && GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); } }
fn main() { unsafe {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a.get(i).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let end = GetTickCount64() + n(1) * 1000;
    let ask = || GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16;
    match a[0].as_str() {
        "down" => { mouse(MOUSEEVENTF_LEFTDOWN, 0); return; }
        "up" => { mouse(MOUSEEVENTF_LEFTUP, 0); return; }
        "keydown" | "keyup" => { let mut i = INPUT { r#type: INPUT_KEYBOARD, ..Default::default() }; i.Anonymous.ki = KEYBDINPUT { wVk: VIRTUAL_KEY(n(1) as u16), dwFlags: if a[0] == "keyup" { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() }; SendInput(&[i], size_of::<INPUT>() as i32); return; }
        "front" => {
            let h = FindWindowW(None, &ws!("{}", a[1]).h()).unwrap_or_default();
            let (me, front) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
            mouse(MOUSE_EVENT_FLAGS(0), 0); // whoever sent the last input may do it
            let _ = AttachThreadInput(me, front, true); // or Windows would only let its button blink
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(me, front, false);
            Sleep(100);
            if GetForegroundWindow() != h { println!("  could not bring {} to the front, window {:x}", a[1], h.0 as usize); }
            return;
        }
        "send" => { for i in 0..n(1) { mouse(MOUSEEVENTF_LEFTDOWN, 0); Sleep((30 + i * 37 % 81) as u32); mouse(MOUSEEVENTF_LEFTUP, 0); Sleep((250 + i * 53 % 170) as u32); } println!("pressed {} times", n(1)); return; }
        "move" => { let mut i = 0; while GetTickCount64() < end { mouse(MOUSEEVENTF_MOVE, if i % 2 == 0 { 1 } else { -1 }); i += 1; let t = std::time::Instant::now(); while (t.elapsed().as_micros() as u64) < n(2).max(20) { std::hint::spin_loop(); } } println!("moved {i} times"); return; }
        "look" | "two" => {
            if a[0] == "two" { std::thread::spawn(move || while GetTickCount64() < end { GetAsyncKeyState(VK_LBUTTON.0 as i32); Sleep(40); }); }
            let mut was = false;
            while GetTickCount64() < end { let s = ask(); let down = s & 0x8000 != 0; if !was && (down || s & 1 != 0) { s_downs.fetch_add(1, SeqCst); } was = down; s_all.fetch_add(1, SeqCst); Sleep(n(2) as u32); }
        }
        "raw" => {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(rawProc), lpszClassName: wz!("PressRaw"), ..Default::default() });
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), wz!("PressRaw"), wz!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32).unwrap();
            until(end);
        }
        "batch" => {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(rawProc), lpszClassName: wz!("PressRaw"), ..Default::default() });
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), wz!("PressRaw"), wz!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32).unwrap();
            let mut room = vec![0u64; 8192];
            while GetTickCount64() < end {
                MsgWaitForMultipleObjects(None, false, 200, QS_ALLINPUT);
                Sleep(n(2) as u32);
                loop {
                    let mut size = (room.len() * 8) as u32;
                    let got = GetRawInputBuffer(Some(room.as_mut_ptr() as *mut RAWINPUT), &mut size, size_of::<RAWINPUTHEADER>() as u32);
                    if got == 0 || got == u32::MAX { break; }
                    let mut at = room.as_ptr() as *const u8;
                    for _ in 0..got {
                        let r = &*(at as *const RAWINPUT);
                        s_all.fetch_add(1, SeqCst);
                        if r.header.dwType == RIM_TYPEMOUSE.0 && r.data.mouse.Anonymous.Anonymous.usButtonFlags as u32 & 1 != 0 { s_downs.fetch_add(1, SeqCst); }
                        at = at.add((r.header.dwSize as usize + 7) & !7);
                    }
                }
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            }
        }
        "hook" => { SetWindowsHookExW(WH_MOUSE_LL, Some(hookProc), None, 0).unwrap(); until(end); }
        _ => {}
    }
    println!("  {}: noticed {} presses, {} calls, {:.0} ms of processor time", a.join(" "), s_downs.load(SeqCst), s_all.load(SeqCst), used());
} }
