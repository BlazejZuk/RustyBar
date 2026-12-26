//! Closing windows, and ending programs that no longer answer. Nothing here holds up the bars: whatever has to wait has a thread of its own.
use crate::common::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows::core::w as wz;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};

/// Whether the program of that window listens now, asked for at most ms. Windows calls one hung only after five seconds, and until then every
/// call that waits for it would hold us up as well.
pub fn listens(h: HWND, ms: u32) -> bool {
    unsafe {
        if IsHungAppWindow(h).as_bool() { return false; }
        SetLastError(ERROR_SUCCESS); // a timeout does not always leave one
        SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, ms, None).0 != 0 || GetLastError() == ERROR_ACCESS_DENIED // one with more rights than we have
    }
}
/// Those that do not answer. A menu waits for this, so only the first few are asked, and Windows knows about the others.
pub fn silentOnes(windows: &[HWND]) -> Vec<HWND> {
    let until = unsafe { GetTickCount64() } + 150;
    windows.iter().copied().filter(|&h| if unsafe { GetTickCount64() } < until { !listens(h, 100) } else { unsafe { IsHungAppWindow(h) }.as_bool() }).collect()
}

/// When a window has not answered for some seconds, Windows puts a stand-in of its own over it, which belongs to dwm.exe. This is the window behind it.
fn behindGhost(h: HWND) -> HWND {
    type Call = unsafe extern "system" fn(HWND) -> HWND;
    static call: std::sync::OnceLock<Option<Call>> = std::sync::OnceLock::new(); // no header of Windows names it
    if className(h) != "Ghost" { return h; }
    let found = call.get_or_init(|| unsafe {
        GetProcAddress(GetModuleHandleW(wz!("user32.dll")).ok()?, windows::core::s!("HungWindowFromGhostWindow")).map(|f| std::mem::transmute::<_, Call>(f))
    });
    let real = found.map_or(HWND::default(), |f| unsafe { f(h) });
    if real.0.is_null() { h } else { real }
}
fn pidOf(h: HWND) -> u32 { let mut pid = 0u32; unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); } pid }
/// The file name of a program, in small letters
fn programName(pid: u32) -> WString {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return WString::new() };
        let (mut b, mut n) = (vec![0u16; 32768], 32768u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { lower(baseName(WString(b[..n as usize].to_vec()))) } else { WString::new() }
    }
}
/// The program that "End task" would end, if it may: not Explorer, which is the desktop as well, not what draws the screen or shows the errors of
/// Windows, not ourselves, and for a store app itself and not the frame that Windows puts around all of them.
pub fn programToEnd(h: HWND) -> Option<u32> {
    let h = behindGhost(h);
    let (mut pid, mut name) = (pidOf(h), programName(pidOf(h)));
    if name == "applicationframehost.exe" {
        let (frame, mut inside) = (pid, None);
        while let Ok(next) = unsafe { FindWindowExW(Some(h), inside, wz!("Windows.UI.Core.CoreWindow"), PCWSTR::null()) } {
            pid = pidOf(next);
            if pid != frame { break; }
            inside = Some(next);
        }
        if pid == frame { return None; }
        name = programName(pid);
    }
    (pid != 0 && pid != unsafe { GetCurrentProcessId() } && !name.empty() && !["explorer.exe", "dwm.exe", "csrss.exe"].iter().any(|n| name == *n)).then_some(pid)
}

/// Asks these windows to close, as a click on their X does. A program with administrator rights hears nothing from us; there Windows asks for
/// those rights, and its own taskkill passes the request on.
pub fn askToClose(windows: &[HWND]) {
    let mut deaf: BTreeSet<u32> = BTreeSet::new();
    for &h in windows {
        let ask = |h: HWND| unsafe { PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) };
        let Err(e) = ask(h) else { continue };
        let real = behindGhost(h);
        if real != h { let _ = ask(real); continue; } // never the program of the stand-in
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() { deaf.insert(pidOf(h)); } // any other error: the window is gone already
    }
    // taskkill closes all windows of a program, so one that has others keeps them all
    let all: Vec<HWND> = g_windows.all().iter().map(|w| w.hwnd).collect();
    deaf.retain(|&pid| pid != 0 && !all.iter().any(|&h| pidOf(h) == pid && !windows.contains(&h)));
    if !deaf.is_empty() { inTurn(deaf.into_iter().collect(), false); }
}
/// Ends the programs of these windows at once. What was not saved is lost.
pub fn endPrograms(windows: &[HWND]) {
    let all: BTreeSet<u32> = windows.iter().filter_map(|&h| programToEnd(h)).collect();
    if !all.is_empty() { inTurn(all.into_iter().collect(), true); }
}
fn inTurn(pids: Vec<u32>, end: bool) {
    static busy: AtomicBool = AtomicBool::new(false); // Windows' question about rights can stay open for long, and one is enough
    if busy.swap(true, SeqCst) { logf!("the last program to end or close still waits for an answer, so nothing is done"); return; }
    // As long as somebody holds a program, Windows gives its number to no other one
    let held: Vec<(u32, Sent<HANDLE>)> = pids.iter().filter_map(|&pid| Some((pid, Sent(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?)))).collect();
    std::thread::spawn(move || {
        for (pid, program) in held {
            let program = program.take();
            let name = programName(pid);
            if !end || !endNow(pid, &name) { withRights(pid, end, &name); }
            unsafe { let _ = CloseHandle(program); }
        }
        busy.store(false, SeqCst);
    });
}
/// false: that needs administrator rights
fn endNow(pid: u32, name: &WString) -> bool {
    unsafe {
        let done = OpenProcess(PROCESS_TERMINATE, false, pid).and_then(|p| { let r = TerminateProcess(p, 1); let _ = CloseHandle(p); r });
        match &done { Ok(()) => logf!("ended {}", name), Err(e) => logf!("ending {}: {}", name, e.code().0 as u32 & 0xFFFF) }
        !matches!(&done, Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult())
    }
}
fn withRights(pid: u32, end: bool, name: &WString) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let (file, args) = ((systemDir() + "\\taskkill.exe").h(), ws!("{}/PID {}", if end { "/F " } else { "" }, pid).h());
        let mut ei = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, lpVerb: wz!("runas"), lpFile: PCWSTR(file.as_ptr()), lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0, ..Default::default()
        };
        let (ok, error) = shellExecute(&mut ei); // comes back when the question is answered
        logf!("{} {} with administrator rights: {}", if end { "ending" } else { "closing" }, name, if ok { w("asked") } else { ws!("no ({})", error) });
        CoUninitialize();
    }
}
