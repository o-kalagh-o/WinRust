use super::*;

thread_local! {
    static RECENT: RefCell<Vec<(HWND, u32)>> = const { RefCell::new(Vec::new()) };
}

unsafe fn process(w: HWND) -> u32 {
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    pid
}

pub(crate) fn forget(w: HWND) {
    RECENT.with_borrow_mut(|v| v.retain(|&(h, _)| h != w));
}

pub(crate) unsafe fn observed(w: HWND, pid: u32) {
    if pid == 0 || pid == std::process::id() || w == GetDesktopWindow() || w == GetShellWindow() { return; }
    RECENT.with_borrow_mut(|v| alt_order::promote(v, (w, pid)));
}

pub(super) unsafe fn confirmed(w: HWND) { observed(w, process(w)); }

/// Prefer independently listed dialogs over their owners. An unlisted shell surface
/// must not masquerade as the active app on the pointer's monitor.
fn listed<T: Copy + PartialEq>(w: T, wins: &[T], owner: impl FnOnce() -> Option<T>) -> Option<T> {
    if wins.contains(&w) { Some(w) } else { owner().filter(|app| wins.contains(app)) }
}

unsafe fn representative(w: HWND, wins: &[HWND]) -> Option<HWND> {
    if w.is_null() { return None; }
    listed(w, wins, || {
        if process(w) == std::process::id() { return None; }
        recent::card_for(w, wins)
    })
}

pub(super) unsafe fn snapshot(front: HWND, wins: &[HWND]) -> (Option<HWND>, Vec<HWND>) {
    let current = representative(front, wins);
    if let Some(w) = current { confirmed(w); }
    // Keep history across monitor and virtual desktop filters. Validate handle reuse
    // outside the RefCell borrow, since window queries can dispatch messages.
    let entries = RECENT.with_borrow(Clone::clone);
    let mut recent = Vec::new();
    for (w, pid) in entries.into_iter().rev() {
        if process(w) != pid { forget(w); continue; }
        if let Some(app) = representative(w, wins) { alt_order::promote(&mut recent, app); }
    }
    (current, recent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_dialog_is_distinct_but_an_unlisted_modal_represents_its_owner() {
        assert_eq!(listed(2, &[1, 2], || Some(1)), Some(2));
        assert_eq!(listed(2, &[1], || Some(1)), Some(1));
        assert_eq!(listed(3, &[1], || None), None);
    }

    #[test]
    fn destruction_removes_all_identities_of_a_handle() {
        let a = std::ptr::without_provenance_mut(1);
        let b = std::ptr::without_provenance_mut(2);
        RECENT.set(vec![(a, 42), (b, 7), (a, 8)]);
        forget(a);
        assert_eq!(RECENT.take(), [(b, 7)]);
    }
}
