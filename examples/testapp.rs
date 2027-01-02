// A stand-in app for tests. testapp <title> <x> <y> [delay=ms] [jump=ms] [single] [max] [cls=Name] [w=..] [h=..] [blankicon] [goneicon] [cover] [lazy=ms] [late=ms] [stays] [hold=path] [dialog] [owned] [keeps] [hides=ms] [grows] [deaf=ms] [placed] [born] [asks[=alone|=tools]] [splash] [dyes=FF0000,ms,00FF00..] [quietly] [passes]
//   deaf: listens to nobody for that long before and after it shows its window, as programs do that load a lot; placed: takes its old place and shows
//   itself in one call; born: can be seen as soon as it is made; asks: opens a message a moment later, alone: one that belongs to no window, tools: a window of its own instead; splash: a picture first; front: in front of all others
//   dyes: the picture of its window has that colour, and after so many milliseconds the next one; its title changes with it, unless quietly
//   hides: its window is there for that long before it is shown, and says in its title on which monitor it was then
//   grows: with hides, without a title bar; before it is shown it covers the monitor that starts at x,y, as a slide show does
//   keeps: closing only hides its window, as apps do that stay loaded; "single" shows it again
//   dialog: without the two boxes for its size, as a window that asks something; owned: it belongs to another window of its program that is hidden
//   lazy: answers nothing for that long after it is minimized; late: makes itself small that long after it was taken out of the maximized state
//   stays: cannot be minimized, as programs with administrator rights cannot by us
//   hold: nobody else can read or write that file for three seconds, as when a virus scanner has it
//   jump: moves itself back to x,y after that long, like apps that restore their old position
//   tabs: as browsers do, a second copy hands over what it was started with and ends, after the delay. With "new" the first one opens a window for it, otherwise
//   the window of its own that was used last shows it: it takes that title.
//   passes: ends as soon as another window comes to the front, as Windows' own panels do
//   single: a second copy only brings the first one's window forward
#![windows_subsystem = "windows"]
#![allow(non_snake_case, non_upper_case_globals, unused_must_use)]
use rb::base::*;
use std::os::windows::ffi::OsStrExt;
use windows::core::{BOOL, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::lstrcpynW;
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, UpdateWindow};
use windows::Win32::System::{Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::{GetModuleHandleW, GetProcAddress}, Ole::*, SystemInformation::GetTickCount64, SystemServices::*, Threading::Sleep};
use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::VK_LWIN, Shell::*, WindowsAndMessaging::*};
static X: G<i32> = G::new(0);
static Y: G<i32> = G::new(0);
static lazy: G<i32> = G::new(0);
static late: G<i32> = G::new(0);
#[repr(C, packed(4))]
struct IconMsg { magic: u32, message: u32, cbSize: u32, hWnd: u32, uID: u32, uFlags: u32, cb: u32, hIcon: u32, tip: [u16; 128], st: u32, stm: u32, info: [u16; 256], ver: u32, title: [u16; 64], inf: u32, g: GUID, bal: u32 }
fn icon(n: PCWSTR) -> HICON { unsafe { LoadIconW(None, n).unwrap_or_default() } }
fn trayWnd() -> HWND { unsafe { FindWindowW(&w("Shell_TrayWnd").h(), None).unwrap_or_default() } }
fn underWine() -> bool { unsafe { GetModuleHandleW(&w("ntdll.dll").h()).ok().and_then(|m| GetProcAddress(m, windows::core::s!("wine_get_version"))).is_some() } }
// Wine's own Shell_NotifyIcon uses another layout, so send what real Windows sends.
fn trayMsg(h: HWND, what: NOTIFY_ICON_MESSAGE, tip: &str, ver: u32) -> LRESULT {
    unsafe {
        if !underWine() { // Explorer refuses this older and shorter layout
            let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 7, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, uCallbackMessage: WM_APP + 9, hIcon: icon(IDI_WARNING), ..Default::default() };
            let _ = lstrcpynW(&mut n.szTip, &w(tip).h());
            n.Anonymous.uVersion = ver;
            return LRESULT(Shell_NotifyIconW(what, &n).as_bool() as isize);
        }
        let mut m: IconMsg = std::mem::zeroed();
        m.magic = 0x34753423; m.message = what.0; m.cbSize = 952; m.hWnd = h.0 as usize as u32; m.uID = 7; m.uFlags = (NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP).0; m.cb = WM_APP + 9; m.hIcon = icon(IDI_WARNING).0 as usize as u32;
        let mut t = [0u16; 128]; lstrcpynW(&mut t, &w(tip).h()); m.tip = t; m.ver = ver;
        let c = COPYDATASTRUCT { dwData: 1, cbData: size_of::<IconMsg>() as u32, lpData: &m as *const _ as *mut _ };
        SendMessageW(trayWnd(), WM_COPYDATA, Some(WPARAM(h.0 as usize)), Some(LPARAM(&c as *const _ as isize)))
    }
}
// file=path: pressing the mouse in the window starts dragging that file, as Explorer does
static dragged: G<WString> = G::new(WString::new());
#[windows_core::implement(IDropSource, Agile = false)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT { if esc.as_bool() { DRAGDROP_S_CANCEL } else if (keys & MK_LBUTTON).0 != 0 { S_OK } else { DRAGDROP_S_DROP } }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT { DRAGDROP_S_USEDEFAULTCURSORS }
}
fn dragFile() {
    unsafe {
        let mut e = DROPEFFECT::default();
        if let Ok(si) = SHCreateItemFromParsingName::<_, _, IShellItem>(&dragged.get().h(), None) { if let Ok(d) = si.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) {
            DoDragDrop(&d, &IDropSource::from(Source), DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK, &mut e); std::mem::forget(d); } std::mem::forget(si); }   // C++ keeps both as well
    }
}
static heard: G<WString> = G::new(WString::new());
fn has(h: HWND, n: &str) -> bool { unsafe { !GetPropW(h, &w(n).h()).0.is_null() } }
fn addTray(h: HWND) { trayMsg(h, NIM_ADD, "Tray tip", 0); trayMsg(h, NIM_SETVERSION, "", 4); }
static usedLast: G<HWND> = G::new(HWND(std::ptr::null_mut()));
/// What a second copy hands over: a title, and a place for a new window
unsafe extern "system" fn tabs(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    if m != WM_COPYDATA { return DefWindowProcW(h, m, wp, l); }
    let c = &*(l.0 as *const COPYDATASTRUCT);
    let t = PCWSTR(c.lpData as *const u16);
    if c.dwData != 0 {
        let n = CreateWindowExW(WINDOW_EX_STYLE(0), &w("TestApp").h(), t, WS_OVERLAPPEDWINDOW | WS_VISIBLE, (c.dwData >> 16) as i32, (c.dwData & 0xFFFF) as i32, 400, 300, None, None, None, None).unwrap_or_default();
        SetForegroundWindow(n);
    } else {
        let to = usedLast.v();
        SetWindowTextW(to, t); if IsIconic(to).as_bool() { ShowWindow(to, SW_RESTORE); } SetForegroundWindow(to);
    }
    LRESULT(1)
}
static dyes: G<Vec<(u32, u32)>> = G::new(vec![]); // when, and which colour
static quietly: G<bool> = G::new(false);
unsafe fn dye(h: HWND) {
    if dyes.get().is_empty() { return; }
    let c = dyes.get().remove(0).1 | 0xFF000000;
    if let Ok(ic) = CreateIcon(None, 32, 32, 1, 32, [0u8; 128].as_ptr(), vec![c; 1024].as_ptr() as *const u8) { SendMessageW(h, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(ic.0 as isize))); }
    if !quietly.v() && IsWindowVisible(h).as_bool() { let mut t = [0u16; 100]; GetWindowTextW(h, &mut t); SetWindowTextW(h, &(WString::upTo0(&t) + "+").h()); }
    if let Some(n) = dyes.get().first() { SetTimer(Some(h), 4, n.0, None); }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_ACTIVATE && wp.0 & 0xFFFF != 0 { usedLast.set(h); }
    if m == WM_ACTIVATE && wp.0 & 0xFFFF == 0 && has(h, "passes") { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
    static created: L<u32> = L::new(|| unsafe { RegisterWindowMessageW(&w("TaskbarCreated").h()) });
    if m == *created.get() && has(h, "tray") { addTray(h); }
    if m == WM_APP + 9 {   // report clicks in the title so the test can read them
        let e = l.0 as u32 & 0xFFFF;
        let n = if e == WM_LBUTTONUP { " L" } else if e == WM_RBUTTONUP { " R" } else if e == WM_LBUTTONDBLCLK { " D" } else if e == NIN_SELECT { " S" } else if e == WM_CONTEXTMENU { " C" } else { "" };
        if e == WM_LBUTTONUP && !IsWindowVisible(h).as_bool() { ShowWindow(h, SW_SHOW); }
        if !n.is_empty() { *heard.get() += n; let t = w("Heard") + &*heard.get(); SetWindowTextW(h, &t.h()); }
    }
    if m == WM_LBUTTONDOWN && !dragged.get().empty() { dragFile(); return LRESULT(0); }
    if m == WM_KEYUP && wp.0 == VK_LWIN.0 as usize && has(h, "start") { ShowWindow(h, SW_HIDE); }   // like the Start menu
    if m == WM_DESTROY { let n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 5, ..Default::default() }; Shell_NotifyIconW(NIM_DELETE, &n); PostQuitMessage(0); }
    if m == WM_SIZE && wp.0 == SIZE_MINIMIZED as usize && lazy.v() > 0 { Sleep(lazy.v() as u32); }
    if m == WM_SIZE && wp.0 == SIZE_RESTORED as usize && late.v() > 0 && has(h, "was") { SetTimer(Some(h), 2, late.v() as u32, None); late.set(0); }
    if m == WM_SIZE && wp.0 == SIZE_MAXIMIZED as usize { SetPropW(h, &w("was").h(), Some(HANDLE(1 as _))); }
    if m == WM_CLOSE && has(h, "keeps") { ShowWindow(h, SW_HIDE); return LRESULT(0); }
    if m == WM_TIMER && wp.0 == 4 { KillTimer(Some(h), 4); dye(h); return LRESULT(0); }
    if m == WM_TIMER && wp.0 == 2 { KillTimer(Some(h), 2); ShowWindow(h, SW_RESTORE); return LRESULT(0); }
    if m == WM_TIMER && wp.0 == 3 { KillTimer(Some(h), 3); let alone = GetPropW(h, &w("asks").h()).0 as usize == 2;
        if GetPropW(h, &w("asks").h()).0 as usize == 3 { CreateWindowExW(WINDOW_EX_STYLE(0), &w("TestApp").h(), &w("Tools").h(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 300, 400, 200, Some(h), None, None, None).ok(); return LRESULT(0); }
        MessageBoxW(if alone { None } else { Some(h) }, &w("Really?").h(), &w("Question").h(), MB_YESNO); return LRESULT(0); }
    if m == WM_TIMER { KillTimer(Some(h), wp.0); SetWindowPos(h, None, X.v(), Y.v(), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    DefWindowProcW(h, m, wp, l)
}
unsafe extern "system" fn stays(code: i32, _: WPARAM, l: LPARAM) -> LRESULT { LRESULT((code == HCBT_MINMAX as i32 && l.0 & 0xFFFF != SW_SHOWNORMAL.0 as isize) as isize) }
fn main() { std::process::exit(unsafe { wWinMain() }); }
unsafe fn wWinMain() -> i32 {
    let argv: Vec<WString> = std::env::args_os().map(|a| WString(a.encode_wide().collect())).collect(); let argc = argv.len();
    let inst = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
    OleInitialize(None);
    for i in 4..argc { if argv[i] == "aware" { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); } }
    let title = if argc > 1 { argv[1].clone() } else { w("None") }; let mut cls = w("TestApp");
    X.set(if argc > 3 { argv[2].toi() } else { 100 }); Y.set(if argc > 3 { argv[3].toi() } else { 100 });
    let (mut delay, mut jump, mut wide, mut ht, mut hides) = (0, 0, 400, 300, 0); let (mut single, mut mx) = (false, false); let (mut cover, mut dialog, mut owned, mut grows) = (false, false, false, false); let (mut deaf, mut placed, mut born, mut asks, mut splash, mut inFront) = (0, false, false, 0, false, false);
    for i in 4..argc {
        let a = &argv[i];
        if *a == "dialog" { dialog = true; }
        if a.isAt(0, 5, "deaf=") { deaf = wtoi(&a[5..]); }
        if *a == "placed" { placed = true; }
        if *a == "born" { born = true; }
        if *a == "asks" { asks = 1; }
        if *a == "asks=alone" { asks = 2; }
        if *a == "asks=tools" { asks = 3; }
        if *a == "splash" { splash = true; }
        if *a == "quietly" { quietly.set(true); }
        if a.isAt(0, 5, "dyes=") { let t = a[5..].iter().map(|&c| c as u8 as char).collect::<String>(); let mut at = 0; for x in t.split(',') { if x.len() == 6 { dyes.get().push((at, u32::from_str_radix(x, 16).unwrap_or(0))); } else { at = x.parse().unwrap_or(0); } } }
        if *a == "front" { inFront = true; }
        if *a == "owned" { owned = true; }
        if *a == "grows" { grows = true; }
        if *a == "cover" { cover = true; }   // a strip that lies over everything and is no app
        if a.isAt(0, 6, "delay=") { delay = wtoi(&a[6..]); }
        if a.isAt(0, 5, "lazy=") { lazy.set(wtoi(&a[5..])); }
        if a.isAt(0, 5, "late=") { late.set(wtoi(&a[5..])); }
        if a.isAt(0, 5, "jump=") { jump = wtoi(&a[5..]); }
        if a.isAt(0, 6, "hides=") { hides = wtoi(&a[6..]); }
        if a.isAt(0, 2, "w=") { wide = wtoi(&a[2..]); }
        if a.isAt(0, 2, "h=") { ht = wtoi(&a[2..]); }
        if a.isAt(0, 4, "cls=") { cls = a.substr(4); }
        if a.isAt(0, 5, "file=") { dragged.set(a.substr(5)); }
        if a.isAt(0, 5, "hold=") {
            use windows::Win32::Storage::FileSystem::*;
            if let Ok(f) = CreateFileW(&a.substr(5).h(), 0x80000000, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) { Sleep(3000); CloseHandle(f); }
            return 0;
        }
        if *a == "single" { single = true; }
        if *a == "max" { mx = true; }
    }
    if single { if let Ok(o) = FindWindowW(&cls.h(), &title.h()) { ShowWindow(o, SW_RESTORE); SetForegroundWindow(o); return 0; } }
    Sleep(delay as u32);
    let me = std::env::current_exe().unwrap(); let me = w("TestTabs ") + &w(me.file_name().unwrap().to_str().unwrap());
    if argv.iter().any(|a| *a == "tabs") {
        if let Ok(o) = FindWindowW(&w("TestTabs").h(), &me.h()) {
            let t = title.h(); let new = argv.iter().any(|a| *a == "new");
            let c = COPYDATASTRUCT { dwData: if new { (X.v() as usize) << 16 | Y.v() as usize } else { 0 }, cbData: (title.size() as u32 + 1) * 2, lpData: PCWSTR::from_raw(t.as_ptr()).0 as *mut _ };
            AllowSetForegroundWindow(ASFW_ANY); SendMessageW(o, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize)));
            return 0;
        }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(tabs), hInstance: inst, lpszClassName: windows::core::w!("TestTabs"), ..Default::default() });
        CreateWindowExW(WINDOW_EX_STYLE(0), &w("TestTabs").h(), &me.h(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None);
    }
    let name = cls.z();
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: PCWSTR(name.as_ptr()),
        hbrBackground: CreateSolidBrush(COLORREF(70 | 110 << 8 | 160 << 16)), hIcon: icon(IDI_INFORMATION), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
    RegisterClassW(&wc);
    let bar = cls.isAt(0, 6, "Shell_");
    if splash {
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - 480) / 2, (GetSystemMetrics(SM_CYSCREEN) - 300) / 2);
        let s = CreateWindowExW(WS_EX_TOOLWINDOW, &cls.h(), &w("Splash").h(), WS_POPUP | WS_VISIBLE, x, y, 480, 300, None, None, Some(inst), None).unwrap_or_default();
        UpdateWindow(s);
        let (mut m, until) = (MSG::default(), GetTickCount64() + 1500);
        while GetTickCount64() < until { while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } Sleep(5); }
        SetWindowTextW(s, &w("").h()); DestroyWindow(s);
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {}
    }
    let owner = if owned { CreateWindowExW(WINDOW_EX_STYLE(0), &cls.h(), &w("Hidden").h(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None).ok() } else { None };
    let h = CreateWindowExW(if inFront { WS_EX_TOPMOST } else if cover { WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE } else if bar { WS_EX_TOOLWINDOW } else { WINDOW_EX_STYLE(0) }, &cls.h(), &title.h(), if bar || cover || grows || wide >= 1000 { WS_POPUP } else if dialog { WS_CAPTION | WS_SYSMENU } else { WS_OVERLAPPEDWINDOW } | if born { WS_VISIBLE } else { WINDOW_STYLE(0) }, X.v(), Y.v(), wide, ht, owner, None, Some(inst), None).unwrap_or_default();
    dye(h);
    let one = Some(HANDLE(1 as _));
    for i in 4..argc { if argv[i] == "blankicon" || argv[i] == "goneicon" {   // an icon with nothing in it, as some web apps of browsers have; one that is destroyed again
        let (hide, show) = ([0xFFu8; 128], [0u8; 128]);
        if let Ok(ic) = CreateIcon(Some(inst), 32, 32, 1, 1, hide.as_ptr(), show.as_ptr()) {
            SendMessageW(h, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(ic.0 as isize)));
            if argv[i] == "goneicon" { DestroyIcon(ic); }
        }
    } }
    for i in 4..argc { if argv[i] == "keeps" { SetPropW(h, &w("keeps").h(), one); } }
    for i in 4..argc { if argv[i] == "passes" { SetPropW(h, &w("passes").h(), one); } }
    for i in 4..argc { if argv[i] == "tray" { SetPropW(h, &w("tray").h(), one); addTray(h); } }
    for i in 4..argc { if argv[i] == "stays" { SetWindowsHookExW(WH_CBT, Some(stays), None, windows::Win32::System::Threading::GetCurrentThreadId()); } }
    if cls == "Windows.UI.Core.CoreWindow" { SetPropW(h, &w("start").h(), one); }
    if hides > 0 {
        let mut m = MSG::default();
        let mut waits = || { let until = GetTickCount64() + hides as u64; while GetTickCount64() < until { while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } Sleep(5); } };
        waits();
        if grows { SetWindowPos(h, None, X.v(), Y.v(), 1280, 800, SWP_NOZORDER | SWP_NOACTIVATE); waits(); }
        let mut r = RECT::default(); GetWindowRect(h, &mut r);
        SetWindowTextW(h, &(title.clone() + if r.left >= 1280 { " right" } else { " left" }).h());
    }
    Sleep(deaf as u32);
    if placed {
        let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: (if mx { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL }).0 as u32, rcNormalPosition: RECT { left: X.v(), top: Y.v(), right: X.v() + wide, bottom: Y.v() + ht }, ..Default::default() };
        SetWindowPlacement(h, &p);
    }
    else { ShowWindow(h, if mx { SW_MAXIMIZE } else { SW_SHOW }); }
    Sleep(deaf as u32);
    if asks > 0 { SetPropW(h, &w("asks").h(), Some(HANDLE(asks as usize as _))); SetTimer(Some(h), 3, 2500, None); }
    let (hw, send) = (Some(WPARAM(h.0 as usize)), |b: HWND, m: u32, wp: Option<WPARAM>, l: isize| { SendMessageW(b, m, wp, Some(LPARAM(l))); });
    for i in 4..argc { if argv[i] == "badge" {   // what ITaskbarList3 does inside
        Sleep(700);
        let band = HWND(GetPropW(trayWnd(), &w("TaskbandHWND").h()).0);
        send(band, WM_USER + 79, hw, icon(IDI_ERROR).0 as isize);
        send(band, WM_USER + 65, hw, 2);
        send(band, WM_USER + 64, hw, 40000);
        SetWindowTextW(h, &w(if !band.0.is_null() { "Badged" } else { "NoBand" }).h());
    } }
    for i in 4..argc { if argv[i] == "realbadge" {   // the way real programs do it
        Sleep(700);
        if let Ok(t) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_ALL) { if t.HrInit().is_ok() {
            t.SetOverlayIcon(h, icon(IDI_ERROR), &w("test").h()); t.SetProgressState(h, TBPF_NORMAL); t.SetProgressValue(h, 60, 100); } std::mem::forget(t); }
    } else if argv[i] == "realtray" {
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 5, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: WM_APP + 9, hIcon: icon(IDI_WARNING), ..Default::default() };
        let mut t = [0u16; 128]; lstrcpynW(&mut t, &w("RustyBar test icon").h()); n.szTip = t; Shell_NotifyIconW(NIM_ADD, &n);
    } }
    if jump != 0 { SetTimer(Some(h), 1, jump as u32, None); }
    let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).0 > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
    0
}
