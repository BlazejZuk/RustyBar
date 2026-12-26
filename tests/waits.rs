//! What waits for other programs must not hold up the bars: jump lists, windows that do not answer, and bars that hang themselves.
//! Programs that hang are this one, started again as `child`, with a hidden window; only one test needs a small window that shows.
#![allow(non_snake_case)]
use rb::common::*;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::core::w as wz;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

/// The log goes to an empty folder instead of that of the person who runs the tests
fn ownFolder() {
    let dir = std::env::temp_dir().join("RustyBar tests of waiting");
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("RUSTYBAR_HOME", &dir);
}
fn pause(ms: u64) { std::thread::sleep(Duration::from_millis(ms)); }

/// A window with the class of our main one, shown only for `RUSTYBAR_SHOWN`. It answers for that long, then its thread sleeps for `hang` ms.
fn hiddenWindow(tell: impl FnOnce(usize), answer: u64, hang: u64) {
    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_SYSCOMMAND && wp.0 & 0xFFF0 == SC_CLOSE as usize { std::process::exit(5); }
        DefWindowProcW(h, m, wp, lp)
    }
    unsafe {
        let inst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: wz!("RustyBar.Main"), ..Default::default() });
        let shown = std::env::var("RUSTYBAR_SHOWN").is_ok();
        let (ex, style, size) = if shown { (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW, 200) } else { (WS_EX_TOOLWINDOW, WS_POPUP, 0) };
        let h = CreateWindowExW(ex, wz!("RustyBar.Main"), wz!("Test"), style, 0, 0, size, size, None, None, Some(inst), None).unwrap();
        if shown { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
        tell(h.0 as usize);
        let answersUntil = Instant::now() + Duration::from_millis(answer);
        let mut m = MSG::default();
        while Instant::now() < answersUntil {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            pause(5);
        }
        pause(hang);
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
    }
}
fn windowOf(c: &Child) -> HWND {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        let mut h = None;
        while let Ok(next) = unsafe { FindWindowExW(None, h, wz!("RustyBar.Main"), PCWSTR::null()) } {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(next, Some(&mut pid)); }
            if pid == c.id() { return next; }
            h = Some(next);
        }
        pause(20);
    }
    panic!("the child has no window");
}
fn start(answer: u64, hang: u64) -> Child {
    Command::new(std::env::current_exe().unwrap()).args(["child", "--exact", "--ignored"]).env("RUSTYBAR_CHILD", format!("{answer} {hang}")).spawn().unwrap()
}
#[test]
#[ignore = "the program that the other tests start"]
fn child() {
    let Ok(how) = std::env::var("RUSTYBAR_CHILD") else { return };
    let (answer, hang) = how.split_once(' ').unwrap();
    hiddenWindow(|_| {}, answer.parse().unwrap(), hang.parse().unwrap());
    std::process::exit(7);
}

#[test]
fn aMenuDoesNotWaitForASlowList() {
    ownFolder();
    fn read(of: &ListOf) -> Vec<JumpItem> {
        if of.id == "none" { return vec![]; }
        if of.id == "slow" { pause(700); }
        vec![JumpItem { title: of.id.clone(), ..Default::default() }]
    }
    let reader = Reader::new(read);
    let ask = |ids: &[&str], ms: u64| {
        let start = Instant::now();
        let list = reader.ask(ids.iter().map(|t| ListOf { id: w(t), name: w("test") }).collect(), Duration::from_millis(ms));
        (list.iter().map(|j| j.title.to_string()).collect::<Vec<_>>(), start.elapsed().as_millis())
    };
    assert_eq!(ask(&["fast"], 5000).0, ["fast"]);
    assert_eq!(ask(&["none", "fast"], 5000).0, ["fast"], "the second app has a list where the first has none");
    let (list, took) = ask(&["slow"], 100);
    assert!(list.is_empty() && took < 500, "{list:?} after {took} ms");
    pause(1200);
    let (list, took) = ask(&["slow"], 100);
    assert!(list == ["slow"] && took < 500, "the late list is there the next time: {list:?} after {took} ms");
}

#[test]
fn aWindowThatHangsIsNotWaitedFor() {
    ownFolder();
    let (tell, told) = std::sync::mpsc::channel();
    let other = std::thread::spawn(move || hiddenWindow(|h| tell.send(h).unwrap(), 1000, 2000));
    let h = HWND(told.recv().unwrap() as *mut _);
    assert!(listens(h, 900));
    assert!(silentOnes(&[h]).is_empty());
    pause(1300); // now it sleeps, and Windows does not call it hung yet
    let start = Instant::now();
    assert!(!listens(h, 60));
    assert_eq!(silentOnes(&[h]), [h]);
    assert!(start.elapsed().as_millis() < 900, "{:?}", start.elapsed());
    assert_eq!(programToEnd(h), None, "never ourselves");
    other.join().unwrap();
}

#[test]
fn aProgramThatHangsCanBeEndedAndOthersAreAskedToClose() {
    ownFolder();
    let (mut hangs, mut listens) = (start(0, 30000), start(30000, 0));
    let (h, l) = (windowOf(&hangs), windowOf(&listens));
    assert_eq!((programToEnd(h), programToEnd(l)), (Some(hangs.id()), Some(listens.id())));
    askToClose(&[l]);
    assert_eq!(listens.wait().unwrap().code(), Some(5), "it heard the request");
    let start = Instant::now();
    endPrograms(&[h]);
    assert!(start.elapsed().as_millis() < 1000, "that is done by another thread");
    assert_eq!(hangs.wait().unwrap().code(), Some(1));
}

/// Windows covers a window that hangs with a stand-in that belongs to dwm.exe, and that is what the bars then see
#[test]
fn theStandInOfWindowsLeadsToTheProgramThatHangs() {
    ownFolder();
    let mut hangs = Command::new(std::env::current_exe().unwrap()).args(["child", "--exact", "--ignored"]).env("RUSTYBAR_CHILD", "500 60000").env("RUSTYBAR_SHOWN", "1").spawn().unwrap();
    let h = windowOf(&hangs);
    let until = Instant::now() + Duration::from_secs(20);
    let mut found = None;
    while found.is_none() && Instant::now() < until {
        pause(200);
        let _ = unsafe { PostMessageW(Some(h), WM_MOUSEMOVE, WPARAM(0), LPARAM(0)) }; // it comes when somebody uses the window
        let mut g = None;
        while let Ok(next) = unsafe { FindWindowExW(None, g, wz!("Ghost"), PCWSTR::null()) } {
            if programToEnd(next) == Some(hangs.id()) { found = Some(next); break; }
            g = Some(next);
        }
    }
    let Some(ghost) = found else { // Wine has none
        println!("no stand-in came, so this was not tried");
        hangs.kill().unwrap();
        hangs.wait().unwrap();
        return;
    };
    println!("the stand-in came");
    assert_eq!(silentOnes(&[ghost]), [ghost]);
    endPrograms(&[ghost]);
    assert_eq!(hangs.wait().unwrap().code(), Some(1));
}

#[test]
fn aWindowThatHangsIsNotMovedNow() {
    ownFolder();
    let mut hangs = start(0, 30000);
    let h = windowOf(&hangs);
    pause(200);
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> windows::core::BOOL { (*(p.0 as *mut Vec<HMONITOR>)).push(m); true.into() }
    let mut all: Vec<HMONITOR> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize)); }
    match all.into_iter().find(|&m| m != monitorOf(h)) {
        Some(other) => {
            let start = Instant::now();
            assert!(!moveToMonitor(h, other));
            assert!(start.elapsed().as_millis() < 1000, "{:?}", start.elapsed());
        }
        None => println!("one monitor only, so this was not tried"),
    }
    hangs.kill().unwrap();
    hangs.wait().unwrap();
}

#[test]
fn howOftenASilentProgramIsAsked() {
    let mut p = Patience::default();
    assert!(!p.waits() && p.mayAsk(0) && !p.over(u64::MAX));
    let (mut now, mut asked) = (5000, 0);
    while !p.over(now) {
        if p.mayAsk(now) { p.heard(false, now); asked += 1; }
        now += 50;
    }
    assert!((64900..65200).contains(&now), "a minute, not {now}");
    assert!((70..85).contains(&asked), "{asked}");
    p.heard(true, now);
    assert!(!p.waits() && p.mayAsk(now), "it answered, so all is as before");
}

#[test]
fn barsThatHangAreEndedAndOthersLeftAlone() {
    ownFolder();
    let (mut hangs, mut lives) = (start(1500, 60000), start(5000, 0)); // the second one answers until it ends by itself
    let watch = |c: &Child| { windowOf(c); let p = c.as_raw_handle() as usize; std::thread::spawn(move || waitForEnd(HANDLE(p as *mut _), 200, 2000)) };
    let both = [watch(&hangs), watch(&lives)];
    for t in both { t.join().unwrap(); }
    assert_eq!(hangs.wait().unwrap().code(), Some(0xCFFFFFFFu32 as i32));
    assert_eq!(lives.wait().unwrap().code(), Some(7));
}

#[test]
fn howLongTheBarsMaySayNothing() {
    let mut s = Silence::default();
    for _ in 0..23 { assert!(!s.tooLong(false, 5000, kSilent), "they are still starting"); }
    assert!(s.tooLong(false, 5000, kSilent));
    let mut s = Silence::default();
    assert!(!s.tooLong(true, 5000, kSilent));
    for _ in 0..5 { assert!(!s.tooLong(false, 5000, kSilent)); }
    assert!(s.tooLong(false, 5000, kSilent));
    assert!(!s.tooLong(true, 5000, kSilent));
    assert!(!s.tooLong(false, 8 * 60 * 60 * 1000, kSilent), "a night asleep counts as one look");
}
