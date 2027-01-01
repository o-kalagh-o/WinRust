//! Selection changes in the open Alt+Tab grid.
use super::*;

pub(super) unsafe fn step(sw: HWND, back: bool, by_row: bool) {
    let view = layout::view();
    let (old, new, count) = SW.with_borrow_mut(|(wins, i)| {
        let old = *i;
        let n = wins.len();
        if n == 0 { return (old, old, 0); }
        *i = if by_row { adjacent(layout::style(), n, view.columns, old, back) }
            else if back { (old + n - 1) % n } else { (old + 1) % n };
        (old, *i, n)
    });
    switcher_hover::cancel(sw);
    if changed(old, new, IsWindowVisible(sw) != 0) {
        if view.scroll(layout::style(), count, new) != view.first {
            sw_layout(sw);
            InvalidateRect(sw, null(), 0);
            return;
        }
        paint::caption_changed(sw);
        invalidate_sw_cards(sw, &[Some(old), Some(new)]);
    }
}

fn changed(old: usize, new: usize, visible: bool) -> bool { visible && old != new }

pub(super) fn after_close(selected: usize, removed: usize, remaining: usize) -> usize {
    (selected - usize::from(removed < selected)).min(remaining.saturating_sub(1))
}

fn adjacent(style: styles::Style, count: usize, columns: usize, current: usize, up: bool) -> usize {
    if style == styles::Style::Mac || columns == 0 || current >= count { return current; }
    let start = current / columns * columns;
    let target = if up {
        if start == 0 { return current; }
        start - columns
    } else {
        if start + columns >= count { return current; }
        start + columns
    };
    // Cards have equal width. On a half-column tie prefer right going down, left going up.
    let here = columns.min(count - start);
    let there = columns.min(count - target);
    let offset = (2 * (current - start) + there + usize::from(!up)).saturating_sub(here) / 2;
    target + offset.min(there - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_taps_and_singletons_need_no_caption_repaint() {
        assert!(!changed(0, 1, false));
        assert!(!changed(0, 0, true));
        assert!(changed(1, 0, true));
    }

    #[test]
    fn vertical_arrows_follow_centered_rows() {
        for style in [styles::Style::Windows11, styles::Style::Gnome] {
            assert_eq!([0, 1, 2, 3].map(|index| adjacent(style, 7, 4, index, false)), [4, 5, 6, 6]);
            assert_eq!([4, 5, 6].map(|index| adjacent(style, 7, 4, index, true)), [0, 1, 2]);
        }
    }

    #[test]
    fn vertical_arrows_move_one_row_and_stop_at_edges() {
        use styles::Style::*;
        assert_eq!(adjacent(Gnome, 9, 3, 1, false), 4);
        assert_eq!(adjacent(Gnome, 9, 3, 7, true), 4);
        assert_eq!(adjacent(Gnome, 9, 3, 1, true), 1);
        assert_eq!(adjacent(Gnome, 9, 3, 7, false), 7);
        assert_eq!(adjacent(Mac, 15, 3, 1, false), 1);
        assert_eq!(adjacent(Vertical, 9, 1, 4, false), 5);
        assert_eq!(adjacent(Vertical, 9, 1, 4, true), 3);
        assert_eq!(adjacent(Vertical, 0, 0, 0, true), 0);
    }

    #[test]
    fn duplicate_app_windows_keep_their_identity_until_the_last_close() {
        let mut wins = vec![(10, "editor"), (22, "editor"), (33, "browser")];
        let mut selected = 1;
        for (removed, expected) in [(0, Some(22)), (1, Some(22)), (0, None)] {
            wins.remove(removed);
            selected = after_close(selected, removed, wins.len());
            assert_eq!(wins.get(selected).map(|window| window.0), expected);
        }
        assert_eq!(after_close(2, 2, 2), 1);
    }
}
