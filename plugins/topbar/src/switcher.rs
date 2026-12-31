//! topbar: the Alt+Tab grid.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

mod navigation;
pub(crate) mod history;
pub(crate) mod session;
mod layout;
pub(crate) mod paint;
pub(super) mod recent;
mod load; // the cards' icons and previews, one at a time
thread_local! {
    pub(super) static SWWND: Cell<HWND> = const { Cell::new(null_mut()) }; // the Alt+Tab switcher
    pub(super) static SW: RefCell<(Vec<HWND>, usize)> = const { RefCell::new((Vec::new(), 0)) }; // frozen MRU order and selection
    static ORIGIN: Cell<HWND> = const { Cell::new(null_mut()) };
    pub(super) static SW_MON: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) }; // the monitor it is shown on
    pub(super) static SW_CARDS: RefCell<(Vec<RECT>, Vec<Option<thumbs::Thumbnail>>)> = const { RefCell::new((Vec::new(), Vec::new())) }; // card rects, DWM previews
    pub(super) static SW_HOVER: Cell<Option<usize>> = const { Cell::new(None) };
    pub(super) static SW_ON_X: Cell<bool> = const { Cell::new(false) };
    pub(super) static SW_CLOSE_PRESS: Cell<Option<HWND>> = const { Cell::new(None) };
    // where the pointer was when the cards were laid out: a window appearing under a still pointer gets a WM_MOUSEMOVE,
    // which must not pick the card under it (#183, #116); None once the pointer really moved
    pub(super) static SW_PT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    // a game's cursor clip when the switcher opened, and its window: put back on close when we return to it
    pub(super) static SW_CLIP: Cell<Option<(RECT, HWND)>> = const { Cell::new(None) };
    // force_fg takes the foreground by attaching and detaching its input queue, and that churn deactivates the window
    // for a moment: it must not close the grid it has just shown (#4801)
    static SW_ACTIVATING: Cell<bool> = const { Cell::new(false) };
}

/// Keep windows on the listed foreground window's monitor, falling back to the pointer
/// only for an unlisted foreground (or none: the option for the pointer's monitor). An unknown monitor leaves the list empty.
fn per_monitor<W: Copy + PartialEq, M: Copy + PartialEq>(
    wins: &mut Vec<W>, foreground: Option<W>, monitor_of: impl Fn(W) -> Option<M>, pointer: impl FnOnce() -> Option<M>, on: bool,
) -> Option<M> {
    if !on { return None; }
    let target = match foreground.filter(|f| wins.contains(f)) {
        Some(f) => monitor_of(f),
        None => pointer(),
    };
    if let Some(m) = target {
        wins.retain(|&w| monitor_of(w) == Some(m));
    } else {
        wins.clear();
    }
    target
}

pub(super) unsafe fn alt_tab(back: bool, by_row: bool) {
    let sw = SWWND.get();
    if SW.with_borrow(|(v, _)| !v.is_empty()) {
        navigation::step(sw, back, by_row);
        return;
    }
    if by_row { return; }
    session::ensure_grid();
    if !snapshot(back) { session::retire(); return; }
    if !session::released() { show_grid(sw); }
}

unsafe fn snapshot(back: bool) -> bool {
    let front = GetForegroundWindow();
    let mut v = alt_tab_windows();
    let (current, recent) = history::snapshot(front, &v);
    // per monitor: only the windows on the active window's monitor (the pointer's when the active window is not listed,
    // e.g. the desktop or the bar), shown on that monitor; one window or none too, never another monitor's. A minimized
    // window counts on the monitor of its restore rectangle (MonitorFromWindow uses it), where it comes back.
    let [ml, mt, mr, mb] = crate::barmon::rect();
    let mut mon = RECT { left: ml, top: mt, right: mr, bottom: mb };
    let known = |m: HMONITOR| Some(m).filter(|m| !m.is_null());
    let pointer = || {
        let mut p: POINT = zeroed();
        if GetCursorPos(&mut p) != 0 { known(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)) } else { known(crate::barmon::hmon()) }
    };
    let of = |w: HWND| known(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST));
    // the user can pick the pointer's monitor instead, wherever the active window is
    let active = current.filter(|_| opt(Opt::AltTabPointer) == 0);
    let target = per_monitor(&mut v, active, of, pointer, i18n::style::alttab_per_monitor());
    if let Some(m) = target {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) != 0 {
            mon = mi.rcMonitor;
        } else {
            v.clear(); // no rectangle to show it on: nothing, rather than another monitor's windows on the bar's one
        }
    }
    if v.is_empty() {
        if GetAsyncKeyState(VK_MENU as i32) < 0 {
            keys(&[0xE8]); // the hook ate the Tab: a lone Alt release would open the active app's menu bar
        }
        return false;
    }
    let mut listed: Vec<_> = v.into_iter().map(|w| (w, GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)).collect();
    let (mut cards, mut selected) = alt_order::initial(&mut listed, current, &recent, back);
    let active = current.unwrap_or(front);
    recent::prioritize(&mut cards, active);
    if recent::apply_desktop(&mut cards, active) && !back { selected = 0; }
    SW.set((cards, selected));
    SW_MON.set(mon);
    ORIGIN.set(front);
    true
}

unsafe fn show_grid(sw: HWND) {
    // a game in mouse-look clips the pointer to a pixel at its center and re-clips it while it keeps the focus, so the
    // pointer snaps back the moment it leaves the cards. Take the focus (as the system switcher does) so the game lets
    // the pointer go anywhere, and release the clip too in case it keeps it without the focus.
    let mut c: RECT = zeroed();
    let fg = ORIGIN.get();
    SW_CLIP.set(None);
    if GetClipCursor(&mut c) != 0 && clipped(&c) {
        SW_CLIP.set(Some((c, fg)));
        ClipCursor(null());
        SetTimer(sw, SW_CLIP_TIMER, 10, None);
    }
    paint::start(sw);
    sw_layout(sw);
    outside_click::watch();
    // Own the foreground until the handoff, even when the cursor was not clipped.
    SW_ACTIVATING.set(true);
    force_fg(sw);
    SW_ACTIVATING.set(false);
    InvalidateRect(sw, null(), 0);
}

pub(super) unsafe fn invalidate_sw_cards(sw: HWND, indices: &[Option<usize>]) { SW_CARDS.with_borrow(|(r, _)| thumbs::invalidate_cards(sw, r, indices)); }

pub(super) use layout::sw_layout;

/// Request a normal close without activating the target. The app may cancel, so wait for its window to go away.
pub(super) unsafe fn alt_close(index: usize) {
    let w = SW.with_borrow(|(v, _)| v.get(index).copied());
    if let Some(w) = w {
        PostMessageW(w, WM_CLOSE, 0, 0);
    }
}

pub(super) unsafe fn sw_remove_window(w: HWND) {
    let empty = SW.with_borrow_mut(|(v, i)| {
        let index = v.iter().position(|&candidate| candidate == w)?;
        v.remove(index);
        *i = (*i - usize::from(index < *i)).min(v.len().saturating_sub(1));
        Some(v.is_empty())
    });
    if empty == Some(true) {
        alt_done(true);
    } else if empty == Some(false) && IsWindowVisible(SWWND.get()) != 0 {
        sw_layout(SWWND.get());
        InvalidateRect(SWWND.get(), null(), 0);
    }
}

/// Ignore hidden helper windows (common with Qt / Chromium) but respect modal dialogs.
unsafe fn active_popup(w: HWND) -> HWND {
    let owner = GetAncestor(w, GA_ROOTOWNER);
    let popup = GetLastActivePopup(if IsWindowEnabled(w) == 0 { owner } else { w });
    if popup != w && !popup.is_null() && IsWindowVisible(popup) != 0
        && IsWindowEnabled(popup) != 0
        && GetWindowLongW(popup, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE == 0
        && GetAncestor(popup, GA_ROOTOWNER) == owner
    { popup } else { w }
}

/// Submit the foreground change here. Queuing it behind a busy app on the switch
/// worker would let the next Alt+Tab run against the previous foreground again.
unsafe fn switch_to_card(w: HWND) {
    let target = active_popup(w);
    if GetForegroundWindow() == target && !crate::activate::needs_restore(target) { return; }
    let mut pid = 0;
    GetWindowThreadProcessId(target, &mut pid);
    if pid != 0 { AllowSetForegroundWindow(pid); }
    // Keep slow cross-thread restores off the bar thread. Windows preserves
    // WPF_RESTORETOMAXIMIZED, and the bar remembers windows it minimized itself.
    if crate::activate::needs_restore(w) { restore_card(w); }
    if target != w && crate::activate::needs_restore(target) { restore_card(target); }
    if SetForegroundWindow(target) == 0 || crate::activate::parked(target) {
        bring(target); // also unparks a window SetForegroundWindow accepted while invisible (#4134)
    }
}

/// A `WM_ACTIVATE (WA_INACTIVE)` closes the grid only once it is open and has taken the foreground: the churn of
/// `force_fg` while it does must not close the grid it has just shown (#4801).
fn cancel_on_deactivate(switching: bool, activating: bool, visible: bool) -> bool {
    switching && !activating && visible
}

fn handoff<T>(target: Option<T>, activate: impl FnOnce(T), hide: impl FnOnce()) {
    if let Some(w) = target { activate(w); }
    hide();
}

/// Task View without Explorer: the Alt+Tab grid, opened or closed by the bar's button and by Win+Tab.
pub(super) unsafe fn toggle_task_grid() {
    if IsWindowVisible(SWWND.get()) != 0 {
        alt_done(true);
    } else {
        SWITCHING.store(true, Relaxed);
        alt_tab(false, false);
    }
}

pub(super) unsafe fn alt_done(cancel: bool) {
    session::finish(cancel);
}

unsafe fn handoff_selection(cancel: bool) {
    let sw = SWWND.get();
    paint::stop(sw);
    load::stop();
    KillTimer(sw, SW_CLIP_TIMER);
    switcher_hover::reset(sw, None);
    outside_click::unwatch();
    let previous = ORIGIN.take();
    let selected = SW.with_borrow(|(wins, i)| wins.get(*i).copied()).filter(|&w| IsWindow(w) != 0 && IsWindowVisible(w) != 0);
    let target = if cancel || selected.is_none() {
        (GetForegroundWindow() == sw && IsWindowVisible(previous) != 0).then_some(previous)
    } else { selected };
    if !cancel && let Some(w) = selected { recent::remember(previous, w); }
    SW.take();
    // Hiding the active popup first gives Windows a chance to reactivate the old app.
    handoff(target, |w| {
        if !cancel && w as isize != FS_WND.get() { FS_LEFT.set(now_ms()); }
        switch_to_card(w);
    }, || { ShowWindow(sw, SW_HIDE); });
    preview_material::release(sw);
    SW_HOVER.set(None);
    SW_ON_X.set(false);
    SW_CLOSE_PRESS.set(None);
    SW_CARDS.with_borrow_mut(|(r, ids)| {
        thumbs::unregister(sw, ids);
        r.clear();
    });
    if let Some((c, fg)) = SW_CLIP.take()
        && GetForegroundWindow() == fg { ClipCursor(&c); }
    let front = GetForegroundWindow();
    if !cancel && selected == Some(front) { history::confirmed(front); }
    update_remote_fg(front);
}

pub(super) unsafe extern "system" fn sw_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
    let at = || SW_CARDS.with_borrow(|(r, _)| thumbs::card_at(r, x, y));
    let close_at = |k| SW_CARDS.with_borrow(|(r, _)| {
        let c = layout::close(&r[k]);
        x >= c.left && x < c.right && y >= c.top && y < c.bottom
    });
    let close_shown = |k| SW_HOVER.get() == Some(k) || SW.with_borrow(|(_, i)| *i == k);
    match msg {
        WM_PAINT => SW.with_borrow(|(v, sel)| SW_CARDS.with_borrow(|(r, ids)| thumbs::paint(hwnd, v, r, ids, Some(*sel), SW_HOVER.get()))),
        WM_ERASEBKGND => return 1,
        thumbs::CARD_ICON_READY => thumbs::take_exe_icons(),
        load::SW_LOAD => load::card(hwnd, wp, lp),
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        // a window of ours takes the foreground from inside its own loop: the fallback of fg::force for a grid Windows
        // refused to put in front, as the bar and the flyouts do. A hidden grid that took it stranded the focus on the
        // bar (#4801).
        msg if msg == winrust_common::fg::WM_FORCE => { winrust_common::fg::take_foreground(hwnd); return 0; }
        WM_ACTIVATE if (wp & 0xffff) == WA_INACTIVE as usize => {
            if cancel_on_deactivate(SWITCHING.load(Relaxed), SW_ACTIVATING.get(), IsWindowVisible(hwnd) != 0) {
                alt_done(true);
            }
        }
        WM_MOUSEMOVE => {
            if SW_PT.get().is_some_and(|p| nudged(p, cursor(), sc(10))) {
                return 0;
            }
            SW_PT.set(None);
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            let hit = at();
            let old_hover = SW_HOVER.replace(hit);
            // Hover picking only arms a card here: the selection changes after its dwell (switcher_hover.rs).
            switcher_hover::moved(hwnd, hit, opt(Opt::NoAltHover) == 0);
            // the close box turns red under the pointer: repaint when it enters or leaves it, not only on a new card (#862)
            let on_x = hit.is_some_and(close_at);
            if old_hover != hit {
                SW_ON_X.set(on_x);
                invalidate_sw_cards(hwnd, &[old_hover, hit]);
            } else if SW_ON_X.replace(on_x) != on_x {
                invalidate_sw_cards(hwnd, &[hit]);
            }
        }
        WM_MOUSELEAVE => {
            switcher_hover::left(hwnd);
            SW_ON_X.set(false);
            if let Some(old) = SW_HOVER.take() { invalidate_sw_cards(hwnd, &[Some(old)]); }
        }
        WM_LBUTTONDOWN => {
            let hit = at().filter(|&k| close_at(k) && close_shown(k));
            SW_CLOSE_PRESS.set(hit.and_then(|k| SW.with_borrow(|(v, _)| v.get(k).copied())));
        }
        WM_LBUTTONUP => {
            let pressed = SW_CLOSE_PRESS.take();
            let Some(k) = at() else { return 0 };
            if let Some(w) = pressed {
                if close_at(k) && SW.with_borrow(|(v, _)| v.get(k) == Some(&w)) {
                    alt_close(k);
                }
            } else {
                SW.with_borrow_mut(|(_, i)| *i = k);
                if GetAsyncKeyState(VK_MENU as i32) < 0 {
                    keys(&[0xE8]); // Alt is still down: its release must not open the menu bar of the app we switch to
                }
                alt_done(false);
            }
        }
        WM_MBUTTONUP => { if let Some(k) = at() { alt_close(k); } }
        WM_MOUSEWHEEL if IsWindowVisible(hwnd) != 0 => navigation::step(hwnd, (wp >> 16) as i16 > 0, false),
        WM_TIMER if wp == paint::FADE_TIMER => paint::tick(hwnd),
        WM_TIMER if wp == SW_CLIP_TIMER => { ClipCursor(null()); }
        WM_TIMER if wp == switcher_hover::SW_HOVER_TIMER => switcher_hover::fired(hwnd),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    #[test]
    fn a_deactivation_while_taking_the_foreground_keeps_the_grid() {
        assert!(super::cancel_on_deactivate(true, false, true));
        assert!(!super::cancel_on_deactivate(true, true, true), "force_fg's own churn closed the grid");
        assert!(!super::cancel_on_deactivate(false, false, true));
        assert!(!super::cancel_on_deactivate(true, false, false));
    }

    #[test]
    fn switcher_hands_off_before_hiding() {
        let order = RefCell::new(Vec::new());
        super::handoff(Some(42), |w| order.borrow_mut().push(w), || order.borrow_mut().push(0));
        assert_eq!(order.take(), [42, 0]);
        super::handoff(None::<i32>, |_| unreachable!(), || order.borrow_mut().push(0));
        assert_eq!(order.take(), [0]);
    }

    fn filtered(
        wins: &[u32], foreground: Option<u32>, monitor_of: impl Fn(u32) -> Option<char>, pointer: impl FnOnce() -> Option<char>, on: bool,
    ) -> (Vec<u32>, Option<char>) {
        let mut ids = wins.to_vec();
        let target = super::per_monitor(&mut ids, foreground, monitor_of, pointer, on);
        (ids, target)
    }

    // windows are numbers, monitors letters: 'P' the primary, 'S' a secondary
    fn on(wins: &[(u32, char)], foreground: Option<u32>, pointer: Option<char>) -> (Vec<u32>, Option<char>) {
        let ids: Vec<u32> = wins.iter().map(|w| w.0).collect();
        filtered(&ids, foreground, |w| wins.iter().find(|x| x.0 == w).map(|x| x.1), || pointer, true)
    }

    // the pointer must not be asked when the foreground window is listed
    fn on_foreground(wins: &[(u32, char)], foreground: u32) -> (Vec<u32>, Option<char>) {
        let ids: Vec<u32> = wins.iter().map(|w| w.0).collect();
        let asked = Cell::new(false);
        let r = filtered(&ids, Some(foreground), |w| wins.iter().find(|x| x.0 == w).map(|x| x.1), || { asked.set(true); Some('P') }, true);
        assert!(!asked.get(), "the pointer was asked although the foreground window is listed");
        r
    }

    #[test]
    fn off_lists_every_window_in_order_without_asking_for_monitors() {
        let wins = [3, 1, 4, 2];
        let r = filtered(&wins, Some(3), |_| -> Option<char> { panic!("monitor asked when off") }, || panic!("pointer asked when off"), false);
        assert_eq!(r, (vec![3, 1, 4, 2], None));
        let r = filtered(&[], None, |_| -> Option<char> { panic!("monitor asked when off") }, || panic!("pointer asked when off"), false);
        assert_eq!(r, (vec![], None));
    }

    #[test]
    fn foreground_on_the_primary_keeps_its_windows_in_order() {
        let wins = [(1, 'P'), (2, 'S'), (3, 'P'), (4, 'S'), (5, 'P')];
        assert_eq!(on_foreground(&wins, 1), (vec![1, 3, 5], Some('P')));
    }

    #[test]
    fn foreground_alone_on_the_primary_lists_only_itself() {
        let wins = [(1, 'P'), (2, 'S'), (3, 'S')];
        assert_eq!(on_foreground(&wins, 1), (vec![1], Some('P')));
    }

    #[test]
    fn foreground_alone_on_a_secondary_lists_only_itself() {
        let wins = [(1, 'S'), (2, 'P'), (3, 'P')];
        assert_eq!(on_foreground(&wins, 1), (vec![1], Some('S')));
    }

    #[test]
    fn foreground_on_a_secondary_keeps_its_windows_in_order() {
        let wins = [(1, 'S'), (2, 'P'), (3, 'S'), (4, 'P'), (5, 'S')];
        assert_eq!(on_foreground(&wins, 1), (vec![1, 3, 5], Some('S')));
    }

    #[test]
    fn the_pointer_cannot_override_a_listed_foreground() {
        let wins = [(1, 'S'), (2, 'P'), (3, 'S')];
        assert_eq!(on(&wins, Some(1), Some('P')), (vec![1, 3], Some('S')));
        // also when the foreground is not first (no foreground tiering by the caller)
        assert_eq!(on(&wins, Some(3), Some('P')), (vec![1, 3], Some('S')));
    }

    #[test]
    fn unlisted_foreground_takes_the_pointers_monitor_not_the_first_windows() {
        // the desktop or the bar (99) is active, the pointer is on the primary, the first window is on a secondary
        let wins = [(1, 'S'), (2, 'P'), (3, 'S'), (4, 'P')];
        assert_eq!(on(&wins, Some(99), Some('P')), (vec![2, 4], Some('P')));
        assert_eq!(on(&wins, None, Some('P')), (vec![2, 4], Some('P')));
    }

    #[test]
    fn unlisted_foreground_with_nothing_on_the_pointers_monitor_lists_nothing() {
        let wins = [(1, 'S'), (2, 'S')];
        assert_eq!(on(&wins, Some(99), Some('P')), (vec![], Some('P')));
    }

    #[test]
    fn no_windows_list_nothing() {
        assert_eq!(on(&[], Some(99), Some('P')), (vec![], Some('P')));
        assert_eq!(on(&[], None, None), (vec![], None));
    }

    #[test]
    fn an_unknown_monitor_fails_closed() {
        let wins = [(1, 'S'), (2, 'P')];
        // no pointer monitor (cursor and bar monitor both failed)
        assert_eq!(on(&wins, Some(99), None), (vec![], None));
        // the foreground window's monitor is gone (window destroyed): the pointer does not stand in for it
        let ids = [1, 2, 3];
        let r = filtered(&ids, Some(1), |w| [(2, 'P'), (3, 'S')].iter().find(|x| x.0 == w).map(|x| x.1), || Some('P'), true);
        assert_eq!(r, (vec![], None));
        // a window without a monitor is never listed
        let r = filtered(&ids, Some(2), |w| [(1, 'P'), (2, 'P')].iter().find(|x| x.0 == w).map(|x| x.1), || None, true);
        assert_eq!(r, (vec![1, 2], Some('P')));
    }

    #[test]
    fn the_alt_order_tiers_survive_the_filter() {
        // z-order: a topmost overlay (1) first; the foreground (3) on a secondary, as are 4 and the overlay
        let z = [(1, 'S'), (2, 'P'), (3, 'S'), (4, 'S')];
        let mut ids = z.map(|w| w.0).to_vec();
        let buffer = ids.as_ptr();
        let target = super::per_monitor(&mut ids, Some(3), |w| z.iter().find(|x| x.0 == w).map(|x| x.1), || Some('P'), true);
        assert_eq!(target, Some('S'));
        assert_eq!(ids.as_ptr(), buffer);
        assert_eq!(ids, [1, 3, 4]);
        let listed: Vec<_> = ids.iter().map(|&w| (w, w == 1)).collect();
        assert_eq!(super::super::alt_order::switcher_order(&listed, Some(3)), [3, 4, 1]);
    }
}
