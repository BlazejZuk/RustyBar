//! Questions to the shell. An icon or a name can lie on a drive that does not answer, and then Windows takes 20 seconds and more to say so.
//! So the bars have them asked on threads of their own, wait a moment for the answers, and draw without one that takes longer: it comes
//! afterwards, with WM_ASKED. The designer asks and waits: it has no buttons that somebody wants to click meanwhile.
use crate::common::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

pub enum Answer { Icon(BitmapPtr), Name(WString) }
type Question = Box<dyn FnOnce() -> Answer + Send>;
struct Desk {
    open: BTreeSet<WString>,                 // asked and not answered yet
    line: VecDeque<(WString, Question)>,
    answers: Vec<(WString, Answer)>,
    free: usize, threads: usize,             // free: those that wait for a question
    waited: Duration, since: Option<Instant>, // how long the bars have waited since then
}
static s_desk: Mutex<Desk> = Mutex::new(Desk { open: BTreeSet::new(), line: VecDeque::new(), answers: Vec::new(), free: 0, threads: 0, waited: Duration::ZERO, since: None });
static s_question: Condvar = Condvar::new();
static s_answer: Condvar = Condvar::new();
static s_later: AtomicBool = AtomicBool::new(false);
const kMost: usize = 6;                                  // one that waits for a drive does not hold up the others
const kWait: Duration = Duration::from_millis(150);      // for all icons together, so that a bar has them in its first picture as long as Windows is quick
const kRest: Duration = Duration::from_secs(5);          // and no more than that in so long
const kMore: Duration = Duration::from_millis(500);      // the next question often follows at once, and the shell answers it faster if it can stay
fn desk() -> MutexGuard<'static, Desk> { s_desk.lock().unwrap_or_else(|e| e.into_inner()) }

/// From now on this program waits only a moment for an answer. on: the bars
pub fn askLater(on: bool) { s_later.store(on, SeqCst); }

fn work() {
    let mut com = false;
    let mut d = desk();
    loop {
        if let Some((key, q)) = d.line.pop_front() {
            drop(d);
            if !com { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); } com = true; }
            let a = q();
            d = desk();
            d.open.remove(&key);
            d.answers.push((key, a));
            s_answer.notify_all();
            unsafe { let _ = PostMessageW(Some(g_mainWnd.v()), WM_ASKED, WPARAM(0), LPARAM(0)); }
            continue;
        }
        d.free += 1;
        let (back, over) = s_question.wait_timeout(d, if com { kMore } else { Duration::from_secs(20) }).unwrap_or_else(|e| e.into_inner());
        d = back;
        d.free -= 1;
        if !over.timed_out() || !d.line.is_empty() { continue; }
        if !com { d.threads -= 1; return; }
        drop(d);
        unsafe { CoUninitialize(); } // while it rests, nobody here would answer the messages that COM gets
        com = false;
        d = desk();
    }
}
/// The answer, or None if it comes later. Somebody who asks the same again in the meantime gets None at once.
pub fn askShell(key: &WString, q: impl FnOnce() -> Answer + Send + 'static) -> Option<Answer> {
    if !s_later.load(SeqCst) { return Some(q()); }
    let mut d = desk();
    let ready = |d: &mut Desk| d.answers.iter().position(|a| a.0 == *key).map(|i| d.answers.remove(i).1);
    if let Some(a) = ready(&mut d) { return Some(a); } // it has just come
    if !d.open.insert(key.clone()) { return None; }
    d.line.push_back((key.clone(), Box::new(q)));
    if d.free < d.line.len() && d.threads < kMost { d.threads += 1; std::thread::spawn(work); } else { s_question.notify_one(); }
    let start = Instant::now();
    if d.since.is_none_or(|s| s.elapsed() > kRest) { d.since = Some(start); d.waited = Duration::ZERO; }
    let most = kWait.saturating_sub(d.waited);
    let before = d.waited;
    loop {
        let passed = start.elapsed();
        d.waited = before + passed;
        if let Some(a) = ready(&mut d) { return Some(a); }
        if passed >= most { return None; }
        d = s_answer.wait_timeout(d, most - passed).unwrap_or_else(|e| e.into_inner()).0;
    }
}
/// WM_ASKED: the answers that nobody has waited for
pub fn asked() -> Vec<(WString, Answer)> { std::mem::take(&mut desk().answers) }
