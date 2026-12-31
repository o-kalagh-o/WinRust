//! Physical capture ends before kb-synth posts the masked completion. The bar
//! retains that gesture until the completion, even if another Tab arrived first.
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};

// ALT_TAB: 0/1 opens, 2/3 steps, 4/5 moves by row; low bit means backwards.
pub(crate) const STEP: usize = 2;
pub(crate) const ROW: usize = 4;
static NEXT: AtomicIsize = AtomicIsize::new(1);
static CAPTURE: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn chord(tracked: u8, flagged: bool, ctrl: bool) -> bool {
    !ctrl && (tracked != 0 || flagged)
}

pub(crate) fn last_alt(vk: u16, tracked: u8) -> bool {
    match vk {
        VK_LMENU => tracked & 2 == 0,
        VK_RMENU => tracked & 1 == 0,
        VK_MENU => tracked == 0,
        _ => false,
    }
}

pub(crate) fn capture() -> isize { CAPTURE.load(SeqCst) }

pub(crate) fn release(id: isize) {
    if CAPTURE.compare_exchange(id, 0, SeqCst, SeqCst).is_ok() {
        SWITCHING.store(false, SeqCst);
        if capture() != 0 { SWITCHING.store(true, SeqCst); }
    }
}

pub(crate) fn tab(back: bool, post: impl FnOnce(usize, isize) -> bool) -> bool {
    if SWITCHING.load(SeqCst) { return post(STEP + usize::from(back), capture()); }
    let id = NEXT.fetch_add(1, Relaxed);
    CAPTURE.store(id, SeqCst);
    SWITCHING.store(true, SeqCst);
    post_start(back, id, post, release)
}

fn post_start(back: bool, id: isize, post: impl FnOnce(usize, isize) -> bool, rollback: impl FnOnce(isize)) -> bool {
    let accepted = post(usize::from(back), id);
    if !accepted { rollback(id); }
    accepted
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { Start(bool), Step(bool, bool), Delete, Finish(bool) }

#[derive(Default)]
struct Inbox {
    active: Option<isize>,
    pending: VecDeque<(isize, Action)>,
}

impl Inbox {
    fn push(&mut self, id: isize, action: Action) {
        if self.active == Some(id) || matches!(action, Action::Start(_)) || self.pending.iter().any(|x| x.0 == id) {
            self.pending.push_back((id, action));
        }
    }

    fn pop(&mut self) -> Option<Action> {
        let id = *self.active.get_or_insert(self.pending.front()?.0);
        let index = self.pending.iter().position(|x| x.0 == id)?;
        self.pending.remove(index).map(|x| x.1)
    }

    fn finish(&mut self) -> Option<isize> {
        let id = self.active.take()?;
        self.pending.retain(|x| x.0 != id);
        Some(id)
    }
}

thread_local! {
    static INBOX: RefCell<Inbox> = RefCell::new(Inbox::default());
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn ensure_grid() { INBOX.with_borrow_mut(|q| { q.active.get_or_insert(0); }); }

pub(super) fn released() -> bool {
    INBOX.with_borrow(|q| already_released(q.active, capture()))
}

fn already_released(active: Option<isize>, held: isize) -> bool {
    active.is_some_and(|id| id != 0 && held != id)
}

pub(super) fn retire() {
    if let Some(id) = INBOX.with_borrow_mut(Inbox::finish) { release(id); }
}

pub(super) unsafe fn finish(cancel: bool) {
    if INBOX.with_borrow(|q| q.active.is_none()) { return; }
    let nested = BUSY.replace(true);
    retire(); // before SetForegroundWindow can synchronously send WA_INACTIVE
    super::handoff_selection(cancel);
    if !nested {
        BUSY.set(false);
        drain();
    }
}

pub(crate) unsafe fn dispatch(up: bool, wp: usize, id: isize) {
    let back = wp & 1 != 0;
    let action = match (up, wp) {
        (false, 0 | 1) => Action::Start(back),
        (false, 2..=5) => Action::Step(back, wp >= ROW),
        (true, 0 | 1) => Action::Finish(back),
        (true, 2) => Action::Delete,
        _ => return,
    };
    // The outside-click watcher and touchpad predate keyboard gesture IDs.
    let id = if id == 0 && action == Action::Finish(true) {
        INBOX.with_borrow(|q| q.active.unwrap_or(0))
    } else { id };
    INBOX.with_borrow_mut(|q| q.push(id, action));
    drain();
}

unsafe fn drain() {
    if BUSY.replace(true) { return; }
    while let Some(action) = INBOX.with_borrow_mut(Inbox::pop) {
        match action {
            Action::Start(back) => alt_tab(back, false),
            Action::Step(back, row) => navigation::step(SWWND.get(), back, row),
            Action::Delete => alt_close(SW.with_borrow(|(_, i)| *i)),
            Action::Finish(cancel) => finish(cancel),
        }
    }
    BUSY.set(false);
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};

    #[test]
    fn modifiers_and_last_physical_release() {
        assert!(chord(1, false, false));
        assert!(chord(0, true, false));
        assert!(!chord(0, false, false));
        assert!(!chord(2, true, true));
        assert!(!last_alt(VK_LMENU, 2));
        assert!(!last_alt(VK_RMENU, 1));
        assert!(last_alt(VK_RMENU, 0));
    }

    #[test]
    fn failed_start_releases_its_capture_and_does_not_swallow_tab() {
        let mut failed = None;
        assert!(!post_start(true, 42, |action, id| {
            assert_eq!((action, id), (1, 42));
            false
        }, |id| failed = Some(id)));
        assert_eq!(failed, Some(42));
        assert!(post_start(false, 43, |action, id| (action, id) == (0, 43), |_| panic!()));
    }

    #[test]
    fn only_released_keyboard_gestures_skip_the_popup() {
        assert!(!already_released(Some(0), 0));
        assert!(!already_released(Some(8), 8));
        assert!(already_released(Some(8), 0));
        assert!(already_released(Some(8), 9));
    }

    #[test]
    fn delayed_mask_does_not_commit_the_next_tap() {
        let mut q = Inbox::default();
        q.push(1, Start(false));
        q.push(1, Step(true, false));
        q.push(2, Start(true));
        q.push(2, Finish(false));
        assert_eq!(q.pop(), Some(Start(false)));
        assert_eq!(q.pop(), Some(Step(true, false)));
        assert_eq!(q.pop(), None);
        q.push(1, Finish(false));
        assert_eq!(q.pop(), Some(Finish(false)));
        assert_eq!(q.finish(), Some(1));
        q.push(1, Finish(false));
        assert_eq!(q.pop(), Some(Start(true)));
        assert_eq!(q.pop(), Some(Finish(false)));
        assert_eq!(q.finish(), Some(2));
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn cancelled_grid_and_empty_snapshot_ignore_queued_keys() {
        for id in [0, 7] {
            let mut q = Inbox::default();
            q.push(id, Start(false));
            assert_eq!(q.pop(), Some(Start(false)));
            q.push(id, Finish(true));
            q.push(id, Delete);
            assert_eq!(q.pop(), Some(Finish(true)));
            assert_eq!(q.finish(), Some(id));
            assert_eq!(q.finish(), None);
            q.push(id, Step(false, true));
            q.push(id, Finish(false));
            assert_eq!(q.pop(), None);
        }
    }
}
