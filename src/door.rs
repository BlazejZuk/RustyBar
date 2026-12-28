//! Sees every new window first and puts it on the monitor where it was asked for before it can be seen on another one.
//! Most programs make their window hidden, give it the place it had last time and show it, all within a few milliseconds and without listening to
//! anybody meanwhile. So this has a thread of its own that does nothing else: the bars can be busy drawing. It decides with what the bars know
//! (`Moment` in launch.rs) as soon as a window is made, moves it in a way that does not wait for its program (`moveAtOnce`), and does so again when the
//! program puts it somewhere else. The bars do the rest once it is shown (`launchOnShown`): its size, bringing it to the front, the log.
use crate::common::*;
use std::sync::atomic::Ordering::SeqCst;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_LBUTTON, VK_LWIN, VK_RWIN};

/// A new window. until: how long it is kept on its monitor; shown: when it was seen first, 0: not yet; thread: the one that made it
#[derive(Clone, Copy)]
struct Guest { home: Home, until: u64, shown: u64, moves: u32, unseen: bool, thread: u32 }
static g_guests: G<BTreeMap<usize, Guest>> = G::new(BTreeMap::new());
static g_ears: G<BTreeMap<u32, HWINEVENTHOOK>> = G::new(BTreeMap::new()); // threads of whose windows we hear when they move: all windows together would be far too many
static g_said: std::sync::Mutex<BTreeMap<usize, Sent<Home>>> = std::sync::Mutex::new(BTreeMap::new()); // where they go, for the bars

const kHidden: u64 = 5000; // that long it may take a program to show a window after it was made
fn ticks() -> u64 { unsafe { GetTickCount64() } }
fn held(k: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 } }
fn isSeen(h: HWND) -> bool { unsafe { IsWindowVisible(h).as_bool() && !isCloaked(h) } }

/// Where the door has sent this window, None: it did not decide about it
pub fn doorSays(h: HWND) -> Option<Home> { g_said.lock().unwrap_or_else(|e| e.into_inner()).get(&key(h)).map(|s| s.0) }
fn say(h: HWND, home: Option<Home>) {
    let mut s = g_said.lock().unwrap_or_else(|e| e.into_inner());
    match home { Some(o) => { s.insert(key(h), Sent(o)); } None => { s.remove(&key(h)); } }
}

/// The bars look at the mouse and the keyboard only a few times a second. If something was pressed since then, they look now.
fn barsLook() {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut i).as_bool() || GetTickCount().wrapping_sub(i.dwTime) as u64 > ticks().saturating_sub(g_looked.load(SeqCst)) { return; }
        SendMessageTimeoutW(g_mainWnd.v(), WM_LOOK, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 10, None);
    }
}
/// Something happened to a window: it was made, shown, brought to the front
fn look(h: HWND, moved: bool) {
    let k = key(h);
    let known = g_guests.get().get(&k).copied();
    if let Some(g) = known { keep(h, g); return; }
    if moved { return; }
    unsafe { if GetAncestor(h, GA_PARENT) != GetDesktopWindow() || IsIconic(h).as_bool() { return; } }
    let seen = isSeen(h);
    if !momentLast().is_some_and(|s| s.isNew(h)) { return; }
    let app = wouldBeAppWindow(h, false);
    if !app && !isDialog(h) { return; }
    if !hasTitleBar(h) && (seen || !mayGrowUp(h)) && (!seen || fills(h)) { return; }
    barsLook();
    let Some(s) = momentLast().map(|s| s.fresher(h)) else { return };
    if !s.isNew(h) { return; } // the bars were faster
    let home = s.home(h, &appOf(h));
    if home.mon.0.is_null() { return; }
    let thread = unsafe { GetWindowThreadProcessId(h, None) };
    say(h, Some(home));
    let g = Guest { home, until: ticks() + kHidden, shown: 0, moves: 0, unseen: false, thread };
    g_guests.get().insert(k, g);
    listen(h, thread);
    keep(h, g);
}
/// Without a title bar it may be a game, or the helper of a program that has only a tray icon. Others get their title bar a moment later.
fn mayGrowUp(h: HWND) -> bool {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(h, &mut r); }
    r.right - r.left >= 200 && r.bottom - r.top >= 150 && !fills(h)
}
/// Whether the person has it in the hand: dragged, or moved with the Windows key
fn inHand(g: &Guest) -> bool { g.shown != 0 && ticks() > g.shown + 300 && (held(VK_LBUTTON) || held(VK_LWIN) || held(VK_RWIN)) }
/// It stays on its monitor, or comes there
fn keep(h: HWND, mut g: Guest) {
    let now = ticks();
    let seen = isSeen(h);
    if now > g.until || inHand(&g) { leave(h); return; }
    if seen && g.shown == 0 {
        g.shown = now;
        g.until = now + holdTime(momentLast().map_or(0, |s| s.insists()));
        if g.unseen { settleShown(h); }
    }
    // Some would fight for their place for ever
    if g.moves < 12 && !unsafe { IsIconic(h) }.as_bool() && monitorOf(h) != g.home.mon && !(seen && !hasTitleBar(h) && fills(h)) && moveAtOnce(h, g.home.mon) {
        g.moves += 1;
        if !seen { g.unseen = true; }
        logf!("moved {} {}", baseName(&appOf(h).target), if !seen { ws!("before it is shown") } else { ws!("at once, {} ms after it was shown", now - g.shown) });
    }
    if let Some(o) = g_guests.get().get_mut(&key(h)) { *o = g; }
}
fn leave(h: HWND) {
    let Some(g) = g_guests.get().remove(&key(h)) else { return };
    say(h, None);
    if g_guests.get().values().any(|o| o.thread == g.thread) { return; }
    let ear = g_ears.get().remove(&g.thread);
    if let Some(e) = ear { unsafe { let _ = UnhookWinEvent(e); } }
}
fn listen(h: HWND, thread: u32) {
    if g_ears.get().contains_key(&thread) { return; }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let e = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(onEvent), pid, thread, WINEVENT_OUTOFCONTEXT);
        if !e.0.is_null() { g_ears.get().insert(thread, e); }
    }
}
unsafe extern "system" fn onEvent(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if obj != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 || h.0.is_null() { return; }
    if ev == EVENT_SYSTEM_MOVESIZESTART || ev == EVENT_OBJECT_DESTROY { leave(h); return; } // the person drags it
    look(h, ev == EVENT_OBJECT_LOCATIONCHANGE);
}
/// Runs until the program ends
pub fn doorOpen() {
    momentTell();
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL); // it sleeps nearly always, and what it does takes less than a millisecond
        for (a, b) in [(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW), (EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED), (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZESTART)] {
            SetWinEventHook(a, b, None, Some(onEvent), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        SetTimer(None, 0, 1000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_TIMER {
                let now = ticks();
                let old: Vec<usize> = g_guests.get().iter().filter(|(&k, g)| now > g.until || !IsWindow(Some(windowOf(k))).as_bool()).map(|(&k, _)| k).collect();
                for k in old { leave(windowOf(k)); }
            }
            DispatchMessageW(&m);
        }
    });
}
