//! Questions to the shell. An icon or a name can lie on a drive that does not answer, and then Windows takes 20 seconds and more to say so.
//! So the bars have them asked on threads of their own, wait a moment for the answer, and draw without it when it takes longer: it comes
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
    late: Option<Instant>,                   // when the bars last waited in vain
}
static s_desk: Mutex<Desk> = Mutex::new(Desk { open: BTreeSet::new(), line: VecDeque::new(), answers: Vec::new(), free: 0, threads: 0, late: None });
static s_question: Condvar = Condvar::new();
static s_answer: Condvar = Condvar::new();
static s_later: AtomicBool = AtomicBool::new(false);
const kMost: usize = 6;                                  // one that waits for a drive does not hold up the others
const kWait: Duration = Duration::from_millis(150);      // so that a bar has its icons in its first picture, as long as Windows is quick
const kRest: Duration = Duration::from_secs(5);          // after waiting in vain, nobody waits for so long
fn desk() -> MutexGuard<'static, Desk> { s_desk.lock().unwrap_or_else(|e| e.into_inner()) }

/// From now on this program waits only a moment for an answer. on: the bars
pub fn askLater(on: bool) { s_later.store(on, SeqCst); }

fn work() {
    let mut d = desk();
    loop {
        let Some((key, q)) = d.line.pop_front() else {
            d.free += 1;
            let (back, over) = s_question.wait_timeout(d, Duration::from_secs(20)).unwrap_or_else(|e| e.into_inner());
            d = back;
            d.free -= 1;
            if over.timed_out() && d.line.is_empty() { d.threads -= 1; return; }
            continue;
        };
        drop(d);
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let a = q();
        unsafe { CoUninitialize(); } // between two questions nobody here would answer the messages that COM gets
        d = desk();
        d.open.remove(&key);
        d.answers.push((key, a));
        s_answer.notify_all();
        unsafe { let _ = PostMessageW(Some(g_mainWnd.v()), WM_ASKED, WPARAM(0), LPARAM(0)); }
    }
}
/// The answer, or None if it comes later. Somebody who asks the same again in the meantime gets None at once.
pub fn askShell(key: &WString, q: impl FnOnce() -> Answer + Send + 'static) -> Option<Answer> {
    if !s_later.load(SeqCst) { return Some(q()); }
    let start = Instant::now();
    let mut d = desk();
    if !d.open.insert(key.clone()) { return None; }
    d.line.push_back((key.clone(), Box::new(q)));
    if d.free < d.line.len() && d.threads < kMost { d.threads += 1; std::thread::spawn(work); } else { s_question.notify_one(); }
    if d.late.is_some_and(|l| l.elapsed() < kRest) { return None; }
    loop {
        if let Some(i) = d.answers.iter().position(|a| a.0 == *key) { return Some(d.answers.remove(i).1); }
        let left = kWait.saturating_sub(start.elapsed());
        if left.is_zero() { d.late = Some(Instant::now()); return None; }
        d = s_answer.wait_timeout(d, left).unwrap_or_else(|e| e.into_inner()).0;
    }
}
/// WM_ASKED: the answers that nobody has waited for
pub fn asked() -> Vec<(WString, Answer)> { std::mem::take(&mut desk().answers) }
