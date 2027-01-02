//! Port of src/tray.cpp
//! Tray icons. Programs hand their icons to whichever window of class Shell_TrayWnd
//! they find first. RustyBar keeps a hidden one in front of Explorer's, notes each icon
//! and passes every message on, so Explorer stays up to date and takes over again the
//! moment RustyBar ends. The technique and message layout follow ManagedShell (Apache 2.0).
//! That hidden window has a thread of its own, because it waits for Explorer in the middle of every message, and the
//! programs wait for it: `Known` is all it needs to answer them. The bars hear what is new by a posted message (`News`).
use crate::common::*;
use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::sync_channel;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use windows::core::{s as lit8, w as lit};
use windows::Win32::System::Com::StringFromGUID2;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, GetCurrentThreadId, WaitForSingleObject};
use windows::Win32::UI::Accessibility::ROLE_SYSTEM_PUSHBUTTON;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{NIF_GUID, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFY_ICON_MESSAGE, NIN_POPUPCLOSE, NIN_POPUPOPEN, NIN_SELECT, NIS_HIDDEN};

pub static g_trayIcons: List<TrayIcon> = List::new();
static g_host: AllThreads<HWND> = AllThreads::none();
static g_pop: G<HWND> = G::new(HWND(null_mut()));
static g_popDpi: G<u32> = G::new(96);
static g_popMon: G<HMONITOR> = G::new(HMONITOR(null_mut()));
static g_popHot: G<i32> = G::new(-1);
static g_popTracking: G<bool> = G::new(false);
static g_announcing: G<bool> = G::new(false);
const kCols: i32 = 6;

// #pragma pack(4) in C++. Nothing in them wants more than 4, so repr(C) is the same; the checks below make sure.
#[repr(C)] #[derive(Clone, Copy)]
struct IconMsg { // always 32-bit handles, whatever the sender is
    magic: u32, message: u32, cbSize: u32, hWnd: u32, uID: u32, uFlags: u32, uCallbackMessage: u32, hIcon: u32,
    szTip: [u16; 128],
    dwState: u32, dwStateMask: u32,
    szInfo: [u16; 256],
    uVersion: u32,
    szInfoTitle: [u16; 64],
    dwInfoFlags: u32,
    guidItem: GUID,
    hBalloonIcon: u32,
}
#[repr(C)] #[derive(Clone, Copy)]
struct IconRectMsg { magic: u32, message: u32, cbSize: u32, pad: u32, hWnd: u32, uID: u32, guidItem: GUID }
const _: () = assert!(size_of::<IconMsg>() == 964 && offset_of!(IconMsg, szTip) == 32 && offset_of!(IconMsg, dwState) == 288 && offset_of!(IconMsg, szInfo) == 296
    && offset_of!(IconMsg, uVersion) == 808 && offset_of!(IconMsg, szInfoTitle) == 812 && offset_of!(IconMsg, dwInfoFlags) == 940 && offset_of!(IconMsg, guidItem) == 944 && offset_of!(IconMsg, hBalloonIcon) == 960);
const _: () = assert!(size_of::<IconRectMsg>() == 40 && offset_of!(IconRectMsg, hWnd) == 16 && offset_of!(IconRectMsg, guidItem) == 24);
const kMagic: u32 = 0x34753423;
const GUID_NULL: GUID = GUID::zeroed();

fn handle32(h: u32) -> HWND { HWND(h as i32 as isize as *mut c_void) }
fn MAKELONG(lo: u32, hi: u32) -> i32 { (lo & 0xFFFF | (hi & 0xFFFF) << 16) as i32 }
fn pointOf(lp: LPARAM) -> POINT { pt(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32) } // {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)}

fn explorerTray() -> HWND {
    for t in windowsTaskbars() { if t.primary { return t.hwnd; } }
    HWND::default()
}

fn sameIcon(t: (HWND, u32, &GUID), h: HWND, id: u32, g: &GUID) -> bool { (!h.0.is_null() && t.0 == h && t.1 == id) || (*g != GUID_NULL && *t.2 == *g) }
fn isIt(t: &TrayIcon, h: HWND, id: u32, g: &GUID) -> bool { sameIcon((t.hwnd, t.id, &t.guid), h, id, g) }
pub fn findTray(h: HWND, id: u32) -> Option<Rc<TrayIcon>> { g_trayIcons.find(|t| isIt(t, h, id, &GUID_NULL)) }
pub fn trayPlaced(h: HWND, id: u32, screen: RECT) { if let Some(k) = known().iter_mut().find(|k| k.0.is(h, id, &GUID_NULL)) { k.0.screen = screen; } }
// An icon that stays on the bars is on each of them, but its program can hear of one place only: that on the bar where the mouse met it last, before that on the main one.
static g_met: G<(HWND, u32, HMONITOR)> = G::new((HWND(null_mut()), 0, HMONITOR(null_mut())));
/// The mouse is on that icon of that monitor's bar
pub fn trayMet(h: HWND, id: u32, mon: HMONITOR, screen: RECT) { if g_met.v() != (h, id, mon) { g_met.set((h, id, mon)); trayPlaced(h, id, screen); } }
/// The bar of that monitor has it there
pub fn trayOnBar(h: HWND, id: u32, mon: HMONITOR, main: bool, screen: RECT) {
    let met = g_met.v();
    let other = (met.0, met.1) == (h, id) && unsafe { GetMonitorInfoW(met.2, &mut MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }) }.as_bool();
    if if other { met.2 == mon } else { main } { trayPlaced(h, id, screen); }
}
static s_arrow: Mutex<RECT> = Mutex::new(rc(0, 0, 0, 0));
/// Where the main bar has the button for the others. Before one of those was seen it stands for all of them, as in Windows
pub fn trayArrow(screen: RECT) { *s_arrow.lock().unwrap_or_else(|e| e.into_inner()) = screen; }

// ---- what the thread of the host knows, and what it tells the bars ---------
/// An icon as the host needs it to answer its program at once. The bars have the rest, in g_trayIcons.
struct Known { hwnd: HWND, id: u32, guid: GUID, screen: RECT }
impl Known { fn is(&self, h: HWND, id: u32, g: &GUID) -> bool { sameIcon((self.hwnd, self.id, &self.guid), h, id, g) } }
static s_known: Mutex<Vec<Sent<Known>>> = Mutex::new(Vec::new());
fn known() -> MutexGuard<'static, Vec<Sent<Known>>> { s_known.lock().unwrap_or_else(|e| e.into_inner()) } // for a moment only: nothing that waits is called with it
enum News {
    Icon { m: Box<IconMsg>, picture: BitmapPtr }, // picture: made while the program waits, since the icon is only sure to be there that long
    Button { window: HWND, what: u32, value: i32, picture: BitmapPtr }, // badge and progress of a window
}
static s_news: Mutex<Vec<Sent<News>>> = Mutex::new(Vec::new());
fn tellBars(n: News) {
    let first = {
        let mut l = s_news.lock().unwrap_or_else(|e| e.into_inner());
        // Some programs tell their progress hundreds of times a second. Only the last counts.
        if let News::Button { window, what, .. } = &n { l.retain(|o| !matches!(&o.0, News::Button { window: w, what: k, .. } if w == window && k == what)); }
        l.push(Sent(n));
        l.len() == 1
    };
    if first { unsafe { let _ = PostMessageW(Some(g_mainWnd.v()), WM_TRAY, WPARAM(0), LPARAM(0)); } }
}
/// WM_TRAY: what the host has heard since the last one
pub fn trayNews() {
    let news = std::mem::take(&mut *s_news.lock().unwrap_or_else(|e| e.into_inner()));
    let (mut bar, mut pop) = (false, false);
    for n in news {
        match n.take() {
            News::Icon { m, picture } => { let (b, p) = iconNews(&m, picture); bar |= b; pop |= p; }
            News::Button { window, what, value, picture } => bar |= buttonNews(window, what, value, picture),
        }
    }
    if bar { barsRepaint(); }
    if pop { trayPopupUpdate(); }
}

// Icons the user keeps visible in Settings > Personalization > Taskbar stay on the bar;
// the rest go in the pop-up, just like on the Windows taskbar.
static g_promoted: G<Vec<(WString, WString)>> = G::new(Vec::new()); // program, guid
fn isPromoted(t: &TrayIcon) -> bool {
    let mut g = [0u16; 64];
    if t.guid != GUID_NULL { unsafe { StringFromGUID2(&t.guid, &mut g); } }
    for p in g_promoted.get().iter() {
        if (g[0] != 0 && lower(WString::upTo0(&g)) == p.1) || (!t.exe.empty() && p.0 == t.exe) { return true; }
    }
    false
}
// Windows tells when the settings changed, so that they need not be read again and again.
fn promotedChanged() -> bool {
    static key: G<HKEY> = G::new(HKEY(null_mut()));
    static event: L<HANDLE> = L::new(|| unsafe { CreateEventW(None, false, false, PCWSTR::null()).unwrap_or_default() });
    static asked: G<bool> = G::new(false);
    unsafe {
        let e = *event.get();
        if asked.v() && WaitForSingleObject(e, 0) != WAIT_OBJECT_0 { return false; }
        if key.v().0.is_null() {
            let mut k = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, lit!("Control Panel\\NotifyIconSettings"), Some(0), KEY_READ, &mut k).0 != 0 { return true; }
            key.set(k);
        }
        asked.set(RegNotifyChangeKeyValue(key.v(), true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).0 == 0);
        if !asked.v() { let _ = RegCloseKey(key.v()); key.set(HKEY(null_mut())); }
    }
    true
}
fn loadPromoted() {
    g_promoted.get().clear();
    unsafe {
        let mut k = HKEY(null_mut());
        if RegOpenKeyExW(HKEY_CURRENT_USER, lit!("Control Panel\\NotifyIconSettings"), Some(0), KEY_READ, &mut k).0 != 0 { return; }
        let mut name = [0u16; 256];
        let mut i = 0u32;
        loop {
            let mut len = 256u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS { break; }
            i += 1;
            let sub = PCWSTR(name.as_ptr());
            let (mut on, mut n) = (0u32, 4u32);
            let _ = RegGetValueW(k, sub, lit!("IsPromoted"), RRF_RT_REG_DWORD, None, Some(&mut on as *mut u32 as *mut c_void), Some(&mut n));
            if on == 0 { continue; }
            let (mut exe, mut guid) = ([0u16; 1024], [0u16; 64]);
            n = 2048;
            if RegGetValueW(k, sub, lit!("ExecutablePath"), RRF_RT_REG_SZ, None, Some(exe.as_mut_ptr() as *mut c_void), Some(&mut n)).0 != 0 { exe[0] = 0; }
            n = 128;
            if RegGetValueW(k, sub, lit!("IconGuid"), RRF_RT_REG_SZ, None, Some(guid.as_mut_ptr() as *mut c_void), Some(&mut n)).0 != 0 { guid[0] = 0; }
            g_promoted.get().push((lower(baseName(WString::upTo0(&exe))), lower(WString::upTo0(&guid))));
        }
        let _ = RegCloseKey(k);
    }
}

// Sound, network and battery have their own button on the bar already.
fn isSystemIcon(g: &GUID) -> bool { g.data1 >= 0x7820ae73 && g.data1 <= 0x7820ae78 && g.data2 == 0x23e3 }

/// Whether it is one of ours now, or was until this message. had: we knew it before; took: Explorer has taken the message
fn knownChange(m: &IconMsg, took: bool) -> bool {
    let owner = handle32(m.hWnd);
    let guid = if m.uFlags & NIF_GUID.0 != 0 { m.guidItem } else { GUID_NULL };
    if isSystemIcon(&guid) { return false; }
    let there = unsafe { IsWindow(Some(owner)).as_bool() };
    let mut all = known();
    let at = all.iter().position(|k| k.0.is(owner, m.uID, &guid));
    match (NOTIFY_ICON_MESSAGE(m.message), at) {
        (NIM_ADD | NIM_MODIFY, Some(i)) => { if there { all[i].0.hwnd = owner; all[i].0.id = m.uID; } true }
        (NIM_ADD, None) if there => { all.push(Sent(Known { hwnd: owner, id: m.uID, guid, screen: RECT::default() })); true }
        (NIM_MODIFY, None) if there && took => { all.push(Sent(Known { hwnd: owner, id: m.uID, guid, screen: RECT::default() })); true }
        (NIM_DELETE, Some(i)) => { all.remove(i); true }
        (NIM_SETVERSION, Some(_)) => m.uVersion <= 4,
        _ => false,
    }
}

fn onIcon(m: &IconMsg, picture: BitmapPtr) -> bool {
    let owner = handle32(m.hWnd);
    let has = |f: u32| m.uFlags & f != 0;
    let guid = if has(NIF_GUID.0) { m.guidItem } else { GUID_NULL };
    if isSystemIcon(&guid) { return false; }
    let it = |t: &TrayIcon| isIt(t, owner, m.uID, &guid);
    if m.message == NIM_ADD.0 || m.message == NIM_MODIFY.0 {
        let there = unsafe { IsWindow(Some(owner)).as_bool() };
        if g_trayIcons.find(it).is_none() {
            if !there { return false; }
            let n = TrayIcon { hwnd: owner, id: m.uID, guid, exe: lower(baseName(appOf(owner).target)), ..Default::default() };
            logf!("tray icon added: {} window {:x} id {:x} flags {:x}{}", n.exe, m.hWnd, m.uID, m.uFlags,
                if has(NIF_STATE.0) && m.dwState & m.dwStateMask & NIS_HIDDEN.0 != 0 { " hidden" } else { "" });
            g_trayIcons.push(n);
        }
        // It is the one that was found, or the one that was just added: the first that fits, either way.
        return g_trayIcons.change(it, |t| {
            if there { t.hwnd = owner; t.id = m.uID; }
            if has(NIF_MESSAGE.0) { t.callback = m.uCallbackMessage; }
            if has(NIF_STATE.0) && m.dwStateMask & NIS_HIDDEN.0 != 0 { t.hidden = m.dwState & NIS_HIDDEN.0 != 0; }
            if has(NIF_TIP.0) { t.tip = WString::upTo0(&m.szTip); }
            if has(NIF_ICON.0) { t.icon = picture; }
            t.promoted = isPromoted(t);
        }).is_some();
    }
    if m.message == NIM_DELETE.0 {
        let Some(t) = g_trayIcons.placeOf(it).and_then(|i| g_trayIcons.remove(i)) else { return false };
        logf!("tray icon removed: {} id {:x}", t.exe, m.uID);
        return true;
    }
    if m.message == NIM_SETVERSION.0 {
        return m.uVersion <= 4 && g_trayIcons.change(it, |t| t.version = m.uVersion).is_some();
    }
    false
}

/// Takes it into the list of the bars. What has changed by that: something on a bar, something in the pop-up
fn iconNews(m: &IconMsg, picture: BitmapPtr) -> (bool, bool) {
    let find = || g_trayIcons.find(|t| isIt(t, handle32(m.hWnd), m.uID, &m.guidItem)); // as it is now, also after the change
    let was = find().unwrap_or_default();
    if !onIcon(m, picture) { return (false, false); }
    // Some programs hand in the same icon every second.
    let Some(t) = find() else { return (true, true) };
    let moved = m.message != NIM_MODIFY.0 || t.hidden != was.hidden || t.promoted != was.promoted;
    let other = moved || t.tip != was.tip || !samePicture(&t.icon, &was.icon);
    (moved || (other && t.promoted), other)
}

fn forward(msg: u32, wp: WPARAM, lp: LPARAM, self_: HWND) -> LRESULT {
    let to = explorerTray();
    unsafe {
        if to.0.is_null() { return DefWindowProcW(self_, msg, wp, lp); }
        if msg == WM_USER + 372 { let _ = PostMessageW(Some(to), msg, wp, lp); return LRESULT(0); }
        let mut r = 0usize;
        SendMessageTimeoutW(to, msg, wp, lp, SMTO_ABORTIFHUNG, 3000, Some(&mut r));
        LRESULT(r as isize)
    }
}

// Wine's tray refuses the message layout real programs use, so tests cannot ask it.
fn underWine() -> bool {
    static wine: L<bool> = L::new(|| unsafe { GetModuleHandleW(lit!("ntdll.dll")).ok().and_then(|m| GetProcAddress(m, lit8!("wine_get_version"))).is_some() });
    *wine.get()
}
// Explorer says no to adding an icon either because it already has it, which is fine, or
// because the icon is not valid. Changing an icon only works if Explorer has it.
fn explorerHas(sent: &[u8], sender: WPARAM, self_: HWND) -> bool {
    if explorerTray().0.is_null() || underWine() { return true; }
    let mut q = asChange(sent);
    let c = COPYDATASTRUCT { dwData: 1, cbData: q.len() as u32, lpData: q.as_mut_ptr() as *mut c_void };
    forward(WM_COPYDATA, sender, LPARAM(&c as *const COPYDATASTRUCT as isize), self_).0 != 0
}
/// The message of a program that adds an icon, as one that changes it. Windows sends more than IconMsg has, and newer versions
/// of Explorer say no to anything shorter, so all of it has to stay.
pub fn asChange(sent: &[u8]) -> Vec<u8> {
    let mut q = sent.to_vec();
    let (what, flags) = (offset_of!(IconMsg, message), offset_of!(IconMsg, uFlags));
    q[what..what + 4].copy_from_slice(&NIM_MODIFY.0.to_ne_bytes());
    q[flags] &= !(NIF_INFO.0 as u8); // no second notification
    q
}

fn samePicture(a: &BitmapPtr, b: &BitmapPtr) -> bool {
    let (a, b) = match (a, b) { (None, None) => return true, (Some(a), Some(b)) => (a, b), _ => return false };
    if Arc::ptr_eq(a, b) { return true; }
    if a.GetWidth() != b.GetWidth() || a.GetHeight() != b.GetHeight() { return false; }
    let r = Rect::new(0, 0, a.GetWidth(), a.GetHeight());
    let (mut x, mut y) = (BitmapData::default(), BitmapData::default());
    if a.LockBits(&r, ImageLockModeRead, PixelFormat32bppPARGB, &mut x) != Ok_ { return false; }
    let mut same = b.LockBits(&r, ImageLockModeRead, PixelFormat32bppPARGB, &mut y) == Ok_;
    if same {
        let n = r.Width as usize * 4;
        let mut i = 0;
        while i < r.Height && same {
            same = unsafe {
                std::slice::from_raw_parts((x.Scan0 as *const u8).offset(i as isize * x.Stride as isize), n) == std::slice::from_raw_parts((y.Scan0 as *const u8).offset(i as isize * y.Stride as isize), n)
            };
            i += 1;
        }
        b.UnlockBits(&mut y);
    }
    a.UnlockBits(&mut x);
    same
}

/// What Windows asks for a program that wants to know where its icon is: first (2) its size, then (1) its corner, counted from the corner of the window that
/// answers. That is ours, and it lies at 0,0. The lower right corner in place of the size put menus into the corner of the last monitor.
pub fn iconPlace(what: u32, r: &RECT) -> i32 { if what == 1 { MAKELONG(r.left as u32, r.top as u32) } else { MAKELONG((r.right - r.left) as u32, (r.bottom - r.top) as u32) } }

unsafe extern "system" fn hostProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { // on the thread of the host
    if msg == WM_COPYDATA && lp.0 != 0 {
        let c = &*(lp.0 as *const COPYDATASTRUCT);
        let (kind, data, size) = (c.dwData, c.lpData as *const u8, c.cbData as usize);
        if kind == 1 && !data.is_null() && size >= offset_of!(IconMsg, szTip) && (data as *const u32).read_unaligned() == kMagic {
            let mut m: IconMsg = std::mem::zeroed();
            std::ptr::copy_nonoverlapping(data, &mut m as *mut IconMsg as *mut u8, min(size, size_of::<IconMsg>()));
            m.szTip[127] = 0;
            let r = forward(msg, wp, lp, h).0 != 0;
            if m.message == NIM_ADD.0 && !r && !explorerHas(std::slice::from_raw_parts(data, size), wp, h) {
                logf!("tray icon refused by Explorer: window {:x} id {:x} flags {:x} state {:x}", m.hWnd, m.uID, m.uFlags, m.dwState & m.dwStateMask);
                return LRESULT(0);
            }
            // Explorer refuses icons it already has. The program should still hear that it worked.
            let ours = knownChange(&m, r);
            if ours {
                let picture = if m.message != NIM_DELETE.0 && m.uFlags & NIF_ICON.0 != 0 && m.hIcon != 0 { iconToBitmap(HICON(handle32(m.hIcon).0)) } else { None };
                tellBars(News::Icon { m: Box::new(m), picture });
            }
            return LRESULT((ours || r) as isize);
        }
        if kind == 3 && !data.is_null() && size >= size_of::<IconRectMsg>() && (data as *const u32).read_unaligned() == kMagic {
            let q = (data as *const IconRectMsg).read_unaligned(); // "where is my icon?"
            let at = known().iter().find(|k| k.0.is(handle32(q.hWnd), q.uID, &q.guidItem)).map(|k| k.0.screen);
            if let Some(mut s) = at {
                if isEmpty(&s) { s = *s_arrow.lock().unwrap_or_else(|e| e.into_inner()); }
                if !isEmpty(&s) { return LRESULT(iconPlace(q.message, &s) as isize); }
            }
        }
    }
    if msg == WM_COPYDATA || msg == WM_ACTIVATEAPP || msg == WM_COMMAND || msg >= WM_USER { return forward(msg, wp, lp, h); }
    if msg == WM_TIMER && wp.0 == T_HIDES { s_hides.store(windowsTaskbarAutoHides(), SeqCst); return LRESULT(0); }
    if msg == WM_WINDOWPOSCHANGING { (*(lp.0 as *mut WINDOWPOS)).flags.0 &= !SWP_SHOWWINDOW.0; }
    DefWindowProcW(h, msg, wp, lp)
}
unsafe extern "system" fn plainProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { DefWindowProcW(h, msg, wp, lp) }

// ---- badges and progress ---------------------------------------------------
// Programs set these through ITaskbarList3, which sends a message to the window named in
// the tray's TaskbandHWND property. Ours notes what it needs and passes everything on.
fn buttonNews(window: HWND, what: u32, value: i32, picture: BitmapPtr) -> bool {
    let Some(w) = findWin(window) else { return false };
    let (mut progress, mut state) = (w.progress, w.progressState);
    if what == WM_USER + 64 { progress = value; if state == 0 { state = 2; } }
    if what == WM_USER + 65 { state = value; if value == 0 { progress = 0; } }
    let badge = what == WM_USER + 79;
    changeWin(window, |w| { w.progress = progress; w.progressState = state; if badge { w.badge = picture; } });
    badge || w.progress / 256 != progress / 256 || w.progressState != state
}
unsafe extern "system" fn bandProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { // on the thread of the host
    if msg < WM_USER || msg >= WM_APP { return DefWindowProcW(h, msg, wp, lp); }
    if msg == WM_USER + 64 || msg == WM_USER + 65 || msg == WM_USER + 79 {
        let picture = if msg == WM_USER + 79 && lp.0 != 0 { iconToBitmap(HICON(lp.0 as *mut c_void)) } else { None };
        tellBars(News::Button { window: HWND(wp.0 as *mut c_void), what: msg, value: lp.0 as i32, picture });
    }
    let mut real = explorerTray();
    if !real.0.is_null() { real = HWND(GetPropW(real, lit!("TaskbandHWND")).0); }
    if real.0.is_null() { return LRESULT(0); }
    let mut r = 0usize;
    if InSendMessage().as_bool() { SendMessageTimeoutW(real, msg, wp, lp, SMTO_ABORTIFHUNG, 3000, Some(&mut r)); }
    else { let _ = PostMessageW(Some(real), msg, wp, lp); }
    LRESULT(r as isize)
}
pub fn trayAskForBadges() {
    unsafe {
        let made = RegisterWindowMessageW(lit!("TaskbarButtonCreated"));
        let all: Vec<HWND> = g_windows.all().iter().map(|w| w.hwnd).collect();
        for w in all { let _ = SendNotifyMessageW(w, made, WPARAM(0), LPARAM(0)); }
    }
}

pub fn trayAnnouncing() -> bool { g_announcing.v() }

/// The windows of the host, made on its thread. The error of the first if Windows does not make it
unsafe fn hostWindows(inst: HINSTANCE) -> windows::core::Result<(HWND, HWND)> {
    let mut wc = WNDCLASSW { lpfnWndProc: Some(hostProc), hInstance: inst, lpszClassName: lit!("Shell_TrayWnd"), ..Default::default() };
    RegisterClassW(&wc);
    let host = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, wc.lpszClassName, lit!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
    wc.lpfnWndProc = Some(plainProc);
    wc.lpszClassName = lit!("TrayNotifyWnd"); // some programs look for this child
    RegisterClassW(&wc);
    let _ = CreateWindowExW(WINDOW_EX_STYLE(0), wc.lpszClassName, PCWSTR::null(), WS_CHILD, 0, 0, 0, 0, Some(host), None, Some(inst), None);
    wc.lpfnWndProc = Some(bandProc);
    wc.lpszClassName = lit!("RustyBar.Band");
    RegisterClassW(&wc);
    let band = CreateWindowExW(WS_EX_TOOLWINDOW, wc.lpszClassName, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None).unwrap_or_default();
    let _ = SetPropW(host, lit!("TaskbandHWND"), Some(HANDLE(band.0)));
    Ok((host, band))
}
const T_HIDES: usize = 1;
static s_hides: AtomicBool = AtomicBool::new(false);
/// Whether Windows' own taskbar hides itself, as it was 2 seconds ago at most. Only Explorer knows, so the thread of the host asks for it.
pub fn trayHides() -> bool { if g_host.v().0.is_null() { windowsTaskbarAutoHides() } else { s_hides.load(SeqCst) } }
static s_ending: AtomicBool = AtomicBool::new(false);
static s_thread: AtomicU32 = AtomicU32::new(0); // of the host, 0 once its windows are gone
pub fn trayInit(inst: HINSTANCE) {
    loadPromoted();
    let (made, isMade) = sync_channel(1);
    let inst = Sent(inst);
    std::thread::spawn(move || unsafe {
        let (host, band) = match hostWindows(inst.take()) {
            Ok(both) => both,
            Err(e) => { logf!("tray host failed: {}", WIN32_ERROR::from_error(&e).map_or(0, |e| e.0)); return; }
        };
        s_thread.store(GetCurrentThreadId(), SeqCst);
        s_hides.store(windowsTaskbarAutoHides(), SeqCst);
        SetTimer(Some(host), T_HIDES, 2000, None);
        g_host.set(host);
        let _ = made.try_send(());
        let mut m = MSG::default();
        loop {
            let r = GetMessageW(&mut m, None, 0, 0).0;
            if s_ending.load(SeqCst) || r < 0 { break; }
            if r == 0 { continue; } // an old way to end Explorer is to send this to the window we stand in for
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = RemovePropW(host, lit!("TaskbandHWND"));
        let _ = DestroyWindow(host);
        let _ = DestroyWindow(band);
        s_thread.store(0, SeqCst);
    });
    if isMade.recv_timeout(Duration::from_secs(5)).is_err() { return; } // it is in the log, or comes later without the old icons
    trayKeepFront();
    // Ask running programs to hand in their icons again, as after an Explorer restart.
    g_announcing.set(true);
    unsafe { let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(lit!("TaskbarCreated")), WPARAM(0), LPARAM(0)); }
    g_announcing.set(false);
}
pub fn trayDestroy() {
    trayPopupClose();
    s_ending.store(true, SeqCst);
    g_host.set(HWND::default());
    let thread = s_thread.load(SeqCst);
    if thread == 0 { return; }
    unsafe { let _ = PostThreadMessageW(thread, WM_NULL, WPARAM(0), LPARAM(0)); }
    for _ in 0..50 { if s_thread.load(SeqCst) == 0 { return; } std::thread::sleep(Duration::from_millis(10)); } // Explorer can hold it up; then the end of the program takes the windows
}

pub fn trayKeepFront() {
    unsafe {
        if !g_host.v().0.is_null() && FindWindowW(lit!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default() != g_host.v() {
            let _ = SetWindowPos(g_host.v(), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

pub fn trayTick() -> bool {
    static n: G<i32> = G::new(0);
    trayNews(); // Windows can lose the message about them, when its queue is full
    let there = |h: HWND| unsafe { IsWindow(Some(h)).as_bool() };
    let mut changed = g_trayIcons.keep(|t| there(t.hwnd));
    known().retain(|k| there(k.0.hwnd));
    n.set(n.v().wrapping_add(1));
    if n.v() % 6 == 0 && promotedChanged() {
        loadPromoted();
        g_trayIcons.changeAll(|t| {
            let p = isPromoted(t);
            if p != t.promoted { t.promoted = p; changed = true; }
        });
    }
    if changed { trayPopupUpdate(); }
    changed
}

// ---- passing the mouse on to the program that owns the icon ---------------
fn tell(t: &TrayIcon, what: u32, p: POINT) {
    unsafe {
        if t.version >= 4 { let _ = SendNotifyMessageW(t.hwnd, t.callback, WPARAM(MAKELONG(p.x as u32, p.y as u32) as u32 as usize), LPARAM(MAKELONG(what, t.id) as u32 as isize)); }
        else { let _ = SendNotifyMessageW(t.hwnd, t.callback, WPARAM(t.id as usize), LPARAM(what as isize)); }
    }
}
fn cursor() -> POINT { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } p }
pub fn trayMouse(h: HWND, id: u32, msg: u32) { trayMouseAt(h, id, msg, cursor()); }
/// Every program understands a click, so the keyboard clicks as well: at is where the icon is
pub fn trayMouseAt(h: HWND, id: u32, msg: u32, at: POINT) {
    let t = match findTray(h, id) { Some(t) if t.callback != 0 => t, _ => return };
    static lastWnd: G<HWND> = G::new(HWND(null_mut()));
    static lastId: G<u32> = G::new(0);
    static lastMsg: G<u32> = G::new(0);
    static lastAt: G<u32> = G::new(0);
    if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
        let twice = unsafe {
            let (mut pid, mut front) = (0u32, 0u32);
            GetWindowThreadProcessId(t.hwnd, Some(&mut pid));
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front));
            if front != pid { passingAway(); } // its own it opens and closes itself
            let _ = AllowSetForegroundWindow(pid); // so its menu closes when you click elsewhere
            let now = GetTickCount();
            let twice = lastWnd.v() == h && lastId.v() == id && lastMsg.v() == msg && now.wrapping_sub(lastAt.v()) <= GetDoubleClickTime();
            lastWnd.set(h); lastId.set(id); lastMsg.set(if twice { 0 } else { msg }); lastAt.set(now);
            twice
        };
        launchFromTray(t.hwnd, at, msg == WM_RBUTTONDOWN);
        tell(&t, if twice { msg + 2 } else { msg }, at); // xBUTTONDBLCLK = xBUTTONDOWN + 2
        return;
    }
    if msg == WM_LBUTTONUP || msg == WM_MBUTTONUP { launchFromTray(t.hwnd, at, false); }
    tell(&t, msg, at);
    if t.version >= 3 && msg == WM_LBUTTONUP { tell(&t, NIN_SELECT, at); }
    if t.version >= 3 && msg == WM_RBUTTONUP { tell(&t, WM_CONTEXTMENU, at); }
}
pub fn trayHover(h: HWND, id: u32, in_: bool) {
    // A program without a text can draw its own when told the mouse is there.
    let t = match findTray(h, id) { Some(t) if t.version >= 4 && t.tip.empty() => t, _ => return };
    tell(&t, if in_ { NIN_POPUPOPEN } else { NIN_POPUPCLOSE }, cursor());
}
pub fn trayTip(h: HWND, id: u32) -> WString { findTray(h, id).map_or(WString::new(), |t| t.tip.clone()) }

/// The same, or the name of its program where it has no text
pub fn trayName(h: HWND, id: u32) -> WString { let t = trayTip(h, id); if t.empty() { let a = appOf(h); if a.name.empty() { tr("Tray icon") } else { a.name } } else { t } }

// ---- pop-up with the icons that are not on the bar ------------------------
fn inPopup() -> Vec<Rc<TrayIcon>> { g_trayIcons.all().into_iter().filter(|t| !t.hidden && !t.promoted).collect() }
/// Window and id of number n in the pop-up
fn popIcon(n: i32) -> Option<(HWND, u32)> { if n < 0 { return None; } inPopup().get(n as usize).map(|t| (t.hwnd, t.id)) }
fn px(v: i32) -> i32 { mulDiv(v, g_popDpi.v() as i32, 96) }
fn cell(i: i32) -> RECT {
    let (x, y) = (px(8) + i % kCols * px(40), px(8) + i / kCols * px(40));
    rc(x, y, x + px(40), y + px(40))
}
fn popHit(p: POINT) -> i32 {
    let n = inPopup().len() as i32;
    for i in 0..n { if ptIn(&cell(i), p) { return i; } }
    -1
}

fn popPaint(dc: HDC, c: &RECT) {
    let icons = inPopup();
    {
        let g = Graphics::fromHDC(dc);
        g.SetSmoothingMode(SmoothingModeAntiAlias);
        g.SetInterpolationMode(InterpolationModeHighQualityBicubic);
        g.SetPixelOffsetMode(PixelOffsetModeHalf);
        let bg = SolidBrush::new(g_theme.v().bg);
        g.FillRectangle(&bg, 0, 0, c.right, c.bottom);
        let edge = Pen::new(g_theme.v().line, 1.0f32);
        g.DrawRectangle(&edge, 0, 0, c.right - 1, c.bottom - 1);
        for (i, t) in icons.iter().enumerate() {
            let r = cell(i as i32);
            if i as i32 == g_popHot.v() { fillRound(&g, &r, px(5) as f32, g_theme.v().hover); }
            let s = px(16);
            drawTrayIcon(&g, t, r.left + (px(40) - s) / 2, r.top + (px(40) - s) / 2, s);
        }
        smallRing(&g, g_pop.v(), g_popDpi.v());
    }
    if icons.is_empty() {
        unsafe {
            let f = CreateFontW(-px(12), 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), CLEARTYPE_QUALITY, 0, &popupFont().h());
            let of = SelectObject(dc, f.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, g_theme.v().textRef);
            let mut all = *c;
            let mut t = tr("No hidden tray icons");
            DrawTextW(dc, &mut t.0, &mut all, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, of);
            let _ = DeleteObject(f.into());
        }
    }
}

fn hoverTo(n: i32) {
    static w: G<HWND> = G::new(HWND(null_mut()));
    static id: G<u32> = G::new(0);
    let to = popIcon(n);
    if n == g_popHot.v() { return; }
    if !w.v().0.is_null() { trayHover(w.v(), id.v(), false); }
    w.set(HWND::default());
    g_popHot.set(n);
    if let Some((h, i)) = to { w.set(h); id.set(i); trayHover(h, i, true); }
    let r = if n >= 0 { cell(n) } else { RECT::default() };
    let mut p = [pt(r.left, r.top), pt(r.right, r.bottom)];
    unsafe { MapWindowPoints(Some(g_pop.v()), None, &mut p); }
    showTip(&rc(p[0].x, p[0].y, p[1].x, p[1].y), g_popDpi.v(), if !w.v().0.is_null() { trayTip(w.v(), id.v()) } else { WString::new() }, 0);
    softRedraw(g_pop.v());
}

const WM_CLICKED: u32 = WM_APP + 2;

unsafe extern "system" fn popProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if g_pop.v().0.is_null() || h != g_pop.v() { return DefWindowProcW(h, msg, wp, lp); } // on its way in or out
    match msg {
        WM_PAINT => { softPaint(h, popPaint); return LRESULT(0); }
        WM_CLICKED => { clickedAt(pt(wp.0 as i32, lp.0 as i32)); return LRESULT(0); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETOBJECT => if let Some(a) = accessAnswer(h, wp, lp, &kSmallTeller) { return a; },
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSELEAVE => { g_popTracking.set(false); hoverTo(-1); return LRESULT(0); }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            if msg == WM_MOUSEMOVE {
                if !g_popTracking.v() {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    g_popTracking.set(TrackMouseEvent(&mut t).is_ok());
                }
                hoverTo(popHit(pointOf(lp)));
            }
            if let Some((w, id)) = popIcon(popHit(pointOf(lp))) { trayMouse(w, id, msg); }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

static g_popAnchor: G<RECT> = G::new(rc(0, 0, 0, 0));
static g_popEdge: G<i32> = G::new(0);
pub fn trayPopupUpdate() {
    if g_pop.v().0.is_null() { return; }
    let n = max(1, inPopup().len() as i32);
    let (cols, rows) = (min(n, kCols), (n + kCols - 1) / kCols);
    let (w, h) = (max(cols * px(40) + px(16), if inPopup().is_empty() { px(170) } else { 0 }), rows * px(40) + px(16));
    let at = beside(&g_popAnchor.v(), g_popEdge.v(), g_popMon.v(), sz(w, h), px(10));
    let (x, y) = (at.x, at.y);
    softRedraw(g_pop.v());
    softPlace(g_pop.v(), &rc(x, y, x + w, y + h), g_popEdge.v());
    for (i, t) in inPopup().into_iter().enumerate() {
        let c = cell(i as i32);
        trayPlaced(t.hwnd, t.id, rc(c.left + x, c.top + y, c.right + x, c.bottom + y));
    }
    if smallIn(g_pop.v()) { smallLook(); }
}
fn parts() -> Vec<Told> {
    let icons = inPopup();
    if icons.is_empty() { return vec![toldWords(&softSize(g_pop.v()), tr("No hidden tray icons"))]; }
    icons.iter().enumerate().map(|(i, t)| {
        Told { rc: cell(i as i32), role: ROLE_SYSTEM_PUSHBUTTON, state: ABLE, name: trayName(t.hwnd, t.id), does: "Press", ..Told::default() }
    }).collect()
}
fn pressIcon(i: i32, menu: bool) {
    let Some((h, id)) = popIcon(i) else { return };
    let r = cell(i);
    let mut at = pt((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    unsafe { let _ = ClientToScreen(g_pop.v(), &mut at); }
    for msg in if menu { [WM_RBUTTONDOWN, WM_RBUTTONUP] } else { [WM_LBUTTONDOWN, WM_LBUTTONUP] } { trayMouseAt(h, id, msg, at); }
}
pub static kSmallTray: Small = Small { wnd: || g_pop.v(), name: || tr("Hidden tray icons"), parts, go: hoverTo, key: |_, _| false, press: pressIcon };
pub fn trayPopupClose() {
    if g_pop.v().0.is_null() { return; }
    smallLeave();
    clicksForget(g_pop.v());
    hoverTo(-1);
    softClose(g_pop.v(), &[]);
    g_pop.set(HWND::default());
    g_popTracking.set(false);
}
pub fn trayPopupMonitor() -> HMONITOR { if !g_pop.v().0.is_null() { g_popMon.v() } else { HMONITOR::default() } } // where the pop-up is open, or null
pub fn trayPopupToggle(mon: HMONITOR, dpi: u32, anchor: &RECT, edge: i32) {
    passingAway();
    let again = !g_pop.v().0.is_null() && g_popMon.v() == mon;
    trayPopupClose();
    if again { return; }
    static reg: G<bool> = G::new(false);
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
        if !reg.v() {
            let wc = WNDCLASSW { lpfnWndProc: Some(popProc), hInstance: inst, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: lit!("RustyBar.Tray"), ..Default::default() };
            reg.set(RegisterClassW(&wc) != 0);
        }
        g_popMon.set(mon);
        g_popDpi.set(dpi);
        g_popAnchor.set(*anchor);
        g_popEdge.set(edge);
        g_pop.set(CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, lit!("RustyBar.Tray"), &APP_TITLE.ws().h(), WS_POPUP, 0, 0, 1, 1,
            None, None, Some(inst), None).unwrap_or_default());
        roundCorners(g_pop.v());
        clicksTell(g_pop.v(), WM_CLICKED);
    }
    trayPopupUpdate();
}

// ---- a click anywhere else closes the pop-up ------------------------------
fn clickedAt(p: POINT) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(WindowFromPoint(p), Some(&mut pid));
        if pid == GetCurrentProcessId() { return; } // the bars decide for themselves
        let owners: Vec<HWND> = g_trayIcons.all().iter().map(|t| t.hwnd).collect();
        for h in owners { // a menu opened by one of the icons
            let mut owner = 0u32;
            GetWindowThreadProcessId(h, Some(&mut owner));
            if owner == pid && className(WindowFromPoint(p)) == "#32768" { return; }
        }
    }
    trayPopupClose();
}
