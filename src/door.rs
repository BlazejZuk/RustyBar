//! Sees every new window first and puts it on the monitor where it was asked for before it can be seen on another one.
//! Most programs make their window hidden, give it the place it had last time and show it, all within a few milliseconds and without listening to
//! anybody meanwhile. So this has a thread of its own that does nothing else: the bars can be busy drawing. It decides with what the bars know
//! (`Moment` in launch.rs) as soon as a window is made, moves it in a way that does not wait for its program (`moveAtOnce`), and does so again when the
//! program puts it somewhere else. The bars do the rest once it is shown (`launchOnShown`): its size, bringing it to the front, the log.
use crate::common::*;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{CreateWaitableTimerExW, GetCurrentThread, SetThreadPriority, SetWaitableTimer, SwitchToThread, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, THREAD_PRIORITY_TIME_CRITICAL, TIMER_ALL_ACCESS};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};

/// A new window. until: how long it is kept on its monitor; shown: when it was seen first, 0: not yet; thread: the one that made it;
/// asked: when it was told to move and has not done so yet, and where it was then; way: how it was moved the last time
#[derive(Clone, Copy)]
struct Guest { home: Home, until: u64, shown: u64, moves: u32, unseen: bool, thread: u32, asked: Option<(Instant, Option<(i32, i32)>)>, way: Option<Way> }
static g_guests: G<BTreeMap<usize, Guest>> = G::new(BTreeMap::new());
static g_ears: G<BTreeMap<u32, HWINEVENTHOOK>> = G::new(BTreeMap::new()); // threads of whose windows we hear when they move: all windows together would be far too many
static g_game: G<bool> = G::new(false); // a full screen is in front: what comes meanwhile is not due to a click, and it needs all the time there is
static g_back: G<Option<Instant>> = G::new(None); // when a program last put its window somewhere else after we had moved it
static g_said: std::sync::Mutex<BTreeMap<usize, Sent<Home>>> = std::sync::Mutex::new(BTreeMap::new()); // where they go, for the bars

// ms between two looks at the mouse and at Enter: while the person does something, and later. A key or button is down for 60 or more, and the bars alone would
// miss some of them: they look less often, can be busy, and any program that asks takes away what Windows remembers of a press that is over.
const kLook: [u32; 2] = [10, 50];
const kHidden: u64 = 5000; // that long it may take a program to show a window after it was made
const kHurry: Duration = Duration::from_millis(30); // that long after a program put its window back it is watched without a pause: it is about to show it
fn ticks() -> u64 { unsafe { GetTickCount64() } }
fn held(k: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 } }
fn isSeen(h: HWND) -> bool { unsafe { IsWindowVisible(h).as_bool() && !isCloaked(h) } }

/// Where the door has sent this window, None: it did not decide about it
pub fn doorSays(h: HWND) -> Option<Home> { g_said.lock().unwrap_or_else(|e| e.into_inner()).get(&key(h)).map(|s| s.0) }
/// The person wants it somewhere else, for example with the menu or a key of the bars: from now on it is left alone
pub fn doorLets(h: HWND) { say(h, None); }
fn say(h: HWND, home: Option<Home>) {
    let mut s = g_said.lock().unwrap_or_else(|e| e.into_inner());
    match home { Some(o) => { s.insert(key(h), Sent(o)); } None => { s.remove(&key(h)); } }
}

/// Something happened to a window: it was made, shown, brought to the front
fn look(h: HWND, moved: bool, since: Instant) {
    let k = key(h);
    let known = g_guests.get().get(&k).copied();
    if let Some(g) = known { keep(h, g, since); return; }
    if moved { return; }
    unsafe { if GetAncestor(h, GA_PARENT) != GetDesktopWindow() || IsIconic(h).as_bool() { return; } }
    let seen = isSeen(h);
    if !momentLast().is_some_and(|s| s.isNew(h)) { return; }
    let app = wouldBeAppWindow(h, false);
    if !app && !isDialog(h) && !isSplash(h) { return; }
    if app && !hasTitleBar(h) && (seen || !mayGrowUp(h)) && (!seen || covers(h)) { return; }
    let who = Who::of(h);
    let thread = unsafe { GetWindowThreadProcessId(h, None) };
    let mut last = HMONITOR::default();
    // First with what is known: the last look at the mouse was a few milliseconds ago. Then with another one, and only if need be with one at all the keys.
    for look in 0..3 {
        if look > 0 { lookFor(look == 2); }
        wasNotThere(h);
        let Some(s) = momentLast().map(|s| s.fresher(h)) else { return };
        if !s.isNew(h) { break; } // the bars were faster
        let home = s.home(&who);
        if !home.mon.0.is_null() && home.mon != last {
            last = home.mon;
            say(h, Some(home));
            let g = Guest { home, until: ticks() + kHidden, shown: 0, moves: 0, unseen: false, thread, asked: None, way: None };
            g_guests.get().insert(k, g);
            keep(h, g, since);
        }
        if look == 1 && !s.byKey(&home) { break; }
    }
    if last.0.is_null() { return; }
    listen(h, thread);
    let g = g_guests.get().get(&k).copied();
    if let Some(g) = g { keep(h, g, since); } // it may have been moved again before we could hear of it
}
/// Without a title bar it may be a game, or the helper of a program that has only a tray icon. Others get their title bar a moment later.
fn mayGrowUp(h: HWND) -> bool {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(h, &mut r); }
    r.right - r.left >= 200 && r.bottom - r.top >= 150 && !covers(h)
}
/// Whether the person has it in the hand: dragged, or moved with keys, of Windows or of another program
fn inHand(g: &Guest) -> bool { g.shown != 0 && ticks() > g.shown + 300 && [VK_LBUTTON, VK_LWIN, VK_RWIN, VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(held) }
/// It stays on its monitor, or comes there. since: when we heard of it
fn keep(h: HWND, mut g: Guest, since: Instant) {
    if doorSays(h).is_none() { leave(h); return; }
    let now = ticks();
    let at = corner(h);
    let waits = g.asked.is_some_and(|(t, was)| t.elapsed() < Duration::from_millis(50) && was == at);
    // Some would fight for their place for ever. What was needed before it could be seen must not be missing afterwards.
    let may = |g: &Guest| !waits && g.moves < if g.shown != 0 { 20 } else { 12 };
    // One that its program has put back is about to be seen: it is moved first, and all questions come later
    let again = may(&g) && now <= g.until && (g.shown == 0 || now < g.shown + 300) && g.way.is_some_and(|w| w.again(h));
    let mut asked = since.elapsed();
    let seen = isSeen(h);
    if now > g.until || inHand(&g) { leave(h); return; }
    if seen && g.shown == 0 {
        g.shown = now;
        g.until = now + holdTime(momentLast().map_or(0, |s| s.insists()));
        if g.unseen { settleShown(h); }
    }
    // What covers a whole monitor without a title bar was put there on purpose: a slide show on the other monitor, or a game
    let moves = again || may(&g) && !unsafe { IsIconic(h) }.as_bool() && monitorOf(h) != g.home.mon && !covers(h) && doorSays(h).is_some() && {
        let way = moveAtOnce(h, g.home.mon);
        asked = since.elapsed();
        g.way = way.or(g.way);
        way.is_some()
    };
    if moves {
        g.moves += 1;
        if g.moves > 1 { g_back.set(Some(Instant::now())); }
        if !seen { g.unseen = true; }
        while monitorOf(h) != g.home.mon && since.elapsed() < asked + Duration::from_millis(1) { unsafe { let _ = SwitchToThread(); } } // the next event is not to find it where it was
        g.asked = (monitorOf(h) != g.home.mon).then(|| (Instant::now(), at));
        let (took, late, k) = (since.elapsed().as_micros(), now - g.shown, key(h));
        logLater(move || format!("moved {} {}, in {took} us ({} to decide)", baseName(&exeOf(windowOf(k))), if seen { format!("at once, {late} ms after it was shown") } else { "before it is shown".into() }, asked.as_micros()));
    }
    if let Some(o) = g_guests.get().get_mut(&key(h)) { *o = g; }
}
/// Looks after those that have just come more often than Windows tells about them: it does that only when their program has dealt with being moved, and
/// some draw everything anew first. Whether there are any.
fn watch() -> bool {
    let now = ticks();
    let all: Vec<(usize, Guest)> = g_guests.get().iter().filter(|(_, g)| now <= if g.shown != 0 { min(g.until, g.shown + 2500) } else { g.until }).map(|(&k, &g)| (k, g)).collect();
    for &(k, mut g) in &all {
        let h = windowOf(k);
        if monitorOf(h) != g.home.mon || (g.shown == 0 && unsafe { IsWindowVisible(h) }.as_bool()) { keep(h, g, Instant::now()); }
        else if g.asked.take().is_some() { if let Some(o) = g_guests.get().get_mut(&k) { *o = g; } }
    }
    !all.is_empty()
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
    if ev == EVENT_SYSTEM_FOREGROUND { g_game.set(isGame(h)); }
    if ev == EVENT_SYSTEM_MOVESIZESTART || ev == EVENT_OBJECT_DESTROY { leave(h); return; } // the person drags it
    look(h, ev == EVENT_OBJECT_LOCATIONCHANGE, Instant::now());
}
fn lookPause() -> u32 {
    if g_game.v() { return INFINITE; }
    let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let quiet = if unsafe { GetLastInputInfo(&mut l) }.as_bool() { (ticks() as u32).wrapping_sub(l.dwTime) } else { 0 };
    kLook[(quiet > 3000) as usize]
}
fn tidy() {
    let now = ticks();
    let old: Vec<usize> = g_guests.get().iter().filter(|(&k, g)| now > g.until || !unsafe { IsWindow(Some(windowOf(k))) }.as_bool()).map(|(&k, _)| k).collect();
    for k in old { leave(windowOf(k)); }
    asideLook(false);
    g_game.set(isGame(unsafe { GetForegroundWindow() })); // not every change comes with an event
}
/// Runs until the program ends
pub fn doorOpen() {
    momentTell();
    moversReady();
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL); // it sleeps nearly always, and what it does takes less than a millisecond
        for (a, b) in [(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW), (EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED), (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZESTART)] {
            SetWinEventHook(a, b, None, Some(onEvent), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        SetTimer(None, 0, 1000, None);
        let clock = CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).unwrap_or_default();
        let (mut m, mut looked) = (MSG::default(), Instant::now());
        loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { // calls onEvent as well
                if m.message == WM_TIMER { tidy(); }
                DispatchMessageW(&m);
            }
            let often = watch() && !clock.0.is_null() && SetWaitableTimer(clock, &-5000, 0, None, None, false).is_ok(); // half a millisecond
            let wait = lookPause();
            if wait != INFINITE && looked.elapsed() >= Duration::from_millis(wait as u64) { looked = Instant::now(); lookFor(false); }
            if often && g_back.v().is_some_and(|t| t.elapsed() < kHurry) { let _ = SwitchToThread(); continue; }
            MsgWaitForMultipleObjects(if often { Some(std::slice::from_ref(&clock)) } else { None }, false, wait, QS_ALLINPUT);
        }
    });
}
