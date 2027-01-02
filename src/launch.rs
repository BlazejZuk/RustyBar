//! Port of src/launch.cpp
//! Makes apps open on the monitor they were started from. Windows gives no
//! dependable way to ask for that, so RustyBar watches for the new window and
//! moves it if it turns up on the wrong monitor.
use crate::common::*;
use std::sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc};
use std::ops::Bound::{Excluded, Unbounded};
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Storage::FileSystem::{CreateFileW, DeleteFileW, GetFileSize, MoveFileExW, ReadFile, WriteFile, CREATE_ALWAYS, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, FILE_SHARE_READ, MOVEFILE_REPLACE_EXISTING, OPEN_EXISTING};
use windows::Win32::System::Com::{CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, GetProcessId, GetProcessTimes, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Controls::LVM_GETSELECTEDCOUNT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetDoubleClickTime, SendInput, INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_APPS, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F1, VK_F12, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RWIN, VK_SHIFT, VK_SPACE, VK_XBUTTON1, VK_XBUTTON2};
use windows::Win32::UI::Shell::{ApplicationActivationManager, IApplicationActivationManager, IShellItem, IShellItemArray, SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem, FOLDERID_LocalAppData, SEE_MASK_HMONITOR, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

const NO_WINDOW: HWND = HWND(std::ptr::null_mut());
const NO_MONITOR: HMONITOR = HMONITOR(std::ptr::null_mut());
const NO_HANDLE: HANDLE = HANDLE(std::ptr::null_mut());

// Handles have no order in Rust; sets and maps of windows have them as numbers, in the order of std::set<HWND>.
pub fn key(h: HWND) -> usize { h.0 as usize }
pub fn windowOf(k: usize) -> HWND { HWND(k as *mut _) }

/// All that says where a new window belongs, as it was at one moment. The bars' thread makes it from what it knows; the thread at the door
/// (door.rs) has to decide while the bars are busy, and takes the newest one. Both decide with the same functions.
#[derive(Clone)]
pub struct Moment {
    knowing: bool, known: Arc<BTreeSet<usize>>,
    waiting: Arc<Sent<Vec<Waiting>>>,
    asked: Asked,
    fronts: [HWND; 2], folderAt: u64,
    rules: Rules, homes: Arc<Vec<ChoiceRow>>, last: Arc<Vec<ChoiceRow>>,
    windows: Arc<Sent<Vec<(HWND, App, u64)>>>, // with when it was used
}
// All of it is copies; the handles in it are numbers to Windows, good in any thread
unsafe impl Send for Moment {}
unsafe impl Sync for Moment {}
/// What the person did last that can bring a window. Both threads look at the mouse and the keyboard (`lookAround`), so this is always the newest.
#[derive(Clone)]
struct Asked {
    start: HMONITOR, startUntil: u64, startBefore: BTreeSet<usize>, fromDesktop: bool,
    icon: Icon, iconBefore: BTreeSet<usize>, iconPress: Option<POINT>,
    tray: Tray, trayBefore: BTreeSet<usize>,
    acts: Vec<Act>,
}
fn askedNow() -> Asked {
    Asked {
        start: g_startMon.v(), startUntil: g_startUntil.v(), startBefore: g_startBefore.copy(), fromDesktop: g_fromDesktop.v(),
        icon: g_icon.v(), iconBefore: g_iconBefore.copy(), iconPress: g_iconPress.v(),
        tray: g_tray.v(), trayBefore: g_trayBefore.copy(), acts: g_acts.copy(),
    }
}
/// A started app whose window is still to come
#[derive(Clone)]
struct Waiting { id: u32, owner: u32, pid: u32, app: App, mon: HMONITOR, size: i32, deadline: u64, before: BTreeSet<usize> }
/// Where a window belongs
#[derive(Clone, Copy, PartialEq)]
pub struct Home { pub mon: HMONITOR, pub why: &'static str, pub size: i32, pub launch: Option<u32> }
/// The person clicked or pressed a key: when, and on which monitor. mouse: where it was let go counts
#[derive(Clone, Copy)]
struct Act { at: u64, mon: HMONITOR, mouse: bool }
static g_acts: Shared<Vec<Act>> = Shared::new(Vec::new()); // the last ones: a program that needs long for its window was asked for by one of those before it started
static g_moment: std::sync::Mutex<Option<Arc<Moment>>> = std::sync::Mutex::new(None);
/// The newest one that the bars made, for the thread at the door
pub fn momentLast() -> Option<Arc<Moment>> { g_moment.lock().unwrap_or_else(|e| e.into_inner()).clone() }
/// Something of that has changed
pub fn momentTell() { moment(); }
/// As it is now; only for the thread of the bars
pub fn moment() -> Arc<Moment> {
    let waiting = Arc::new(Sent(g_launches.get().iter().map(|l| Waiting { id: l.id, owner: l.owner, pid: l.pid, app: l.app.clone(), mon: l.mon, size: l.size, deadline: l.deadline, before: l.before.clone() }).collect::<Vec<_>>()));
    let (homes, last) = choicesNow();
    let p = Arc::new(Moment {
        knowing: g_knowing.v(), known: Arc::new(g_known.copy()), waiting, asked: askedNow(),
        fronts: g_fronts.v(), folderAt: g_folderAt.v(), rules: g_rules.v(), homes: Arc::new(homes), last: Arc::new(last),
        windows: Arc::new(Sent(g_windows.all().iter().map(|w| (w.hwnd, w.app.clone(), w.used)).collect())),
    });
    *g_moment.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
    p
}
// GetAsyncKeyState(k) & 0x8000
fn held(k: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 } }
fn ticks() -> u64 { unsafe { GetTickCount64() } }
fn infoOf(m: HMONITOR, mi: &mut MONITORINFO) -> bool { mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32; unsafe { GetMonitorInfoW(m, mi).as_bool() } }

struct Launch {
    id: u32,
    app: App,
    pid: u32,
    proc: HANDLE,           // kept until the launch is forgotten
    exitedAt: u64,
    from: HMONITOR, mon: HMONITOR, // of the bar that was used, and where the window goes: null, it decides itself
    size: i32,              // one of appPlaces()
    started: u64, deadline: u64,
    before: BTreeSet<usize>, // windows that were already open
    existing: HWND,         // an old window the app brought forward instead
    existingAt: u64,
    placed: bool,
    owner: u32,             // the program of its first window
    front: HWND,            // what was in front when the user asked for the app
}
static g_launches: G<Vec<Launch>> = G::new(Vec::new());
struct Started { id: u32, error: u32, ok: bool, proc: HANDLE } // what became of it
static g_became: Parcels<Started> = Parcels::new();

/// For a program that does not answer: when to ask it again. It gets a minute; asked too often, the bars would stutter.
#[derive(Clone, Copy, Default)]
pub struct Patience { next: u64, gap: u64, end: u64 }
impl Patience {
    pub fn waits(&self) -> bool { self.gap != 0 }
    pub fn over(&self, now: u64) -> bool { self.waits() && now > self.end }
    pub fn mayAsk(&self, now: u64) -> bool { now >= self.next }
    pub fn heard(&mut self, answers: bool, now: u64) {
        if answers { *self = Patience::default(); return; }
        if !self.waits() { self.end = now + 60000; }
        self.gap = (self.gap * 2).clamp(100, 800);
        self.next = now + self.gap;
    }
}

#[derive(Clone, Copy)]
struct Hold { mon: HMONITOR, until: u64, how: i32, again: i32, at: u64, most: i32, patience: Patience, late: u64 } // how: as in place(); its size is checked again a few times. most: how often it may be maximized again, 0 if it was not. late: how much longer a jump back is undone, unless the person moved it
static g_pressed: Shared<u64> = Shared::new(0); // when a mouse button or the Windows key was last seen down
static g_hand: Shared<u64> = Shared::new(0); // when a mouse button or one of Ctrl, Shift, Alt and Windows was last seen down: a window can be moved with them
static g_holds: G<BTreeMap<usize, Hold>> = G::new(BTreeMap::new()); // windows to keep in place while they finish starting

// After the Start menu was used on a monitor, the next new window belongs there.
static g_startMon: Shared<HMONITOR> = Shared::new(NO_MONITOR);
static g_startUntil: Shared<u64> = Shared::new(0);
static g_startBefore: Shared<BTreeSet<usize>> = Shared::new(BTreeSet::new());
static g_startIgnored: G<u64> = G::new(0);     // Windows can still report Start after we closed it: not a new use of it
static g_fromDesktop: Shared<bool> = Shared::new(false); // it was the desktop, not Start
static g_desktop: Shared<HWND> = Shared::new(NO_WINDOW);

// After a click or Enter in a folder window or on the desktop, the next new window belongs on that monitor. It can take a few seconds,
// or longer if its program started in that time. The window of a .bat file does not count: what that starts is still to come.
#[derive(Clone, Copy)]
struct Icon { mon: HMONITOR, from: u64, to: u64, folder: HWND, pid: u32, until: u64 } // folder: null for the desktop; pid: the program that showed its first window, and until when more of them count
static g_icon: Shared<Icon> = Shared::new(Icon { mon: NO_MONITOR, from: 0, to: 0, folder: NO_WINDOW, pid: 0, until: 0 });
static g_iconBefore: Shared<BTreeSet<usize>> = Shared::new(BTreeSet::new()); // the windows that could be seen then
fn iconUsed(mon: HMONITOR, folder: HWND, open: &dyn Fn() -> BTreeSet<usize>) {
    let now = ticks();
    if now > g_icon.v().from + unsafe { GetDoubleClickTime() } as u64 { g_iconBefore.set(open()); }
    g_icon.set(Icon { mon, from: now, to: now + 10000, folder, pid: 0, until: 0 });
}
// An icon beside the clock was used on a bar: what its program shows then belongs to the monitor of that bar, also a window that it had only hidden.
#[derive(Clone, Copy)]
struct Tray { pid: u32, mon: HMONITOR, until: u64 }
static g_tray: Shared<Tray> = Shared::new(Tray { pid: 0, mon: NO_MONITOR, until: 0 });
static g_trayBefore: Shared<BTreeSet<usize>> = Shared::new(BTreeSet::new()); // the windows that could be seen then
/// menu: it shows one, and the person takes a while to choose
pub fn launchFromTray(icon: HWND, at: POINT, menu: bool) {
    g_trayBefore.set(appWindowsNow());
    g_tray.set(Tray { pid: pidOf(icon), mon: unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) }, until: ticks() + if menu { 20000 } else { 4000 } });
}
// Folders open things as soon as the button goes down, and an app that is loaded already shows its window before it is up again.
static g_iconPress: Shared<Option<POINT>> = Shared::new(None); // where a folder or the desktop was pressed, None: the last press was somewhere else
fn iconLeft() { let i = g_icon.v(); g_icon.set(Icon { to: min(i.to, ticks()), ..i }); }
/// When its program started, as ticks() would have said it then
fn startOf(pid: u32) -> u64 {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let at = startedAt(p);
        let _ = CloseHandle(p);
        at
    }
}
pub fn startedAt(p: HANDLE) -> u64 {
    unsafe {
        let (mut t, mut x) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [a, b, c] = &mut x;
        let ok = GetProcessTimes(p, &mut t, a, b, c).is_ok();
        let ms = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10000;
        if ok { ticks().saturating_sub(ms(GetSystemTimeAsFileTime()).saturating_sub(ms(t))) } else { 0 }
    }
}
/// Such a window is here: only what follows from the same program, as after a splash screen, still belongs to it
fn iconOpened(h: HWND, a: &App) {
    if let Some(o) = g_holds.get().get_mut(&key(h)) { o.late = 7500; }
    let e = lower(baseName(&a.target));
    if !hasTitleBar(h) || unsafe { GetWindowTextLengthW(h) } == 0 || ["openwith.exe", "cmd.exe", "conhost.exe", "openconsole.exe", "windowsterminal.exe", "powershell.exe", "pwsh.exe"].iter().any(|c| e == *c) { return; }
    let (now, i) = (ticks(), g_icon.v());
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); }
    if i.pid == 0 { g_icon.set(Icon { to: min(i.to, now), pid, until: now + 6000, ..i }); }
}
/// Others show what was opened in a window that is there already: it comes to the front, and the person did not go to it
fn iconBrings(h: HWND) {
    let i = g_icon.v();
    if h == i.folder || i.folder.0.is_null() || i.mon.0.is_null() || ticks() > i.to || !g_iconBefore.change(|s| s.contains(&key(h))) || !isAppWindow(h, false) || monitorOf(h) == i.mon { return; }
    if g_holds.get().get(&key(h)).is_some_and(|o| o.until >= i.from + holdsFor()) { return; } // it got its place since then
    let m = match g_rules.v().desktop { 0 => i.mon, 1 => mainMonitor(), _ => return };
    unsafe {
        // Closed or minimized, the folder leaves the front to another window.
        if !IsWindowVisible(i.folder).as_bool() || isCloaked(i.folder) || IsIconic(i.folder).as_bool() || moment().pulling() { return; }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        if GetAncestor(WindowFromPoint(p), GA_ROOT) == h { return; }
    }
    if !idOf(i.mon).is_some_and(|id| g_designs.get().of(&id).bring != 0) { return; }
    if !oneMoreOn(h, m) { place(h, m, "shows something from a folder", -1); }
    iconOpened(h, &appOf(h));
}
// Windows that have been seen. An app's own monitor counts only for new ones: later a window
// is where the person put it, also after it was hidden or on another virtual desktop.
static g_known: G<BTreeSet<usize>> = G::new(BTreeSet::new());
static g_knowing: G<bool> = G::new(false);
static g_fronts: G<[HWND; 2]> = G::new([NO_WINDOW; 2]); // the windows in front, now and before

fn appWindowsNow() -> BTreeSet<usize> {
    let mut s: BTreeSet<usize> = BTreeSet::new();
    unsafe extern "system" fn one(h: HWND, p: LPARAM) -> BOOL {
        if isAppWindow(h, false) { (*(p.0 as *mut BTreeSet<usize>)).insert(key(h)); }
        TRUE
    }
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&mut s as *mut BTreeSet<usize> as isize)); }
    s
}

/// All windows, the one in front first
pub fn inOrder() -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    unsafe extern "system" fn one(h: HWND, p: LPARAM) -> BOOL { (*(p.0 as *mut Vec<HWND>)).push(h); TRUE }
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&mut v as *mut Vec<HWND> as isize)); }
    v
}
/// A window as apps have for their files and pages
fn canShow(h: HWND) -> bool {
    let (style, ex) = unsafe { (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) };
    style & WS_MAXIMIZEBOX.0 != 0 && style & WS_DISABLED.0 == 0 && ex & WS_EX_TOPMOST.0 == 0 && isAppWindow(h, false)
}
/// Whether its program has another window on that monitor. Then what was opened belongs into that one, and to move this one with all that is in it
/// would be wrong as well.
fn oneMoreOn(h: HWND, mon: HMONITOR) -> bool {
    let app = appOf(h);
    let more = !ownWindows(&app) && g_windows.all().iter().any(|w| w.hwnd != h && w.mon == mon && sameApp(&app, &w.app) && canShow(w.hwnd) && pidOf(w.hwnd) == pidOf(h));
    if more { logf!("{} stays on the {}: it has a window on the {} already", baseName(&app.target), monitorLabel(monitorOf(h), true), monitorLabel(mon, true)); }
    more
}

/// The program that started it, 0: not to be found out. A number can belong to another program by now, which is then younger.
fn parentOf(pid: u32) -> u32 {
    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(p: HANDLE, what: i32, info: *mut [usize; 6], size: u32, got: *mut u32) -> i32);
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let mut i = [0usize; 6]; // PROCESS_BASIC_INFORMATION, whose last part is the parent
        let ok = NtQueryInformationProcess(p, 0, &mut i, std::mem::size_of_val(&i) as u32, std::ptr::null_mut()) >= 0;
        let _ = CloseHandle(p);
        if ok { i[5] as u32 } else { 0 }
    }
}
fn startedBy(mut pid: u32, ancestor: u32) -> bool {
    if ancestor == 0 { return false; }
    for _ in 0..8 {
        if pid == ancestor { return true; }
        if pid == 0 { return false; }
        pid = parentOf(pid);
    }
    false
}

// Store apps cannot be given files on a command line. This is how Explorer does it.
fn openInStoreApp(id: WString, files: Vec<WString>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut hr: i32 = 0;
        match CoCreateInstance::<_, IApplicationActivationManager>(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) {
            Err(e) => hr = e.code().0,
            Ok(am) => {
                let _ = CoAllowSetForegroundWindow(&am, None);
                for f in &files {
                    let mut si: Option<IShellItem> = None;
                    let mut arr: Option<IShellItemArray> = None;
                    hr = match SHCreateItemFromParsingName::<_, _, IShellItem>(&f.h(), None) { Ok(x) => { si = Some(x); 0 } Err(e) => e.code().0 };
                    if hr >= 0 { hr = match SHCreateShellItemArrayFromShellItem::<_, IShellItemArray>(si.as_ref()) { Ok(x) => { arr = Some(x); 0 } Err(e) => e.code().0 }; }
                    if hr >= 0 { hr = match am.ActivateForFile(&id.h(), arr.as_ref(), PCWSTR::null()) { Ok(_) => 0, Err(e) => e.code().0 }; }
                    drop(arr);
                    drop(si);
                }
                drop(am); // before CoUninitialize
            }
        }
        logf!("open files in store app: 0x{:08x}", hr as u32);
        CoUninitialize();
    }
}

// The one of the windows crate makes an Error of the result, which can change what GetLastError says.
pub(crate) fn shellExecute(ei: &mut SHELLEXECUTEINFOW) -> (bool, u32) {
    windows_core::link!("shell32.dll" "system" fn ShellExecuteExW(info: *mut SHELLEXECUTEINFOW) -> BOOL);
    unsafe {
        let ok = ShellExecuteExW(ei).as_bool();
        (ok, if ok { 0 } else { GetLastError().0 })
    }
}

pub fn launchApp(a: &App, mon: HMONITOR, owner: Option<&App>, files: Option<&[WString]>) {
    static nextId: G<u32> = G::new(0);
    nextId.set(nextId.v().wrapping_add(1));
    let id = nextId.v();
    let app = owner.unwrap_or(a).clone();
    let from = mon;
    let rule = ruleOf(&app);
    let own = if rule.strict { moment().ruled(&Who { h: NO_WINDOW, app: app.clone().into(), exe: Default::default() }, &rule.monitor) } else { NO_MONITOR };
    let mon = if !own.0.is_null() { own } else if g_rules.v().bar != 0 { NO_MONITOR } else { mon };
    let before = appWindowsNow();
    let front = unsafe { GetForegroundWindow() };
    activateForget(); // an earlier button must not cover the new app
    let started = ticks();
    let l = Launch {
        id, app, pid: 0, proc: NO_HANDLE, exitedAt: 0, from, mon, size: rule.place, started, deadline: started + 30000,
        before, existing: NO_WINDOW, existingAt: 0, placed: false, owner: 0, front,
    };

    // Shell apps with only an app ID are opened through the Apps folder.
    let store = a.target.empty() || isStoreApp(a);
    if store {
        if let Some(files) = files {
            g_launches.get().push(l);
            momentTell();
            let (id, files) = (a.aumid.clone(), files.to_vec());
            std::thread::spawn(move || openInStoreApp(id, files));
            return;
        }
    }
    // Registered first: a fast app can show its window before ShellExecute returns.
    g_launches.get().push(l);
    momentTell();
    whichWake();
    if startIsOpen() { closeStart(); } // it would keep the new window from coming to the front
    claimInput();
    // Windows can take a while to start something, and the bars should keep moving meanwhile.
    let file = if store { w("shell:AppsFolder\\") + &a.aumid } else { a.target.clone() };
    let args = if store { WString::new() } else { a.args.clone() };
    let dir = if store { WString::new() } else { a.dir.clone() };
    let mon = Sent(mon);
    std::thread::spawn(move || unsafe {
        let mon = mon.take();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let (fileZ, argsZ, dirZ) = (file.z(), args.z(), dir.z());
        let mut ei = SHELLEXECUTEINFOW::default();
        ei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        ei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | (if !mon.0.is_null() { SEE_MASK_HMONITOR } else { 0 });
        ei.lpFile = PCWSTR(fileZ.as_ptr());
        ei.lpParameters = if args.empty() { PCWSTR::null() } else { PCWSTR(argsZ.as_ptr()) };
        ei.lpDirectory = if dir.empty() { PCWSTR::null() } else { PCWSTR(dirZ.as_ptr()) };
        ei.nShow = SW_SHOWNORMAL.0;
        ei.Anonymous.hMonitor = HANDLE(mon.0);
        let (ok, error) = shellExecute(&mut ei);
        if let Err(r) = g_became.post(g_mainWnd.v(), WM_STARTED, Started { id, error, ok, proc: ei.hProcess }) {
            if !r.proc.0.is_null() { let _ = CloseHandle(r.proc); }
        }
        CoUninitialize();
    });
}
pub fn launchStarted(wp: WPARAM) {
    let Some(mut r) = g_became.take(wp) else { return };
    let mut all = g_launches.get();
    let place = all.iter().position(|x| x.id == r.id);
    let failed = place.is_some() && !r.ok;
    if let Some(i) = place {
        logf!("launch {}: {} (error {})", all[i].app.name, if r.ok { "ok" } else { "FAILED" }, r.error);
        if failed { all.remove(i); }
        else if !r.proc.0.is_null() {
            let it = &mut all[i];
            it.pid = unsafe { GetProcessId(r.proc) };
            it.proc = r.proc;
            r.proc = NO_HANDLE;
        }
    }
    drop(all);
    if !r.proc.0.is_null() { unsafe { let _ = CloseHandle(r.proc); } }
    momentTell();
    if failed { barsRepaint(); }
}

pub fn launchSettings(page: &str, mon: HMONITOR) {
    let (mut a, mut settings) = (App::default(), App::default());
    settings.name = w("Settings");
    a.name = settings.name.clone();
    a.target = w(page);
    settings.aumid = w("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel");
    launchApp(&a, mon, Some(&settings), None);
}

// std::string's find and find_first_not_of, for the file of Task Manager
fn findIn(s: &[u8], t: &[u8], from: usize) -> usize {
    if from > s.len() || t.len() > s.len() - from { return NPOS; }
    s[from..].windows(t.len()).position(|x| x == t).map_or(NPOS, |i| i + from)
}
fn findNot(s: &[u8], set: &[u8], from: usize) -> usize { (from..s.len()).find(|&i| !set.contains(&s[i])).unwrap_or(NPOS) }
// atol
fn atol(s: &[u8]) -> i32 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || (9..=13).contains(&s[i])) { i += 1; }
    let neg = i < s.len() && s[i] == b'-';
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') { i += 1; }
    let mut v = 0i64;
    while i < s.len() && s[i].is_ascii_digit() { v = (v * 10 + (s[i] - b'0') as i64).min(1 << 40); i += 1; }
    (if neg { -v } else { v }).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

// Task Manager runs with administrator rights, so Windows does not let us move its window.
// It does remember where it was last, in a small file of its own. Correcting that place
// before it starts makes it open here. Anything unexpected in the file: leave it alone.
fn placeTaskManager(mon: HMONITOR) {
    unsafe {
        let dir = knownFolder(&FOLDERID_LocalAppData);
        if dir.empty() { return; }
        let file = dir + "\\Microsoft\\Windows\\TaskManager\\settings.json";
        let Ok(f) = CreateFileW(&file.h(), GENERIC_READ.0, FILE_SHARE_READ, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) else { return };
        let size = GetFileSize(f, None);
        let mut got = 0u32;
        let mut s = vec![0u8; if size < 1024 * 1024 { size as usize } else { 0 }];
        if !s.is_empty() { let _ = ReadFile(f, Some(&mut s[..]), Some(&mut got), None); }
        let _ = CloseHandle(f);
        let mut from = findIn(&s, b"\"FullPosition\"", 0);
        if s.is_empty() || got != size || from == NPOS { return; }
        from = findIn(&s, b"{", from);
        let to = if from == NPOS { from } else { findIn(&s, b"}", from) };
        if to == NPOS || to - from > 400 { return; }
        let mut part = s[from..to].to_vec();
        #[derive(Clone, Copy, Default)]
        struct Number { at: usize, len: usize, v: i32 }
        let number = |key: &str, n: &mut Number| -> bool {
            let mut p = findIn(&part, format!("\"{}\"", key).as_bytes(), 0);
            if p == NPOS { return false; }
            p = findIn(&part, b":", p);
            if p == NPOS { return false; }
            p = findNot(&part, b" \t\r\n", p + 1);
            if p == NPOS { return false; }
            let mut e = findNot(&part, b"-0123456789", p);
            if e == NPOS { e = part.len(); }
            *n = Number { at: p, len: e - p, v: atol(&part[p..]) };
            n.len > 0
        };
        let keys = ["Left", "Top", "Right", "Bottom"];
        let mut n = [Number::default(); 4];
        for i in 0..4 { if !number(keys[i], &mut n[i]) { return; } }
        let mut r = rc(n[0].v, n[1].v, n[2].v, n[3].v);
        let was = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        let (mut a, mut b) = (MONITORINFO::default(), MONITORINFO::default());
        if r.right.wrapping_sub(r.left) < 100 || r.bottom.wrapping_sub(r.top) < 100 || was == mon || !infoOf(was, &mut a) || !infoOf(mon, &mut b) { return; }
        r = placeOn(&r, &a.rcWork, &b.rcWork, dpiOf(was), dpiOf(mon), true);
        let v = [r.left, r.top, r.right, r.bottom];
        for _done in 0..4 { // from the back, so that earlier places stay right
            let mut last = NPOS;
            for i in 0..4 { if n[i].len != 0 && (last == NPOS || n[i].at > n[last].at) { last = i; } }
            if last == NPOS { break; } // never: all four have a length
            let end = min(n[last].at + n[last].len, part.len()); // like std::string::replace
            part.splice(n[last].at..end, v[last].to_string().into_bytes());
            n[last].len = 0;
        }
        s.splice(from..to, part);
        let tmp = &file + ".rustybar";
        let Ok(f) = CreateFileW(&tmp.h(), GENERIC_WRITE.0, FILE_SHARE_MODE(0), None, CREATE_ALWAYS, FILE_FLAGS_AND_ATTRIBUTES(0), None) else { return };
        let mut ok = WriteFile(f, Some(&s[..]), Some(&mut got), None).is_ok() && got as usize == s.len();
        let _ = CloseHandle(f);
        if !ok || MoveFileExW(&tmp.h(), &file.h(), MOVEFILE_REPLACE_EXISTING).is_err() { let _ = DeleteFileW(&tmp.h()); ok = false; }
        logf!("task manager will open here: {}", if ok { "ok" } else { "FAILED" });
    }
}
pub fn launchTaskManager(mon: HMONITOR) {
    let mut a = App::default();
    a.name = w("Task Manager");
    a.target = systemDir() + "\\Taskmgr.exe";
    let mut running = false;
    for w in g_windows.all() { running |= sameApp(&a, &w.app); }
    if !running && g_rules.v().bar == 0 { placeTaskManager(mon); }
    launchApp(&a, mon, None, None);
}

// Gives a window one of appPlaces() on that monitor.
fn sized(h: HWND, mon: HMONITOR, how: i32) {
    unsafe {
        let (mut r, mut seen) = (RECT::default(), RECT::default());
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let mut mi = MONITORINFO::default();
        if how == 0 || !infoOf(mon, &mut mi) || GetWindowRect(h, &mut r).is_err() || IsIconic(h).as_bool() || IsHungAppWindow(h).as_bool() { return; }
        if how == 2 && style & WS_MAXIMIZEBOX.0 != 0 { if !IsZoomed(h).as_bool() { let _ = ShowWindow(h, SW_MAXIMIZE); } return; }
        if IsZoomed(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); let _ = GetWindowRect(h, &mut r); }
        let (mut to, mut edge) = (mi.rcWork, RECT::default());
        let stretched = GetDpiForWindow(h) != dpiOf(mon); // an app without scaling of its own
        let (w, tall) = (to.right - to.left, to.bottom - to.top);
        if how == 3 { to.right = to.left + w / 2; }
        if how == 4 { to.left += w / 2; }
        if how == 5 { to.bottom = to.top + tall / 2; }
        if how == 6 { to.top += tall / 2; }
        if how > 1 && style & WS_THICKFRAME.0 != 0 { // its frame has invisible edges, which may lie outside
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32).is_ok() && seen.right > seen.left {
                edge = rc(seen.left - r.left, seen.top - r.top, r.right - seen.right, r.bottom - seen.bottom);
            }
            let most = 16 * dpiOf(mon) as i32 / 96; // more than that: the window is just being scaled for another monitor
            for e in [edge.left, edge.top, edge.right, edge.bottom] { if e < 0 || e > most { edge = RECT::default(); break; } }
            if stretched { // Windows goes by the monitor of its corner, so that must not be on another one
                let other = |x: i32, y: i32| -> bool { let m = MonitorFromPoint(pt(x, y), MONITOR_DEFAULTTONULL); !m.0.is_null() && m != mon };
                if other(to.left - edge.left, to.top) { edge.left = 0; }
                if other(to.left, to.top - edge.top) { edge.top = 0; }
            }
            to = rc(to.left - edge.left, to.top - edge.top, to.right + edge.right, to.bottom + edge.bottom);
        } else { // in the middle of that part, not larger than it
            let may = style & WS_THICKFRAME.0 != 0;
            let (mut x, mut y) = (r.right - r.left, r.bottom - r.top);
            if may { x = min(x, to.right - to.left); y = min(y, to.bottom - to.top); }
            let (left, top) = (max(to.left, to.left + (to.right - to.left - x) / 2), max(to.top, to.top + (to.bottom - to.top - y) / 2));
            to = rc(left, top, left + x, top + y);
        }
        let near_ = |a: i32, b: i32| (a - b).abs() <= 2;
        if near_(r.left, to.left) && near_(r.top, to.top) && near_(r.right, to.right) && near_(r.bottom, to.bottom) { return; }
        // For a window that Windows stretches it gets place and size wrong when both come at once.
        let f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let _ = SetWindowPos(h, None, to.left, to.top, to.right - to.left, to.bottom - to.top, if stretched { f | SWP_NOSIZE } else { f });
        if stretched { let _ = SetWindowPos(h, None, 0, 0, to.right - to.left, to.bottom - to.top, f | SWP_NOMOVE); }
    }
}

/// How long a window is held on its monitor while its program starts; 2: not at all
pub fn holdTime(insist: i32) -> u64 { match insist { 1 => 10000, 2 => 0, _ => 2500 } }
fn holdsFor() -> u64 { if g_rules.v().insist != 0 { 10000 } else { 2500 } }
/// Whether this window has to wait because its program does not answer. needed: something is to be done with it now.
fn heldUp(k: usize, h: HWND, o: Hold, needed: bool, now: u64) -> bool {
    if !needed && !o.patience.waits() { return false; }
    if !o.patience.mayAsk(now) { return true; }
    let answers = listens(h, 50);
    if let Some(o) = g_holds.get().get_mut(&k) {
        if answers && o.patience.waits() { o.until = now + holdsFor(); } // only now it can jump back
        o.patience.heard(answers, now);
    }
    !answers
}
// mon: null, it stays where it is. how: one of appPlaces(), 0 for what counts for all apps, -1 to leave its size alone.
fn place(h: HWND, mut mon: HMONITOR, why: &str, mut how: i32) {
    if mon.0.is_null() && how == 0 { return; }
    if how == 0 && g_rules.v().size != 0 { how = g_rules.v().size; } // both begin with the middle and the whole monitor
    how = max(how, 0);
    if mon.0.is_null() { logf!("place {} ({})", baseName(&appOf(h).target), why); }
    else { logf!("place {} on the {} ({}{})", baseName(&appOf(h).target), monitorLabel(mon, true), why, if monitorOf(h) == mon { ", is there" } else { "" }); }
    // A window without a title bar that fills its monitor is most likely a game. Leave it.
    let mut mi = MONITORINFO::default();
    let mut r = RECT::default();
    let most = unsafe { IsZoomed(h) }.as_bool();
    let mut patience = Patience::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
        infoOf(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        if covers(h) { return; }
        // Its monitor at once, whatever its program is doing. The rest comes in launchTick: many show their window and go on loading.
        let moves = !mon.0.is_null() && moveAtOnce(h, mon).is_some();
        if moves { patience.heard(false, ticks()); }
        else if (how != 0 || (!mon.0.is_null() && monitorOf(h) != mon)) && !listens(h, 100) { patience.heard(false, ticks()); logf!("it does not answer yet"); }
        if mon.0.is_null() { mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST); }
        else if !patience.waits() { moveToMonitor(h, mon); }
    }
    if !patience.waits() { sized(h, mon, how); }
    let now = ticks();
    let insist = g_rules.v().insist;
    if insist != 2 || patience.waits() { g_holds.get().insert(key(h), Hold { mon, patience, until: now + holdsFor(), how, again: if how != 0 { 4 } else { 0 }, at: now + 150, most: if most { 3 } else { 0 }, late: 0 }); }
}

// The monitor that a rule means, for a window of this app. Null: none, or it is not there now.
fn withMouse() -> HMONITOR {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
    }
}
fn mainMonitor() -> HMONITOR { unsafe { MonitorFromPoint(pt(0, 0), MONITOR_DEFAULTTOPRIMARY) } }
// What a folder window opens, such as the window that asks where to extract a zip, the properties of a file or a copy in
// progress. Windows puts these on the main monitor or where the last one was; they belong beside their folder.
static g_folderAt: G<u64> = G::new(0); // when the last new folder window came
fn isFolder(h: HWND) -> bool { let c = className(h); c == "CabinetWClass" || c == "ExploreWClass" }
fn isExplorers(exe: &WString) -> bool { // Explorer has some of its windows shown by these two
    let e = lower(baseName(exe));
    e == "explorer.exe" || e == "rundll32.exe" || e == "dllhost.exe"
}
pub fn hasTitleBar(h: HWND) -> bool { unsafe { GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 } }
/// A window with a title bar that has no button of its own, because it belongs to another window
pub fn isDialog(h: HWND) -> bool {
    unsafe {
        !GetWindow(h, GW_OWNER).unwrap_or_default().0.is_null() && hasTitleBar(h) &&
            GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
    }
}
/// The window at the end of the row: a dialog can belong to another one. Itself, if it belongs to none. GA_ROOTOWNER passes over windows that are no pop-ups.
fn ownerOf(mut h: HWND) -> HWND {
    for _ in 0..16 { match unsafe { GetWindow(h, GW_OWNER) } { Ok(o) if !o.0.is_null() => h = o, _ => break } }
    h
}
/// The picture that a program shows while it starts: without a title bar and a button of its own, in the middle of the monitor. Other programs show
/// small windows of that kind as well, but in places that somebody chose.
pub fn isSplash(h: HWND) -> bool {
    let (mut r, mut mi) = (RECT::default(), MONITORINFO::default());
    unsafe {
        let (style, ex) = (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let owner = GetWindow(h, GW_OWNER).unwrap_or_default();
        if style & WS_CHILD.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0 || ex & (WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0 || (!owner.0.is_null() && IsWindowVisible(owner).as_bool()) { return false; }
        if pidOf(h) == GetCurrentProcessId() { return false; } // ours lie where they belong: that for Alt + Tab, soon after the start
        if GetWindowRect(h, &mut r).is_err() || !infoOf(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) { return false; }
    }
    let middle = |m: &RECT| ((r.left + r.right) - (m.left + m.right)).abs() * 12 <= m.right - m.left && ((r.top + r.bottom) - (m.top + m.bottom)).abs() * 12 <= m.bottom - m.top;
    r.right - r.left >= 200 && r.bottom - r.top >= 100 && !sameRect(&r, &mi.rcMonitor) && (middle(&mi.rcMonitor) || middle(&mi.rcWork)) && ticks() <= startOf(pidOf(h)) + 15000
}
fn dialogShown(h: HWND) {
    if !unsafe { IsWindowVisible(h) }.as_bool() || isCloaked(h) || !isDialog(h) { return; }
    let p = moment();
    if !g_known.get().insert(key(h)) || !g_knowing.v() { return; }
    let new = Who::of(h);
    let m = doorSays(h).map_or_else(|| p.dialogHome(&new), |o| o.mon);
    if isExplorers(new.exe()) { logf!("{} shows a dialog, {}", new.exe(), className(h)); }
    if !m.0.is_null() && monitorOf(h) != m { place(h, m, "opened from a folder", -1); }
}

// ---- where a new window belongs ------------------------------------------------
pub fn pidOf(h: HWND) -> u32 { let mut pid = 0u32; unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); } pid }
/// A new window and its app. All about an app takes a while to find out, its program is known at once.
pub struct Who { h: HWND, app: std::cell::OnceCell<App>, exe: std::cell::OnceCell<WString> }
impl Who {
    pub fn of(h: HWND) -> Who { Who { h, app: Default::default(), exe: Default::default() } }
    fn app(&self) -> &App { self.app.get_or_init(|| appOf(self.h)) }
    /// Without its folder, in small letters
    fn exe(&self) -> &WString { self.exe.get_or_init(|| lower(baseName(&self.app.get().map_or_else(|| exeOf(self.h), |a| a.target.clone())))) }
}
impl Moment {
    /// The button is down, and not just since it opened something: a window that comes now may be a tab that is being pulled out of another
    fn pulling(&self) -> bool {
        if !held(VK_LBUTTON) { return false; }
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        !self.asked.iconPress.is_some_and(|a| (a.x - p.x).abs() <= 10 && (a.y - p.y).abs() <= 10)
    }
    /// Many apps stay loaded when their window is closed and show the same one again. It was not there when the icon was used, so it counts as new.
    pub fn cameBack(&self, h: HWND) -> bool {
        let k = key(h);
        self.known.contains(&k) && ((ticks() <= self.asked.icon.to && !self.asked.iconBefore.contains(&k)) || self.fromTray(h))
    }
    /// Whether the program of the icon beside the clock that was used shows this. Large programs have several, which start each other.
    fn fromTray(&self, h: HWND) -> bool {
        let t = self.asked.tray;
        if ticks() > t.until || self.asked.trayBefore.contains(&key(h)) { return false; }
        let pid = pidOf(h);
        startedBy(pid, t.pid) || startedBy(t.pid, pid)
    }
    /// Whether another key than Enter can be the reason that this window came
    pub fn byKey(&self, home: &Home) -> bool { self.rules.other == 0 && (home.mon.0.is_null() || home.why == "opened by itself") }
    pub fn insists(&self) -> i32 { self.rules.insist }
    /// With what has happened since: the bars can be busy
    pub fn fresher(&self, new: HWND) -> Moment {
        let mut p = Moment { asked: askedNow(), ..self.clone() };
        let f = unsafe { GetForegroundWindow() };
        if f != new && f != p.fronts[0] && isAppWindow(f, false) { p.fronts = [f, p.fronts[0]]; }
        p
    }
    /// Whether a window that comes now is new to us. Before the first look around none is.
    pub fn isNew(&self, h: HWND) -> bool { self.knowing && (!self.known.contains(&key(h)) || self.cameBack(h)) }
    /// Whether a new window was opened from an icon
    fn fromIcon(&self, h: HWND) -> bool {
        let (now, i) = (ticks(), self.asked.icon);
        if i.mon.0.is_null() || now > i.from + 60000 { return false; }
        let pid = pidOf(h);
        if i.pid != 0 && (pid == i.pid || startedBy(pid, i.pid)) { return now < i.until; }
        let born = startOf(pid);
        let started = born + 700 >= i.from && born <= i.to; // a press can be noticed half a second late
        started || (now <= i.to && !self.pulling())
    }
    fn withOthers(&self, new: &Who) -> HMONITOR { // where its window is that was used last
        let mut m = NO_MONITOR;
        let mut last = 0u64;
        for (w, app, used) in self.windows.0.iter() {
            if *w != new.h && unsafe { IsWindow(Some(*w)).as_bool() } && (m.0.is_null() || *used > last) && sameApp(new.app(), app) { m = monitorOf(*w); last = *used; }
        }
        m
    }
    fn ruled(&self, w: &Who, monitor: &WString) -> HMONITOR {
        if *monitor == "main" { return mainMonitor(); }
        if *monitor == "mouse" { return withMouse(); }
        if *monitor == "last" { monitorNamed(&choiceOf(&self.last, w.app())) } else { monitorNamed(monitor) }
    }
    fn byItself(&self, new: &Who) -> HMONITOR { // a window that nobody opened from a bar, Start or the desktop
        match self.rules.other {
            1 => return withMouse(),
            2 => {
                for f in self.fronts { unsafe { if !f.0.is_null() && f != new.h && IsWindow(Some(f)).as_bool() && !IsIconic(f).as_bool() { return MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST); } } }
                return withMouse();
            }
            3 => return mainMonitor(),
            4 => return self.withOthers(new),
            5 => return self.ruled(new, &w("last")),
            6 => return self.besideFolder(new),
            _ => {}
        }
        let beside = self.besideFolder(new);
        if !beside.0.is_null() { beside } else { self.askedFrom(new) }
    }
    /// The monitor on which the person clicked or pressed something to get this window. Null: it came by itself, like those of programs that
    /// start with Windows or of one that has news.
    fn askedFrom(&self, new: &Who) -> HMONITOR {
        let h = new.h;
        // Such as a small video that stays in front of everything: somebody chose its place. Questions can stay in front as well.
        let (style, ex) = unsafe { (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) };
        if ex & WS_EX_TOPMOST.0 != 0 && style & WS_THICKFRAME.0 != 0 && className(h) != "#32770" { return NO_MONITOR; }
        if isFolder(h) && isExplorers(new.exe()) && self.fronts.iter().any(|&f| f != h && isFolder(f)) && ticks() < self.folderAt + 10000 { return NO_MONITOR; } // brought back, as in besideFolder
        let born = startOf(pidOf(h));
        let young = self.asked.acts.iter().rev().find(|x| x.at <= born + 700 && born <= x.at + 3000); // it is noticed up to half a second late
        young.or(self.asked.acts.last().filter(|x| ticks() <= x.at + 3000)).map_or(NO_MONITOR, |x| x.mon)
    }
    fn besideFolder(&self, new: &Who) -> HMONITOR {
        if !isExplorers(new.exe()) { return NO_MONITOR; }
        let h = new.h;
        unsafe {
            let owner = ownerOf(h);
            let from = if owner != h && IsWindowVisible(owner).as_bool() { Some(owner) }
                else { // Alt+Tab, the task view and the like are Explorer's too, without a title bar
                    self.fronts.into_iter().find(|&f| !f.0.is_null() && f != h && IsWindow(Some(f)).as_bool() && IsWindowVisible(f).as_bool() && (hasTitleBar(f) || !isExplorers(&exeOf(f))))
                };
            let Some(f) = from else { return NO_MONITOR };
            let front = className(GetForegroundWindow());
            if owner == h && (front == "Progman" || front == "WorkerW") { return NO_MONITOR; } // the desktop is in use, not a folder
            if IsIconic(f).as_bool() || !isExplorers(&exeOf(f)) { return NO_MONITOR; }
            // Several folders one after the other: Explorer brings back those that were open when Windows ended, each to its place.
            if isFolder(h) && isFolder(f) && ticks() < self.folderAt + 10000 { return NO_MONITOR; }
            MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST)
        }
    }
    /// Where a dialog belongs: beside its folder, to the desktop's icon, to the window that it belongs to
    fn dialogHome(&self, new: &Who) -> HMONITOR {
        let h = new.h;
        if self.pulling() { return NO_MONITOR; }
        if isExplorers(new.exe()) {
            if self.asked.fromDesktop && self.startOpen() { return self.homeOf(new, false).mon; }
            let m = self.besideFolder(new);
            if !m.0.is_null() { return m; }
        }
        if self.rules.other != 0 && self.rules.other != 2 { return NO_MONITOR; }
        let asks = className(h) == "#32770" || unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & WS_THICKFRAME.0 == 0;
        let owner = ownerOf(h);
        if owner == h { return NO_MONITOR; }
        let there = isAppWindow(owner, false) && !unsafe { IsIconic(owner) }.as_bool();
        // Others can have been put somewhere else on purpose, and come back there with their program. Those that a click in it opens belong beside it.
        let called = there && self.known.contains(&key(owner)) && self.asked.acts.last().is_some_and(|x| ticks() <= x.at + 3000 && x.mon == monitorOf(owner));
        if !asks && !called { return NO_MONITOR; }
        if there { return monitorOf(owner); }
        self.byItself(new)
    }
    fn startOpen(&self) -> bool { !self.asked.start.0.is_null() && ticks() < self.asked.startUntil }
    /// Which of the started apps this window belongs to
    fn launchOf(&self, new: &Who) -> Option<&Waiting> {
        let h = new.h;
        let (now, pid) = (ticks(), pidOf(h));
        // Once it is here, another copy of the same app that somebody else starts is not ours.
        self.waiting.0.iter().rev().filter(|l| now <= l.deadline && !l.before.contains(&key(h)))
            .find(|l| (if l.owner != 0 { pid == l.owner || startedBy(pid, l.owner) } else { sameApp(&l.app, new.app()) }) || startedBy(pid, l.pid))
    }
    /// Where a window belongs that was not started from a bar, why, and the size its app always gets
    fn homeOf(&self, new: &Who, isNew: bool) -> Home {
        let h = new.h;
        let fresh = isNew && !self.pulling();
        let chosen = if self.homes.is_empty() { AppRule::default() } else { ruleFrom(&choiceOf(&self.homes, new.app())) };
        let rule = if fresh { chosen.clone() } else { AppRule::default() };
        let home = if fresh { self.ruled(new, &rule.monitor) } else { NO_MONITOR };
        let to = |mon: HMONITOR, why: &'static str, size: i32| Home { mon, why, size, launch: None };
        if !home.0.is_null() { return to(home, "always opens there", rule.place); }
        if self.startOpen() && !self.asked.startBefore.contains(&key(h)) {
            let how = if self.asked.fromDesktop { self.rules.desktop + (self.rules.desktop > 0) as i32 } else { self.rules.start }; // the desktop has no "with the mouse"
            let m = match how { 0 => self.asked.start, 1 => withMouse(), 2 => mainMonitor(), _ => NO_MONITOR };
            return to(m, if self.asked.fromDesktop { "opened from the desktop" } else { "started from Start" }, rule.place);
        }
        if isNew && self.fromTray(h) { return to(if self.rules.bar == 0 { self.asked.tray.mon } else { NO_MONITOR }, "opened from its icon beside the clock", chosen.place); }
        if isNew && self.fromIcon(h) {
            let m = match self.rules.desktop { 0 => self.asked.icon.mon, 1 => mainMonitor(), _ => NO_MONITOR };
            return to(m, if !self.asked.icon.folder.0.is_null() { "opened from a folder" } else { "opened from the desktop" }, chosen.place);
        }
        if !fresh { return to(NO_MONITOR, "", rule.place); }
        let m = self.byItself(new);
        to(m, if !m.0.is_null() { "opened by itself" } else { "has a place of its own" }, rule.place)
    }
    /// The windows of an app that can show what is opened, the one used last first and minimized ones at the end. Not its small windows, such as a video
    /// that stays in front of everything, nor the private ones of Firefox, which have an ID of their own: it shows no file in them.
    pub fn windowsOf(&self, app: &App) -> Vec<HWND> {
        let mut v: Vec<HWND> = self.windows.0.iter().filter(|w| sameApp(app, &w.1) && canShow(w.0) && lower(&w.1.aumid).find("private", 0) == NPOS).map(|w| w.0).collect();
        if v.len() < 2 { return v; }
        let order = inOrder();
        v.sort_by_key(|&h| (unsafe { IsIconic(h) }.as_bool(), order.iter().position(|&o| o == h)));
        v
    }
    /// Whether that program was started by the one of the window: many have several that belong together
    pub fn isPartOf(&self, pid: u32, h: HWND) -> bool { startedBy(pid, pidOf(h)) }
    /// Where something belongs that an app is about to show in one of its windows. A new window would come there.
    /// pid: the copy that hands it over
    pub fn homeOfFile(&self, app: App, pid: u32) -> HMONITOR {
        let ours = parentOf(pid) == unsafe { GetCurrentProcessId() }; // started a moment ago, and Windows has not said yet which one it is
        if let Some(l) = self.waiting.0.iter().rev().find(|l| startedBy(pid, l.pid) || (ours && l.pid == 0 && sameApp(&l.app, &app))) { return l.mon; }
        self.homeOf(&Who { h: NO_WINDOW, app: app.into(), exe: Default::default() }, true).mon
    }
    /// The same for every window that has just come: one of an app from a bar, a dialog, or any other
    pub fn home(&self, new: &Who) -> Home {
        let h = new.h;
        if !wouldBeAppWindow(h, false) {
            let mon = if isDialog(h) { self.dialogHome(new) } else if !isSplash(h) { NO_MONITOR } else { self.launchOf(new).map_or_else(|| self.homeOf(new, self.isNew(h)).mon, |l| l.mon) };
            return Home { mon, why: "opened from a folder", size: -1, launch: None };
        }
        if let Some(l) = self.launchOf(new) { return Home { mon: l.mon, why: "started from taskbar", size: l.size, launch: Some(l.id) }; }
        self.homeOf(new, self.isNew(h))
    }
}

pub fn launchOnShown(h: HWND) { if shown(h) { momentTell(); } }
/// false: nothing has changed
fn shown(h: HWND) -> bool {
    let now = ticks();
    let there = g_known.get().contains(&key(h));
    if there && g_holds.get().contains_key(&key(h)) && !moment().cameBack(h) { return false; }
    if !isAppWindow(h, false) { dialogShown(h); return true; }
    if !there { lookAgain(h); }
    let p = moment(); // as it is before this window counts as one that was there
    let new = p.isNew(h);
    g_iconBefore.change(|s| s.insert(key(h)));
    g_trayBefore.change(|s| s.insert(key(h)));
    let first = g_known.get().insert(key(h)) && g_knowing.v();
    if !new && g_launches.get().is_empty() && !p.startOpen() { return true; }
    let a = appOf(h);
    // The door was there first, and the window has its place already. What it decided counts: now it can look different, with the window in front.
    let home = doorSays(h).unwrap_or_else(|| p.home(&Who { h, app: a.clone().into(), exe: Default::default() }));
    if let Some(id) = home.launch {
        let pid = pidOf(h);
        let mut all = g_launches.get();
        let Some(l) = all.iter_mut().find(|l| l.id == id) else { return true };
        l.placed = true;
        if l.owner == 0 { l.owner = pid; }
        // Stay alert a little longer for a main window that follows a splash screen.
        l.deadline = min(l.deadline, now + 6000);
        l.before.insert(key(h));
        let (m, size) = (l.mon, l.size);
        let (front, fg) = (l.front, unsafe { GetForegroundWindow() });
        drop(all); // moving a window can start anything
        place(h, m, home.why, size);
        // Over a full-screen game the new window can end up behind it.
        if !fg.0.is_null() && fg != h && (fg == front || isStartHost(fg)) && isAppWindow(h, true) { activateWindow(h); }
        return true;
    }
    let opened = new && p.fromIcon(h);
    if p.startOpen() && !p.asked.startBefore.contains(&key(h)) { g_startMon.set(NO_MONITOR); }
    if first && isFolder(h) { g_folderAt.set(now); }
    else if first && isExplorers(&a.target) { logf!("{} shows a window, {}", baseName(&a.target), className(h)); }
    if !home.mon.0.is_null() || home.size != 0 { place(h, home.mon, home.why, home.size); }
    else if first { logf!("{} stays on the {}", baseName(&a.target), monitorLabel(monitorOf(h), true)); }
    if opened { iconOpened(h, &a); }
    true
}

// A file on the desktop can open in a window that is already there, such as a PDF in the browser.
// That window comes to the front and is brought to the monitor of the file, unless it seems that
// the person went to it: with the mouse, Alt+Tab or the Windows key.
fn openedFromDesktop(h: HWND) -> bool {
    if !g_fromDesktop.v() || g_startMon.v().0.is_null() || ticks() > g_startUntil.v() || !g_startBefore.change(|s| s.contains(&key(h))) || monitorOf(h) == g_startMon.v() || !isAppWindow(h, false) { return false; }
    for k in [VK_MENU, VK_LWIN, VK_RWIN] { if held(k) { return false; } }
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        if GetAncestor(WindowFromPoint(p), GA_ROOT) == h { return false; }
        let view = FindWindowExW(Some(g_desktop.v()), None, windows::core::w!("SHELLDLL_DefView"), None).unwrap_or(NO_WINDOW);
        let list = if !view.0.is_null() { FindWindowExW(Some(view), None, windows::core::w!("SysListView32"), None).unwrap_or(NO_WINDOW) } else { NO_WINDOW };
        let mut selected = 1usize; // a click beside the icons selects none
        if !list.0.is_null() { SendMessageTimeoutW(list, LVM_GETSELECTEDCOUNT, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, Some(&mut selected)); }
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        selected > 0 && g_rules.v().desktop != 2 && GetMonitorInfoW(g_startMon.v(), &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() && g_designs.get().of(&stableId(&WString::upTo0(&mi.szDevice))).bring != 0
    }
}

fn frontIs(h: HWND) { if h != g_fronts.v()[0] && isAppWindow(h, false) { let mut f = g_fronts.get(); f[1] = f[0]; f[0] = h; } }
pub fn launchOnForeground(h: HWND) {
    let now = ticks();
    frontIs(h);
    iconBrings(h);
    if isStartHost(h) {
        if now < g_startIgnored.v() { return; }
        g_startMon.set(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) });
        g_startUntil.set(now + 120000);
        g_startBefore.set(appWindowsNow());
        g_fromDesktop.set(false);
    } else if !g_startMon.v().0.is_null() && now < g_startUntil.v() && g_startUntil.v() - now > 8000 &&
              (held(VK_LBUTTON) | held(VK_ESCAPE)) {
        // Escape, or a click beside Start, closes it while the key or button goes down. An app
        // is started when it comes up.
        g_startMon.set(NO_MONITOR);
    } else if !g_startMon.v().0.is_null() {
        g_startUntil.set(min(g_startUntil.v(), now + 8000));
    }
    // appOf may call other programs, and what comes meanwhile may change the list
    let asked: Vec<_> = g_launches.get().iter().filter(|l| !l.placed && l.existing.0.is_null() && now < l.started + 5000 && l.before.contains(&key(h))).map(|l| (l.id, l.app.clone())).collect();
    for (id, app) in &asked { if sameApp(app, &appOf(h)) { isThere(*id, h, now); } }
    momentTell();
}

fn isThere(id: u32, h: HWND, now: u64) { // what was started then had a window already
    if let Some(l) = g_launches.get().iter_mut().find(|l| l.id == id) {
        l.existing = h;
        l.existingAt = now;
    }
}
// Start and its search say that they are in front while they are still invisible and on the monitor where they were open last.
// Windows brings them over just before it shows them, so only then it is known where they are.
pub fn launchStartShown(h: HWND) {
    if g_startMon.v().0.is_null() || g_fromDesktop.v() || ticks() > g_startUntil.v() || !isStartHost(h) { return; }
    g_startMon.set(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) });
    momentTell();
}
pub fn launchStartOpens() { g_startIgnored.set(0); }
pub fn launchStartClosed() {
    g_startMon.set(NO_MONITOR);
    g_startIgnored.set(ticks() + 1500);
    momentTell();
}

/// A quick program can show its window before the next look at the mouse
fn lookAgain(new: HWND) {
    launchDesktopTick();
    wasNotThere(new);
}
/// The same for the thread at the door
/// The door looks, with what the bars know
pub fn lookFor(keys: bool) {
    let Some(p) = momentLast() else { return };
    let open = || p.windows.0.iter().filter(|w| unsafe { IsWindowVisible(w.0) }.as_bool()).map(|w| key(w.0)).collect(); // the bars list only those that can be seen, and this is quick
    lookAround(p.fronts, &|h| p.known.contains(&key(h)), &open, keys);
}
/// A full screen with nothing around it
pub fn isGame(f: HWND) -> bool { !hasTitleBar(f) && fills(f) && isAppWindow(f, false) }
/// A window that has just come was not there when something was clicked, even if the bars have noticed that only now
pub fn wasNotThere(new: HWND) {
    g_startBefore.change(|s| s.remove(&key(new)));
    g_iconBefore.change(|s| s.remove(&key(new)));
}
/// The keys that can open something, besides Enter. One that was down before does not count again: some stay down for as long as a game is played.
fn keyPressed(down: &mut BTreeSet<u16>) -> bool {
    let mut any = false;
    for k in [VK_SPACE, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_APPS, VK_DELETE, VK_ESCAPE].into_iter().map(|k| k.0).chain(VK_F1.0..=VK_F12.0) {
        let s = unsafe { GetAsyncKeyState(k as i32) };
        any |= s != 0 && !down.contains(&k);
        if s < 0 { down.insert(k); } else { down.remove(&k); }
    }
    any
}
/// Remembers where the person did something last. A key has no place: it is meant for the window in front.
fn acted(press: bool, f: HWND) {
    if isGame(f) && (!press || withMouse() == monitorOf(f)) { return; } // a game: what comes meanwhile comes by itself
    let a = Act { at: ticks(), mouse: press, mon: if press || !isAppWindow(f, false) { withMouse() } else { monitorOf(f) } };
    g_acts.change(|all| {
        if all.len() >= 24 { all.remove(0); }
        all.push(a);
    });
    whichWake();
}
/// What a look at the mouse and the keyboard keeps for the next one: whether a button and Enter were down, when the desktop was pressed, the other keys
/// from: where the button went down; drags: it was moved since
struct Look { was: bool, entered: bool, last: u64, down: BTreeSet<u16>, from: (i32, i32), drags: bool }
static g_look: std::sync::Mutex<Look> = std::sync::Mutex::new(Look { was: false, entered: false, last: 0, down: BTreeSet::new(), from: (0, 0), drags: false });
static g_presses: Shared<(u64, bool)> = Shared::new((0, false)); // how many there were, and whether the last one was with the left button
/// Apps opened from an icon or the menu of the desktop, or from a folder, belong to that monitor too. There is no event for a click there, so this
/// looks at the mouse buttons and at what is under the pointer. The bars do it a few times a second, and the door when a window has come: whoever is
/// first sees a press, and both know of it then. fronts: what was in front as far as is known; known: whether that window was
/// there before; open: the windows that can be seen; keys: also at those besides Enter. To ask for thirty of them takes two milliseconds while a program
/// starts, and only few windows are due to one.
fn lookAround(fronts: [HWND; 2], known: &dyn Fn(HWND) -> bool, open: &dyn Fn() -> BTreeSet<usize>, keys: bool) {
    // The other thread may be looking just now, and what it sees counts here as well. A call to Windows below can also lead here again.
    static by: AtomicU32 = AtomicU32::new(0);
    let (me, since) = (unsafe { GetCurrentThreadId() }, std::time::Instant::now());
    let mut look = loop {
        match g_look.try_lock() {
            Ok(l) => break l,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(_) if by.load(Relaxed) == me || since.elapsed().as_millis() >= 20 => return,
            Err(_) => std::thread::yield_now(),
        }
    };
    by.store(me, Relaxed);
    // The lowest bit: pressed and let go again since the last look.
    let (left, right) = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16, GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16) };
    let down = (left | right) & 0x8000 != 0;
    let press = !look.was && (down || (left | right) & 1 != 0);
    if look.was || press {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        if press { (look.from, look.drags) = ((p.x, p.y), false); }
        // What is dragged opens where it is dropped, as a tab that is pulled out of its window, and no longer in the folder that it comes from.
        if !look.drags && ((p.x - look.from.0).abs() > 10 || (p.y - look.from.1).abs() > 10) { look.drags = true; iconLeft(); }
        if look.drags { whichWake(); g_acts.change(|all| if let Some(a) = all.last_mut().filter(|a| a.mouse) { (a.at, a.mon) = (ticks(), withMouse()); }); }
    }
    look.was = down;
    let key_ = unsafe { GetAsyncKeyState(VK_RETURN.0 as i32) } as u16;
    let enter = key_ != 0 && !look.entered;
    look.entered = key_ & 0x8000 != 0;
    // What a key has opened can be in front already.
    let fg = unsafe { GetForegroundWindow() };
    let front = [fg, fronts[0], fronts[1]].into_iter().find(|&f| known(f)).unwrap_or(fg);
    if (keys && keyPressed(&mut look.down)) || press || enter { acted(press, front); }
    if enter && isFolder(front) { iconUsed(monitorOf(front), front, open); }
    if keys && [VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held) { iconLeft(); g_fromDesktop.set(false); } // to another window by keyboard
    if down || press || (keys && [VK_MENU, VK_LWIN, VK_RWIN, VK_CONTROL, VK_SHIFT, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2].into_iter().any(held)) { g_hand.set(ticks()); }
    if press || down || (keys && (held(VK_LWIN) || held(VK_RWIN))) { g_pressed.set(ticks()); }
    if g_startMon.v().0.is_null() { g_fromDesktop.set(false); }
    if !press { return; }
    let mut p = POINT::default();
    let mut h;
    unsafe {
        let _ = GetCursorPos(&mut p);
        h = WindowFromPoint(p);
        if !h.0.is_null() { h = GetAncestor(h, GA_ROOT); }
    }
    let c = className(h);
    let now = ticks();
    g_presses.change(|n| *n = (n.0 + 1, left != 0));
    g_iconPress.set(None);
    let known = known(h); // one that came just now was not there to be clicked
    let iconPressed = |mon: HMONITOR, folder: HWND| { iconUsed(mon, folder, open); g_iconPress.set(Some(p)); };
    if isFolder(h) {
        let mut r = RECT::default();
        let m = monitorOf(h);
        unsafe { let _ = GetWindowRect(h, &mut r); }
        // Its tabs and the buttons that close and minimize it open nothing.
        if known && p.y < r.top + 36 * dpiOf(m) as i32 / 96 { iconLeft(); }
        else if known { iconPressed(m, h); }
    }
    else if c == "Progman" || c == "WorkerW" { iconPressed(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) }, NO_WINDOW); }
    else if !g_icon.v().folder.0.is_null() && !hasTitleBar(h) && !c.isAt(0, 6, "Shell_") && isExplorers(&exeOf(h)) { iconPressed(g_icon.v().mon, g_icon.v().folder); } // the menu of the folder
    else if !g_icon.v().mon.0.is_null() && lower(baseName(&exeOf(h))) == "openwith.exe" { iconPressed(g_icon.v().mon, g_icon.v().folder); } // which app shall open it
    else if known || isAppWindow(h, false) || c.isAt(0, 9, "RustyBar.") || c.isAt(0, 6, "Shell_") { iconLeft(); }
    if c == "Progman" || c == "WorkerW" {
        if !g_fromDesktop.v() || now.wrapping_sub(look.last) > unsafe { GetDoubleClickTime() } as u64 { g_startBefore.set(open()); }
        g_desktop.set(h);
        g_startMon.set(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) });
        g_fromDesktop.set(true);
    } else if !g_fromDesktop.v() { return; }
    else if isAppWindow(h, false) || c.isAt(0, 9, "RustyBar.") { g_startMon.set(NO_MONITOR); g_fromDesktop.set(false); return; }
    // Anything else is the desktop's own menu.
    g_startUntil.set(now + 6000);
    look.last = now;
}
pub fn launchDesktopTick() {
    static seen: G<u64> = G::new(0);
    static front: G<HWND> = G::new(NO_WINDOW);
    lookAround(g_fronts.v(), &|h| g_known.get().contains(&key(h)), &appWindowsNow, true);
    let (n, left) = g_presses.v();
    let fg = unsafe { GetForegroundWindow() };
    let other = fg != front.v();
    front.set(fg);
    if n != seen.v() {
        seen.set(n);
        if left { barsCovered(true); }
        return;
    }
    iconBrings(fg);
    if !other || !openedFromDesktop(fg) { return; }
    let m = if g_rules.v().desktop == 1 { mainMonitor() } else { g_startMon.v() };
    g_startMon.set(NO_MONITOR);
    if !oneMoreOn(fg, m) { place(fg, m, "shows something from the desktop", -1); }
}

pub fn fills(h: HWND) -> bool { // the whole monitor, as a full screen does
    let (mut r, mut mi) = (RECT::default(), MONITORINFO::default());
    unsafe { GetWindowRect(h, &mut r).is_ok() && infoOf(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) && sameRect(&r, &mi.rcMonitor) }
}
/// Without a title bar over a whole monitor or more: a game, a slide show, the picture on which one marks a part of the screen. Its place was chosen on purpose.
pub fn covers(h: HWND) -> bool {
    let (mut r, mut mi) = (RECT::default(), MONITORINFO::default());
    !hasTitleBar(h) && unsafe { GetWindowRect(h, &mut r).is_ok() && infoOf(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) } && surrounds(&r, &mi.rcMonitor)
}
/// Whether all of b is in a
pub fn surrounds(a: &RECT, b: &RECT) -> bool { a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom }
pub fn launchWaits(a: &App, mon: HMONITOR) -> bool { // it was started from that monitor and has not shown a window yet
    let now = ticks();
    for l in g_launches.get().iter() {
        if l.from == mon && !l.placed && l.existing.0.is_null() && now.wrapping_sub(l.started) < 12000 && !(l.exitedAt != 0 && now.wrapping_sub(l.exitedAt) > 1500) && sameApp(a, &l.app) { return true; }
    }
    false
}
pub fn launchTick() {
    let now = ticks();
    if !g_knowing.v() {
        g_knowing.set(true);
        unsafe extern "system" fn one(h: HWND, _: LPARAM) -> BOOL { if IsWindowVisible(h).as_bool() { g_known.get().insert(key(h)); } TRUE }
        unsafe { let _ = EnumWindows(Some(one), LPARAM(0)); } // cloaked ones too
    }
    let fg = unsafe { GetForegroundWindow() };
    frontIs(fg); // a new window can say that it is in front before it can be seen
    let (mut asked, mut bring) = (Vec::new(), Vec::new());
    for l in g_launches.get().iter_mut() {
        // Its window may have had the focus all along, which raises no event.
        // The started copy ending soon means it handed over to the one already running.
        if !l.proc.0.is_null() && l.exitedAt == 0 && unsafe { WaitForSingleObject(l.proc, 0) } == WAIT_OBJECT_0 { l.exitedAt = now; }
        let settled = (l.exitedAt != 0 && now > l.exitedAt + 1000) || now > l.started + 4000;
        if !l.placed && l.existing.0.is_null() && settled && now < l.started + 6000 && l.before.contains(&key(fg)) {
            asked.push((l.id, l.app.clone())); // as in launchOnForeground
        }
        // Apps that allow one window only just bring it forward. Bring it over here too.
        if !l.existing.0.is_null() && !l.placed && now > l.existingAt + 700 {
            l.placed = true;
            l.deadline = now;
            bring.push((l.existing, l.mon));
        }
    }
    for (id, app) in &asked { if sameApp(app, &appOf(fg)) { isThere(*id, fg, now); } }
    for (existing, mon) in bring {
        if !mon.0.is_null() && unsafe { IsWindow(Some(existing)).as_bool() } && monitorOf(existing) != mon && !oneMoreOn(existing, mon) { place(existing, mon, "already open", -1); }
    }
    g_launches.get().retain(|l| {
        if now < l.deadline { return true; }
        if !l.proc.0.is_null() { unsafe { let _ = CloseHandle(l.proc); } }
        false
    });
    // Some apps jump back to where they were last time. Undo that, unless the user is dragging.
    let mouse = held(VK_LBUTTON);
    let mut it = g_holds.get().iter().next().map(|(&k, &o)| (k, o));
    while let Some((k, o)) = it {
        let h = windowOf(k);
        unsafe {
            let away = !mouse && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != o.mon;
            let ends = if o.patience.waits() { o.patience.over(now) } else { now > o.until + o.late };
            if ends || !IsWindow(Some(h)).as_bool() { g_holds.get().remove(&k); }
            else if !o.patience.waits() && now > o.until { // some go back only when they have loaded what they show
                let game = covers(h);
                if away && (game || now < g_hand.v() + 1000) { g_holds.get().remove(&k); }
                else if away && !heldUp(k, h, o, true, now) {
                    logf!("{} went back by itself", baseName(&appOf(h).target));
                    moveToMonitor(h, o.mon);
                }
            }
            else if heldUp(k, h, o, away || (!mouse && o.again > 0 && now >= o.at), now) {}
            else if g_rules.v().insist == 2 { // moved once and then left alone
                g_holds.get().remove(&k);
                if away { moveToMonitor(h, o.mon); }
                sized(h, o.mon, o.how);
            } else {
                let o = if o.patience.waits() { Hold { until: now + holdsFor(), ..o } } else { o };
                if away { moveToMonitor(h, o.mon); }
                // Moving a maximized window takes it out of that state for a moment. An app that is still starting can
                // answer that late and end up small, and would then open small from now on. A little later than that: the click that started the app can be noticed after its window.
                let since = o.until.saturating_sub(holdsFor());
                if IsZoomed(h).as_bool() { if let Some(o) = g_holds.get().get_mut(&k) { if o.how == 0 && o.most == 0 { o.most = 3; } } }
                else if o.how == 0 && o.most > 0 && g_pressed.v() < since + 500 && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !IsHungAppWindow(h).as_bool() && !fills(h) {
                    let _ = ShowWindowAsync(h, SW_MAXIMIZE);
                    logf!("maximized {} again", baseName(&appOf(h).target));
                    if let Some(o) = g_holds.get().get_mut(&k) { o.most = if o.most > 1 { o.most - 1 } else { -1 }; }
                }
                // Its size too, worked out anew: on a monitor with other scaling Windows and the app change it once more.
                let mut again = None;
                if let Some(o) = g_holds.get().get_mut(&k) {
                    if !mouse && o.again > 0 && now >= o.at {
                        o.again -= 1;
                        o.at = now + 300;
                        again = Some(*o);
                    }
                }
                if let Some(o) = again { sized(h, o.mon, o.how); }
            }
        }
        it = g_holds.get().range((Excluded(k), Unbounded)).next().map(|(&k, &o)| (k, o));
    }
}

pub fn launchGone(h: HWND) { if g_known.get().remove(&key(h)) { momentTell(); } }

pub fn launchForget(h: HWND) {
    doorLets(h);
    g_holds.get().remove(&key(h));
    let a = appOf(h);
    for l in g_launches.get().iter_mut() {
        if sameApp(&l.app, &a) { l.placed = true; }
    }
}

// ---- bringing a window to the front ----------------------------------------
// Windows only lets the program that had the last input do this, and otherwise just makes
// the button flash. Over a full-screen game that rule is easily missed: the game and a
// closing Start menu both claim the front at the same moment. So we make sure of the last
// input, look whether it worked, and try again for a second.
static g_want: G<HWND> = G::new(NO_WINDOW);
static g_front: G<HWND> = G::new(NO_WINDOW);
static g_wantUntil: G<u64> = G::new(0);
static g_tries: G<i32> = G::new(0);

pub fn launchBusy() -> bool { !g_launches.get().is_empty() || !g_holds.get().is_empty() || !g_want.v().0.is_null() || !g_waking.v().0.0.is_null() }

pub fn isInFront(h: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        !fg.0.is_null() && (fg == h || GetAncestor(fg, GA_ROOTOWNER) == h)
    }
}
pub fn claimInput() {
    let mut i = INPUT::default();
    i.r#type = INPUT_MOUSE; // a mouse event that moves nothing
    unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32); }
}
// Windows ends a ban on changing the front window when Alt is pressed. The second key, which
// no keyboard has, keeps the Alt press from opening a menu.
fn pressAlt(down: bool) {
    let mut i = [INPUT::default(); 2];
    const NO_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    unsafe {
        i[0].r#type = INPUT_KEYBOARD;
        i[1].r#type = INPUT_KEYBOARD;
        i[0].Anonymous.ki.wVk = if down { VK_MENU } else { NO_KEY };
        i[1].Anonymous.ki.wVk = if down { NO_KEY } else { VK_MENU };
        if !down { i[0].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP; i[1].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP; }
        SendInput(&i, std::mem::size_of::<INPUT>() as i32);
    }
}
fn bringForward(h: HWND) {
    unsafe {
        let (mut top, fg) = (GetLastActivePopup(h), GetForegroundWindow());
        if top.0.is_null() || !IsWindowVisible(top).as_bool() { top = h; }
        claimInput();
        if SetForegroundWindow(top).as_bool() && isInFront(h) { return; }
        let (other, me) = (if !fg.0.is_null() { GetWindowThreadProcessId(fg, None) } else { 0 }, GetCurrentThreadId());
        if g_tries.v() >= 2 && other != 0 && other != me && listens(fg, 60) && AttachThreadInput(me, other, true).as_bool() { // from one that hangs we would catch it
            let _ = SetForegroundWindow(top); // sharing the front program's input lifts the rule
            let _ = AttachThreadInput(me, other, false);
            if isInFront(h) { return; }
        }
        if g_tries.v() >= 1 && g_tries.v() <= 4 && !held(VK_MENU) {
            pressAlt(true);
            let _ = SetForegroundWindow(top);
            pressAlt(false);
            if isInFront(h) { return; }
        }
        // This one restores a minimized window by itself. Together with the restoring that activateWindow has asked for,
        // a maximized window was restored twice, and the second time makes it small. So let the app do the first one.
        if g_waking.v().0 == h && IsIconic(h).as_bool() { return; }
        SwitchToThisWindow(top, true);
    }
}
static g_startWait: G<u64> = G::new(0); // Start was open: until when we wait for it to go away
static g_overStart: G<bool> = G::new(false);
static g_waking: G<(HWND, u64)> = G::new((NO_WINDOW, 0)); // a minimized window that was asked to come back, and when; until it does
// Brings a minimized window back as it was. The app may be slow, so this can come twice before it answers, and
// SW_RESTORE would then take a window that is maximized again out of that state.
fn wakeWindow(h: HWND) {
    unsafe {
        if !IsIconic(h).as_bool() { g_waking.set((NO_WINDOW, 0)); return; }
        if g_waking.v().0 == h && ticks() < g_waking.v().1 + 2000 { return; }
        let asked = wakeUp(h);
        g_waking.set(if asked { (h, ticks()) } else { (NO_WINDOW, 0) });
    }
}
/// The same from any thread, and only once. Whether it was asked: not a window with administrator rights
pub fn wakeUp(h: HWND) -> bool {
    unsafe {
        let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let most = GetWindowPlacement(h, &mut wp).is_ok() && wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0;
        IsIconic(h).as_bool() && ShowWindowAsync(h, if most { SW_SHOWMAXIMIZED } else { SW_RESTORE }).as_bool()
    }
}
pub fn activateWindow(h: HWND) {
    wakeWindow(h);
    g_want.set(h);
    g_front.set(unsafe { GetForegroundWindow() });
    g_tries.set(0);
    // While Start is open, Windows lets no program put a window in front. Windows' own
    // taskbar closes Start first, and so do we.
    let now = ticks();
    g_overStart.set(startIsOpen());
    g_startWait.set(if g_overStart.v() { now + 700 } else { 0 });
    g_wantUntil.set(now + if g_overStart.v() { 2500 } else { 1200 });
    if g_overStart.v() { logf!("closing start to show {}", baseName(&appOf(h).target)); closeStart(); }
    else { bringForward(h); }
}
pub fn activateForget() { g_want.set(NO_WINDOW); }
pub fn activating(h: HWND) -> bool { !g_want.v().0.is_null() && g_want.v() == h }
pub fn activateTick() {
    if !g_waking.v().0.0.is_null() && !unsafe { IsIconic(g_waking.v().0) }.as_bool() { g_waking.set((NO_WINDOW, 0)); }
    if g_want.v().0.is_null() { return; }
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        // A third window in front means the user has moved on. After Start closes, Windows itself
        // puts another window in front, so then only a click elsewhere counts.
        let mut elsewhere = !fg.0.is_null() && fg != g_front.v() && pid != GetCurrentProcessId() && !isStartHost(fg);
        if g_overStart.v() && elsewhere {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let mut under = 0u32;
            GetWindowThreadProcessId(WindowFromPoint(p), Some(&mut under));
            elsewhere = held(VK_LBUTTON) && under != GetCurrentProcessId();
        }
        if g_startWait.v() != 0 && !isInFront(g_want.v()) && !elsewhere && ticks() < g_startWait.v() && startIsOpen() { return; }
        g_startWait.set(0);
        if !IsWindow(Some(g_want.v())).as_bool() || isInFront(g_want.v()) || elsewhere {
            if (g_tries.v() != 0 || g_overStart.v()) && isInFront(g_want.v()) { logf!("brought {} to the front after {} more tries", baseName(&appOf(g_want.v()).target), g_tries.v()); }
            g_want.set(NO_WINDOW);
        } else if ticks() > g_wantUntil.v() {
            logf!("could not bring {} to the front of {}", baseName(&appOf(g_want.v()).target), baseName(&appOf(fg).target));
            g_want.set(NO_WINDOW);
        } else {
            g_tries.set(g_tries.v() + 1);
            bringForward(g_want.v());
        }
    }
}
