// Which icons windows name and which ones the buttons of the bars show, on real Windows. test/windows/faces.ps1 uses it.
//   faces windows          every window that has a button: its program and ID, and the sizes of the icons that it names
//   faces bar NAME [FILE]  the buttons of the bars that have NAME in their name: nine colours from the middle of the button, where its icon is, and
//                          its picture in FILE with a number behind it
#![allow(non_snake_case, unused_must_use)]
use rb::common::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::{Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Descendants}, HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2}};

windows::core::link!("user32.dll" "system" fn PrintWindow(h: HWND, dc: HDC, flags: u32) -> windows::core::BOOL);
fn tops() -> Vec<HWND> {
    unsafe extern "system" fn one(h: HWND, p: LPARAM) -> windows::core::BOOL { (*(p.0 as *mut Vec<HWND>)).push(h); true.into() }
    let mut v: Vec<HWND> = vec![];
    unsafe { EnumWindows(Some(one), LPARAM(&mut v as *mut _ as isize)); }
    v
}
/// What the window shows there. Not taken from the screen: a new Windows can have something over all of it.
fn pictureIn(h: HWND, r: &RECT) -> Vec<u32> { unsafe {
    let mut all = RECT::default(); GetWindowRect(h, &mut all);
    let (cx, cy, tx, ty) = (all.right - all.left, all.bottom - all.top, r.right - r.left, r.bottom - r.top);
    let (screen, dc) = (GetDC(None), CreateCompatibleDC(None));
    let b = CreateCompatibleBitmap(screen, cx, cy);
    let was = SelectObject(dc, b.into());
    PrintWindow(h, dc, 2); // PW_RENDERFULLCONTENT
    SelectObject(dc, was);
    let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: cx, biHeight: -cy, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut px = vec![0u32; (cx * cy) as usize];
    GetDIBits(dc, b, 0, cy as u32, Some(px.as_mut_ptr() as *mut _), &mut i, DIB_RGB_COLORS);
    DeleteObject(b.into()); DeleteDC(dc); ReleaseDC(None, screen);
    let at = |x: i32, y: i32| if (0..cx).contains(&x) && (0..cy).contains(&y) { px[(y * cx + x) as usize] } else { 0 };
    (0..tx * ty).map(|n| at(r.left - all.left + n % tx, r.top - all.top + n / tx)).collect()
} }
fn save(px: &[u32], cx: i32, file: &str) {
    let px: Vec<u32> = px.iter().map(|p| p | 0xFF000000).collect();
    bitmapOf(&px, cx, px.len() as i32 / cx).unwrap().Save(&w(file), &GUID::from_values(0x557cf406, 0x1a04, 0x11d3, [0x9a, 0x73, 0, 0, 0xf8, 0x1e, 0xf3, 0x2e]));
}
fn main() { unsafe {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    gdip::startup();
    let a: Vec<String> = std::env::args().collect();
    for h in tops() { if ["UserOOBEWindowClass", "Shell_OOBEProxy"].contains(&className(h).to_string().as_str()) { ShowWindow(h, SW_HIDE); } } // a new Windows wants to be set up first: a window of Explorer that is no folder
    if a.len() == 2 && a[1] == "windows" {
        for h in tops().into_iter().filter(|&h| IsWindowVisible(h).as_bool() && isAppWindow(h, true)) {
            let ask = |what: usize| { let mut r = 0; SendMessageTimeoutW(h, WM_GETICON, WPARAM(what), LPARAM(0), SMTO_ABORTIFHUNG, 500, Some(&mut r)); r };
            let sizes: Vec<_> = [("big", ask(1)), ("small2", ask(2)), ("class", GetClassLongPtrW(h, GCLP_HICON)), ("classSmall", GetClassLongPtrW(h, GCLP_HICONSM))].into_iter()
                .filter_map(|(n, i)| iconToBitmap(HICON(i as *mut _)).map(|b| format!("{n} {}", b.GetWidth()))).collect();
            let app = appOf(h);
            println!("{} [{}] {}: {}", app.target, className(h), app.aumid, sizes.join(", "));
        }
    } else if a.len() > 2 && a[1] == "bar" {
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let mut bars: Vec<(i32, HWND)> = tops().into_iter().filter(|&h| className(h) == "RustyBar.Bar").map(|h| { let mut r = RECT::default(); GetWindowRect(h, &mut r); (r.left, h) }).collect();
        bars.sort_by_key(|b| b.0);
        let mut n = 0;
        for (_, h) in bars {
            let Ok(all) = u.ElementFromHandle(h).and_then(|e| e.FindAll(TreeScope_Descendants, &u.CreateTrueCondition()?)) else { continue };
            for e in (0..all.Length().unwrap_or(0)).filter_map(|i| all.GetElement(i).ok()) {
                let (name, r) = (e.CurrentName().unwrap_or_default().to_string(), e.CurrentBoundingRectangle().unwrap_or_default());
                if !name.contains(&a[2]) || r.right <= r.left { continue; }
                n += 1;
                let (px, cx, cy) = (pictureIn(h, &r), r.right - r.left, r.bottom - r.top);
                let nine: Vec<_> = (0..9).map(|i| format!("{:06X}", px[((cy / 2 + (i / 3 - 1) * 5) * cx + cx / 2 + (i % 3 - 1) * 5) as usize] & 0xFFFFFF)).collect();
                println!("{}", nine.join(" "));
                if a.len() > 3 { save(&px, cx, &a[3].replace(".png", &format!("{n}.png"))); }
            }
        }
    } else { println!("see its first lines"); }
} }
