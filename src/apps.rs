//! Port of src/apps.cpp
//! Which windows exist, which program each belongs to, its icon, and moving it.
use crate::common::*;
use std::ffi::c_void;
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand};
use windows::Win32::Storage::FileSystem::{DeleteFileW, GetFileAttributesW, FILE_FLAGS_AND_ATTRIBUTES, INVALID_FILE_ATTRIBUTES};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE, RRF_RT_ANY, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThread, OpenProcess, QueryFullProcessImageNameW, SetThreadPriority, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::HiDpi::{GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor, GetWindowDpiAwarenessContext, DPI_AWARENESS_PER_MONITOR_AWARE, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItem2, IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SHGetFileInfoW, ShellLink, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_System, FOLDERID_SystemX86, FOLDERID_Windows, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
};

pub static g_windows: List<Win> = List::new(); // in first-seen order

pub fn isCloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut u32 as *mut c_void, 4).is_ok() && c != 0 }
}

// The rules Windows uses for giving a window a taskbar button.
pub fn isAppWindow(h: HWND, needTitle: bool) -> bool { unsafe { IsWindowVisible(h).as_bool() && !isCloaked(h) && wouldBeAppWindow(h, needTitle) } }
/// The same for a window that cannot be seen yet
pub fn wouldBeAppWindow(h: HWND, needTitle: bool) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_APPWINDOW.0 == 0 {
            if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 { return false; }
            let owner = GetWindow(h, GW_OWNER).unwrap_or_default();
            if !owner.0.is_null() && IsWindowVisible(owner).as_bool() { return false; }
            if !owner.0.is_null() && !IsIconic(h).as_bool() && !needTitle { return false; }
        }
        if needTitle && GetWindowTextLengthW(h) == 0 { return false; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() { return false; }
    }
    let c = className(h);
    c != "Progman" && c != "WorkerW" && c != "Shell_TrayWnd" && c != "Shell_SecondaryTrayWnd" &&
        c != "Windows.UI.Core.CoreWindow"
}

fn propString(ps: &IPropertyStore, k: &PROPERTYKEY) -> WString {
    unsafe {
        if let Ok(v) = ps.GetValue(k) { // clears itself
            let i = &v.Anonymous.Anonymous;
            if i.vt == VT_LPWSTR { return WString::fromPtr(i.Anonymous.pwszVal.0); }
        }
    }
    WString::new()
}

fn windowProps(h: HWND) -> Option<IPropertyStore> { unsafe { SHGetPropertyStoreForWindow(h).ok() } }

/// GetApplicationUserModelId, looked up because Wine, where the tests run, does not have it
pub unsafe fn packagedId(p: HANDLE, len: &mut u32, buf: *mut u16) -> bool {
    type Call = unsafe extern "system" fn(HANDLE, *mut u32, *mut u16) -> u32;
    static call: std::sync::OnceLock<Option<Call>> = std::sync::OnceLock::new(); // the thread that waits for Start asks as well
    let found = call.get_or_init(|| unsafe {
        let k = windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::w!("kernel32.dll")).ok()?;
        windows::Win32::System::LibraryLoader::GetProcAddress(k, windows::core::s!("GetApplicationUserModelId")).map(|f| std::mem::transmute::<_, Call>(f))
    });
    found.is_some_and(|f| f(p, len, buf) == 0)
}
/// The program of a window, with its folder. Much quicker than all about its app.
pub fn exeOf(h: HWND) -> WString {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return WString::new() };
        let (mut buf, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { WString(buf[..n as usize].to_vec()) } else { WString::new() }
    }
}
pub fn appOf(h: HWND) -> App {
    let mut a = App::default();
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 1024];
            let mut n = 1024u32;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut n).is_ok() { a.target = WString(buf[..n as usize].to_vec()); }
            let mut len = 1024u32;
            if packagedId(p, &mut len, buf.as_mut_ptr()) { a.aumid = WString::upTo0(&buf); }
            let _ = CloseHandle(p);
        }
    }
    if let Some(ps) = windowProps(h) {
        let id = propString(&ps, &PKEY_AppUserModel_ID);
        if !id.empty() { a.aumid = id; }
        // Web apps and browser profiles say how they want to be started again.
        let cmd = propString(&ps, &PKEY_AppUserModel_RelaunchCommand);
        if !cmd.empty() && a.aumid.findc('!', 0) == NPOS {
            let quoted = cmd[0] == b'"' as u16;
            let end = if quoted { cmd.findc('"', 1) } else { cmd.findc(' ', 0) };
            let exe = if quoted { cmd.substrn(1, if end == NPOS { end } else { end - 1 }) } else { cmd.substrn(0, end) };
            if unsafe { GetFileAttributesW(&exe.h()) } != INVALID_FILE_ATTRIBUTES {
                let mut rest = if end == NPOS { cmd.size() } else { end + 1 };
                while rest < cmd.size() && cmd[rest] == b' ' as u16 { rest += 1; }
                a.args = cmd.substr(rest);
                if lower(&exe) != lower(&a.target) { a.target = exe; }
            }
        }
    }
    #[cfg(RUSTYBAR_TEST)] if baseName(&a.target) == "webapp.exe" { a.aumid = w("Chrome._crx_test"); }
    a.dir = dirName(&a.target);
    a.name = baseName(&a.target);
    let dot = a.name.rfindc('.');
    if dot != NPOS { a.name.resize(dot); }
    a
}

fn isWebApp(a: &App) -> bool { a.aumid.find("_crx_", 0) != NPOS || a.args.find("--app-id=", 0) != NPOS }
pub fn isStoreApp(a: &App) -> bool { a.aumid.findc('!', 0) != NPOS }

/// Under which names Windows knows the picture of a browser's web app, the ones of its pins first; None for any other app. Its window can
/// come with the logo of the browser, and its program is the browser itself, so neither of them says what it is.
pub fn webAppIds(a: &App, pins: &[Pins]) -> Option<Vec<WString>> {
    let web = isWebApp(a);
    let mut ids: Vec<WString> = vec![];
    let mut pinned = pins.iter().flat_map(|m| m.apps.iter()).filter(|p| (web || isWebApp(p)) && sameApp(p, a)).peekable();
    let web = web || pinned.peek().is_some();
    for p in pinned {
        if !p.aumid.empty() && !ids.contains(&p.aumid) { ids.push(p.aumid.clone()); }
    }
    if a.aumid.find("_crx_", 0) != NPOS && !ids.contains(&a.aumid) { ids.push(a.aumid.clone()); }
    web.then_some(ids)
}
/// The same text, whatever the size of its letters. Nothing is copied: the bars compare apps thousands of times for one picture.
pub fn sameLetters(a: &[u16], b: &[u16]) -> bool {
    fn small(c: u16) -> u16 {
        if c < 128 { return (c as u8).to_ascii_lowercase() as u16; }
        let mut one = [c];
        unsafe { CharLowerBuffW(&mut one); } // as lower() does
        one[0]
    }
    a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| x == y || small(x) == small(y))
}
/// Folder and name of a path, like dirName and baseName
fn parted(path: &[u16]) -> (&[u16], &[u16]) {
    match path.iter().rposition(|&c| c == b'\\' as u16 || c == b'/' as u16) { Some(i) => (&path[..i], &path[i + 1..]), None => (&[], path) }
}
// Explorer's program shows more than folders. The control panel and others come with an ID of their own, and are apps of their own on Windows' taskbar too.
fn isExplorer(name: &[u16]) -> bool { "explorer.exe".units(|n| sameLetters(name, n)) }
fn showsFolders(a: &App) -> bool { a.aumid.empty() || "microsoft.windows.explorer".units(|n| sameLetters(&a.aumid, n)) }
pub fn sameApp(pin: &App, run: &App) -> bool {
    if !pin.aumid.empty() && sameLetters(&pin.aumid, &run.aumid) { return true; }
    if isWebApp(pin) || isWebApp(run) { return isWebApp(pin) && isWebApp(run) && pin.args == run.args && !pin.args.empty(); }
    if isStoreApp(pin) && isStoreApp(run) { return false; }
    let (a, b) = (&pin.target[..], &run.target[..]);
    let ((dirA, nameA), (dirB, nameB)) = (parted(a), parted(b));
    if a.is_empty() || b.is_empty() || "applicationframehost.exe".units(|n| sameLetters(nameB, n)) { return false; }
    if sameLetters(a, b) { return !isExplorer(nameB) || (showsFolders(pin) && showsFolders(run)); }
    // Discord, Slack and similar start through a program one folder above the real one.
    ("update.exe".units(|n| sameLetters(nameA, n)) || (sameLetters(nameA, nameB) && sameLetters(dirA, parted(dirB).0))) &&
        b.len() > dirA.len() && b[dirA.len()] == b'\\' as u16 && sameLetters(&b[..dirA.len()], dirA)
}

pub fn resolveShortcut(lnk: &WString) -> App {
    let mut a = App::default();
    a.name = baseName(lnk);
    if a.name.size() > 4 { let n = a.name.size() - 4; a.name.resize(n); }
    unsafe {
        let sl: IShellLinkW = match CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) { Ok(s) => s, Err(_) => return a };
        if let Ok(pf) = sl.cast::<IPersistFile>() {
            if pf.Load(&lnk.h(), STGM_READ).is_ok() {
                let mut b = [0u16; 2048];
                // Through the table, because GetPath says S_FALSE when there is no path
                if (sl.vtable().GetPath)(sl.as_raw(), PWSTR(b.as_mut_ptr()), 2048, std::ptr::null_mut(), 0) == S_OK { a.target = WString::upTo0(&b); }
                b[0] = 0;
                if sl.GetArguments(&mut b).is_ok() { a.args = WString::upTo0(&b); }
                b[0] = 0;
                if sl.GetWorkingDirectory(&mut b).is_ok() {
                    let mut x = [0u16; 2048];
                    ExpandEnvironmentStringsW(PCWSTR(b.as_ptr()), Some(&mut x));
                    a.dir = WString::upTo0(&x);
                }
                if let Ok(ps) = sl.cast::<IPropertyStore>() { a.aumid = propString(&ps, &PKEY_AppUserModel_ID); }
            }
        }
    }
    // The File Explorer pin points at a shell folder rather than a program.
    if a.target.empty() && (a.aumid.empty() || lower(&a.aumid) == "microsoft.windows.explorer") {
        a.target = windowsDir() + "\\explorer.exe";
        a.args.clear();
    }
    a
}

// ---- icons ---------------------------------------------------------------
// GDI+ wants colours already multiplied by their opacity. Where one is larger than that, drawing
// overflows and leaves pixels in wrong colours at the edges.
fn multiplied(px: &mut [u32]) {
    let (mut edges, mut over) = (0usize, 0usize);
    for &c in px.iter() {
        let (a, top) = (c >> 24, max(max(c >> 16 & 255, c >> 8 & 255), c & 255));
        edges += (a > 0 && a < 255) as usize;
        over += (a < 255 && top > a + 12) as usize;
    }
    let plain = over * 5 > edges; // it was never done
    for c in px.iter_mut() {
        let a = *c >> 24;
        let mut out = a << 24;
        for s in [16, 8, 0] { let v = *c >> s & 255; out |= (if plain { (v * a + 127) / 255 } else { min(v, a) }) << s; }
        *c = out;
    }
}
fn infoOf(w: i32, h: i32) -> BITMAPINFO {
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
    bi
}
/// The pixels into a new bitmap; false when it cannot be written to
fn filled(out: &Bitmap, px: &[u32], w: i32, h: i32) -> bool {
    let mut d = BitmapData::default();
    let r = Rect::new(0, 0, w, h);
    if out.LockBits(&r, ImageLockModeWrite, PixelFormat32bppPARGB, &mut d) != Ok_ { return false; }
    for y in 0..h as isize { unsafe { std::ptr::copy_nonoverlapping(px.as_ptr().offset(y * w as isize) as *const u8, (d.Scan0 as *mut u8).offset(y * d.Stride as isize), w as usize * 4); } }
    out.UnlockBits(&mut d);
    true
}
fn fromHBitmap(hb: HBITMAP) -> BitmapPtr {
    let mut bm = BITMAP::default();
    if unsafe { GetObjectW(hb.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void)) } == 0 || bm.bmWidth < 8 { return None; }
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let mut bi = infoOf(w, h);
    let mut px = vec![0u32; (w * h) as usize];
    unsafe {
        let dc = GetDC(None);
        GetDIBits(dc, hb, 0, h as u32, Some(px.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
    }
    if px.iter().all(|&c| c == 0) { return None; } // nothing in it
    let alpha = px.iter().any(|&c| c >> 24 != 0);
    if !alpha { for c in px.iter_mut() { *c |= 0xFF000000; } }
    multiplied(&mut px);
    let out = Arc::new(Bitmap::new(w, h, PixelFormat32bppPARGB));
    if !filled(&out, &px, w, h) { return None; }
    Some(out)
}

// Draw on black and on white; the difference between the two is the transparency.
// This handles every icon format, old mask-only ones included.
pub fn iconToBitmap(ic: HICON) -> BitmapPtr { let (w, h, px) = iconPixels(ic)?; bitmapOf(&px, w, h) }
pub fn bitmapOf(px: &[u32], w: i32, h: i32) -> BitmapPtr {
    let b = Arc::new(Bitmap::new(w, h, PixelFormat32bppPARGB));
    if filled(&b, px, w, h) { Some(b) } else { None }
}
/// its size and its pixels, premultiplied
pub fn iconPixels(ic: HICON) -> Option<(i32, i32, Vec<u32>)> {
    unsafe {
        let mut ii = ICONINFO::default();
        if ic.0.is_null() || GetIconInfo(ic, &mut ii).is_err() { return None; }
        let coloured = !ii.hbmColor.0.is_null();
        let mut bm = BITMAP::default();
        GetObjectW(if coloured { ii.hbmColor } else { ii.hbmMask }.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
        let (w, h) = (bm.bmWidth, if coloured { bm.bmHeight } else { bm.bmHeight / 2 });
        if coloured { let _ = DeleteObject(ii.hbmColor.into()); }
        let _ = DeleteObject(ii.hbmMask.into());
        if w <= 0 || h <= 0 || w > 512 { return None; }
        let bi = infoOf(w, h);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dc = CreateCompatibleDC(None);
        let mut out = None;
        if let Ok(dib) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, dib.into());
            let n = (w * h) as usize;
            let mut black = vec![0u32; n];
            let bits = bits as *mut u32;
            std::ptr::write_bytes(bits as *mut u8, 0, n * 4);
            let _ = DrawIconEx(dc, 0, 0, ic, w, h, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            std::ptr::copy_nonoverlapping(bits, black.as_mut_ptr(), n);
            std::ptr::write_bytes(bits as *mut u8, 0xFF, n * 4);
            let _ = DrawIconEx(dc, 0, 0, ic, w, h, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            for i in 0..n {
                let diff = max(0, (*bits.add(i) >> 8 & 255) as i32 - (black[i] >> 8 & 255) as i32);
                black[i] = (black[i] & 0xFFFFFF) | ((255 - diff) as u32) << 24;
            }
            // Nothing to see: an empty icon, or one that its program has already destroyed.
            if black.iter().any(|&c| c >> 24 > 8) {
                multiplied(&mut black);
                out = Some((w, h, black));
            }
            SelectObject(dc, old);
            let _ = DeleteObject(dib.into());
        }
        let _ = DeleteDC(dc);
        out
    }
}

// ---- what people chose per app: one line each in a file that the bars and the designer share ----
#[derive(Clone, Default)] pub struct ChoiceRow { pub app: App, pub value: WString }
pub fn choicesOf(t: &WString) -> Vec<ChoiceRow> {
    let mut rows = vec![];
    let mut a = 0;
    while a < t.size() {
        let b = min(t.findc('\n', a), t.size());
        let mut f = vec![WString::new()];
        for i in a..b { if t[i] == b'\t' as u16 { f.push(WString::new()); } else if t[i] != b'\r' as u16 { f.last_mut().unwrap().push(t[i]); } }
        if f.len() == 6 {
            let mut f = f.into_iter();
            let mut next = || f.next().unwrap();
            let app = App { name: next(), target: next(), args: next(), aumid: next(), dir: next() };
            rows.push(ChoiceRow { app, value: next() });
        }
        a = b + 1;
    }
    rows
}
pub fn choicesText(rows: &[ChoiceRow]) -> WString {
    let mut t = WString::new();
    for r in rows {
        for (x, end) in [(&r.app.name, "\t"), (&r.app.target, "\t"), (&r.app.args, "\t"), (&r.app.aumid, "\t"), (&r.app.dir, "\t"), (&r.value, "\r\n")] { t += oneLine(x); t += end; }
    }
    t
}
pub fn choiceOf(rows: &[ChoiceRow], a: &App) -> WString { rows.iter().find(|r| sameApp(&r.app, a) || sameApp(a, &r.app)).map_or(WString::new(), |r| r.value.clone()) }
struct AppChoices { file: &'static str, rows: Vec<ChoiceRow>, read: bool }
impl AppChoices {
    const fn new(file: &'static str) -> Self { AppChoices { file, rows: Vec::new(), read: false } }
    fn load(&mut self) -> bool { // false: the file is there but cannot be read, and what is here stays
        self.read = true;
        match keptRead(self.file) { Kept::Busy => return false, Kept::Text(t) => self.rows = choicesOf(&t), _ => self.rows.clear() }
        true
    }
    fn of(&mut self, a: &App) -> WString { // empty: nothing chosen
        if !self.read { self.load(); }
        choiceOf(&self.rows, a)
    }
    fn set(&mut self, a: &App, value: &WString) -> bool {
        if !self.load() { return false; }
        self.rows.retain(|r| !(sameApp(&r.app, a) || sameApp(a, &r.app)));
        if !value.empty() { self.rows.push(ChoiceRow { app: a.clone(), value: value.clone() }); }
        let t = choicesText(&self.rows);
        if self.file == "last.txt" { return writeText(keptPath(self.file), t); } // written often, and nobody chose it
        let ok = keptWrite(self.file, &t);
        if !ok { self.load(); } // what counts is what will be there the next time
        ok
    }
}
static g_ownIcons: G<AppChoices> = G::new(AppChoices::new("icons.txt")); // copies of the pictures are in the folder icons
static g_homes: G<AppChoices> = G::new(AppChoices::new("monitors.txt"));
static g_last: G<AppChoices> = G::new(AppChoices::new("last.txt"));
static g_ownPictures: G<BTreeMap<WString, BitmapPtr>> = G::new(BTreeMap::new());

pub fn appChoicesLoad() {
    g_ownIcons.get().load();
    g_homes.get().load();
    g_ownPictures.get().clear();
}
pub fn appsWithChoices() -> Vec<App> {
    let mut v = vec![];
    for c in [&g_ownIcons, &g_homes] {
        let mut c = c.get();
        if !c.read { c.load(); }
        for r in &c.rows { v.push(r.app.clone()); }
    }
    v
}
/// The monitors of the apps, chosen and last, for others who decide where windows go
pub fn choicesNow() -> (Vec<ChoiceRow>, Vec<ChoiceRow>) {
    let rows = |c: &G<AppChoices>| { let mut c = c.get(); if !c.read { c.load(); } c.rows.clone() };
    (rows(&g_homes), rows(&g_last))
}
pub fn homeOf(a: &App) -> WString { g_homes.get().of(a) }
pub fn setHome(a: &App, monitor: &WString) -> bool { g_homes.get().set(a, monitor) }
pub fn lastMonitorOf(a: &App) -> WString { g_last.get().of(a) }
pub fn setLastMonitor(mut a: App, id: &WString) {
    if !isWebApp(&a) { a.args.clear(); } // what was opened is nobody's business
    a.name.clear();
    let mut last = g_last.get();
    if last.of(&a) == *id { return; }
    if last.rows.len() > 200 { last.rows.remove(0); }
    last.set(&a, id);
}
pub fn anyHome(monitor: impl Ws) -> bool {
    let monitor = monitor.ws();
    let mut homes = g_homes.get();
    if !homes.read { homes.load(); }
    homes.rows.iter().any(|r| r.value.starts(&monitor))
}
pub fn hasOwnIcon(a: &App) -> bool { !g_ownIcons.get().of(a).empty() }
// The pictures come from outside, so the helper process of pictures.rs reads them, and what it makes of them is all that is ever
// opened here. Until 0.15 the file itself was read, from a copy or from the program: those are brought in once, when they are first needed.
pub fn iconsDir() -> WString { dataDir() + "\\icons\\" }
fn isOurs(file: &WString) -> bool { let d = iconsDir(); lower(file.substrn(0, d.size())) == lower(&d) && file.find_first_of("\\/:", d.size()) == NPOS } // directly in the folder
fn ownIcon(a: &App, px: i32) -> BitmapPtr {
    let file = g_ownIcons.get().of(a);
    if file.empty() { return None; }
    let key = ws!("{}", px) + &file;
    if let Some(b) = g_ownPictures.get().get(&key) { return b.clone(); }
    let kept = isOurs(&file) && file.ends(".mbpic");
    let b = if kept { keptIcon(&file, px).and_then(|p| bitmapOf(&p, px, px)) } else { None };
    if !kept {
        static asked: G<BTreeSet<WString>> = G::new(BTreeSet::new());
        if asked.get().insert(file.clone()) { bringIcon(NewIcon { app: None, from: file, file: WString::new(), then: None }); }
    }
    g_ownPictures.get().insert(key, b.clone());
    b
}
struct NewIcon {
    app: Option<App>, // None: for all that have it already
    from: WString, file: WString, // where it comes from, and what was made of it: empty if nothing
    then: Option<Box<dyn FnOnce(bool)>>,
}
static g_newIcons: Parcels<NewIcon> = Parcels::new();
unsafe extern "system" fn iconProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg != WM_APP { return DefWindowProcW(h, msg, wp, lp); }
    if let Some(n) = g_newIcons.take(wp) { iconCame(n); }
    LRESULT(0)
}
fn bringIcon(n: NewIcon) { // in the background, because the helper takes a moment
    static wnd: G<HWND> = G::new(HWND(std::ptr::null_mut()));
    unsafe {
        if wnd.v().0.is_null() {
            let inst = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
            let class = windows::core::w!("RustyBar.Icons");
            let wc = WNDCLASSW { lpfnWndProc: Some(iconProc), hInstance: inst, lpszClassName: class, ..Default::default() };
            RegisterClassW(&wc);
            wnd.set(CreateWindowExW(WINDOW_EX_STYLE(0), class, windows::core::w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None).unwrap_or_default());
        }
    }
    let both = Sent((wnd.v(), n));
    std::thread::spawn(move || {
        let (to, mut n) = both.take();
        n.file = importIcon(&n.from);
        let _ = g_newIcons.post(to, WM_APP, n);
    });
}
fn iconCame(n: NewIcon) {
    let mut good = !n.file.empty();
    match &n.app {
        Some(a) => good = good && useIcon(a, &n.file),
        None if good => {
            appChoicesLoad(); // somebody can have chosen another one meanwhile
            let those: Vec<App> = g_ownIcons.get().rows.iter().filter(|r| r.value == n.from).map(|r| r.app.clone()).collect();
            for a in &those { useIcon(a, &n.file); }
            g_ownPictures.get().clear();
            if g_mainWnd.v().0.is_null() { iconsChanged(); } else { barsIconsChanged(); }
        }
        None => { // it stays in the list, but the app shows its own. Or another of our processes was faster
            appChoicesLoad();
            if g_ownIcons.get().rows.iter().any(|r| r.value == n.from) { logf!("icons: one that was chosen earlier cannot be read"); }
        }
    }
    if let Some(then) = n.then { then(good); }
}
/// file: one of importIcon, or empty for the app's own icon again
fn useIcon(a: &App, file: &WString) -> bool {
    appChoicesLoad();
    let old = g_ownIcons.get().of(a);
    let good = g_ownIcons.get().set(a, file);
    // Only our own files, and one that the same picture gave to another app has to stay
    if good && isOurs(&old) && !g_ownIcons.get().rows.iter().any(|r| r.value == old) { unsafe { let _ = DeleteFileW(&old.h()); } }
    good
}
pub fn plainIcon(a: &App) -> bool { useIcon(a, &WString::new()) }
/// Takes a picture, an icon or a program from anywhere. then: hears whether there was a picture in it
pub fn setOwnIcon(a: &App, from: &WString, then: Box<dyn FnOnce(bool)>) { bringIcon(NewIcon { app: Some(a.clone()), from: from.clone(), file: WString::new(), then: Some(then) }); }

/// What a function of the shell gave: the text, and its memory is freed. None: it failed or gave nothing
unsafe fn given(r: windows::core::Result<PWSTR>) -> Option<WString> {
    let t = r.ok()?;
    if t.0.is_null() { return None; }
    let s = WString::fromPtr(t.0);
    CoTaskMemFree(Some(t.0 as *const c_void));
    Some(s)
}

static g_names: G<BTreeMap<WString, WString>> = G::new(BTreeMap::new()); // the cache of appName
pub fn appName(a: &App) -> WString {
    // A name somebody chose for the pin is best. Programs such as Steam show their windows from a helper further down in the folder.
    let mut near_: Option<App> = None; // a copy, because the shell is asked below
    let target = lower(&a.target);
    for m in &g_cfg.get().pins {
        for p in &m.apps {
            if p.name.empty() { continue; }
            if sameApp(p, a) { return p.name.clone(); }
            let dir = lower(dirName(&p.target)) + "\\";
            if near_.is_none() && dir.size() > 8 && p.aumid.empty() && p.args.empty() && dir.find("\\windows\\", 0) == NPOS && target.starts(&dir) { near_ = Some(p.clone()); }
        }
    }
    let key = &a.target + "|" + &a.aumid;
    let kept = g_names.get().get(&key).cloned();
    let mut out = kept.unwrap_or_else(|| {
        let b = a.clone();
        match askShell(&(w("name|") + &key), move || Answer::Name(nameInShell(&b))) {
            Some(Answer::Name(n)) => { nameKeep(key, n.clone()); n }
            _ => a.name.clone(), // it comes later
        }
    });
    if let Some(n) = &near_ { if baseName(&target) != baseName(lower(&n.target)) && lower(&out).find("helper", 0) != NPOS { out = n.name.clone(); } }
    out
}
fn nameKeep(key: WString, n: WString) { let mut all = g_names.get(); if all.len() > 500 { all.clear(); } all.insert(key, n); }
/// On any thread, and it can take long
fn nameInShell(a: &App) -> WString {
    let mut out = WString::new();
    const about: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_values(0x0CEF7D53, 0xFA64, 0x11D1, [0xA2, 0x03, 0x00, 0x00, 0xF8, 0x1F, 0xED, 0xEE]), pid: 3 }; // what the program file says it is
    for k in 0..2 {
        if !out.empty() { break; }
        if (if k != 0 { &a.target } else { &a.aumid }).empty() { continue; }
        unsafe {
            let path = if k != 0 { a.target.clone() } else { w("shell:AppsFolder\\") + &a.aumid };
            let item: IShellItem2 = match SHCreateItemFromParsingName(&path.h(), None) { Ok(i) => i, Err(_) => continue };
            if let Some(t) = given(if k != 0 { item.GetString(&about) } else { item.GetDisplayName(SIGDN_NORMALDISPLAY) }) { out = t; }
            if k != 0 && (out.size() < 4 || lower(&out) == lower(&a.name) || lower(&out).find(".exe", 0) != NPOS) { // "fm" says less than the name of the product
                const product: PROPERTYKEY = PROPERTYKEY { fmtid: about.fmtid, pid: 7 };
                if let Some(t) = given(item.GetString(&product)) { if t.size() > 3 { out = t; } }
            }
        }
    }
    if out.empty() || out.size() > 60 { out = a.name.clone(); }
    out
}
static g_icons: G<BTreeMap<WString, (BitmapPtr, u64)>> = G::new(BTreeMap::new()); // the cache of appIcon, and when it was asked
/// Windows does not always know an icon at once, so one that was not there is asked for again.
fn iconKept(key: &WString) -> Option<BitmapPtr> {
    let all = g_icons.get();
    let (b, at) = all.get(key)?;
    (b.is_some() || unsafe { GetTickCount64() }.wrapping_sub(*at) < 20000).then(|| b.clone())
}
/// The icon that this finds; None also while it is still being looked for
fn iconAsked(key: WString, find: impl FnOnce() -> BitmapPtr + Send + 'static) -> BitmapPtr {
    if let Some(b) = iconKept(&key) { return b; }
    let b = match askShell(&(w("icon|") + &key), move || Answer::Icon(find())) { Some(Answer::Icon(b)) => b, _ => None };
    iconKeep(key, b.clone());
    b
}
fn iconKeep(key: WString, b: BitmapPtr) { g_icons.get().insert(key, (b, unsafe { GetTickCount64() })); }
/// WM_ASKED: what the shell has said about icons and names since the last time. false: nothing that is still wanted
pub fn appsAnswered() -> bool {
    let all = asked();
    let any = !all.is_empty();
    for (key, a) in all {
        let key = key.substr(5); // without "icon|", "name|" or "face|"
        match a { Answer::Icon(b) => iconKeep(key, b), Answer::Name(n) => nameKeep(key, n), Answer::Own(own) => { g_own.get().insert(key, own); } }
    }
    any
}
fn shellIcon(path: &WString, px: i32) -> BitmapPtr {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&path.h(), None).ok()?;
        let hb = f.GetImage(sz(px, px), SIIGBF_ICONONLY).ok().filter(|hb| !hb.0.is_null())?;
        let out = fromHBitmap(hb);
        let _ = DeleteObject(hb.into());
        out
    }
}
/// The picture of a web app itself, never that of its browser. None for other apps, and when Windows has none.
pub fn webAppIcon(a: &App, px: i32) -> BitmapPtr {
    let ids = webAppIds(a, &g_cfg.get().pins)?;
    if let Some(own) = ownIcon(a, px) { return Some(own); }
    ids.iter().find_map(|id| {
        let key = w("|") + id + "|" + ws!("{}", px);
        #[cfg(not(RUSTYBAR_TEST))] let find = { let path = w("shell:AppsFolder\\") + id; move || shellIcon(&path, px) };
        #[cfg(RUSTYBAR_TEST)] let find = move || bitmapOf(&vec![0xFFFF0033; (px * px) as usize], px, px); // Wine knows no installed apps
        iconAsked(key, find)
    })
}
pub fn isBrowsersApp(a: &App) -> bool { webAppIds(a, &g_cfg.get().pins).is_some() }
pub fn appIcon(a: &App, px: i32) -> BitmapPtr {
    if let Some(own) = ownIcon(a, px) { return Some(own); }
    if let Some(b) = webAppIcon(a, px) { return Some(b); }
    let key = &a.target + "|" + &a.aumid + "|" + ws!("{}", px);
    let a = a.clone();
    iconAsked(key, move || {
        // Installed apps are looked up by app ID first, which gives the right icon
        // for store apps, web apps and apps started through an updater.
        for p in [if a.aumid.empty() { WString::new() } else { w("shell:AppsFolder\\") + &a.aumid }, a.target.clone()] {
            if p.empty() { continue; }
            if let Some(b) = shellIcon(&p, px) { return Some(b); }
        }
        if a.target.empty() { return None; }
        unsafe {
            let mut fi = SHFILEINFOW::default();
            if SHGetFileInfoW(&a.target.h(), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut fi), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) == 0 || fi.hIcon.0.is_null() { return None; }
            let out = iconToBitmap(fi.hIcon);
            let _ = DestroyIcon(fi.hIcon);
            out
        }
    })
}

// Whose picture a button shows. A window can change its own at any time: File Explorer's is the folder in it, others show what they are busy with.
// Windows' taskbar takes the picture that belongs to the app if Start has the app or its registration says so, and that of the window for all others.
fn registered(name: &WString, what: &str) -> bool { unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &(w("Applications\\") + name).h(), &w(what).h(), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS } }
/// Programs that only run others, such as Java: their windows know better what they are
fn runsOthers(name: &WString) -> bool {
    static hosts: std::sync::OnceLock<WString> = std::sync::OnceLock::new();
    let all = hosts.get_or_init(|| {
        let (mut t, mut n) = ([0u16; 2048], 4096u32);
        let key = windows::core::w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileAssociation");
        let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, windows::core::w!("HostApps"), RRF_RT_REG_SZ, None, Some(t.as_mut_ptr() as *mut c_void), Some(&mut n)) } == ERROR_SUCCESS;
        w(";") + if ok { lower(WString::upTo0(&t)) } else { w("applaunch.exe;dllhost.exe;hh.exe;java.exe;javaw.exe;mmc.exe;mshta.exe;rundll32.exe;winhlp32.exe") } + ";"
    });
    all.find(&(w(";") + lower(name) + ";"), 0) != NPOS || registered(name, "IsHostApp")
}
/// How Start calls a program that has no ID of its own: by its place, with an ID for the folders that every Windows has
pub fn startIds(path: &WString) -> Vec<WString> {
    let mut ids = vec![];
    for f in [FOLDERID_System, FOLDERID_SystemX86, FOLDERID_Windows, FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86] {
        let d = knownFolder(&f) + "\\";
        if d.size() > 3 && path.size() > d.size() && sameLetters(&path[..d.size()], &d) { ids.push(ws!("{{{:?}}}\\", f) + path.substr(d.size())); }
    }
    ids.push(path.clone());
    ids
}
fn inStart(id: &WString) -> bool {
    #[cfg(RUSTYBAR_TEST)] return lower(id).ends("\\listed.exe"); // Wine's Start knows no apps
    #[cfg(not(RUSTYBAR_TEST))] unsafe { SHCreateItemFromParsingName::<_, _, IShellItem2>(&(w("shell:AppsFolder\\") + id).h(), None).is_ok() }
}
/// On any thread, as it asks the shell. pinned: it is on a bar, where its own picture is seen while it is closed
fn hasOwnPicture(a: &App, pinned: bool) -> bool {
    let name = baseName(&a.target);
    if !a.aumid.empty() && inStart(&a.aumid) { return true; }
    if name.empty() { return false; }
    if registered(&name, "TaskbarGroupIcon") || registered(&name, "UseExecutableForTaskbarGroupIcon") { return true; }
    if runsOthers(&name) { return false; }
    (a.aumid.empty() && startIds(&a.target).iter().any(inStart)) || (pinned && unsafe { ExtractIconExW(&a.target.h(), -1, None, None, 0) } > 0) // one without an icon would look like any other
}
static g_own: G<BTreeMap<WString, bool>> = G::new(BTreeMap::new()); // the cache of hasOwnPicture
/// The picture that an app has whatever its windows show. None: only its windows know it, or nobody has found out yet
pub fn faceOf(a: &App, px: i32) -> BitmapPtr {
    if let Some(own) = ownIcon(a, px) { return Some(own); }
    if isBrowsersApp(a) { return webAppIcon(a, px); }
    if isStoreApp(a) || (isExplorer(parted(&a.target).1) && showsFolders(a)) { return appIcon(&pinOf(a).unwrap_or_else(|| a.clone()), px); }
    let pin = pinOf(a);
    let key = &a.target + "|" + &a.aumid + if pin.is_some() { "|pin" } else { "|" };
    let known = g_own.get().get(&key).copied();
    let own = known.or_else(|| {
        let (b, pinned) = (a.clone(), pin.is_some());
        let Some(Answer::Own(own)) = askShell(&(w("face|") + &key), move || Answer::Own(hasOwnPicture(&b, pinned))) else { return None };
        g_own.get().insert(key, own);
        Some(own)
    });
    if own != Some(true) { return None; }
    appIcon(&pin.unwrap_or_else(|| a.clone()), px)
}
/// The pin of that very program: its button shall look the same, open or closed. Not one with another ID, such as that of another profile of a browser
fn pinOf(a: &App) -> Option<App> {
    let cfg = g_cfg.get();
    cfg.pins.iter().flat_map(|m| m.apps.iter()).find(|p| {
        if p.aumid.empty() || a.aumid.empty() { sameLetters(&p.target, &a.target) && sameApp(p, a) } else { sameLetters(&p.aumid, &a.aumid) }
    }).cloned()
}
/// What a button shows for a window, as large as it is drawn
pub fn iconOf(w: &Win, px: i32) -> BitmapPtr {
    if let Some(b) = faceOf(&w.app, px) { return Some(b); }
    let Some(i) = &w.icon else { return appIcon(&w.app, px) };
    // The same picture from the program, when that of the window is too small for this design
    if w.iconLike && i.GetWidth() * 5 < px * 4 { if let Some(big) = appIcon(&w.app, px) { if big.GetWidth() > i.GetWidth() { return Some(big); } } }
    Some(i.clone())
}
/// Whether two icons show the same, whatever their size
pub fn alike(a: &Bitmap, b: &Bitmap) -> bool {
    const N: usize = 16;
    let small = |i: &Bitmap| {
        let to = Bitmap::new(N as i32, N as i32, PixelFormat32bppPARGB);
        let g = Graphics::fromImage(&to);
        g.SetInterpolationMode(InterpolationModeHighQualityBilinear);
        g.SetPixelOffsetMode(PixelOffsetModeHalf);
        g.DrawImageF(i, RectF::new(0, 0, N as i32, N as i32));
        drop(g);
        let mut d = BitmapData::default();
        let mut px = vec![0u32; N * N];
        if to.LockBits(&Rect::new(0, 0, N as i32, N as i32), ImageLockModeRead, PixelFormat32bppPARGB, &mut d) == Ok_ {
            for (y, row) in px.chunks_mut(N).enumerate() { unsafe { std::ptr::copy_nonoverlapping((d.Scan0 as *const u8).offset(y as isize * d.Stride as isize) as *const u32, row.as_mut_ptr(), N); } }
            to.UnlockBits(&mut d);
        }
        px
    };
    let off: u32 = small(a).iter().zip(small(b)).map(|(x, y)| x.to_le_bytes().iter().zip(y.to_le_bytes()).map(|(&p, q)| p.abs_diff(q) as u32).sum::<u32>()).sum();
    off < 16 * (N * N * 4) as u32
}

const kSettles: u64 = 10000; // milliseconds: some programs show their window first and give it its picture later
/// The picture of a window. now: made from is, and kept if the window still has that one. false: it did not answer, so this can be something else than it has
fn windowIcon(h: HWND, a: &App, now: &BitmapPtr, is: &mut usize) -> (BitmapPtr, bool) {
    let was = *is;
    *is = 0;
    if let Some(b) = faceOf(a, 64) { return (Some(b), true); }
    let mut silent = false; // and asking for the other size would only wait once more
    if !isStoreApp(a) && !(isExplorer(parted(&a.target).1) && showsFolders(a)) {
        // Web apps of a browser sometimes name an icon with nothing in it, so each is tried until one shows something.
        for from in 0..4 {
            let mut r = 0usize;
            unsafe {
                match from {
                    0 | 1 => if silent {} else if SendMessageTimeoutW(h, WM_GETICON, WPARAM(if from == 0 { ICON_BIG } else { ICON_SMALL2 } as usize), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 60, Some(&mut r)).0 == 0 { r = 0; silent = true; },
                    2 => r = GetClassLongPtrW(h, GCLP_HICON),
                    _ => r = GetClassLongPtrW(h, GCLP_HICONSM),
                }
            }
            if silent && now.is_some() { *is = was; return (now.clone(), false); }
            if r == 0 { continue; }
            if r == was && now.is_some() { *is = r; return (now.clone(), true); }
            if let Some(b) = iconToBitmap(HICON(r as *mut c_void)) { *is = r; return (Some(b), !silent); }
            static told: G<BTreeSet<(usize, i32)>> = G::new(BTreeSet::new());
            if told.get().len() < 100 && told.get().insert((h.0 as usize, from)) { logf!("{} names an icon with nothing in it ({}), so another one is used", baseName(&a.target), from); }
        }
    }
    (appIcon(a, 32).or_else(|| now.clone()), !silent) // better the one it had than none
}

// ---- window list ---------------------------------------------------------
pub fn findWin(h: HWND) -> Option<Rc<Win>> { g_windows.find(|w| w.hwnd == h) } // as it is now; what happens to it later does not show
pub fn changeWin(h: HWND, how: impl FnOnce(&mut Win)) { g_windows.change(|w| w.hwnd == h, how); }
pub fn setFlash(h: HWND, on: bool) { changeWin(h, |w| w.flash = on); }
pub fn forgetIcon(h: HWND) { changeWin(h, |w| w.iconOld = true); }

fn placement() -> WINDOWPLACEMENT { WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() } }
fn info(m: HMONITOR) -> Option<MONITORINFO> {
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() { Some(i) } else { None }
}

pub fn monitorOf(h: HWND) -> HMONITOR {
    if let Some(m) = headsFor(h) { return m; }
    let mut wp = placement();
    let mut r = RECT::default();
    unsafe {
        // Minimized windows are far off at the top left, and stay there for a moment when they come back.
        let away = IsIconic(h).as_bool() || (GetWindowRect(h, &mut r).is_ok() && r.left <= -30000 && r.top <= -30000);
        if !away || GetWindowPlacement(h, &mut wp).is_err() { return MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST); }
        MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST)
    }
}

// Some windows change monitors by themselves. The log shows which, to find out why: all that were
// not dragged by the mouse or moved by us, with the time since the last key, click or mouse movement.
fn logJump(w: &Win, to: HMONITOR) {
    if info(w.mon).is_none() || info(to).is_none() || doorSays(w.hwnd).is_some() { return; } // a monitor came or went, or we keep it in its place
    unsafe {
        if GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000 != 0 || (w.moved != 0 && GetTickCount64().wrapping_sub(w.moved) < 4000) { return; }
        let mut in_ = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = GetLastInputInfo(&mut in_);
        logf!("{} went to the {}{}, last input {} ms ago", baseName(&w.app.target), monitorLabel(to, true),
            if IsIconic(w.hwnd).as_bool() { " while minimized" } else { "" }, GetTickCount().wrapping_sub(in_.dwTime));
    }
}

fn samePicture(a: &BitmapPtr, b: &BitmapPtr) -> bool {
    match (a, b) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false }
}

pub fn refreshWindows() -> bool {
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL {
        if isAppWindow(h, true) { (*(p.0 as *mut Vec<HWND>)).push(h); }
        true.into()
    }
    let mut live: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut live as *mut _ as isize)); }
    let mut changed = g_windows.keep(|w| live.contains(&w.hwnd));
    live.reverse(); // oldest first
    for &h in &live {
        if findWin(h).is_none() {
            let n = Win { hwnd: h, app: appOf(h), since: unsafe { GetTickCount64() }, ..Default::default() };
            g_windows.push(n);
            changed = true;
        }
        let mut t = [0u16; 256];
        unsafe { GetWindowTextW(h, &mut t); }
        let t = WString::upTo0(&t);
        let m = monitorOf(h);
        let Some(w) = findWin(h) else { continue };
        if w.title != t { changeWin(h, |w| w.title = t); changed = true; }
        if w.mon != m {
            if !w.mon.0.is_null() { logJump(&w, m); }
            changeWin(h, |w| w.mon = m);
            changed = true;
        }
        // Asking a window for its icon means waiting for its answer, so not every time its title changes. And after a while it keeps the one it has:
        // the button of an app is found by its picture, so that must not change with what the app does.
        let now = unsafe { GetTickCount64() };
        let (age, asked) = (now.wrapping_sub(w.since), now.wrapping_sub(w.iconAt));
        if (w.icon.is_none() || (!w.iconKept && ((w.iconOld && asked > 1500) || (age > kSettles && asked > 5000)))) && !unsafe { IsHungAppWindow(h) }.as_bool() {
            let was = w.icon.clone();
            changeWin(h, |w| { w.iconOld = false; w.iconAt = now; });
            // The window and the shell are asked, and that takes a while: the list can be another one afterwards.
            let (app, mut is) = (w.app.clone(), w.iconIs);
            let (icon, sure) = windowIcon(h, &app, &was, &mut is);
            changed |= !samePicture(&icon, &was);
            let like = is != 0 && icon.as_ref().is_some_and(|i| appIcon(&app, 32).is_some_and(|p| alike(i, &p)));
            changeWin(h, |w| { w.icon = icon; w.iconIs = is; w.iconLike = like; w.iconKept = sure && age > kSettles; });
        }
    }
    changed
}

// ---- moving --------------------------------------------------------------
pub fn dpiOf(m: HMONITOR) -> u32 {
    let (mut x, mut y) = (96u32, 96u32);
    unsafe { let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y); }
    x
}
// Keep the same relative place: centred stays centred, right-aligned stays right-aligned.
pub fn placeOn(r: &RECT, from: &RECT, to: &RECT, dpiFrom: u32, dpiTo: u32, resize: bool) -> RECT {
    let (w, h, bw, bh) = (r.right - r.left, r.bottom - r.top, to.right - to.left, to.bottom - to.top);
    let nw = if resize { min(mulDiv(w, dpiTo as i32, dpiFrom as i32), bw) } else { w };
    let nh = if resize { min(mulDiv(h, dpiTo as i32, dpiFrom as i32), bh) } else { h };
    let place = |pos: i32, start: i32, span: i32, size: i32, start2: i32, span2: i32, size2: i32| {
        let mut f = if span > size { (pos - start) as f64 / (span - size) as f64 } else { 0.0 };
        f = min(1.0, max(0.0, f));
        start2 + (f * max(0, span2 - size2) as f64) as i32
    };
    let x = place(r.left, from.left, from.right - from.left, w, to.left, bw, nw);
    let y = place(r.top, from.top, from.bottom - from.top, h, to.top, bh, nh);
    rc(x, y, x + nw, y + nh)
}
pub fn monitorLabel(m: HMONITOR, forLog: bool) -> WString {
    let in_ = |t: &str| if forLog { w(t) } else { tr(t) };
    #[derive(Clone, Copy)] struct Mon { h: HMONITOR, r: RECT }
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, r: *mut RECT, p: LPARAM) -> BOOL { (*(p.0 as *mut Vec<Mon>)).push(Mon { h, r: *r }); true.into() }
    let mut v: Vec<Mon> = vec![];
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
        if !GetMonitorInfoW(m, &mut mi as *mut _ as *mut MONITORINFO).as_bool() { return in_("monitor"); }
    }
    let main = if v.len() > 1 && mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 { w(" (") + in_("main") + ")" } else { WString::new() };
    let d = WString::upTo0(&mi.szDevice);
    // Rows from top to bottom, and in every row from left to right
    v.sort_by_key(|x| x.r.top + x.r.bottom);
    let mut rows: Vec<Vec<Mon>> = vec![];
    for x in &v {
        let o = rows.last().map(|row| row[0].r);
        if let Some(o) = o {
            let same = min(o.bottom, x.r.bottom) - max(o.top, x.r.top);
            if same * 2 > min(o.bottom - o.top, x.r.bottom - x.r.top) { rows.last_mut().unwrap().push(*x); continue; }
        }
        rows.push(vec![*x]);
    }
    const high: [&str; 3] = ["upper", "middle", "lower"];
    const across: [&str; 3] = ["left", "middle", "right"];
    const four: [&str; 4] = ["far left", "left", "right", "far right"];
    let count = rows.len();
    for i in 0..count {
        if count > 3 { break; }
        let w = &mut rows[i];
        w.sort_by_key(|x| x.r.left);
        let name = if count == 1 { WString::new() } else { in_(high[if count == 2 { i * 2 } else { i }]) };
        for k in 0..w.len() {
            if w.len() > 4 { break; }
            if w[k].h != m { continue; }
            let part = if w.len() == 1 { "" } else if w.len() == 4 { four[k] } else { across[if w.len() == 2 { k * 2 } else { k }] };
            if name.empty() && part.is_empty() { break; } // there is only this one
            let gap = if !part.is_empty() && !name.empty() { " " } else { "" };
            return name + gap + (if part.is_empty() { WString::new() } else { in_(part) }) + " " + in_("monitor") + main;
        }
    }
    in_("monitor") + " " + (if d.size() > 11 { d.substr(11) } else { d }) + main // \\.\DISPLAY2
}
/// Windows stretches it on a monitor with another scaling than the one it was made for
fn isStretched(h: HWND) -> bool { unsafe { GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(h)) != DPI_AWARENESS_PER_MONITOR_AWARE } }
/// Place and size of a window. Windows gets both wrong for one that it stretches when they come at once: it could get smaller each time.
pub fn putWindow(h: HWND, r: &RECT, more: SET_WINDOW_POS_FLAGS) -> bool {
    let f = SWP_NOZORDER | SWP_NOACTIVATE | more;
    let (w, high) = (r.right - r.left, r.bottom - r.top);
    unsafe {
        if !isStretched(h) { return SetWindowPos(h, None, r.left, r.top, w, high, f).is_ok(); }
        SetWindowPos(h, None, r.left, r.top, 0, 0, f | SWP_NOSIZE).is_ok() && SetWindowPos(h, None, 0, 0, w, high, f | SWP_NOMOVE).is_ok()
    }
}
/// Puts it at n, on a monitor that may have another scaling. Twice: crossing to such a screen makes the app resize itself.
/// One that Windows stretches keeps its size by itself, unless there is no room for it.
fn putAcross(h: HWND, n: &RECT, work: &RECT, otherScaling: bool, more: SET_WINDOW_POS_FLAGS) -> bool {
    let fits = (n.right - n.left) < work.right - work.left && (n.bottom - n.top) < work.bottom - work.top;
    if otherScaling && fits && isStretched(h) { return unsafe { SetWindowPos(h, None, n.left, n.top, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE | more).is_ok() }; }
    putWindow(h, n, more);
    putWindow(h, n, more)
}
// To make a thread takes longer than to wake one, and each is busy until the program listens that it moves something for. So a spare one is always waiting.
struct Movers { jobs: std::collections::VecDeque<Box<dyn FnOnce() + Send>>, all: usize, idle: usize }
static g_movers: std::sync::Mutex<Movers> = std::sync::Mutex::new(Movers { jobs: std::collections::VecDeque::new(), all: 0, idle: 0 });
static g_moverWakes: std::sync::Condvar = std::sync::Condvar::new();
const kMovers: (usize, usize) = (3, 24); // that many wait, and there are never more: programs that never listen again
fn moversNow() -> std::sync::MutexGuard<'static, Movers> { g_movers.lock().unwrap_or_else(|e| e.into_inner()) }
/// So many are ready that the first windows need not wait for one
pub fn moversReady() {
    let mut m = moversNow();
    while m.idle < kMovers.0 + m.jobs.len() && m.all < kMovers.1 {
        m.all += 1;
        m.idle += 1; // it will be in a moment
        std::thread::spawn(|| {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL); // a program that starts keeps all processors busy; this sleeps nearly always
                let _ = IsGUIThread(true); // the first call that has to do with windows takes longer
            }
            let mut m = moversNow();
            loop {
                if let Some(job) = m.jobs.pop_front() {
                    m.idle -= 1;
                    drop(m);
                    job();
                    m = moversNow();
                    m.idle += 1;
                }
                else if m.idle > kMovers.0 { m.idle -= 1; m.all -= 1; return; }
                else { m = g_moverWakes.wait(m).unwrap_or_else(|e| e.into_inner()); }
            }
        });
    }
}
fn jumpTo(h: HWND, x: i32, y: i32) { unsafe { let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING); } }
/// A window that is on its way to a monitor with another scaling. Before Windows lets it cross, it asks the program how large it is to be there, and a
/// program that is busy starting answers late. Until then the window lies beside all monitors, where nobody sees it on the wrong one: Windows counts that
/// place to the monitor that it comes from, so it gets there without a question. was, at: its left and top before and there; gaveUp: it took too long
#[derive(Clone, Copy)]
struct Aside { was: (i32, i32), at: (i32, i32), to: Sent<HMONITOR>, since: u64, gaveUp: bool }
static g_aside: Shared<BTreeMap<usize, Aside>> = Shared::new(BTreeMap::new());
const kAside: u64 = 2000; // then it is better seen on the wrong monitor than not at all
pub fn corner(h: HWND) -> Option<(i32, i32)> { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r).is_ok().then_some((r.left, r.top)) } }
/// The monitor that a window beside all monitors is meant for
fn headsFor(h: HWND) -> Option<HMONITOR> { g_aside.change(|all| all.get(&key(h)).copied()).filter(|o| !o.gaveUp && corner(h) == Some(o.at)).map(|o| o.to.0) }
pub fn besideAll(r: &RECT, a: &MONITORINFO, from: HMONITOR) -> Option<(i32, i32)> {
    let (w, h, m) = (r.right - r.left, r.bottom - r.top, a.rcMonitor);
    let (x, y) = (r.left.min(m.right - w).max(m.left), r.top.min(m.bottom - h).max(m.top));
    // Below and to the right first: there it can grow without coming into sight, as some do meanwhile.
    [(x, m.bottom + 64), (m.right + 64, y), (x, m.top - h - (m.bottom - m.top)), (m.left - w - (m.right - m.left), y)].into_iter().find(|&(x, y)| unsafe {
        let there = rc(x, y, x + w, y + h);
        MonitorFromRect(&there, MONITOR_DEFAULTTONULL).0.is_null() && MonitorFromRect(&there, MONITOR_DEFAULTTONEAREST) == from
    })
}
fn putAside(h: HWND, was: (i32, i32), at: (i32, i32), to: HMONITOR) {
    let now = unsafe { GetTickCount64() };
    let goes = g_aside.change(|all| {
        if all.get(&key(h)).is_some_and(|o| o.gaveUp) { return false; }
        all.insert(key(h), Aside { was, at, to: Sent(to), since: now, gaveUp: false });
        true
    });
    if goes { jumpTo(h, at.0, at.1); }
}
/// After that long there it goes back to where it was; one that has left is forgotten
fn asideEnds(h: HWND, after: u64) {
    let Some(o) = g_aside.change(|all| all.get(&key(h)).copied()) else { return };
    let now = unsafe { GetTickCount64() };
    if corner(h) != Some(o.at) { if !o.gaveUp || now > o.since + 60000 { g_aside.change(|all| all.remove(&key(h))); } return; }
    if after > 0 && !unsafe { IsWindowVisible(h) }.as_bool() { g_aside.change(|all| if let Some(o) = all.get_mut(&key(h)) { o.since = now; }); return; } // nobody misses it yet
    if o.gaveUp || now < o.since + after { return; }
    g_aside.change(|all| if let Some(o) = all.get_mut(&key(h)) { o.gaveUp = true; });
    jumpTo(h, o.was.0, o.was.1);
    let k = key(h);
    logLater(move || format!("{} does not answer and stays where it was", baseName(&exeOf(windowOf(k)))));
}
/// Looked at now and then, so that no window stays there. all: also those that have just come, because RustyBar ends
pub fn asideLook(all: bool) { for k in g_aside.change(|a| a.keys().copied().collect::<Vec<_>>()) { asideEnds(windowOf(k), if all { 0 } else { kAside }); } }
/// Puts a window on another monitor this instant, also while its program is busy starting and hears nothing. Most calls that move the window of another
/// program ask that program first. With SWP_NOSENDCHANGING and without a new size Windows moves the window and only then tells its program; the call
/// comes back when that has listened, so it runs in a thread that nobody waits for. That thread then also corrects the size.
/// None: it is there already, or cannot be moved.
pub fn moveAtOnce(h: HWND, to: HMONITOR) -> Option<Way> {
    let from = monitorOf(h);
    if from == to || unsafe { IsIconic(h) }.as_bool() { return None; }
    let w = Way { from: Sent(from), to: Sent(to), a: Sent(info(from)?), b: Sent(info(to)?), dpiFrom: dpiOf(from), dpiTo: dpiOf(to), stretched: isStretched(h) };
    let mut r = RECT::default();
    (unsafe { GetWindowRect(h, &mut r) }.is_ok() && goAlong(h, &r, w)).then_some(w)
}
/// From which monitor to which one, with all that need not be asked again when a program puts its window back: while it starts, each question to Windows
/// can take a tenth of a millisecond, and the window is about to be seen
#[derive(Clone, Copy)]
pub struct Way { from: Sent<HMONITOR>, to: Sent<HMONITOR>, a: Sent<MONITORINFO>, b: Sent<MONITORINFO>, dpiFrom: u32, dpiTo: u32, stretched: bool }
impl Way {
    /// Moves it once more if it is back where this begins, but not one that `covers` that monitor
    pub fn again(&self, h: HWND) -> bool {
        let (mut r, m) = (RECT::default(), self.a.0.rcMonitor);
        if unsafe { GetWindowRect(h, &mut r) }.is_err() { return false; }
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        x >= m.left && x < m.right && y >= m.top && y < m.bottom && !(surrounds(&r, &m) && !hasTitleBar(h)) && goAlong(h, &r, *self)
    }
}
fn goAlong(h: HWND, r: &RECT, w: Way) -> bool {
    let aside = if w.dpiFrom != w.dpiTo && !w.stretched { besideAll(r, &w.a.0, w.from.0) } else { None };
    // While the program does not listen, it can put the window somewhere else, and that comes here again. Only the last time counts for its size and place.
    static newest: Shared<(u64, BTreeMap<usize, u64>)> = Shared::new((0, BTreeMap::new()));
    let mine = newest.change(|n| { n.0 += 1; n.1.insert(key(h), n.0); n.0 });
    let it = (Sent(h), Sent(*r));
    let job = move || {
        let (h, r) = (it.0.take(), it.1.take());
        let (to, a, b, dpiFrom, dpiTo) = (w.to.take(), w.a.take(), w.b.take(), w.dpiFrom, w.dpiTo);
        if let Some(p) = aside { putAside(h, (r.left, r.top), p, to); }
        let n = if unsafe { IsZoomed(h) }.as_bool() { filling(&r, &a, &b, dpiFrom, dpiTo) } else { placeOn(&r, &a.rcWork, &b.rcWork, 96, 96, false) };
        jumpTo(h, n.left, n.top);
        if aside.is_some() { asideEnds(h, 0); }
        let last = newest.change(|n| if n.1.get(&key(h)) == Some(&mine) { n.1.remove(&key(h)) } else { None }).is_some();
        if last && unsafe { IsWindow(Some(h)) }.as_bool() && monitorOf(h) == to { settle(h, &r, &a, &b, dpiFrom, dpiTo); }
    };
    {
        let mut m = moversNow();
        if m.jobs.len() >= 8 { return false; }
        m.jobs.push_back(Box::new(job));
    }
    g_moverWakes.notify_one();
    moversReady();
    true
}
/// Where a maximized window lies on b that filled a like r: its frame is outside the monitor
fn filling(r: &RECT, a: &MONITORINFO, b: &MONITORINFO, dpiFrom: u32, dpiTo: u32) -> RECT {
    let over = |v: i32| v.clamp(0, 32) * dpiTo as i32 / dpiFrom as i32;
    let (o, w) = (a.rcWork, b.rcWork);
    rc(w.left - over(o.left - r.left), w.top - over(o.top - r.top), w.right + over(r.right - o.right), w.bottom + over(r.bottom - o.bottom))
}
/// The rest for a window that was moved without its size: r is where it was
fn settle(h: HWND, r: &RECT, a: &MONITORINFO, b: &MONITORINFO, dpiFrom: u32, dpiTo: u32) {
    unsafe {
        let mut now = RECT::default();
        if IsIconic(h).as_bool() || GetWindowRect(h, &mut now).is_err() { return; }
        let same = |x: &RECT, y: &RECT| (x.left - y.left).abs() < 3 && (x.top - y.top).abs() < 3 && (x.right - y.right).abs() < 3 && (x.bottom - y.bottom).abs() < 3;
        if IsZoomed(h).as_bool() {
            if isStretched(h) && dpiFrom != dpiTo { return; }
            let n = filling(r, a, b, dpiFrom, dpiTo);
            if !same(&now, &n) { putAcross(h, &n, &b.rcWork, false, SET_WINDOW_POS_FLAGS(0)); }
            restores(h, b);
            return;
        }
        if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 == 0 { return; }
        let n = placeOn(r, &a.rcWork, &b.rcWork, dpiFrom, dpiTo, true);
        let grown = (now.right - now.left - (r.right - r.left)).abs() > 2 || (now.bottom - now.top - (r.bottom - r.top)).abs() > 2; // by itself, for the other scaling
        if !grown && !same(&now, &n) { putAcross(h, &n, &b.rcWork, dpiFrom != dpiTo, SET_WINDOW_POS_FLAGS(0)); }
    }
}
/// A maximized window that gets small again shall do so on the monitor where it is
pub fn restores(h: HWND, b: &MONITORINFO) {
    unsafe {
        let mut wp = placement();
        if !IsWindowVisible(h).as_bool() || !IsZoomed(h).as_bool() || GetWindowPlacement(h, &mut wp).is_err() { return; } // the call for it would show a hidden one
        let from = MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST);
        let to = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let Some(a) = info(from) else { return };
        if from != to { restoresThere(h, &a, b, dpiOf(from), dpiOf(to), WINDOWPLACEMENT_FLAGS(0)); }
    }
}
/// After a window was moved that could not be seen: what counts only for one that can. For one that is still on its way it comes when it arrives.
pub fn settleShown(h: HWND) {
    if headsFor(h).is_some() { return; }
    if let Some(b) = info(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }) { let h = Sent(h); let b = Sent(b); std::thread::spawn(move || restores(h.take(), &b.take())); }
}
fn restoresThere(h: HWND, a: &MONITORINFO, b: &MONITORINFO, dpiFrom: u32, dpiTo: u32, flags: WINDOWPLACEMENT_FLAGS) -> bool {
    let mut wp = placement();
    let inset = |m: &MONITORINFO| (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top); // that place is counted from the work area
    unsafe {
        if GetWindowPlacement(h, &mut wp).is_err() { return false; }
        let (r, (x, y)) = (wp.rcNormalPosition, inset(a));
        let sizable = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        let n = placeOn(&rc(r.left + x, r.top + y, r.right + x, r.bottom + y), &a.rcWork, &b.rcWork, dpiFrom, dpiTo, sizable);
        let (x, y) = inset(b);
        wp.rcNormalPosition = rc(n.left - x, n.top - y, n.right - x, n.bottom - y);
        wp.showCmd = SW_SHOWMAXIMIZED.0 as u32;
        wp.flags = flags;
        SetWindowPlacement(h, &wp).is_ok()
    }
}
/// The same for one that can be seen: small in between, it would blink. False: it did not work out, or it is one that Windows stretches.
fn moveFilling(h: HWND, a: &MONITORINFO, b: &MONITORINFO, dpiFrom: u32, dpiTo: u32) -> bool {
    unsafe {
        let (mut r, w) = (RECT::default(), b.rcWork);
        if !IsZoomed(h).as_bool() || isStretched(h) || GetWindowRect(h, &mut r).is_err() { return false; }
        let n = filling(&r, a, b, dpiFrom, dpiTo);
        if !putAcross(h, &n, &w, false, SET_WINDOW_POS_FLAGS(0)) { return false; }
        restoresThere(h, a, b, dpiFrom, dpiTo, WINDOWPLACEMENT_FLAGS(0)); // what came of it counts: Wine calls it failed when it was not
        let mut wp = placement();
        IsZoomed(h).as_bool() && putWindow(h, &n, SET_WINDOW_POS_FLAGS(0)) && GetWindowRect(h, &mut r).is_ok() && r.left <= w.left && r.top <= w.top && r.right >= w.right && r.bottom >= w.bottom &&
            GetWindowPlacement(h, &mut wp).is_ok() && MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    }
}
/// Waits for the program of that window, so one that does not answer stays where it is.
pub fn moveToMonitor(h: HWND, to: HMONITOR) -> bool {
    let from = monitorOf(h);
    if from == to { return true; }
    if !listens(h, 100) { return false; }
    unsafe {
        changeWin(h, |w| w.moved = GetTickCount64());
        let (Some(a), Some(b)) = (info(from), info(to)) else { return false };
        let mut wp = placement();
        let _ = GetWindowPlacement(h, &mut wp);
        let (maximized, minimized) = (wp.showCmd == SW_SHOWMAXIMIZED.0 as u32, wp.showCmd == SW_SHOWMINIMIZED.0 as u32);
        let maxed = maximized || (minimized && wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0);
        if maximized && moveFilling(h, &a, &b, dpiOf(from), dpiOf(to)) { logf!("move {} to other monitor: ok, maximized all the way", baseName(&appOf(h).target)); return true; }
        if maximized || minimized { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
        if maxed && IsZoomed(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);

        let n = placeOn(&r, &a.rcWork, &b.rcWork, dpiOf(from), dpiOf(to), GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0);
        let ok = putAcross(h, &n, &b.rcWork, dpiOf(from) != dpiOf(to), SET_WINDOW_POS_FLAGS(0));
        let mut got = RECT::default();
        let _ = GetWindowRect(h, &mut got);
        let sizes = ws!("{}x{} at {} to {}x{} at {}, wanted {}x{}{}", r.right - r.left, r.bottom - r.top, dpiOf(from), got.right - got.left, got.bottom - got.top, dpiOf(to), n.right - n.left, n.bottom - n.top, if isStretched(h) { ", stretched" } else { "" });
        if maxed { let _ = ShowWindow(h, SW_MAXIMIZE); }
        let done = ok && MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == to;
        let error = if ok { 0 } else { GetLastError().0 };
        logf!("move {} to other monitor: {} (error {}), {}", baseName(&appOf(h).target), if done { "ok" } else { "FAILED" }, error, sizes);
        done
    }
}
