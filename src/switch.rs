//! Alt + Tab on the monitor where somebody is. Windows always opens its own window for it on the main monitor and lists the windows of all of them, and
//! nothing can tell it otherwise. So with several monitors this window takes its place. The hook of the Windows key (shell.rs) hands the keys over.
//! Windows' own one still comes while a program with administrator rights is in front, because Windows hides its keys from us, and while Start is open,
//! because then nobody else may come to the front.
use crate::common::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use windows::Win32::Graphics::Dwm::{DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::ROLE_SYSTEM_LISTITEM;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_LMENU, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP};

// ---- the keys, on the thread of the hook ------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step { Begin { back: bool, stays: bool, at: u64 }, Next(bool), Key(VIRTUAL_KEY), LetGo }
static g_steps: Mutex<VecDeque<Step>> = Mutex::new(VecDeque::new()); // pressed, and not handled by the bars yet
static g_asked: AtomicU64 = AtomicU64::new(0);       // since when the first of them waits
static g_ready: AtomicBool = AtomicBool::new(false); // Alt + Tab is ours
static g_on: AtomicBool = AtomicBool::new(false);    // our window is open or about to come: the keys below are ours too
static g_stays: AtomicBool = AtomicBool::new(false); // with Ctrl it stays open when Alt is let go
const kKeys: [VIRTUAL_KEY; 8] = [VK_ESCAPE, VK_RETURN, VK_SPACE, VK_DELETE, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN];

const kHangs: u64 = 1000; // ms without an answer: the bars hang, and Windows shall do it

fn say(s: Step) {
    let mut all = g_steps.lock().unwrap();
    if all.is_empty() { g_asked.store(ticks(), SeqCst); }
    all.push_back(s);
}
fn theyHang() -> bool {
    let mut all = g_steps.lock().unwrap();
    if all.is_empty() || ticks() - g_asked.load(SeqCst) < kHangs { return false; }
    all.clear();
    g_on.store(false, SeqCst);
    g_stays.store(false, SeqCst);
    true
}
fn wakeBars() { unsafe { let _ = PostMessageW(Some(g_mainWnd.v()), WM_SWITCH, WPARAM(0), LPARAM(0)); } }
/// Start, its search and Windows' own window for this let nobody else come to the front
fn windowsHasIt() -> bool { let c = className(unsafe { GetForegroundWindow() }); c == "Windows.UI.Core.CoreWindow" || c == "XamlExplorerHostIslandWindow" }
/// A key that the hook has seen, and which others are down. True: it is ours, and nobody else shall get it.
pub fn switchSees(key: u32, up: bool, down: impl Fn(VIRTUAL_KEY) -> bool) -> bool {
    static taken: G<BTreeSet<u32>> = G::new(BTreeSet::new()); // those whose release is ours too
    let key_ = VIRTUAL_KEY(key as u16);
    if up {
        if [VK_LMENU, VK_RMENU, VK_MENU].contains(&key_) && !g_stays.load(SeqCst) && g_on.swap(false, SeqCst) { say(Step::LetGo); wakeBars(); }
        return taken.get().remove(&key);
    }
    let alt = down(VK_MENU);
    if !alt && !g_stays.load(SeqCst) { g_on.store(false, SeqCst); } // letting go of it can be missed, for example on the lock screen
    let on = g_on.load(SeqCst);
    if (on || key_ == VK_TAB && alt) && theyHang() { return false; }
    if key_ == VK_TAB {
        let back = down(VK_SHIFT);
        if on { say(Step::Next(back)); }
        else {
            if !alt || !g_ready.load(SeqCst) || down(VK_LWIN) || down(VK_RWIN) || windowsHasIt() { return false; }
            let stays = down(VK_CONTROL);
            g_stays.store(stays, SeqCst);
            g_on.store(true, SeqCst);
            say(Step::Begin { back, stays, at: ticks() });
            pressNothing(); // a shortcut of ours: it gives us the right to put a window in front, and Alt alone does not open the menu of the program
        }
    } else if on && kKeys.contains(&key_) {
        if [VK_ESCAPE, VK_RETURN, VK_SPACE].contains(&key_) { g_on.store(false, SeqCst); }
        say(Step::Key(key_));
    } else { return false; }
    wakeBars();
    taken.get().insert(key);
    true
}

// ---- the windows to choose from ------------------------------------------------------------
#[derive(Clone, Copy, Default)]
struct Cell { window: HWND, thumb: HTHUMBNAIL, src: SIZE, rc: RECT, pic: RECT } // thumb: 0 for none
const NONE: HWND = HWND(std::ptr::null_mut());
static g_open: G<bool> = G::new(false);  // since the first Tab; the window itself comes a moment later
static g_since: G<u64> = G::new(0);
static g_wnd: G<HWND> = G::new(NONE);    // null: not shown
static g_from: G<HWND> = G::new(NONE);   // was in front
static g_to: G<HWND> = G::new(NONE);     // where it goes, or ours itself for wherever a click leads: ours stays for a moment, but nobody sees it
static g_until: G<u64> = G::new(0);      // how long that one may take to come to the front
static g_there: G<u64> = G::new(0);      // when it did
static g_used: G<Vec<HWND>> = G::new(Vec::new()); // the windows that were in front, the last one first
static g_mon: G<HMONITOR> = G::new(HMONITOR(std::ptr::null_mut()));
static g_one: G<bool> = G::new(false);   // only the windows of that monitor
static g_sticky: G<bool> = G::new(false);
static g_dpi: G<u32> = G::new(96);
static g_list: List<Cell> = List::new();
static g_at: G<usize> = G::new(0);       // chosen with the keys
static g_hot: G<i32> = G::new(-1);       // under the mouse
static g_hotX: G<bool> = G::new(false);
static g_mouse: G<POINT> = G::new(pt(0, 0)); // where it was when the window came: that it lies under it then means nothing
static g_tracking: G<bool> = G::new(false);
const kTimer: usize = 0x5711;
const kWait: u32 = 80;   // ms until the window shows. Who only taps the keys goes to the window from before and sees nothing of it
const kLook: u32 = 60;   // ms from one look to the next while it is open
const WM_CLICKED: u32 = WM_APP + 2; // a mouse button went down somewhere

fn px(v: i32) -> i32 { mulDiv(v, g_dpi.v() as i32, 96) }
fn ticks() -> u64 { unsafe { GetTickCount64() } }
fn front() -> HWND { unsafe { GetForegroundWindow() } }

/// Whether Alt + Tab is ours now; the bars ask often enough to notice new settings and monitors
pub fn switchReady() { g_ready.store(g_designs.get().all.tabOn != 2 && unsafe { GetSystemMetrics(SM_CMONITORS) } > 1, SeqCst); }

fn monitorNow() -> HMONITOR {
    if g_designs.get().all.tabOn == 1 { return monitorInUse(); }
    let mut p = POINT::default();
    unsafe { let _ = GetCursorPos(&mut p); MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) }
}
/// The window that a dialog belongs to is the one in the list
fn mainOf(h: HWND) -> HWND { if findWin(h).is_some() { h } else { unsafe { GetAncestor(h, GA_ROOTOWNER) } } }
fn isUsed(h: HWND) {
    let h = mainOf(h);
    if h.0.is_null() || g_used.get().first() == Some(&h) { return; }
    let mut all = g_used.get();
    all.retain(|&o| o != h);
    all.insert(0, h);
    all.truncate(500);
}
/// The one used last comes first, also when it is minimized now, as in Windows' own. Then those that were not in front since we are here, from front to back.
fn windowsNow() -> Vec<HWND> {
    let (used, order) = (g_used.copy(), inOrder());
    let place = |h: HWND| used.iter().chain(&order).position(|&o| o == h).unwrap_or(usize::MAX);
    let mut all: Vec<(usize, HWND)> = g_windows.all().iter().filter(|w| !g_one.v() || w.mon == g_mon.v()).map(|w| (place(w.hwnd), w.hwnd)).collect();
    all.sort_by_key(|w| w.0);
    all.into_iter().map(|w| w.1).collect()
}
fn begin(back: bool, stays: bool) {
    let from = match g_to.v() { _ if front() != g_wnd.v() => front(), to if to == g_wnd.v() || to.0.is_null() => g_from.v(), to => to };
    if g_open.v() { finish(); }
    previewClose();
    g_from.set(from);
    g_open.set(true);
    g_since.set(ticks());
    g_sticky.set(stays);
    let mon = monitorNow();
    g_mon.set(mon);
    g_one.set(idOf(mon).is_some_and(|id| g_designs.get().of(&id).tabOne != 0));
    refreshWindows();
    isUsed(from);
    g_used.get().retain(|&h| unsafe { IsWindow(Some(h)) }.as_bool());
    let all = windowsNow();
    // The window in use is the first one, and the next one is meant. Without it, on another monitor, the first one is.
    let mine = all.first() == Some(&mainOf(from));
    g_at.set(if all.len() < 2 { 0 } else if back { all.len() - 1 } else { mine as usize });
    g_list.set(all.into_iter().map(|window| Cell { window, ..Default::default() }).collect());
    unsafe { SetTimer(Some(g_mainWnd.v()), kTimer, if stays { 1 } else { kWait }, Some(due)); }
}
/// Everything that the hook has said since the last time
pub fn switchSteps() {
    static busy: G<bool> = G::new(false);
    if busy.put(true) { return; } // a call to Windows led here again: the loop below goes on with it
    loop {
        let Some(s) = g_steps.lock().unwrap().pop_front() else { break };
        match s {
            Step::Begin { back, stays, at } => if ticks() - at < kHangs { begin(back, stays) }, // later nobody expects it any more
            _ if !g_open.v() || !g_to.v().0.is_null() => {}
            Step::Next(back) => next(back),
            Step::LetGo => go(),
            Step::Key(k) => match k {
                VK_ESCAPE => cancel(),
                VK_RETURN | VK_SPACE => go(),
                VK_LEFT | VK_RIGHT => next(k == VK_LEFT),
                VK_DELETE => if let Some(c) = g_list.at(g_at.v()) { askToClose(&[c.window]); },
                _ => if let Some(i) = toward(&parts(), g_at.v(), k) { choose(i); },
            },
        }
    }
    busy.set(false);
}
fn choose(i: usize) {
    let was = g_at.put(i);
    if was == i || g_wnd.v().0.is_null() { return; }
    draw(was);
    draw(i);
    accessMoved(g_wnd.v(), i as i32);
}
fn next(back: bool) {
    let n = g_list.len();
    if n > 0 { choose((g_at.v() + if back { n - 1 } else { 1 }) % n); }
}

// ---- the end -----------------------------------------------------------------------------
/// Takes it all away. What is in front then is the business of whoever calls.
fn finish() {
    g_open.set(false);
    g_to.set(NONE);
    unsafe { let _ = KillTimer(Some(g_mainWnd.v()), kTimer); }
    if !g_stays.load(SeqCst) || g_sticky.v() { g_on.store(false, SeqCst); }
    let w = g_wnd.put(NONE);
    let all = g_list.all();
    g_list.clear();
    if w.0.is_null() { return; }
    clicksForget(w);
    for c in all { if c.thumb != 0 { let _ = unsafe { DwmUnregisterThumbnail(c.thumb) }; } }
    let _ = unsafe { DestroyWindow(w) };
    dropPicture();
}
/// To the chosen window
fn go() {
    let Some(c) = g_list.at(g_at.v()) else { cancel(); return };
    if unsafe { IsWindow(Some(c.window)) }.as_bool() { goTo(c.window) } else { cancel() }
}
fn goTo(h: HWND) {
    g_on.store(false, SeqCst);
    logf!("alt + tab: to {} on the {}", baseName(findWin(h).map_or(WString::new(), |w| w.app.target.clone())), monitorLabel(monitorOf(h), true));
    activateWindow(h);
    leave(h);
}
/// A minimized window or a slow program takes a moment to come to the front. If ours went at once, Windows would put some other window there until then.
fn leave(to: HWND) {
    let ours = g_wnd.v();
    if ours.0.is_null() { finish(); return; }
    g_to.set(to);
    g_until.set(ticks() + 700);
    g_there.set(0);
    unsafe {
        SetWindowLongW(ours, GWL_EXSTYLE, GetWindowLongW(ours, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as i32);
        let _ = SetLayeredWindowAttributes(ours, COLORREF(0), 0, LWA_ALPHA);
        SetTimer(Some(g_mainWnd.v()), kTimer, 15, Some(due));
    }
}
/// Back to where it was
fn cancel() {
    g_on.store(false, SeqCst);
    let (from, ours) = (g_from.v(), g_wnd.v());
    if ours.0.is_null() || from.0.is_null() { finish(); return; }
    if front() == ours { unsafe { let _ = SetForegroundWindow(from); } }
    leave(from);
}
/// Another program's window has come to the front: a question, or something that was clicked
pub fn switchFront(h: HWND) {
    if h == front() { isUsed(h); }
    if !g_open.v() || !g_to.v().0.is_null() || g_wnd.v().0.is_null() || h == g_from.v() || h != front() { return; }
    finish();
}

// Wine tells the display nothing of a window that a program puts in front. When ours goes, the display gives the keys to the one that was clicked last.
#[cfg(RUSTYBAR_TEST)]
static g_again: G<HWND> = G::new(NONE);
#[cfg(RUSTYBAR_TEST)]
unsafe extern "system" fn again(_: HWND, _: u32, _: usize, _: u32) {
    let _ = KillTimer(Some(g_mainWnd.v()), kTimer + 1);
    if g_wnd.v().0.is_null() { let _ = SetForegroundWindow(g_again.v()); }
}
unsafe extern "system" fn due(_: HWND, _: u32, _: usize, _: u32) {
    if !g_open.v() { let _ = KillTimer(Some(g_mainWnd.v()), kTimer); return; }
    let ours = g_wnd.v();
    if !g_to.v().0.is_null() { // on its way out
        let now = ticks();
        if front() != ours {
            if g_there.v() == 0 { g_there.set(now); }
            else if now - g_there.v() >= 150 {
                #[cfg(RUSTYBAR_TEST)] { g_again.set(front()); SetTimer(Some(g_mainWnd.v()), kTimer + 1, 100, Some(again)); }
                finish();
            }
        }
        else if now > g_until.v() { let _ = SetForegroundWindow(g_from.v()); finish(); }
        return;
    }
    if !g_sticky.v() && GetAsyncKeyState(VK_MENU.0 as i32) >= 0 { // nobody told us that it was let go
        if ours.0.is_null() || front() == ours { go(); } else { finish(); }
        return;
    }
    if ours.0.is_null() { show(); return; }
    // Windows close and new ones come while it is open. What was chosen stays chosen.
    let there = |h: HWND| IsWindow(Some(h)).as_bool() && isAppWindow(h, false);
    let all = g_list.all();
    if all.iter().any(|c| !there(c.window)) {
        let at = g_at.v();
        let kept = (at..all.len()).chain((0..at).rev()).find(|&i| there(all[i].window)).map(|i| all[i].window);
        for c in &all { if c.thumb != 0 { let _ = DwmUnregisterThumbnail(c.thumb); } }
        g_list.set(all.iter().filter(|c| there(c.window)).map(|c| Cell { window: c.window, ..Default::default() }).collect());
        g_at.set(kept.and_then(|h| g_list.placeOf(|c| c.window == h)).unwrap_or(0));
        g_hot.set(-1);
        lay();
        accessMoved(ours, g_at.v() as i32);
    }
}

// ---- the window ----------------------------------------------------------------------------
/// Where the windows lie: the place of each, and that of its picture in there, which is empty in a plain list
pub struct Laid { pub size: SIZE, pub cells: Vec<(RECT, RECT)> }
/// Rows of pictures as large as fit, or a list without any when there are too many. sizes: of the windows, 0 when Windows has no picture of one;
/// most: how large all of it may be; high: how high one picture may be; px: what the scaling of the monitor makes of a number
pub fn switchLaid(sizes: &[SIZE], most: SIZE, high: i32, px: impl Fn(i32) -> i32) -> Laid {
    let (edge, pad, head) = (px(16), px(8), px(34));
    let (wide, tall) = (most.cx - 2 * edge, most.cy - 2 * edge);
    for k in [1.0f64, 0.86, 0.74, 0.63, 0.54, 0.46, 0.39, 0.33] {
        let h = high as f64 * k;
        let pics: Vec<SIZE> = sizes.iter().map(|s| {
            if s.cx <= 0 || s.cy <= 0 { return sz((h * 1.3) as i32, (h * 0.8) as i32); }
            let f = min(min(h / s.cy as f64, h * 2.2 / s.cx as f64), 1.0);
            sz(max(1, (s.cx as f64 * f) as i32), max(1, (s.cy as f64 * f) as i32))
        }).collect();
        let row = head + pics.iter().map(|p| p.cy).max().unwrap_or(0) + pad;
        let mut rows: Vec<(i32, Vec<i32>)> = vec![(0, vec![])]; // how wide each one is, and the places in it
        for p in &pics {
            let w = min(max(p.cx, px(130)) + 2 * pad, wide);
            if rows.last().is_some_and(|r| r.0 > 0 && r.0 + w > wide) { rows.push((0, vec![])); }
            if let Some(r) = rows.last_mut() { r.1.push(w); r.0 += w; }
        }
        if rows.len() as i32 * row > tall { continue; }
        let all = rows.iter().map(|r| r.0).max().unwrap_or(0);
        let mut cells = vec![];
        for (y, (long, places)) in rows.iter().enumerate() {
            let (mut x, y) = (edge + (all - long) / 2, edge + y as i32 * row);
            for w in places {
                let p = pics[cells.len()];
                let (left, top) = (x + (w - p.cx) / 2, y + head + (row - head - pad - p.cy) / 2);
                cells.push((rc(x, y, x + w, y + row), rc(left, top, left + p.cx, top + p.cy)));
                x += w;
            }
        }
        return Laid { size: sz(all + 2 * edge, rows.len() as i32 * row + 2 * edge), cells };
    }
    let n = sizes.len() as i32;
    let rows = max(1, min(n, tall / px(34)));
    let cols = (n + rows - 1) / rows;
    let w = min(px(300), wide / max(1, cols));
    let cells = (0..n).map(|i| { let (x, y) = (edge + i / rows * w, edge + i % rows * px(34)); (rc(x, y, x + w, y + px(34)), RECT::default()) }).collect();
    Laid { size: sz(cols * w + 2 * edge, rows * px(34) + 2 * edge), cells }
}
/// Everything in its place, for the first time or after a window has gone
fn lay() {
    let wnd = g_wnd.v();
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { let _ = GetMonitorInfoW(g_mon.v(), &mut mi); }
    let m = mi.rcMonitor;
    let mut cells: Vec<Cell> = g_list.all().iter().map(|c| **c).collect();
    for c in cells.iter_mut() {
        c.thumb = unsafe { DwmRegisterThumbnail(wnd, c.window) }.unwrap_or(0);
        if c.thumb != 0 { c.src = unsafe { DwmQueryThumbnailSourceSize(c.thumb) }.unwrap_or_default(); }
    }
    let most = sz((m.right - m.left) * 88 / 100, (m.bottom - m.top) * 84 / 100);
    let laid = if cells.is_empty() { Laid { size: sz(min(px(340), most.cx), px(80)), cells: vec![] } }
        else { switchLaid(&cells.iter().map(|c| c.src).collect::<Vec<_>>(), most, (m.bottom - m.top) * 19 / 100, px) };
    for (c, l) in cells.iter_mut().zip(&laid.cells) {
        (c.rc, c.pic) = *l;
        if c.thumb == 0 { continue; }
        if isEmpty(&c.pic) { let _ = unsafe { DwmUnregisterThumbnail(c.thumb) }; c.thumb = 0; continue; }
        let t = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: c.pic, fVisible: true.into(), opacity: 255, ..Default::default() };
        let _ = unsafe { DwmUpdateThumbnailProperties(c.thumb, &t) };
    }
    g_list.set(cells);
    newPicture(laid.size);
    let (x, y) = ((m.left + m.right - laid.size.cx) / 2, (m.top + m.bottom - laid.size.cy) / 2);
    unsafe {
        let _ = SetWindowPos(wnd, Some(HWND_TOPMOST), x, y, laid.size.cx, laid.size.cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(Some(wnd), None, false);
        let _ = UpdateWindow(wnd);
    }
}
fn show() {
    static class: L<bool> = L::new(|| unsafe {
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: windows::core::w!("RustyBar.Switch"), ..Default::default() };
        RegisterClassW(&wc) != 0
    });
    if !*class.get() { return; }
    unsafe {
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, windows::core::w!("RustyBar.Switch"), &w(APP_TITLE).h(), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None).unwrap_or_default().into()), None).unwrap_or_default();
        if h.0.is_null() { finish(); return; }
        g_wnd.set(h);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA); // unseen until everything is drawn
        roundCorners(h);
        g_dpi.set(dpiOf(g_mon.v()));
        g_hot.set(-1);
        g_hotX.set(false);
        g_tracking.set(false);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        g_mouse.set(p);
        lay();
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetForegroundWindow(h); // as Windows' own does: a game in full screen makes room, and we may put the chosen window in front
        clicksTell(h, WM_CLICKED);
        SetTimer(Some(g_mainWnd.v()), kTimer, kLook, Some(due));
        logf!("alt + tab: {} windows{} on the {} after {} ms{}", g_list.len(), if g_one.v() { " of its own" } else { "" }, monitorLabel(g_mon.v(), true), ticks() - g_since.v(), if front() == h { "" } else { ", not in front" });
        accessMoved(h, g_at.v() as i32);
    }
}

// Its picture is kept, and a new choice draws only the two that change: on a large monitor all of it would take too long.
#[derive(Clone, Copy)]
struct Picture { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, size: SIZE }
static g_picture: G<Option<Picture>> = G::new(None);
fn dropPicture() {
    let Some(p) = g_picture.put(None) else { return };
    unsafe { SelectObject(p.dc, p.old); let _ = DeleteObject(p.bmp.into()); let _ = DeleteDC(p.dc); }
}
fn newPicture(size: SIZE) {
    dropPicture();
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, size.cx, size.cy);
        let old = SelectObject(dc, bmp.into());
        ReleaseDC(None, screen);
        g_picture.set(Some(Picture { dc, bmp, old, size }));
        {
            let g = Graphics::fromHDC(dc);
            g.FillRectangle(&SolidBrush::new(g_theme.v().bg), 0, 0, size.cx, size.cy);
            g.DrawRectangle(&Pen::new(g_theme.v().line, 1), 0, 0, size.cx - 1, size.cy - 1);
        }
        if g_list.isEmpty() { words(dc, &tr("No open windows on this monitor"), rc(px(16), 0, size.cx - px(16), size.cy), true); }
    }
    for i in 0..g_list.len() { draw(i); }
}
fn words(dc: HDC, text: &WString, mut r: RECT, middle: bool) {
    if text.empty() { return; } // Windows would read the first letter of a text without any
    unsafe {
        let f = CreateFontW(-px(12), 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), CLEARTYPE_QUALITY, 0, &popupFont().h());
        let of = SelectObject(dc, f.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, g_theme.v().textRef);
        DrawTextW(dc, &mut text.clone().0, &mut r, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | if middle { DT_CENTER } else { DT_LEFT });
        SelectObject(dc, of);
        let _ = DeleteObject(f.into());
    }
}
fn xRect(c: &Cell) -> RECT { rc(c.rc.right - px(34), c.rc.top + px(5), c.rc.right - px(6), c.rc.top + px(31)) }
fn titleOf(h: HWND) -> WString { findWin(h).map_or(WString::new(), |w| if w.title.empty() { w.app.name.clone() } else { w.title.clone() }) }
/// One of them, as it is now
fn draw(i: usize) {
    let (Some(c), Some(p)) = (g_list.at(i), g_picture.v()) else { return };
    let theme = g_theme.v();
    let (on, hot) = (i == g_at.v(), i as i32 == g_hot.v());
    let icon = findWin(c.window).and_then(|w| iconOf(&w, 64));
    {
        let g = Graphics::fromHDC(p.dc);
        g.SetInterpolationMode(InterpolationModeHighQualityBicubic);
        g.FillRectangle(&SolidBrush::new(theme.bg), c.rc.left, c.rc.top, c.rc.right - c.rc.left, c.rc.bottom - c.rc.top);
        g.SetSmoothingMode(SmoothingModeAntiAlias);
        let r = rc(c.rc.left + px(2), c.rc.top + px(2), c.rc.right - px(2), c.rc.bottom - px(2));
        if on || hot { fillRound(&g, &r, px(7) as f32, theme.hover); }
        if on {
            let (ring, path, thick) = (Pen::new(theme.accent, px(5) as f32 / 2.0), GraphicsPath::new(), px(5) as f32 / 4.0);
            roundPath(&path, r.left as f32 + thick, r.top as f32 + thick, (r.right - r.left) as f32 - 2.0 * thick, (r.bottom - r.top) as f32 - 2.0 * thick, px(6) as f32);
            g.DrawPath(&ring, &path);
        }
        if let Some(icon) = &icon {
            g.DrawImageF(icon, RectF::new((c.rc.left + px(11)) as f32, (c.rc.top + px(10)) as f32, px(16), px(16)));
            if c.thumb == 0 && !isEmpty(&c.pic) { // no live picture: the icon large
                let s = min(px(48), c.pic.bottom - c.pic.top);
                g.DrawImageF(icon, RectF::new((c.pic.left + c.pic.right - s) as f32 / 2.0, (c.pic.top + c.pic.bottom - s) as f32 / 2.0, s, s));
            }
        }
        if hot {
            let (x, over) = (xRect(&c), g_hotX.v());
            if over { fillRound(&g, &x, px(4) as f32, Color::rgb(196, 43, 28)); }
            let pen = Pen::new(if over { Color::rgb(255, 255, 255) } else { theme.text }, px(3) as f32 / 2.0);
            let (cx, cy, d) = ((x.left + x.right) as f32 / 2.0, (x.top + x.bottom) as f32 / 2.0, px(9) as f32 / 2.0);
            g.DrawLine(&pen, cx - d, cy - d, cx + d, cy + d);
            g.DrawLine(&pen, cx - d, cy + d, cx + d, cy - d);
        }
    }
    words(p.dc, &titleOf(c.window), rc(c.rc.left + px(34), c.rc.top + px(1), if hot { xRect(&c).left } else { c.rc.right - px(10) }, c.rc.top + px(35)), false);
    unsafe { let _ = InvalidateRect(Some(g_wnd.v()), Some(&c.rc), false); }
}

fn hoverAt(p: POINT) {
    let all = g_list.all();
    let hot = all.iter().position(|c| ptIn(&c.rc, p));
    let x = hot.is_some_and(|i| ptIn(&xRect(&all[i]), p));
    let now = hot.map_or(-1, |i| i as i32);
    let (was, wasX) = (g_hot.put(now), g_hotX.put(x));
    if was == now && wasX == x { return; }
    for i in [was, now] { if i >= 0 { draw(i as usize); } }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if g_wnd.v() != h || h.0.is_null() { return DefWindowProcW(h, msg, wp, lp); }
    let p = pt(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let r = ps.rcPaint;
            if let Some(k) = g_picture.v() { let _ = BitBlt(dc, r.left, r.top, min(r.right, k.size.cx) - r.left, min(r.bottom, k.size.cy) - r.top, Some(k.dc), r.left, r.top, SRCCOPY); }
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETOBJECT => if let Some(a) = accessAnswer(h, wp, lp, &kSwitchTeller) { return a; },
        WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR => return LRESULT(0), // the hook has them, and Alt must not look for a menu here
        WM_MOUSELEAVE => { g_tracking.set(false); hoverAt(pt(-1, -1)); return LRESULT(0); }
        WM_MOUSEMOVE => {
            let mut now = POINT::default();
            let _ = GetCursorPos(&mut now);
            let was = g_mouse.v();
            if (now.x, now.y) == (was.x, was.y) { return LRESULT(0); }
            g_mouse.set(pt(i32::MIN, 0));
            if !g_tracking.v() {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                g_tracking.set(TrackMouseEvent(&mut t).is_ok());
            }
            hoverAt(p);
            return LRESULT(0);
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            hoverAt(p);
            let Some(c) = usize::try_from(g_hot.v()).ok().and_then(|i| g_list.at(i)) else { return LRESULT(0) };
            if msg == WM_MBUTTONUP || g_hotX.v() { askToClose(&[c.window]); } else { goTo(c.window); }
            return LRESULT(0);
        }
        WM_CLICKED => { // elsewhere: that is where the person wants to be, but Windows does not know it yet
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if !ptIn(&r, pt(wp.0 as i32, lp.0 as i32)) && g_to.v().0.is_null() { g_on.store(false, SeqCst); leave(h); }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

// ---- for screen readers ----------------------------------------------------------------------
fn parts() -> Vec<Told> {
    g_list.all().iter().map(|c| Told { rc: c.rc, role: ROLE_SYSTEM_LISTITEM, state: ABLE, name: titleOf(c.window), about: tr("Delete closes it"), does: "Press", ..Told::default() }).collect()
}
static kSwitchTeller: Teller = Teller {
    name: |_| tr("Open windows"),
    count: |_| g_list.len() as i32,
    part: |h, i| {
        let mut t = parts().into_iter().nth(i as usize)?;
        let mut at = POINT::default();
        unsafe { let _ = ClientToScreen(h, &mut at); }
        t.rc = rc(t.rc.left + at.x, t.rc.top + at.y, t.rc.right + at.x, t.rc.bottom + at.y);
        Some(t)
    },
    on: |_| if g_list.isEmpty() { -1 } else { g_at.v() as i32 },
    press: |_, i| if let Some(c) = g_list.at(i as usize) { goTo(c.window); },
    take: |_, i| if (i as usize) < g_list.len() { choose(i as usize); },
};
