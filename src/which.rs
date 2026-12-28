//! Which window of an app shows what is opened. An app that is open already has its new copy hand the file over and end, and then nearly every one
//! takes the window that was used last: browsers, editors. With a window on each monitor that is often the one on the other monitor, and nobody can
//! tell an app which to take. So the window on the monitor where something is opened is made the one that was used last, in the moment in which the new
//! copy is still starting. A thread of its own looks for that copy after each click and key, because Windows tells nobody without administrator
//! rights that a program has started.
use crate::common::*;
use std::sync::{atomic::{AtomicU64, Ordering::Relaxed}, OnceLock};
use std::thread::{park, sleep, Thread};
use std::time::Duration;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{GetCurrentThread, OpenProcess, QueryFullProcessImageNameW, SetThreadPriority, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Shell::CommandLineToArgvW;

const kLook: Duration = Duration::from_millis(10); // the new copy needs at least 60 ms until it hands something over
const kAfter: u64 = 3000; // that long after a click or key a program may start because of it, as in `askedFrom`
static g_watcher: OnceLock<Thread> = OnceLock::new();
static g_last: AtomicU64 = AtomicU64::new(0); // when that was, 0: not yet
fn ticks() -> u64 { unsafe { GetTickCount64() } }
/// Somebody has clicked or pressed something, or a bar starts a program
pub fn whichWake() { g_last.store(ticks(), Relaxed); if let Some(t) = g_watcher.get() { t.unpark(); } }
/// Runs until the program ends
pub fn whichOpen() {
    let t = std::thread::spawn(|| {
        unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST); }
        let (mut starts, mut new) = (Starts::default(), Vec::new());
        loop {
            let last = g_last.load(Relaxed);
            if last == 0 || ticks() > last + kAfter { park(); starts = Starts::default(); continue; } // numbers of programs are used again after a while
            new.append(&mut starts.since(last.saturating_sub(700))); // it is noticed up to half a second late
            // One that is just being made has no name yet.
            new.retain(|p| { let app = programOf(p.p); let named = !app.target.empty(); if named { handsOver(p, app); } !named && ticks() < startedAt(p.p) + 300 });
            sleep(kLook);
        }
    });
    let _ = g_watcher.set(t.thread().clone());
}

/// A program that has just started
pub struct Young { p: HANDLE, pub pid: u32 }
impl Drop for Young { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.p); } } }
/// Tells which programs are new
#[derive(Default)]
pub struct Starts { known: BTreeSet<u32> }
impl Starts {
    /// The ones that have started since the last time, but not before then
    pub fn since(&mut self, then: u64) -> Vec<Young> {
        let now = all();
        let new = now.difference(&self.known).filter_map(|&pid| {
            let it = Young { p: unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?, pid };
            (startedAt(it.p) >= then).then_some(it)
        }).collect();
        self.known = now;
        new
    }
}
/// All that are running. That takes Windows less than a tenth of a millisecond.
fn all() -> BTreeSet<u32> {
    let mut v = vec![0u32; 1024];
    loop {
        let (size, mut got) = ((v.len() * 4) as u32, 0u32);
        if unsafe { EnumProcesses(v.as_mut_ptr(), size, &mut got) }.is_err() { return BTreeSet::new(); }
        if got < size { v.truncate(got as usize / 4); return v.into_iter().collect(); }
        v = vec![0; v.len() * 2];
    }
}

/// These show each file in a window of its own, though all of them belong to one program
pub fn ownWindows(a: &App) -> bool { let exe = lower(baseName(&a.target)); ["winword.exe", "excel.exe", "powerpnt.exe", "explorer.exe"].iter().any(|n| exe == *n) }
/// If that is a new copy of an app that is open, with something to show, the window on the right monitor comes first
fn handsOver(new: &Young, app: App) {
    let Some(s) = momentLast() else { return };
    let open = s.windowsOf(&app);
    if open.len() < 2 || open.iter().any(|&h| s.isPartOf(new.pid, h)) || ownWindows(&app) { return; }
    if commandLine(new.p).is_some_and(|l| !shows(&l)) { return; }
    let s = s.fresher(HWND::default());
    let mon = s.homeOfFile(app, new.pid);
    let there = |h: &&HWND| monitorOf(**h) == mon;
    let Some(&h) = open.iter().find(there) else { return };
    // An app of which every window is a program of its own hands nothing over.
    if !open.iter().any(|o| !there(&o) && pidOf(*o) == pidOf(h)) || h == unsafe { GetForegroundWindow() } { return; }
    let age = ticks().saturating_sub(startedAt(new.p));
    let there = useFirst(h);
    let k = key(h);
    logLater(move || format!("{} is about to show something: its window on the {} comes first, {age} ms after the start{}", baseName(&exeOf(windowOf(k))), monitorLabel(monitorOf(windowOf(k)), true), if there { "" } else { ", but does not come to the front" }));
}
/// Whether there is more on it than switches: a file, a folder or the address of a page. Other addresses, such as those of games, are orders to the
/// app, which shows them in no window.
pub fn shows(line: &WString) -> bool {
    let mut n = 0;
    let line = line.h();
    let v = unsafe { CommandLineToArgvW(&line, &mut n) };
    if v.is_null() { return false; }
    let all: Vec<WString> = (1..n as usize).map(|i| lower(&unsafe { WString::fromPtr((*v.add(i)).0) })).collect();
    unsafe { let _ = LocalFree(Some(HLOCAL(v as *mut _))); }
    all.iter().any(|a| {
        if a.empty() || a[0] == b'-' as u16 || a[0] == b'/' as u16 { return false; }
        let end = a.findc(':', 0);
        end == NPOS || end < 2 || a.substrn(0, end).0.iter().any(|&c| c != b'-' as u16 && !u8::try_from(c).is_ok_and(|c| c.is_ascii_alphanumeric())) || ["http", "https", "file"].iter().any(|s| a.substrn(0, end) == *s)
    })
}
fn programOf(p: HANDLE) -> App {
    let mut a = App { target: ofAnyLength(|b| { let mut n = b.len() as u32; unsafe { match QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(b.as_mut_ptr()), &mut n) { Ok(_) => n, Err(e) => if e.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult() { b.len() as u32 } else { 0 } } } }), ..Default::default() };
    let (mut b, mut n) = ([0u16; 1024], 1024u32);
    if unsafe { packagedId(p, &mut n, b.as_mut_ptr()) } { a.aumid = WString::upTo0(&b); }
    a
}
/// With what it was started, None: Windows does not say it (or Wine, where the tests run)
fn commandLine(p: HANDLE) -> Option<WString> {
    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(p: HANDLE, what: i32, info: *mut core::ffi::c_void, size: u32, got: *mut u32) -> i32);
    let mut b = vec![0usize; 8192 + 4]; // a command line has at most 32767 signs
    unsafe {
        if NtQueryInformationProcess(p, 60, b.as_mut_ptr() as *mut _, (b.len() * 8) as u32, std::ptr::null_mut()) < 0 { return None; } // ProcessCommandLineInformation
        let u = &*(b.as_ptr() as *const UNICODE_STRING);
        (u.Length > 0).then(|| WString(std::slice::from_raw_parts(u.Buffer.0, u.Length as usize / 2).to_vec()))
    }
}
/// Brings it to the front, minimized ones too. Whether it is there: Windows needs a few milliseconds for it
fn useFirst(h: HWND) -> bool {
    wakeUp(h);
    (0..10).any(|_| {
        claimInput();
        unsafe { let _ = SetForegroundWindow(h); }
        sleep(Duration::from_millis(3));
        unsafe { GetForegroundWindow() == h }
    })
}
