// What holds the bars up on real Windows. Small helpers for test/windows/trial.ps1:
//   trial window <title> <x> <y> <ms>    a window that changes its title every so many ms (0: never)
//   trial answers <seconds>              asks a bar all the time whether it answers, and tells how long that took at most
//   trial icon <ms> <seconds>            has a tray icon and changes its text every so many ms; tells how long Windows took for that
//   trial suspend <program> <seconds>    stops that program and lets it go on
//   trial events <seconds>               counts what the hooks and the shell hook of a taskbar hear
//   trial settings <exe>                 how long the settings window takes to appear
//   trial churn <seconds>                opens and closes windows and tray icons all the time
//   trial counts <what>                  handles, GDI and user objects, threads and memory of RustyBar
//   trial close                          ends RustyBar as Exit does
#![allow(non_snake_case, non_upper_case_globals)]
use rb::common::*;
use windows::core::w as wz;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;

unsafe fn pump(ms: u32) { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } Sleep(ms); }
unsafe extern "system" fn windowProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    static n: G<i32> = G::new(0);
    if m == WM_TIMER { n.set(n.v() + 1); let _ = SetWindowTextW(h, &ws!("Changing {}", n.v()).h()); return LRESULT(0); }
    if m == WM_APP { println!("  the icon hears message {:x}", l.0 as u32 & 0xFFFF); }
    if m == WM_DESTROY { PostQuitMessage(0); }
    DefWindowProcW(h, m, wp, l)
}
static g_heard: G<BTreeMap<u32, (u32, u32)>> = G::new(BTreeMap::new());
static g_shell: G<BTreeMap<usize, u32>> = G::new(BTreeMap::new());
unsafe extern "system" fn onEvent(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    let of = obj == 0 && child == 0 && !h.0.is_null() && isAppWindow(h, true);
    let mut a = g_heard.get();
    let e = a.entry(ev).or_insert((0, 0));
    e.0 += 1;
    e.1 += of as u32;
}
unsafe extern "system" fn shellProc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    static s: L<u32> = L::new(|| unsafe { RegisterWindowMessageW(wz!("SHELLHOOK")) });
    if m == s.v() { *g_shell.get().entry(wp.0).or_insert(0) += 1; }
    DefWindowProcW(h, m, wp, l)
}
unsafe fn made(proc: WNDPROC, title: &str, style: WINDOW_STYLE, x: i32, y: i32) -> HWND {
    let wc = WNDCLASSW { lpfnWndProc: proc, lpszClassName: wz!("RustyBarTrial"), hIcon: LoadIconW(None, IDI_INFORMATION).unwrap_or_default(), ..Default::default() };
    RegisterClassW(&wc);
    CreateWindowExW(WINDOW_EX_STYLE(0), wz!("RustyBarTrial"), &w(title).h(), style, x, y, 300, 200, None, None, None, None).unwrap()
}
unsafe fn pidsOf(name: &str) -> Vec<u32> {
    let mut v = vec![];
    let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
    let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut ok = Process32FirstW(s, &mut e).is_ok();
    while ok { if lower(WString::upTo0(&e.szExeFile)) == name { v.push(e.th32ProcessID); } ok = Process32NextW(s, &mut e).is_ok(); }
    v
}
fn main() { unsafe {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize| a[i].parse::<f64>().unwrap();
    match &a[1][..] {
        "window" => {
            let h = made(Some(windowProc), &a[2], WS_OVERLAPPEDWINDOW | WS_VISIBLE, num(3) as i32, num(4) as i32);
            if num(5) > 0.0 { SetTimer(Some(h), 1, num(5) as u32, None); }
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); }
        }
        "answers" => {
            // A posted message waits in the same line as a click; sent ones would get through while the bars wait for somebody.
            let main = FindWindowW(wz!("RustyBar.Main"), None).unwrap_or_default();
            let (ask, file) = (RegisterWindowMessageW(wz!("RustyBar.Report")), std::env::var("RUSTYBAR_HOME").unwrap() + "\\report.txt");
            let (t, mut most, mut held, mut n) = (seconds(), 0f64, 0f64, 0);
            while seconds() - t < num(2) {
                let _ = std::fs::remove_file(&file);
                let s = seconds();
                let _ = PostMessageW(Some(main), ask, WPARAM(0), LPARAM(0));
                while !std::path::Path::new(&file).exists() && seconds() - s < 60.0 { Sleep(3); }
                let d = seconds() - s;
                if d > 0.1 { println!("  after {:.1} s: no answer for {:.0} ms", s - t, d * 1000.0); held += d; }
                most = most.max(d);
                n += 1;
                Sleep(20);
            }
            println!("bars {:x}: asked {n} times, longest {:.0} ms, silent for {:.1} s of {:.1}", main.0 as usize, most * 1000.0, held, num(2));
        }
        "icon" => {
            let h = made(Some(windowProc), "Icon", WS_POPUP, 0, 0);
            let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 5, uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE, uCallbackMessage: WM_APP, hIcon: LoadIconW(None, IDI_WARNING).unwrap(), ..Default::default() };
            println!("icon added: {}", Shell_NotifyIconW(NIM_ADD, &d).as_bool());
            let (t, mut most, mut n, mut no) = (seconds(), 0f64, 0, 0);
            while seconds() - t < num(3) {
                n += 1;
                for (i, c) in format!("Text {n}\0").encode_utf16().enumerate() { d.szTip[i] = c; }
                let s = seconds();
                no += !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() as i32;
                most = most.max(seconds() - s);
                pump(num(2) as u32);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
            println!("icon: {n} changes, {no} failed, longest {:.0} ms", most * 1000.0);
        }
        "suspend" => {
            windows_core::link!("ntdll.dll" "system" fn NtSuspendProcess(p: HANDLE) -> i32);
            windows_core::link!("ntdll.dll" "system" fn NtResumeProcess(p: HANDLE) -> i32);
            let all: Vec<HANDLE> = pidsOf(&a[2]).into_iter().filter_map(|p| OpenProcess(PROCESS_SUSPEND_RESUME, false, p).ok()).collect();
            for &p in &all { NtSuspendProcess(p); }
            println!("{} of {} stopped", a[2], all.len());
            Sleep((num(3) * 1000.0) as u32);
            for &p in &all { NtResumeProcess(p); }
        }
        "events" => {
            let h = made(Some(shellProc), "", WS_POPUP, 0, 0);
            println!("shell hook: {}", RegisterShellHookWindow(h).as_bool());
            for (x, y) in [(3u32, 3u32), (0xb, 0xb), (0x16, 0x17), (0x8000, 0x8003), (0x800c, 0x800c), (0x8017, 0x8018)] { SetWinEventHook(x, y, None, Some(onEvent), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS); }
            let t = seconds();
            while seconds() - t < num(2) { pump(5); }
            for (e, n) in g_heard.get().iter() { println!("event {e:04x}: {} heard, {} about a window with a button", n.0, n.1); }
            for (e, n) in g_shell.get().iter() { println!("shell hook {e:04x}: {n}"); }
        }
        "settings" => {
            let t = seconds();
            let _ = std::process::Command::new(&a[2]).arg("--settings").spawn();
            while seconds() - t < 90.0 && !FindWindowW(wz!("RustyBar.Designer"), None).is_ok_and(|h| IsWindowVisible(h).as_bool()) { Sleep(10); }
            println!("the settings window appears after {:.1} s", seconds() - t);
        }
        "churn" => {
            let (t, mut n) = (seconds(), 0);
            while seconds() - t < num(2) {
                n += 1;
                let h = made(Some(windowProc), &format!("Window {n}"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 200 + n % 7 * 300, 100 + n % 5 * 100);
                let d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 6, uFlags: NIF_ICON | NIF_MESSAGE, uCallbackMessage: WM_APP + 1, hIcon: LoadIconW(None, IDI_WARNING).unwrap(), ..Default::default() };
                let _ = Shell_NotifyIconW(NIM_ADD, &d);
                for _ in 0..6 { pump(20); }
                let _ = SetWindowTextW(h, &ws!("Another title {}", n).h());
                let _ = ShowWindow(h, if n % 2 == 0 { SW_MINIMIZE } else { SW_MAXIMIZE });
                for _ in 0..6 { pump(20); }
                if n % 3 != 0 { let _ = Shell_NotifyIconW(NIM_DELETE, &d); } // the others just go
                SetWindowLongPtrW(h, GWLP_WNDPROC, DefWindowProcW as *const () as isize);
                let _ = DestroyWindow(h);
                pump(20);
            }
            println!("{n} windows and icons came and went");
        }
        "counts" => {
            use windows::Win32::System::ProcessStatus::*;
            for p in pidsOf("rustybar.exe") {
                let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, p) else { continue };
                let (mut n, mut m) = (0u32, PROCESS_MEMORY_COUNTERS_EX::default());
                let _ = GetProcessHandleCount(h, &mut n);
                let _ = GetProcessMemoryInfo(h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                let (gdi, user) = (GetGuiResources(h, GR_GDIOBJECTS), GetGuiResources(h, GR_USEROBJECTS));
                if user > 5 { println!("  {}: {n} handles, {gdi} GDI, {user} user objects, {} KB of its own", a[2], m.PrivateUsage / 1024); }
            }
        }
        "close" => { if let Ok(h) = FindWindowW(wz!("RustyBar.Main"), None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } Sleep(2500); }
        _ => println!("what?"),
    }
} }
