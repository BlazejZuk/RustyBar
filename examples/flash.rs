// Measures on real Windows with two monitors whether something that is opened shows on the wrong one first. For machines without a person, as GitHub's:
// it moves the mouse, clicks and closes windows. test/windows/flash.ps1 uses it.
//   flash open FILE by|enter|click X on MONITOR for MS : opens FILE from a folder window on that monitor and tells what every new window did
//   flash open FILE enter 1 6000 NAME       the folder is on monitor 1 (counted from the left, from 0); Enter
//   flash open FILE click 1 6000 NAME       the same with a double click
//   flash open NAME bar 1 6000 NAME         a click on the button of that name on the bar of that monitor
//   flash open FILE desktop 1 6000 NAME     a double click on its icon on the desktop of that monitor; it has to be on the desktop already
//   flash teach FILE 0 max|normal|big NAME  opens it plainly, puts its window on monitor 0 and closes it, so that the app remembers that place
//   flash twins APP.exe FILE by|enter|desktop|bar|link 1 6000 WORD NAME [normal|max|min]
//     Two windows of that program are open already. One is put on each monitor, the left one is used last, and then FILE is opened on monitor 1.
//     Tells in which of them it is (WORD comes into the title then) and whether one was moved. The last one: how the right window lies there before
#![allow(non_snake_case, non_upper_case_globals, unused_must_use)]
use std::collections::BTreeMap;
use std::sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex};
use windows::core::{w, Interface, BOOL, BSTR, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dwm::*, Dxgi::*, Gdi::*};
use windows::Win32::System::{Com::*, Performance::*, Threading::*, Variant::VARIANT};
use windows::Win32::UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*};

fn now() -> i64 { let (mut c, mut f) = (0, 0); unsafe { QueryPerformanceCounter(&mut c); QueryPerformanceFrequency(&mut f); } (c as i128 * 1_000_000 / f as i128) as i64 }
fn rect(h: HWND) -> RECT { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r); } r }
fn class(h: HWND) -> String { let mut c = [0u16; 128]; let n = unsafe { GetClassNameW(h, &mut c) }; String::from_utf16_lossy(&c[..n as usize]) }
fn cloaked(h: HWND) -> bool { let mut c = 0u32; unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as *mut _, 4).is_ok() && c != 0 } }
fn program(h: HWND) -> String { unsafe {
    let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return format!("?{pid}") };
    let mut b = [0u16; 600]; let mut n = 600;
    QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(b.as_mut_ptr()), &mut n);
    CloseHandle(p);
    String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_lowercase()
} }
fn tops() -> Vec<HWND> {
    unsafe extern "system" fn one(h: HWND, p: LPARAM) -> BOOL { (*(p.0 as *mut Vec<HWND>)).push(h); TRUE }
    let mut v: Vec<HWND> = vec![]; unsafe { EnumWindows(Some(one), LPARAM(&mut v as *mut _ as isize)); } v
}
fn screens() -> Vec<RECT> {
    unsafe extern "system" fn one(_: HMONITOR, _: HDC, r: *mut RECT, p: LPARAM) -> BOOL { (*(p.0 as *mut Vec<RECT>)).push(*r); TRUE }
    let mut v: Vec<RECT> = vec![]; unsafe { EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut v as *mut _ as isize)); }
    v.sort_by_key(|r: &RECT| r.left); v
}
fn on(r: &RECT, s: &[RECT]) -> i32 { // the monitor that shows most of it
    let mut best = (-1, 0i64);
    for (i, m) in s.iter().enumerate() { let a = (r.right.min(m.right) - r.left.max(m.left)).max(0) as i64 * (r.bottom.min(m.bottom) - r.top.max(m.top)).max(0) as i64; if a > best.1 { best = (i as i32, a); } }
    best.0
}
/// Something that a person takes for a window: not a tooltip, menu, shadow or a speck
fn counts(h: HWND) -> bool { unsafe {
    let (s, x, r) = (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32, rect(h));
    (s & WS_CHILD.0) == 0 && (x & WS_EX_TRANSPARENT.0) == 0 && r.right - r.left > 100 && r.bottom - r.top > 60 && !["tooltips_class32", "#32768", "SysShadow", "RustyBar.Bar", "RustyBar.Tip", "Shell_TrayWnd", "MultitaskingViewFrame", "ForegroundStaging", "XamlExplorerHostIslandWindow"].contains(&class(h).as_str())
} }

// ---- what the monitors really showed: Windows tells which parts of a screen it drew anew
struct Drawn { at: i64, screen: usize, r: RECT, picture: Arc<Picture> }
/// One of 16 x 16 points of what a screen showed
struct Picture { wide: usize, points: Vec<u32> }
impl Picture {
    /// How much of r looks different in another one, in percent
    fn differs(&self, o: &Picture, r: &RECT) -> usize {
        let (mut all, mut other) = (0, 0);
        for (i, p) in self.points.iter().enumerate() {
            let (x, y) = ((i % self.wide) as i32 * 16, (i / self.wide) as i32 * 16);
            if x < r.left || x >= r.right || y < r.top || y >= r.bottom { continue; }
            all += 1; if o.points.get(i) != Some(p) { other += 1; }
        }
        if all == 0 { 0 } else { other * 100 / all }
    }
}
fn film(screen: usize, s: Vec<RECT>, out: Arc<Mutex<Vec<Drawn>>>, stop: Arc<AtomicBool>) { unsafe {
    let f: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
    for i in 0.. { let Ok(a) = f.EnumAdapters1(i) else { break }; for k in 0.. { let Ok(o) = a.EnumOutputs(k) else { break };
        let d = o.GetDesc().unwrap(); if d.DesktopCoordinates != s[screen] || !d.AttachedToDesktop.as_bool() { continue; }
        let (mut dev, mut ctx, mut copy) = (None, None, None::<ID3D11Texture2D>);
        let mut last = Arc::new(Picture { wide: 1, points: vec![] });
        if let Err(e) = D3D11CreateDevice(&a, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)) { println!("no film: {e}"); return; }
        let dup = match o.cast::<IDXGIOutput1>().unwrap().DuplicateOutput(dev.as_ref().unwrap()) { Ok(d) => d, Err(e) => { println!("no film of {screen}: {e}"); return; } };
        let mut buf = vec![RECT::default(); 4096];
        while !stop.load(SeqCst) {
            let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            if dup.AcquireNextFrame(50, &mut info, &mut res).is_err() { continue; }
            if info.LastPresentTime != 0 && info.TotalMetadataBufferSize > 0 {
                let mut n = 0; let mut fq = 0; QueryPerformanceFrequency(&mut fq);
                let at = (info.LastPresentTime as i128 * 1_000_000 / fq as i128) as i64;
                if let Some(t) = res.as_ref().and_then(|r: &IDXGIResource| r.cast::<ID3D11Texture2D>().ok()) {
                    let mut d = D3D11_TEXTURE2D_DESC::default(); t.GetDesc(&mut d);
                    if copy.is_none() { let d = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d }; dev.as_ref().unwrap().CreateTexture2D(&d, None, Some(&mut copy)); }
                    let (c, to, mut m) = (ctx.as_ref().unwrap(), copy.as_ref().unwrap(), D3D11_MAPPED_SUBRESOURCE::default());
                    c.CopyResource(to, &t);
                    if c.Map(to, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_ok() {
                        let mut points = vec![];
                        for y in (0..d.Height as usize).step_by(16) { for x in (0..d.Width as usize).step_by(16) { points.push(*((m.pData as *const u8).add(y * m.RowPitch as usize + x * 4) as *const u32)); } }
                        c.Unmap(to, 0);
                        last = Arc::new(Picture { wide: (d.Width as usize).div_ceil(16), points });
                    }
                }
                if dup.GetFrameDirtyRects((buf.len() * size_of::<RECT>()) as u32, buf.as_mut_ptr(), &mut n).is_ok() {
                    for r in &buf[..n as usize / size_of::<RECT>()] { let o = s[screen]; out.lock().unwrap().push(Drawn { at, screen, picture: last.clone(), r: RECT { left: r.left + o.left, top: r.top + o.top, right: r.right + o.left, bottom: r.bottom + o.top } }); }
                }
            }
            drop(res); dup.ReleaseFrame();
        }
        return;
    } }
    println!("no film of {screen}: no such output");
} }

// ---- what every new window did
#[derive(Clone, PartialEq)] struct State { visible: bool, cloaked: bool, r: (i32, i32, i32, i32), style: u32, zoomed: bool }
fn stateOf(h: HWND) -> State { let r = rect(h); unsafe { State { visible: IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool(), cloaked: cloaked(h), r: (r.left, r.top, r.right, r.bottom), style: GetWindowLongPtrW(h, GWL_STYLE) as u32, zoomed: IsZoomed(h).as_bool() } } }
struct Seen { h: isize, name: String, class: String, steps: Vec<(i64, State)>, counts: bool }
fn watch(old: Vec<isize>, seen: Arc<Mutex<Vec<Seen>>>, stop: Arc<AtomicBool>) { unsafe {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    let was: BTreeMap<isize, State> = old.iter().map(|&h| (h, stateOf(HWND(h as _)))).collect();
    let (mut last, mut round) = (0, 0);
    let mut all: Vec<HWND> = vec![];
    while !stop.load(SeqCst) {
        let n = now();
        if n - last > 1000 { all = tops(); last = n; round += 1; } // the list costs more than looking at single windows
        for &h in &all {
            let k = h.0 as isize;
            if round % 20 != 0 && was.contains_key(&k) { continue; } // hundreds, and new ones are what matters
            let mut v = seen.lock().unwrap();
            let i = v.iter().position(|s| s.h == k);
            if i.is_none() && was.contains_key(&k) && { let s = stateOf(h); let o: &State = &was[&k]; (s.visible && !s.cloaked) == (o.visible && !o.cloaked) && s.r == o.r } { continue; }
            let i = i.unwrap_or_else(|| { v.push(Seen { h: k, name: program(h), class: class(h), steps: vec![], counts: false }); v.len() - 1 });
            if !IsWindow(Some(h)).as_bool() { continue; }
            let s = stateOf(h);
            if v[i].steps.last().map(|x| &x.1) != Some(&s) { v[i].steps.push((now(), s)); }
            if !v[i].counts { v[i].counts = counts(h); }
        }
        std::thread::sleep(std::time::Duration::from_micros(100));
    }
} }

// ---- the folder and what is in it
fn send(i: &[INPUT]) { unsafe { SendInput(i, size_of::<INPUT>() as i32); } }
static PRESSED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0); // when a key or button went down last
fn press(k: VIRTUAL_KEY) { PRESSED.store(now(), SeqCst); for f in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] { let mut i = INPUT { r#type: INPUT_KEYBOARD, ..Default::default() }; i.Anonymous.ki.wVk = k; i.Anonymous.ki.dwFlags = f; send(&[i]); unsafe { Sleep(30); } } }
fn mouse(f: MOUSE_EVENT_FLAGS) { if f == MOUSEEVENTF_LEFTDOWN { PRESSED.store(now(), SeqCst); } let mut i = INPUT { r#type: INPUT_MOUSE, ..Default::default() }; i.Anonymous.mi.dwFlags = f; send(&[i]); }
/// A new Windows wants to be set up first, on all of the screen
fn uncovered(x: i32, y: i32) { unsafe { for _ in 0..5 {
    let h = GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT);
    if class(h) != "UserOOBEWindowClass" { return; }
    println!("the setup of Windows was in the way: {:?}", ShowWindow(h, SW_HIDE)); Sleep(300);
} } }
fn doubleClick(x: i32, y: i32) { unsafe { SetCursorPos(x, y); Sleep(120); mouse(MOUSEEVENTF_LEFTDOWN); Sleep(40); mouse(MOUSEEVENTF_LEFTUP); Sleep(90); mouse(MOUSEEVENTF_LEFTDOWN); Sleep(70); mouse(MOUSEEVENTF_LEFTUP); } }
fn click(x: i32, y: i32) { unsafe { SetCursorPos(x, y); Sleep(500); mouse(MOUSEEVENTF_LEFTDOWN); Sleep(60); mouse(MOUSEEVENTF_LEFTUP); } }
fn front(h: HWND) { unsafe { for _ in 0..10 { let mut i = INPUT { r#type: INPUT_MOUSE, ..Default::default() }; i.Anonymous.mi.dwFlags = MOUSEEVENTF_MOVE; send(&[i]); SetForegroundWindow(h); for _ in 0..8 { Sleep(40); if GetForegroundWindow() == h { return; } } println!("      Alt for {} {}, in front {} {}", program(h), class(h), program(GetForegroundWindow()), class(GetForegroundWindow())); press(VK_MENU); } } } // Alt opens the menu of a window that comes to the front late
/// A folder window with that file selected, in the middle of the monitor
fn folder(file: &str, screen: &RECT) -> Option<HWND> { unsafe {
    let old = tops();
    let (dir, args) = (file.rsplit_once('\\').unwrap().0, HSTRING::from(format!("/n,/select,\"{file}\"")));
    ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, PCWSTR::null(), SW_SHOWNORMAL);
    for _ in 0..200 { Sleep(50); if let Some(&h) = tops().iter().find(|h| !old.contains(h) && class(**h) == "CabinetWClass" && IsWindowVisible(**h).as_bool() && !cloaked(**h)) {
        Sleep(2800); // for that long RustyBar keeps it where it opened
        let (w, t) = (screen.right - screen.left, screen.bottom - screen.top);
        ShowWindow(h, SW_RESTORE);
        SetWindowPos(h, None, screen.left + w / 8, screen.top + t / 8, w * 3 / 4, t * 5 / 8, SWP_NOZORDER);
        Sleep(700); front(h); Sleep(500); return Some(h);
    } }
    println!("no folder window for {dir}"); None
} }
fn place(h: HWND, name: &str) -> Option<(i32, i32)> { unsafe { // where that file is in the folder window
    let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    for _ in 0..20 {
        let e = a.ElementFromHandle(h).ok()?;
        for n in [name, name.rsplit_once('.').map_or(name, |x| x.0)] {
            let c = a.CreateAndCondition(&a.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(BSTR::from(n))).ok()?, &a.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ListItemControlTypeId.0)).ok()?).ok()?;
            if let Ok(i) = e.FindFirst(TreeScope_Descendants, &c) { if let Ok(r) = i.CurrentBoundingRectangle() { if r.right > r.left { return Some((r.left + (r.right - r.left).min(120) / 2, (r.top + r.bottom) / 2)); } } }
        }
        Sleep(200);
    }
    None
} }
/// Where a button of a bar is
fn button(h: HWND, name: &str) -> Option<(i32, i32)> { unsafe {
    let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let all = a.ElementFromHandle(h).ok()?.FindAll(TreeScope_Descendants, &a.CreateTrueCondition().ok()?).ok()?;
    for i in 0..all.Length().ok()? {
        let e = all.GetElement(i).ok()?;
        if !e.CurrentName().is_ok_and(|n| n.to_string().starts_with(name)) { continue; }
        if let Ok(r) = e.CurrentBoundingRectangle() { if r.right > r.left { return Some(((r.left + r.right) / 2, (r.top + r.bottom) / 2)); } }
    }
    None
} }
/// The icons of the desktop, put side by side on that monitor, with nothing over them
fn desktop(screen: &RECT) -> Option<HWND> { unsafe {
    for h in tops() { if IsWindowVisible(h).as_bool() && !cloaked(h) && counts(h) && GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_MINIMIZEBOX.0 != 0 && !IsIconic(h).as_bool() { ShowWindow(h, SW_MINIMIZE); } }
    let mut view = HWND::default();
    for h in tops() { if let Ok(v) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) { view = v; } }
    icons(view, screen)
} }
fn icons(view: HWND, screen: &RECT) -> Option<HWND> { unsafe {
    let list = FindWindowExW(Some(view), None, w!("SysListView32"), None).ok()?;
    let (n, o) = (SendMessageW(list, 0x1004, None, None).0, rect(list)); // LVM_GETITEMCOUNT
    for i in 0..n {
        let (x, y) = (screen.left - o.left + 100 + (i as i32 % 5) * 160, screen.top - o.top + 100 + (i as i32 / 5) * 160);
        SendMessageW(list, 0x100F, Some(WPARAM(i as usize)), Some(LPARAM((x & 0xFFFF | y << 16) as isize))); // LVM_SETITEMPOSITION
    }
    Sleep(500);
    Some(list)
} }
/// What has come since then. Never the others: the program that runs all this has a window too.
fn closeNew(old: &[HWND]) { unsafe { for _ in 0..3 {
    let mut any = false;
    for h in tops() { if !old.contains(&h) && IsWindowVisible(h).as_bool() && !cloaked(h) && counts(h) && !["Windows.UI.Core.CoreWindow", "Shell_SecondaryTrayWnd"].contains(&class(h).as_str()) { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); any = true; } }
    if !any { return; } Sleep(1200);
} } }
fn shell(file: &str) { let f = HSTRING::from(file); unsafe { ShellExecuteW(None, w!("open"), &f, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL); } }

// ---- a program that is running gets something to open
windows_core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(p: HANDLE, what: i32, info: *mut core::ffi::c_void, size: u32, got: *mut u32) -> i32);
fn title(h: HWND) -> String { let mut t = [0u16; 300]; let n = unsafe { GetWindowTextW(h, &mut t) }; String::from_utf16_lossy(&t[..n as usize]) }
fn programs() -> Vec<u32> { let (mut v, mut n) = (vec![0u32; 4096], 0u32); unsafe { windows::Win32::System::ProcessStatus::EnumProcesses(v.as_mut_ptr(), 16384, &mut n); } v.truncate(n as usize / 4); v }
/// Its name, when it was started, by which other one, with what
fn about(pid: u32) -> Option<(String, i64, u32, String, HANDLE)> { unsafe {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid).ok()?;
    let (mut b, mut n) = ([0u16; 600], 600);
    QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(b.as_mut_ptr()), &mut n);
    let name = String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_lowercase();
    let (mut t, mut x) = (FILETIME::default(), [FILETIME::default(); 3]); let [e, k, u] = &mut x;
    GetProcessTimes(p, &mut t, e, k, u);
    let l = |t: FILETIME| ((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) / 10;
    let born = now() - (l(windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime()) - l(t));
    let mut i = [0usize; 6]; NtQueryInformationProcess(p, 0, i.as_mut_ptr() as _, 48, std::ptr::null_mut());
    let mut c = vec![0usize; 4096]; let ok = NtQueryInformationProcess(p, 60, c.as_mut_ptr() as _, 32768, std::ptr::null_mut()) >= 0; // ProcessCommandLineInformation
    let line = if ok { let u = &*(c.as_ptr() as *const UNICODE_STRING); if u.Buffer.0.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(u.Buffer.0, u.Length as usize / 2)) } } else { "?".into() };
    Some((name, born, i[5] as u32, line, p))
} }
/// The windows of a program that a person would call windows
fn windowsOf(app: &str) -> Vec<HWND> { tops().into_iter().filter(|&h| unsafe { IsWindowVisible(h) }.as_bool() && !cloaked(h) && (counts(h) || unsafe { IsIconic(h) }.as_bool()) && unsafe { GetWindowTextLengthW(h) } > 0 && program(h) == app).collect() }
fn twins(s: &[RECT], app: &str, file: &str, how: &str, ms: u32, word: &str, name: &str, state: &str) { unsafe {
    let mut two = windowsOf(app);
    if two.len() < 2 { println!("{name}: {} windows of {app}, two are needed", two.len()); return; }
    two.sort_by_key(|h| h.0 as isize); // the same ones left and right each time
    let two = [two[0], two[1]];
    for (i, h) in two.into_iter().enumerate() {
        ShowWindow(h, SW_RESTORE); Sleep(300);
        let (m, w) = (s[i], s[i].right - s[i].left);
        SetWindowPos(h, None, m.left + w / 2, m.top + 60, w * 2 / 5, (m.bottom - m.top) * 2 / 3, SWP_NOZORDER); Sleep(300);
    }
    if state == "max" { ShowWindow(two[1], SW_MAXIMIZE); }
    front(two[1]); Sleep(500);
    if state == "min" { ShowWindow(two[1], SW_MINIMIZE); Sleep(500); }
    let from = if how == "desktop" { let mut v = HWND::default(); for h in tops() { if let Ok(x) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) { v = x; } } front(two[0]); Sleep(500); icons(v, &s[1]) }
        else if how == "link" { // a window of another program, which has the app open something when it is clicked
            let h = tops().into_iter().find(|&h| title(h) == "Other"); if let Some(h) = h { SetWindowPos(h, None, s[1].left + 80, s[1].top + 200, 600, 400, SWP_NOZORDER); front(two[0]); front(h); } Sleep(500); h }
        else if how == "bar" { front(two[0]); tops().into_iter().find(|&h| class(h) == "RustyBar.Bar" && on(&rect(h), s) == 1) }
        else { let f = folder(file, &s[1]); if state != "still" { front(two[0]); Sleep(700); } f };
    let Some(f) = from else { println!("{name}: nothing to open it from"); return };
    if how == "click" || how == "enter" { front(f); Sleep(500); }
    let short = file.rsplit('\\').next().unwrap();
    let at = if how == "bar" { button(f, short).or_else(|| button(f, &title(two[1]))) } else if how == "link" { Some((s[1].left + 300, s[1].top + 400)) } else { place(f, short).filter(|_| how != "enter") }; // the keys go to the file from there
    if let Some((x, y)) = at { uncovered(x, y); }
    if how != "enter" && at.is_none() { println!("{name}: the file is not there"); }
    if let Ok(a) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) { if let Ok(e) = a.GetFocusedElement() { println!("      the keys go to {:?} {:?} of {:?}, in front {} {}", e.CurrentName(), e.CurrentClassName(), e.CurrentControlType(), program(GetForegroundWindow()), class(GetForegroundWindow())); } }
    let was = two.map(|h| (rect(h), on(&rect(h), s), IsIconic(h).as_bool()));
    let (stop, said) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::<(i64, String)>::new())));
    let t = { let (stop, said, app, word) = (stop.clone(), said.clone(), app.to_string(), word.to_string()); let two = two.map(|h| h.0 as isize); std::thread::spawn(move || {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut known: std::collections::BTreeSet<u32> = programs().into_iter().collect();
        let (mut living, mut titles, mut fg): (Vec<(u32, HANDLE)>, _, _) = (vec![], two.map(|h| title(HWND(h as _))), GetForegroundWindow());
        let who = |h: HWND| two.iter().position(|&k| k == h.0 as isize).map_or_else(|| format!("{} {}", program(h), class(h)), |i| ["the LEFT one", "the RIGHT one"][i].into());
        while !stop.load(SeqCst) {
            for pid in programs() { if known.insert(pid) { if let Some((n, born, by, line, p)) = about(pid) {
                if n == app || !["conhost.exe", "svchost.exe"].contains(&n.as_str()) { said.lock().unwrap().push((born, format!("{n} {pid} started by {by} {}: {}", about(by).map_or("?".into(), |b| b.0), line.chars().take(230).collect::<String>()))); }
                if n == app { living.push((pid, p)); } else { CloseHandle(p); }
            } } }
            living.retain(|(pid, p)| { let over = WaitForSingleObject(*p, 0) == WAIT_OBJECT_0; if over { said.lock().unwrap().push((now(), format!("{pid} ended"))); CloseHandle(*p); } !over });
            for i in 0..2 { let x = title(HWND(two[i] as _)); if x != titles[i] { said.lock().unwrap().push((now(), format!("{} has another title{}", who(HWND(two[i] as _)), if x.contains(&word) { ", the file" } else { "" }))); titles[i] = x; } }
            let f = GetForegroundWindow(); if f != fg { fg = f; said.lock().unwrap().push((now(), format!("in front: {}", who(f)))); }
            Sleep(1);
        }
    }) };
    Sleep(300);
    let from = now();
    if let Some((x, y)) = at { match how { // on a bar the middle button opens one more
        "bar" => { SetCursorPos(x, y); Sleep(500); PRESSED.store(now(), SeqCst); mouse(MOUSEEVENTF_MIDDLEDOWN); Sleep(60); mouse(MOUSEEVENTF_MIDDLEUP); }
        "link" => { click(x, y); shell(file); }
        _ => doubleClick(x, y),
    } } else { press(VK_RETURN); }
    if state == "again" { Sleep(2500); println!("      again"); press(VK_RETURN); }
    Sleep(ms); stop.store(true, SeqCst); t.join();
    let is = two.map(|h| (rect(h), on(&rect(h), s), IsIconic(h).as_bool()));
    let has = two.map(|h| title(h).contains(word));
    let others: Vec<i32> = windowsOf(app).into_iter().filter(|h| !two.contains(h)).map(|h| on(&rect(h), s)).collect();
    let moved: Vec<String> = (0..2).filter(|&i| is[i].1 != was[i].1 && !(is[i].2 || was[i].2)).map(|i| format!("the {} window went to monitor {}", ["left", "right"][i], is[i].1)).collect();
    let good = has[1] && !has[0] && moved.is_empty() && others.is_empty() && !is[1].2;
    println!("{} {name}: the file is in {}{}{}", if good { "RIGHT" } else { "WRONG" }, match has { [true, true] => "both windows", [true, false] => "the left window", [false, true] => "the right window", _ => "neither" },
        if moved.is_empty() { String::new() } else { format!("; {}", moved.join(", ")) }, if others.is_empty() { String::new() } else { format!("; new windows on {others:?}") });
    if std::env::var("STEPS").is_ok() || !good { let mut v = said.lock().unwrap().clone(); v.sort_by_key(|x| x.0); let p = PRESSED.load(SeqCst); for (t, x) in v { println!("      {:>8.1} {x}", (t - p) as f64 / 1000.0); } println!("      before {was:?}, after {is:?}, asked at {:.1}", (from - p) as f64 / 1000.0); }
    if how == "click" || how == "enter" { PostMessageW(Some(f), WM_CLOSE, WPARAM(0), LPARAM(0)); Sleep(500); }
    for h in windowsOf(app) { if !two.contains(&h) { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } }
    Sleep(500);
} }

fn info(h: HWND) -> String { unsafe {
    let t = GetWindowThreadProcessId(h, None);
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    GetGUIThreadInfo(t, &mut g);
    let name = |w: HWND| if w.0.is_null() { "none".to_string() } else { format!("{}{}", class(w), if w == h { " itself" } else { "" }) };
    format!("in front {}, flags {:x}, active {}, focus {}, dpi {}", if GetForegroundWindow() == h { "yes".into() } else { class(GetForegroundWindow()) }, g.flags.0, name(g.hwndActive), name(g.hwndFocus), GetDpiForWindow(h))
} }
fn chosen(h: HWND, name: &str) -> String { unsafe {
    let Ok(a) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return String::new() };
    let focused = a.GetFocusedElement().map(|e| format!("{} of type {}", e.CurrentName().unwrap_or_default(), e.CurrentControlType().unwrap_or_default().0 - 50000)).unwrap_or("nothing".into());
    let is = |p: UIA_PROPERTY_ID| -> String {
        let f = || -> windows::core::Result<bool> { let e = a.ElementFromHandle(h)?; let c = a.CreateAndCondition(&a.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(BSTR::from(name)))?, &a.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ListItemControlTypeId.0))?)?; bool::try_from(&e.FindFirst(TreeScope_Descendants, &c)?.GetCurrentPropertyValue(p)?) };
        f().map_or("?".into(), |v| v.to_string())
    };
    format!("focus on \"{focused}\", {name} selected {}, has focus {}", is(UIA_SelectionItemIsSelectedPropertyId), is(UIA_HasKeyboardFocusPropertyId))
} }
fn child(h: HWND, name: &str) -> Option<HWND> { unsafe {
    let mut c = FindWindowExW(Some(h), None, None, None);
    while let Ok(x) = c { if class(x) == name { return Some(x); } if let Some(y) = child(x, name) { return Some(y); } c = FindWindowExW(Some(h), Some(x), None, None); }
    None
} }
/// Whether a folder window still hears the keys after it was moved in several ways
fn keys(s: &[RECT], mode: i32, file: &str, how: &str) { unsafe {
    let old: Vec<isize> = tops().iter().map(|h| h.0 as isize).collect();
    let (o, m0, m1) = (old.clone(), s[0], s[1]);
    let t = std::thread::spawn(move || {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let jump = |h: HWND, x: i32, y: i32| { SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING); };
        let nap = || std::thread::sleep(std::time::Duration::from_micros(200));
        let from = now(); let mut said = vec![];
        loop {
            let mut h = HWND::default(); let mut new = None;
            while let Ok(n) = FindWindowExW(None, Some(h), w!("CabinetWClass"), None) { h = n; if !o.contains(&(h.0 as isize)) { new = Some(h); break; } }
            if let Some(h) = new {
                let made = now();
                let until = |what: &dyn Fn() -> bool| { while !what() && now() - made < 5_000_000 { nap(); } (now() - made) / 1000 };
                let there = (m1.left + 200, m1.top + 200);
                let side = (m0.left + 200, m0.bottom.max(m1.bottom) + 64);
                if (2..10).contains(&mode) && mode != 4 { jump(h, side.0, side.1); }
                let shown = || IsWindowVisible(h).as_bool() && !cloaked(h);
                match mode {
                    1 | 2 => jump(h, there.0, there.1),
                    3 | 4 => { said.push(format!("shown {} ms", until(&shown))); jump(h, there.0, there.1); }
                    5 => { said.push(format!("tab {} ms", until(&|| child(h, "ShellTabWindowClass").is_some()))); jump(h, there.0, there.1); }
                    6 => { said.push(format!("view {} ms", until(&|| child(h, "SHELLDLL_DefView").is_some()))); jump(h, there.0, there.1); }
                    7 => { said.push(format!("list {} ms", until(&|| child(h, "SHELLDLL_DefView").is_some_and(|v| child(v, "DirectUIHWND").is_some())))); jump(h, there.0, there.1); }
                    8 => { said.push(format!("answers {} ms", { let mut r = 0; SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_BLOCK, 5000, Some(&mut r)); (now() - made) / 1000 })); jump(h, there.0, there.1); }
                    _ => {}
                }
                said.push(format!("moved {} ms", (now() - made) / 1000));
                said.push(format!("shown {} ms at {:?}", until(&shown), { let r = rect(h); (r.left, r.top, r.right, r.bottom) }));
                return Some((h.0 as isize, said));
            }
            if now() - from > 8_000_000 { return None; }
            nap();
        }
    });
    let args = if how == "plain" { HSTRING::from(format!("/n,\"{}\"", file.rsplit_once('\\').unwrap().0)) } else { HSTRING::from(format!("/n,/select,\"{file}\"")) };
    ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, PCWSTR::null(), SW_SHOWNORMAL);
    let Some((h, said)) = t.join().unwrap() else { println!("KEYS {mode}: no folder"); return };
    let h = HWND(h as _);
    Sleep(2500);
    println!("KEYS {mode} {how}: {said:?}, now on {}{}; {}", on(&rect(h), s), if IsZoomed(h).as_bool() { ", maximized" } else { "" }, info(h));
    let say = |what: &str| println!("     {what}: {}", chosen(h, "quick"));
    let enter = |what: &str| { let old = tops(); press(VK_RETURN); Sleep(1500); let new: Vec<HWND> = tops().into_iter().filter(|x| !old.contains(x) && program(*x) == "testapp.exe" && IsWindowVisible(*x).as_bool()).collect(); println!("     {what}: {}", if new.is_empty() { "NOTHING" } else { "opened" }); let any = !new.is_empty(); for n in &new { PostMessageW(Some(*n), WM_CLOSE, WPARAM(0), LPARAM(0)); } Sleep(500); front(h); any };
    say("at first");
    if !enter("Enter") {
        press(VK_END); Sleep(300); say("after End");
        press(VK_HOME); Sleep(300); say("after Home");
        for k in [VK_Q, VK_U, VK_I] { press(k); } Sleep(1200); say("after typing its name"); enter("Enter then");
        press(VK_TAB); Sleep(300); say("after Tab");
    }
    if how == "max" && !IsZoomed(h).as_bool() { ShowWindow(h, SW_MAXIMIZE); Sleep(800); }
    if how == "last" { ShowWindow(h, SW_RESTORE); Sleep(800); }
    PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); Sleep(800);
} }

fn main() { unsafe {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let a: Vec<String> = std::env::args().collect();
    let s = screens();
    let arg = |i: usize| a.get(i).cloned().unwrap_or_default();
    match arg(1).as_str() {
        "teach" => {
            let (m, old) = (s[arg(3).parse::<usize>().unwrap()], tops());
            shell(&arg(2));
            let wait: u32 = arg(6).parse().unwrap_or(5000);
            Sleep(wait);
            let Some(h) = tops().into_iter().find(|h| !old.contains(h) && IsWindowVisible(*h).as_bool() && !cloaked(*h) && counts(*h) && GetWindowTextLengthW(*h) > 0) else { println!("teach {}: no window", arg(5)); return };
            ShowWindow(h, SW_RESTORE); Sleep(200);
            SetWindowPos(h, None, m.left + 200, m.top + 120, 900, 640, SWP_NOZORDER); Sleep(400);
            if arg(4) == "max" { ShowWindow(h, SW_MAXIMIZE); Sleep(700); }
            println!("teach {}: {} {} on {} {}", arg(5), program(h), class(h), on(&rect(h), &s), if IsZoomed(h).as_bool() { "max" } else { "normal" });
            Sleep(500); PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); Sleep(2000);
        }
        "open" => {
            let (file, how, right, ms, name) = (arg(2), arg(3), arg(4).parse::<usize>().unwrap(), arg(5).parse::<u32>().unwrap(), arg(6));
            let all = tops();
            let from = match how.as_str() {
                "bar" => tops().into_iter().find(|&h| class(h) == "RustyBar.Bar" && on(&rect(h), &s) == right as i32),
                "desktop" => desktop(&s[right]),
                _ => folder(&file, &s[right]),
            };
            let Some(f) = from else { println!("{name}: nothing to open it from"); return };
            let r = rect(f);
            if how == "click" || how == "enter" { uncovered((r.left + r.right) / 2, (r.top + r.bottom) / 2); front(f); Sleep(300); }
            let at = match how.as_str() { "bar" => button(f, &file), "enter" => None, _ => place(f, file.rsplit('\\').next().unwrap()) };
            if let (Some((x, y)), false) = (at, how == "click") { uncovered(x, y); }
            if how != "enter" && at.is_none() { println!("{name}: the file is not in the folder window"); }
            let (stop, seen, drawn) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::<Seen>::new())), Arc::new(Mutex::new(Vec::<Drawn>::new())));
            let old: Vec<isize> = tops().iter().map(|h| h.0 as isize).collect();
            let mut t = vec![];
            for i in 0..s.len() { let (s, d, p) = (s.clone(), drawn.clone(), stop.clone()); t.push(std::thread::spawn(move || film(i, s, d, p))); }
            { let (o, n, p) = (old.clone(), seen.clone(), stop.clone()); t.push(std::thread::spawn(move || watch(o, n, p))); }
            Sleep(700);
            let from = now();
            if let Some((x, y)) = at { if how == "bar" { click(x, y); } else { doubleClick(x, y); } let mut p = POINT::default(); let ok = GetCursorPos(&mut p); let u = WindowFromPoint(p); if (p.x, p.y) != (x, y) || GetAncestor(u, GA_ROOT) != GetAncestor(f, GA_ROOT) { println!("{name}: meant {x},{y}, clicked {},{} {ok:?} on {} {}", p.x, p.y, program(u), class(GetAncestor(u, GA_ROOT))); } } else { press(VK_RETURN); }
            Sleep(ms);
            stop.store(true, SeqCst); for x in t { x.join(); }
            let ms = |t: i64| format!("{:.1}", (t - from) as f64 / 1000.0);
            let mut wrongs: Vec<(i64, i64, RECT)> = vec![];
            // What came before the file was opened is late from something else
            for w in seen.lock().unwrap().iter().filter(|w| w.counts && w.steps[0].0 >= PRESSED.load(SeqCst) && w.steps.iter().any(|x| x.1.visible && !x.1.cloaked)) {
                let (mut bad, mut good, mut first, mut end) = (0, 0, 0, -1);
                for i in 0..w.steps.len() {
                    let (t, st) = &w.steps[i];
                    if !st.visible || st.cloaked { continue; }
                    let r = RECT { left: st.r.0, top: st.r.1, right: st.r.2, bottom: st.r.3 };
                    if r.right - r.left < 60 || r.bottom - r.top < 40 { continue; }
                    let (m, to) = (on(&r, &s), w.steps.get(i + 1).map_or(from + 1000 * arg(5).parse::<i64>().unwrap(), |x| x.0));
                    if m < 0 { continue; }
                    if first == 0 { first = *t; }
                    end = m;
                    if m == right as i32 { good += to - t; } else { bad += to - t; wrongs.push((*t, to, r)); }
                }
                println!("{} {:22} {:24} made {:>7} seen {:>7} wrong for {:>7} ms, ends on {}", if end < 0 { "-----" } else if end != right as i32 { "STAYS" } else if bad > 0 { "FLASH" } else { "ok   " }, name, format!("{} {}", w.name, w.class).chars().take(48).collect::<String>(), ms(w.steps[0].0), if first == 0 { "never".into() } else { ms(first) }, bad as f64 / 1000.0, if end == right as i32 { "the right one" } else { "the wrong one" });
                if std::env::var("STEPS").is_ok() || bad > 0 { for (t, x) in w.steps.iter().take(24) { println!("        {:>8} {}{}{} {:?} caption {}", ms(*t), if x.visible { "visible" } else { "hidden" }, if x.cloaked { " cloaked" } else { "" }, if x.zoomed { " max" } else { "" }, x.r, x.style & WS_CAPTION.0 == WS_CAPTION.0); } }
                let _ = good;
            }
            // pictures of the wrong monitor in which something of the size of a window was drawn while one was there
            let d = drawn.lock().unwrap();
            let big: Vec<_> = d.iter().filter(|x| x.screen != right && x.at >= from && x.r.right - x.r.left >= 200 && x.r.bottom - x.r.top >= 100).collect();
            let mut times: Vec<i64> = big.iter().map(|x| x.at).collect(); times.dedup();
            // The window is in a picture if that looks different there than the last one before it came
            let mut shown = std::collections::BTreeSet::new();
            for (a, b, r) in &wrongs { for i in 0..s.len() { if i == right { continue; }
                let o = s[i];
                let r = RECT { left: r.left.max(o.left) - o.left + 12, top: r.top.max(o.top) - o.top + 12, right: r.right.min(o.right) - o.left - 12, bottom: r.bottom.min(o.bottom - 60) - o.top - 12 };
                let Some(before) = d.iter().filter(|x| x.screen == i && x.at < *a).next_back() else { continue };
                for x in d.iter().filter(|x| x.screen == i && x.at >= *a && x.at <= *b + 20000) { let p = x.picture.differs(&before.picture, &r); if p >= 30 { shown.insert((x.at, p)); } }
            } }
            if !wrongs.is_empty() { println!("      {name}: seen in {} pictures of the wrong monitor {:?}", shown.len(), shown.iter().map(|x| (ms(x.0), x.1)).take(6).collect::<Vec<_>>()); }
            println!("      {name}: {} pictures of the wrong monitor changed{}; {} of the right one", times.len(), times.first().map_or(String::new(), |a| format!(" from {} to {}, first {:?}", ms(*a), ms(*times.last().unwrap()), { let r = big[0].r; (r.left, r.top, r.right, r.bottom) })), d.iter().filter(|x| x.screen == right && x.at >= from).count());
            closeNew(&all);
        }
        "twins" => twins(&s, &arg(2), &arg(3), &arg(4), arg(6).parse().unwrap_or(6000), &arg(7), &arg(8), &arg(9)),
        "ids" => for h in windowsOf(&arg(2)) { // TEMPORARY
            let p: windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore = windows::Win32::UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow(h).unwrap();
            let v = p.GetValue(&windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID).unwrap();
            println!("ID {} of {}", v, title(h));
        },
        "keys" => keys(&s, arg(2).parse().unwrap(), &arg(3), &arg(4)),
        _ => println!("flash open|teach|twins, see its first lines"),
    }
} }
