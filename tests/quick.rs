//! Quick tests of what can be tried without a taskbar: `cargo test`. They run on Windows, GitHub runs them for every change.
//! They keep to a settings folder of their own, one after the other (RUST_TEST_THREADS in .cargo/config.toml), because the program
//! has global values. The bars themselves are tried by the scripts in test/.
#![allow(non_snake_case)]
use rb::common::*;
use std::sync::OnceLock;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

/// Settings go to an empty folder instead of those of the person who runs the tests. Call it first in each test that reads or writes any.
fn ownFolder() -> &'static std::path::Path {
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); } // like the program, for the threads that it starts
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join("RustyBar quick tests");
        let _ = std::fs::remove_dir_all(&dir); // of the last time
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("RUSTYBAR_HOME", &dir);
        dir
    })
}

fn day(y: u16, m: u16, d: u16) -> SYSTEMTIME {
    addDays(&SYSTEMTIME { wYear: y, wMonth: m, wDay: d, ..Default::default() }, 0) // addDays finds the day of the week
}

#[test]
fn settingsStayInTheOwnFolder() {
    let dir = ownFolder();
    assert_eq!(dataDir().to_string(), dir.to_str().unwrap());
    let file = dataDir() + "\\text.txt";
    let text = "one line\r\nZażółć gęślą jaźń \u{1F980}\r\n";
    assert!(writeText(&file, text));
    assert_eq!(readText(&file), text);
}

#[test]
fn everyReadyDesignComesBackFromItsText() {
    assert!(readyDesigns().len() > 10);
    for one in readyDesigns() {
        let mut back = Design::default();
        assert!(readDesign(&designText(&one.d), &mut back), "{}", one.name);
        assert!(same(&one.d, &back), "{} is another design after reading it:\n{}\n{}", one.name, designText(&one.d), designText(&back));
    }
}

#[test]
fn everyNumberOfADesignIsKeptWithinItsLimits() {
    for f in designFields() {
        let Some(n) = f.num else { continue };
        if f.type_ == FieldType::Colour { continue; }
        for (typed, kept) in [(i32::MIN, f.lo), (f.lo, f.lo), (f.hi, f.hi), (i32::MAX, f.hi)] {
            let mut d = Design::default();
            assert!(readDesign(&w(&format!("rustybar design 1\r\n{}={}\r\n", f.key, typed)), &mut d));
            assert_eq!(d.num(n), kept, "{}={}", f.key, typed);
        }
    }
}

#[test]
fn otherTextIsNoDesign() {
    let mut d = Design::default();
    for t in ["", "height=40", "design 1", "\u{0}\u{1}\u{2}"] { assert!(!readDesign(&w(t), &mut d), "{:?}", t); }
    assert!(same(&d, &Design::default()));
}

#[test]
fn noPartOfABarIsThereTwice() {
    let mut d = Design::default();
    assert!(readDesign(&w("rustybar design 1\r\nleft=start apps start\r\ncentre=apps clock\r\nright=clock nonsense tray\r\n"), &mut d));
    assert_eq!((d.left.to_string(), d.centre.to_string(), d.right.to_string()), ("start apps".into(), "clock".into(), "tray".into()));
}

#[test]
fn weeksAreCountedAsInEurope() {
    for (d, week) in [(day(2026, 1, 1), 1), (day(2026, 12, 28), 53), (day(2027, 1, 3), 53), (day(2027, 1, 4), 1), (day(2024, 12, 30), 1), (day(2021, 1, 1), 53)] {
        assert_eq!(weekOf(&d), week, "{}-{}-{}", d.wYear, d.wMonth, d.wDay);
    }
}

#[test]
fn daysAreCountedOverLeapYears() {
    let d = addDays(&day(2028, 2, 28), 2);
    assert_eq!((d.wYear, d.wMonth, d.wDay), (2028, 3, 1));
    assert_eq!(daysBetween(&day(2028, 1, 1), &day(2029, 1, 1)), 366);
    assert_eq!(daysBetween(&day(2027, 1, 1), &day(2026, 12, 31)), -1);
}

#[test]
fn polishHasThreeForms() {
    ownFolder();
    assert!(languageChoose(1));
    assert_eq!(trCount(1, "%1 window|%1 windows"), "1 window");
    assert_eq!(trCount(5, "%1 window|%1 windows"), "5 windows");
    assert!(languageChoose(2));
    let forms = [1, 2, 5, 12, 22, 25].map(|n| trCount(n, "%1 window|%1 windows").to_string());
    assert!(languageChoose(1));
    assert_eq!(forms, ["1 okno", "2 okna", "5 okien", "12 okien", "22 okna", "25 okien"]);
}

#[test]
fn namesOfFiles() {
    assert_eq!(baseName("C:\\Some folder\\app.exe"), "app.exe");
    assert_eq!(dirName("C:\\Some folder\\app.exe"), "C:\\Some folder");
    assert_eq!(baseName("app.exe"), "app.exe");
    assert_eq!(lower("ŻÓŁW.EXE"), "żółw.exe");
}

#[test]
fn contrastIsMeasuredAsForTheWeb() {
    let (black, white) = (Color::rgb(0, 0, 0), Color::rgb(255, 255, 255));
    assert!((contrastOf(black, white) - 21.0).abs() < 0.01);
    assert!((contrastOf(white, white) - 1.0).abs() < 0.01);
    // colours as in the contrast themes of Windows 11: text stays readable on a chosen button
    for (back, text, mark) in [((0, 0, 0), (255, 255, 255), (138, 238, 251)), ((45, 50, 54), (255, 255, 255), (140, 226, 142)), ((255, 250, 239), (61, 61, 61), (144, 57, 9)), ((32, 32, 32), (255, 255, 255), (214, 180, 253))] {
        let c = |t: (i32, i32, i32)| Color::rgb(t.0, t.1, t.2);
        let k = Contrast { back: c(back), text: c(text), dim: c(text), mark: c(mark), onMark: c(back) };
        assert!(contrastOf(k.tint(), k.text) >= 7.0);
    }
}

#[test]
fn highContrastKeepsThePlaceAndLeavesNothingBehindTheText() {
    ownFolder();
    for n in readyDesigns() {
        let mut d = n.d.clone();
        plainDesign(&mut d);
        assert_eq!((d.edge, d.height, d.icon, d.autoHide, d.left.clone()), (n.d.edge, n.d.height, n.d.icon, n.d.autoHide, n.d.left.clone()));
        assert_eq!((d.opacity, d.show, d.follow, d.back, d.text), (100, 0, 0, 0, 0));
        assert!(d.image.empty() && d.border >= 1);
    }
}

#[test]
fn aProgramHearsWhereItsIconIs() { // a menu went to the corner of the last monitor: it was told a corner where Windows wants the size
    let r = rc(3569, 2001, 3629, 2061);
    let two = |n: i32| (n as i16 as i32, (n >> 16) as i16 as i32);
    assert_eq!((two(rb::tray::iconPlace(2, &r)), two(rb::tray::iconPlace(1, &r))), ((60, 60), (3569, 2001)));
    assert_eq!(two(rb::tray::iconPlace(1, &rc(-1900, -40, -1860, 0))), (-1900, -40)); // on a monitor to the left
}

#[test]
fn aQuestionAboutATrayIconStaysAsLongAsItsMessage() { // Explorer says no to a shorter one, and the icon was missing on the bars
    let mut sent: Vec<u8> = (0..1484u32).map(|i| i as u8).collect();
    sent[4..8].copy_from_slice(&0u32.to_ne_bytes()); // NIM_ADD
    sent[20..24].copy_from_slice(&0xB7u32.to_ne_bytes()); // with a notification (0x10)
    let asked = rb::tray::asChange(&sent);
    assert_eq!(asked.len(), sent.len());
    assert_eq!(asked[4..8], 1u32.to_ne_bytes()); // NIM_MODIFY
    assert_eq!(asked[20..24], 0xA7u32.to_ne_bytes());
    assert_eq!((&asked[..4], &asked[8..20], &asked[24..]), (&sent[..4], &sent[8..20], &sent[24..]));
}

#[test]
fn everySettingIsExplained() {
    use rb::designer::demo::says;
    use rb::explain::*;
    let known: Vec<String> = designFields().iter().map(|f| f.key.to_string()).chain(ruleFields().iter().map(|f| format!("rule:{}", f.key))).collect();
    for k in &known { assert!(explained(k).is_some(), "{k} has no entry in explain.rs"); }
    for f in ruleFields() { assert_eq!(ruleKey(f), format!("rule:{}", f.key)); }
    ownFolder();
    languageChoose(2);
    let polish = |t: &str| t.is_empty() || tr(t) != t;
    for (i, e) in allExplained().iter().enumerate() {
        assert!(e.key.starts_with("row:") || known.iter().any(|k| k == e.key), "{} is no setting", e.key);
        assert!(!allExplained()[..i].iter().any(|o| o.key == e.key), "{} is there twice", e.key);
        assert!(!e.short.is_empty() && e.short.chars().count() <= 200, "{}: the short text has to fit under the mouse", e.key);
        assert!(polish(e.short) && polish(e.long), "{} has no Polish text", e.key);
        let variants = variantsOf(e).split('|').count() as i32;
        match e.demo {
            Demo::None => {}
            Demo::Play(s) => for v in 0..variants { assert!(!says(s, v).is_empty() && polish(says(s, v)), "{}: nothing is said about picture {v}", e.key); },
            Demo::Bars(values, _) => assert!(!values.is_empty(), "{}", e.key),
        }
    }
    languageChoose(1);
}
/// Needs two monitors and says nothing with one. The window is never seen: it stays hidden, or cloaked as those of store apps are before they show.
#[test]
fn aWindowThatIsNotShownYetMovesUnseen() {
    ownFolder();
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_DPICHANGED { // as apps do: the size that Windows suggests
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if m == WM_APP { // as Windows does it for a store app that was maximized: first its place, then the size
            let _ = SetWindowPos(h, None, wp.0 as i32, lp.0 as i32, 900, 700, SWP_NOZORDER | SWP_NOACTIVATE);
            std::thread::sleep(std::time::Duration::from_millis(5));
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
        if m == WM_DESTROY { PostQuitMessage(0); }
        DefWindowProcW(h, m, wp, lp)
    }
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> windows::core::BOOL { (*(l.0 as *mut Vec<HMONITOR>)).push(m); true.into() }
    // A program of its own, as far as Windows can tell: a window in another thread
    fn open(x: i32, y: i32, cloaked: bool, maximized: bool) -> (HWND, std::thread::JoinHandle<()>) {
        let (tell, told) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(Default::default(), windows::core::w!("RustyBar.Test.Unseen"), windows::core::w!("unseen"), WS_OVERLAPPEDWINDOW, x, y, 800, 600, None, None, None, None).unwrap();
            if cloaked {
                let on = windows::core::BOOL(1);
                DwmSetWindowAttribute(h, DWMWA_CLOAK, &on as *const _ as *const _, 4).unwrap();
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                if maximized { let _ = ShowWindow(h, SW_MAXIMIZE); }
            }
            tell.send(h.0 as isize).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        });
        (HWND(told.recv().unwrap() as *mut _), thread)
    }
    unsafe {
        let mut all: Vec<HMONITOR> = Vec::new();
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize));
        if all.len() < 2 { return; }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: windows::core::w!("RustyBar.Test.Unseen"), ..Default::default() });
        for (cloaked, maximized) in [(false, false), (true, false), (true, true)] { for (from, to) in [(all[0], all[1]), (all[1], all[0])] {
            let work = |m: HMONITOR| { let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; assert!(GetMonitorInfoW(m, &mut mi).as_bool()); mi.rcWork };
            let (a, b) = (work(from), work(to));
            let (h, thread) = open(a.left + 200, a.top + 150, cloaked, maximized);
            assert_eq!((monitorOf(h), isCloaked(h), IsZoomed(h).as_bool()), (from, cloaked, maximized));
            assert!(!isAppWindow(h, false));
            assert!(moveAtOnce(h, to).is_some());
            std::thread::sleep(std::time::Duration::from_millis(120)); // nothing waits for it
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).unwrap();
            assert_eq!((monitorOf(h), IsZoomed(h).as_bool()), (to, maximized));
            assert_eq!((IsWindowVisible(h).as_bool(), isCloaked(h)), (cloaked, cloaked));
            if maximized {
                assert!(r.left <= b.left && r.top <= b.top && r.right >= b.right && r.bottom >= b.bottom, "it does not fill the monitor");
                let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                GetWindowPlacement(h, &mut wp).unwrap();
                r = wp.rcNormalPosition;
                assert_eq!(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), to);
            }
            let wide = 800 * dpiOf(to) as i32 / dpiOf(from) as i32;
            assert!((r.right - r.left - wide).abs() <= 2, "{} wide instead of {wide}", r.right - r.left);
            assert!(moveAtOnce(h, to).is_none(), "it is there already");
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            thread.join().unwrap();
        } }
        // Asked in the middle of being maximized, it is still maximized afterwards
        for (from, to) in [(all[0], all[1]), (all[1], all[0])] {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            assert!(GetMonitorInfoW(from, &mut mi).as_bool());
            let (h, thread) = open(mi.rcWork.left + 200, mi.rcWork.top + 150, true, false);
            PostMessageW(Some(h), WM_APP, WPARAM((mi.rcWork.left + 260) as usize), LPARAM((mi.rcWork.top + 190) as isize)).unwrap();
            let mut r = RECT::default();
            while r.left != mi.rcWork.left + 260 { GetWindowRect(h, &mut r).unwrap(); assert!(!IsZoomed(h).as_bool(), "the test was too slow"); }
            assert!(moveAtOnce(h, to).is_some());
            std::thread::sleep(std::time::Duration::from_millis(120));
            GetWindowRect(h, &mut r).unwrap();
            assert!(GetMonitorInfoW(to, &mut mi).as_bool());
            assert!(IsZoomed(h).as_bool() && monitorOf(h) == to && r.right - r.left >= mi.rcWork.right - mi.rcWork.left, "it is no longer maximized");
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            thread.join().unwrap();
        }
    }
}

/// A new copy of an app has something to show if it was started with a file or the address of a page
#[test]
fn whatAnAppIsToShow() {
    for (line, is) in [
        (r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint -url "C:\Users\me\a paper.pdf""#, true), (r#"chrome.exe --single-argument https://example.org/"#, true),
        (r#"code.exe notes.txt"#, true), (r#"reader.exe /n "\\server\share\a.pdf""#, true), (r#"browser.exe file:///C:/a.html"#, true),
        (r#""C:\Program Files\Mozilla Firefox\firefox.exe""#, false), (r#"chrome.exe --profile-directory="Profile 1" --app-id=abc"#, false), (r#"games.exe steam://rungameid/570"#, false),
        (r#"music.exe "" -x"#, false), ("", false),
    ] { assert_eq!(shows(&w(line)), is, "{line}"); }
}
/// Which programs are new is told once for each, and only for those that have started since
#[test]
fn whichProgramsAreNew() {
    ownFolder();
    let mut s = Starts::default();
    let start = || std::process::Command::new("cmd").args(["/c", "ping -n 3 127.0.0.1 >nul"]).spawn().unwrap();
    let now = || unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let mut old = start();
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let then = now() - 700;
    s.since(then);
    let mut new = start();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let got: Vec<u32> = s.since(then).iter().map(|p| p.pid).collect();
    assert!(got.contains(&new.id()) && !got.contains(&old.id()), "{got:?}, not {} but {}", old.id(), new.id());
    assert!(!s.since(then).iter().any(|p| p.pid == new.id()), "it is told only once");
    for p in [&mut old, &mut new] { p.kill().unwrap(); p.wait().unwrap(); }
}
/// A game, a slide show or the picture on which a screenshot tool lets one mark a part stays on the monitors that its program chose
#[test]
fn whatCoversAMonitorIsLeftAlone() {
    ownFolder();
    unsafe {
        let (x, y, w, h) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let (one, two) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        for (style, r, left) in [
            (WS_POPUP, (x, y, w, h), true), (WS_POPUP, (0, 0, one, two), true), (WS_POPUP, (0, 0, one - 100, two), false),
            (WS_POPUP, (100, 100, 400, 300), false), (WS_OVERLAPPEDWINDOW, (-8, -8, one + 16, two + 16), false),
        ] {
            let it = CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("Static"), windows::core::w!("covers"), style, r.0, r.1, r.2, r.3, None, None, None, None).unwrap();
            assert_eq!(covers(it), left, "{r:?}");
            DestroyWindow(it).unwrap();
        }
    }
}

/// Where a window waits that is on its way: out of sight, also when it grows, and still counted to its monitor
#[test]
fn aWindowOnItsWayCannotBeSeen() {
    ownFolder();
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> windows::core::BOOL { (*(l.0 as *mut Vec<HMONITOR>)).push(m); true.into() }
    unsafe {
        let mut all: Vec<HMONITOR> = Vec::new();
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize));
        let many = all.len() > 2;
        for m in all {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            assert!(GetMonitorInfoW(m, &mut mi).as_bool());
            let (l, t, r, b) = (mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom);
            for window in [rc(l + 50, t + 50, l + 500, t + 400), rc(l - 8, t - 8, r + 8, b + 8), rc(r - 100, b - 100, r + 400, b + 300)] {
                let Some((x, y)) = besideAll(&window, &mi, m) else { assert!(many, "no place for it"); continue }; // there can be others on all sides
                let there = rc(x, y, x + (window.right - window.left) * 3 / 2, y + (window.bottom - window.top) * 3 / 2);
                assert!(MonitorFromRect(&there, MONITOR_DEFAULTTONULL).0.is_null(), "it can be seen");
                assert_eq!(MonitorFromRect(&rc(x, y, x + window.right - window.left, y + window.bottom - window.top), MONITOR_DEFAULTTONEAREST), m);
            }
        }
    }
}
/// Needs two monitors, best with different scaling, and real Windows: in Wine every move waits for the program. While a program is busy, its window leaves
/// the wrong monitor all the same; it is on the other one as soon as the program listens, and not lost if that takes too long.
#[test]
fn theWindowOfABusyProgramLeavesAtOnce() {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_APP { std::thread::sleep(std::time::Duration::from_millis(wp.0 as u64)); }
        if m == WM_DESTROY { PostQuitMessage(0); }
        DefWindowProcW(h, m, wp, lp)
    }
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> windows::core::BOOL { (*(l.0 as *mut Vec<HMONITOR>)).push(m); true.into() }
    ownFolder(); // it may write into the log
    let pause = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
    unsafe {
        if GetProcAddress(GetModuleHandleW(windows::core::w!("ntdll.dll")).unwrap(), windows::core::s!("wine_get_version")).is_some() { return; }
        let mut all: Vec<HMONITOR> = Vec::new();
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize));
        if all.len() < 2 { return; }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: windows::core::w!("RustyBar.Test.Busy"), ..Default::default() });
        for busy in [600u64, 3500] { for (from, to) in [(all[0], all[1]), (all[1], all[0])] {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            assert!(GetMonitorInfoW(from, &mut mi).as_bool());
            let (tell, told) = std::sync::mpsc::channel();
            let (x, y) = (mi.rcWork.left + 200, mi.rcWork.top + 150);
            let thread = std::thread::spawn(move || {
                let h = CreateWindowExW(WS_EX_NOACTIVATE, windows::core::w!("RustyBar.Test.Busy"), windows::core::w!("busy"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, y, 800, 600, None, None, None, None).unwrap();
                tell.send(h.0 as isize).unwrap();
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
            });
            let h = HWND(told.recv().unwrap() as *mut _);
            let place = || { let mut r = RECT::default(); GetWindowRect(h, &mut r).unwrap(); r };
            let seenOn = |r: &RECT| MonitorFromRect(r, MONITOR_DEFAULTTONULL);
            assert_eq!(seenOn(&place()), from);
            pause(100);
            PostMessageW(Some(h), WM_APP, WPARAM(busy as usize), LPARAM(0)).unwrap();
            pause(50);
            assert!(moveAtOnce(h, to).is_some());
            pause(50);
            assert_ne!(seenOn(&place()), from, "it is still on the wrong monitor");
            assert_eq!(monitorOf(h), to, "it counts as being on its way");
            assert!(moveAtOnce(h, to).is_none(), "it is on its way already");
            if busy > 2500 {
                pause(2200);
                asideLook(false);
                pause(50);
                assert!(!seenOn(&place()).0.is_null(), "it cannot be seen");
            }
            pause(busy - if busy > 2500 { 2300 } else { 100 } + 400);
            assert_eq!(seenOn(&place()), to);
            assert_eq!(monitorOf(h), to);
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            thread.join().unwrap();
        } }
    }
}

#[test]
fn aWebAppIsNotItsBrowser() {
    let app = |target: &str, args: &str, id: &str| App { target: w(target), args: w(args), aumid: w(id), ..App::default() };
    let ids = |a: &App, pins: Vec<App>| webAppIds(a, &[Pins { apps: pins, ..Pins::default() }]).map(|v| v.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" "));
    let (proxy, chrome, args) = ("C:\\Chrome\\chrome_proxy.exe", "C:\\Chrome\\chrome.exe", "--profile-directory=Default --app-id=abc");
    let music = app(proxy, args, "Chrome._crx_abc");
    assert_eq!(ids(&music, vec![]), Some("Chrome._crx_abc".into()));
    assert_eq!(ids(&music, vec![app(chrome, "", ""), music.clone()]), Some("Chrome._crx_abc".into()));
    assert_eq!(ids(&app(chrome, "", "Chrome._crx_abc"), vec![music.clone()]), Some("Chrome._crx_abc".into()), "a window that has only its ID yet");
    assert_eq!(ids(&app(proxy, args, "Chrome.Other"), vec![music.clone()]), Some("Chrome._crx_abc".into()), "found by how it starts");
    assert_eq!(ids(&app(proxy, args, "Chrome"), vec![]), Some("".into()), "the ID of the browser has the picture of the browser");
    assert_eq!(ids(&app(chrome, "", "Chrome"), vec![music, app(chrome, "", "Chrome")]), None, "the browser itself");
    assert_eq!(ids(&app("C:\\t\\left.exe", "", ""), vec![app("C:\\t\\left.exe", "", "")]), None);
}
#[test]
fn anAppKeepsItsPicture() {
    ownFolder();
    gdip::startup();
    let app = |target: &str, id: &str| App { target: w(target), aumid: w(id), ..App::default() };
    let colour = |c: u32, n: i32| bitmapOf(&vec![c; (n * n) as usize], n, n);
    let window = |a: App, icon: BitmapPtr| Win { app: a, icon, ..Win::default() };
    let same = |a: BitmapPtr, b: &BitmapPtr| a.is_some_and(|a| Arc::ptr_eq(&a, b.as_ref().unwrap()));
    let red = colour(0xFFFF0000, 32);
    let explorer = windowsDir() + "\\explorer.exe";
    for id in ["", "Microsoft.Windows.Explorer"] {
        let a = App { target: explorer.clone(), aumid: w(id), ..App::default() };
        let own = appIcon(&a, 32);
        assert!(own.is_some());
        assert!(same(iconOf(&window(a, red.clone()), 32), &own), "File Explorer, whatever folder its window shows");
    }
    // Nobody but its window knows how that one looks, on every monitor
    let unknown = window(app("C:\\nowhere\\loose.exe", ""), red.clone());
    for px in [16, 32, 64] { assert!(same(iconOf(&unknown, px), &red)); }
    let folders = app("C:\\Windows\\explorer.exe", "Microsoft.Windows.Explorer");
    assert!(sameApp(&folders, &app("c:\\windows\\Explorer.EXE", "")) && !sameApp(&folders, &app("C:\\Windows\\explorer.exe", "Microsoft.Windows.ControlPanel")));
}
#[test]
fn iconsAreComparedWhateverTheirSize() {
    gdip::startup();
    let half = |n: i32, c: u32| bitmapOf(&(0..n * n).map(|i| if i % n < n / 2 { c } else { 0 }).collect::<Vec<_>>(), n, n).unwrap();
    assert!(alike(&half(32, 0xFF2080FF), &half(256, 0xFF2080FF)) && alike(&half(48, 0xFF2080FF), &half(16, 0xFF2080FF)));
    assert!(!alike(&half(32, 0xFF2080FF), &half(32, 0xFFFFD040)) && !alike(&half(32, 0xFF2080FF), &half(32, 0)));
}
#[test]
fn startCallsAProgramByItsPlace() {
    let ids = |t: &WString| startIds(t).iter().map(|i| i.to_string()).collect::<Vec<_>>();
    let program = systemDir() + "\\notepad.exe";
    let all = ids(&program);
    assert!(all.contains(&"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\notepad.exe".to_string()) && all.last() == Some(&program.to_string()), "{all:?}");
    assert_eq!(ids(&w("D:\\own\\program.exe")), ["D:\\own\\program.exe"]);
}

#[test]
fn aPictureInFullSizeHasNoInvisibleEdges() {
    let r = rc(93, 100, 507, 407); // 7 left, right and below
    let whole = rc(100, 100, 500, 400);
    assert_eq!(withoutEdges(&r, SIZE { cx: 400, cy: 300 }, 96), whole);
    assert_eq!(withoutEdges(&r, SIZE { cx: 160, cy: 28 }, 96), withoutEdges(&r, SIZE::default(), 96), "a picture of another size says nothing about the edges");
    let own = withoutEdges(&r, SIZE::default(), 96);
    assert!(own.top == 100 && own.left > 93 && own.left < 110 && own.right < 507 && own.bottom < 407);
}

/// How apps were compared until 0.26, with copies in small letters
fn sameAppByCopies(pin: &App, run: &App) -> bool {
    let web = |a: &App| a.aumid.text().contains("_crx_") || a.args.text().contains("--app-id=");
    let store = |a: &App| a.aumid.text().contains('!');
    if !pin.aumid.empty() && lower(&pin.aumid) == lower(&run.aumid) { return true; }
    if web(pin) || web(run) { return web(pin) && web(run) && pin.args == run.args && !pin.args.empty(); }
    if store(pin) && store(run) { return false; }
    let (a, b) = (lower(&pin.target), lower(&run.target));
    if a.empty() || b.empty() || baseName(&b) == "applicationframehost.exe" { return false; }
    let folders = |x: &App| x.aumid.empty() || lower(&x.aumid) == "microsoft.windows.explorer"; // since 0.29 the control panel is not File Explorer
    if a == b { return baseName(&a) != "explorer.exe" || (folders(pin) && folders(run)); }
    if baseName(&a) == "update.exe" || (baseName(&a) == baseName(&b) && dirName(&a) == dirName(dirName(&b))) { return b.starts(dirName(&a) + "\\"); }
    false
}
#[test]
fn appsAreTheSameWhateverTheSizeOfTheirLetters() {
    let targets = ["", "x.exe", "C:\\x.exe", "C:\\Programy\\ŻÓŁĆ\\Gęś.exe", "c:\\programy\\żółć\\GĘŚ.EXE", "C:\\Programy\\ŻÓŁĆ\\app-1.2\\Gęś.exe", "C:\\Programy\\ŻÓŁĆ\\Update.exe", "C:\\Programy\\ŻÓŁĆowy\\Gęś.exe",
                   "C:/a/b.exe", "C:/a/1/b.exe", "\\b.exe", "Update.exe", "\\Update.exe", "C:\\Windows\\System32\\ApplicationFrameHost.exe", "C:\\Windows\\explorer.exe", "C:\\Δ\\Σ.exe", "c:\\δ\\σ.exe", "C:\\\u{1F980}\\i.exe", "C:\\\u{1F980}\\I.exe", "C:\\İ\\ı.exe"];
    let ids = ["", "Company.App", "company.APP", "Microsoft.Windows.Explorer", "Chrome._crx_abc", "Store.App_x!App", "store.app_X!app", "Store.Other_x!App"];
    let args = ["", "--app-id=abc", "--APP-ID=abc", "--profile=1 --app-id=abc"];
    let mut all = vec![];
    for t in targets { for i in ids { for a in args { all.push(App { target: w(t), aumid: w(i), args: w(a), ..Default::default() }); } } }
    let mut same = 0;
    for a in &all { for b in &all {
        assert_eq!(sameApp(a, b), sameAppByCopies(a, b), "{a:?} and {b:?}");
        same += sameApp(a, b) as i32;
    } }
    assert!(same > all.len() as i32);
}
#[test]
fn looksIntoTextsWithoutCopying() {
    let long = "a literal that is longer than the room on the stack, żółć and all";
    let t = w("x ") + long + " y";
    assert_eq!((t.find(long, 0), t.find("żółć", 0), t.rfind(long), t.find("", 3), t.find("nothing", 0)), (2, 55, 2, 3, NPOS));
    assert!(t.starts("x ") && t.ends(" y") && !t.ends("long text that is not there at the end of it, at all") && t.isAt(2, 3, "a l") && w("ab").ends("ab"));
    assert_eq!((w("a\\b/c").find_last_of("\\/"), w("  a ").find_first_not_of(" ", 0), w("  a ").find_last_not_of(" ")), (3, 2, 2));
    let mut twice = w("ab");
    let same = twice.clone();
    twice += &same;
    twice += "\u{1F980}";
    assert_eq!(twice, "abab\u{1F980}");
}

#[test]
fn aDriveThatDoesNotAnswerHoldsUpNobody() {
    use rb::ask::*;
    use std::time::{Duration, Instant};
    let name = |a: Option<Answer>| match a { Some(Answer::Name(n)) => n.to_string(), Some(_) => "an icon".into(), None => "later".into() };
    let slow = |ms: u64| move || { std::thread::sleep(Duration::from_millis(ms)); Answer::Name(ws!("after {}", ms)) };
    assert_eq!(name(askShell(&w("a"), slow(300))), "after 300"); // without askLater it is asked right here
    askLater(HWND::default(), 150);
    assert_eq!(name(askShell(&w("b"), slow(1))), "after 1"); // so does a bar, for a moment
    let start = Instant::now();
    assert_eq!(name(askShell(&w("c"), slow(900))), "later");
    assert_eq!(name(askShell(&w("c"), slow(900))), "later"); // asked only once
    for i in 0..3 { assert_eq!(name(askShell(&ws!("d{}", i), slow(700))), "later"); } // and nobody waits for the next ones
    assert!(start.elapsed() < Duration::from_millis(300), "{:?}", start.elapsed()); // they wait 0.15 seconds at most, all together
    std::thread::sleep(Duration::from_millis(1300)); // all four at the same time
    let mut all: Vec<String> = asked().into_iter().map(|(k, a)| format!("{k}: {}", name(Some(a)))).collect();
    all.sort();
    askLater(HWND::default(), u64::MAX);
    assert_eq!(all, ["c: after 900", "d0: after 700", "d1: after 700", "d2: after 700"]);
}

#[test]
fn whatAltTabShowsHasRoom() {
    let sz = |cx, cy| SIZE { cx, cy };
    for (most, high, dpi) in [(sz(1689, 907), 205, 96), (sz(3379, 1814), 410, 144), (sz(1126, 672), 152, 96), (sz(950, 1612), 364, 96)] { // the last one stands upright
        let px = |v: i32| v * dpi / 96;
        for n in 1..=120 {
            let sizes: Vec<SIZE> = (0..n).map(|i| match i % 5 { 0 => sz(1920, 1032), 1 => sz(700, 1400), 2 => sz(0, 0), 3 => sz(5000, 90), _ => sz(400, 300) }).collect();
            let l = switchLaid(&sizes, most, high, px);
            assert_eq!(l.cells.len(), n);
            assert!(l.size.cx <= most.cx && l.size.cy <= most.cy, "{n} windows need {}x{} of {}x{}", l.size.cx, l.size.cy, most.cx, most.cy);
            for (i, (r, p)) in l.cells.iter().enumerate() {
                assert!(r.left >= 0 && r.top >= 0 && r.right <= l.size.cx && r.bottom <= l.size.cy && r.right - r.left >= px(60) && r.bottom - r.top >= px(30), "{i} of {n} lies at {r:?}");
                assert!(isEmpty(p) || p.left >= r.left && p.right <= r.right && p.top >= r.top && p.bottom <= r.bottom, "the picture of {i} of {n} lies at {p:?} in {r:?}");
                for (o, _) in &l.cells[..i] { assert!(o.right <= r.left || r.right <= o.left || o.bottom <= r.top || r.bottom <= o.top, "{i} of {n} lies on another"); }
            }
            if n <= 6 { assert!(l.cells.iter().all(|c| !isEmpty(&c.1)), "{n} windows have pictures"); }
        }
    }
    let l = switchLaid(&[sz(1920, 1080), sz(960, 1080)], sz(1689, 907), 205, |v| v);
    assert!(l.cells[0].1.bottom - l.cells[0].1.top == 205 && l.cells[1].1.right - l.cells[1].1.left == 182, "pictures keep the shape of their windows");
}
