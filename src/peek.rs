//! While the mouse rests on a small picture in a preview, its window shows in full size at its real place, and all others become glass.
// Windows does all of that itself: it is what its own taskbar uses. No window is moved, resized, activated or restored, so there is nothing to undo.
// The function has no public name, only a number in dwmapi.dll. Microsoft's PowerToys (Window Walker) calls it the same way.
use crate::common::*;
use windows::core::BOOL;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, OnceLock};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Peek = unsafe extern "system" fn(on: BOOL, window: HWND, below: HWND, by: i32, place: *const RECT) -> i32; // below: this window stays above the one that is shown
fn windowsPeek() -> Option<Peek> {
    static found: OnceLock<Option<Peek>> = OnceLock::new();
    *found.get_or_init(|| unsafe {
        if GetProcAddress(GetModuleHandleW(windows::core::w!("ntdll.dll")).unwrap_or_default(), windows::core::s!("wine_get_version")).is_some() { return None; } // there the number leads to nothing and ends the program
        let dwm = LoadLibraryExW(windows::core::w!("dwmapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        std::mem::transmute(GetProcAddress(dwm, windows::core::PCSTR(113 as *const u8)))
    })
}
fn show(window: HWND, below: HWND) {
    const kByTaskbar: i32 = 3; // for a picture on the taskbar
    if cfg!(RUSTYBAR_TEST) { let mut r = RECT::default(); let _ = unsafe { GetWindowRect(window, &mut r) }; logf!("full size: window at {},{}", r.left, r.top); }
    let Some(f) = windowsPeek() else { return };
    let said = unsafe { f(true.into(), window, below, kByTaskbar, std::ptr::null()) };
    static told: AtomicBool = AtomicBool::new(false);
    if said < 0 && !told.swap(true, SeqCst) { logf!("Windows does not show windows in full size ({:08x})", said); }
}
/// At once and from any process, so the second copy can also do it for bars that crashed
pub fn peekEndNow() {
    const kBySwitcher: i32 = 4; // what PowerToys gives here
    if cfg!(RUSTYBAR_TEST) { logf!("full size: over"); }
    if let Some(f) = windowsPeek() { unsafe { f(false.into(), HWND::default(), HWND::default(), kBySwitcher, std::ptr::null()); } }
}

// Windows can take its time, so a thread of its own asks it. Of several wishes that wait only the last one counts.
static g_open: AtomicUsize = AtomicUsize::new(0); // wishes that are not done yet
type Wish = Option<(usize, usize)>; // the window and the preview above it; None: the end
fn wish(w: Wish) {
    static thread: OnceLock<mpsc::Sender<Wish>> = OnceLock::new();
    let to = thread.get_or_init(|| {
        let (to, wishes) = mpsc::channel::<Wish>();
        std::thread::spawn(move || while let Ok(first) = wishes.recv() {
            let mut all = vec![first];
            all.extend(wishes.try_iter());
            match all[all.len() - 1] {
                Some((window, below)) => show(HWND(window as *mut _), HWND(below as *mut _)),
                None => peekEndNow(),
            }
            g_open.fetch_sub(all.len(), SeqCst);
        });
        to
    });
    g_open.fetch_add(1, SeqCst);
    let _ = to.send(w);
}

const kTimer: usize = 81;
const kRest: u32 = 500;  // ms until the first one shows
const kNext: u32 = 60;   // from one picture to the next
const kLeave: u32 = 150; // after the mouse has left, to cross a gap without a flash
const NONE: HWND = HWND(std::ptr::null_mut());
static g_now: G<HWND> = G::new(NONE);  // shown in full size
static g_next: G<HWND> = G::new(NONE); // shown when the timer is due; null: none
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
    wish(there.then_some((w.0 as usize, preview.0 as usize)));
    true
}
pub fn peekEnd(preview: HWND) {
    if !preview.0.is_null() { let _ = unsafe { KillTimer(Some(preview), kTimer) }; }
    g_next.set(NONE);
    if g_now.v().0.is_null() { return; }
    g_now.set(NONE);
    wish(None);
}
/// Before the program ends: nobody else would tell Windows that it is over
pub fn peekWait() { for _ in 0..50 { if g_open.load(SeqCst) == 0 { return; } std::thread::sleep(std::time::Duration::from_millis(10)); } }

/// This window of ours stays as it is while another one shows in full size
pub fn staysInPeek(h: HWND) {
    let yes: BOOL = true.into();
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &yes as *const BOOL as *const _, size_of::<BOOL>() as u32) };
}
