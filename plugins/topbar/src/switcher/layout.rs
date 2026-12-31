use super::*;

thread_local! {
    static CAPTION: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
}

pub(super) fn caption() -> RECT { CAPTION.get() }

struct Panel {
    tiles: Vec<RECT>,
    title: RECT,
    width: i32,
    height: i32,
}

fn panel(n: usize, width: i32, height: i32, big: bool, scale: impl Fn(i32) -> i32) -> Panel {
    let pad = scale(20).min(width / 8).min(height / 8);
    let band = scale(36).min(height / 5);
    let gap = scale(12).min(height / 10);
    let aw = (width - 2 * pad).max(1);
    let ah = (height - 2 * pad - band - gap).max(1);
    let k = if big { 5 } else { 3 };
    let cw = scale(thumbs::CARD_W * k / 2);
    let ch = scale(thumbs::CARD_H * k / 2);
    let (mut tiles, tw, th) = thumbs::grid(n, aw, ah, cw, ch, gap);
    // Fit even the shared grid's minimum size on small high-DPI displays.
    let ratio = (f64::from(aw) / f64::from(tw.max(1))).min(f64::from(ah) / f64::from(th.max(1))).min(1.0);
    let fit = |x: i32| (f64::from(x) * ratio).round() as i32 + pad;
    for r in &mut tiles {
        *r = RECT { left: fit(r.left), top: fit(r.top), right: fit(r.right), bottom: fit(r.bottom) };
    }
    let top = fit(th) + gap;
    let title = RECT { left: pad, top, right: fit(tw), bottom: top + band };
    Panel { tiles, title, width: title.right + pad, height: title.bottom + pad }
}

pub(super) fn close(r: &RECT) -> RECT {
    let mut x = thumbs::close_rect(r);
    if x.left < r.left || x.bottom > r.bottom || r.bottom - r.top < sc(48) {
        x = RECT { left: r.right, top: r.top, right: r.right, bottom: r.top };
    }
    x
}

pub(super) fn content(r: &RECT, preview: bool) -> (RECT, RECT) {
    let side = (r.bottom - r.top).min(r.right - r.left);
    let inset = sc(10).min(side / 10);
    let top = (close(r).bottom + inset / 2).max(r.top + inset);
    let size = sc(if opt(Opt::BigAltTab) != 0 { 64 } else { 48 }).min((side - 2 * inset).max(0));
    let bottom = r.bottom - inset;
    let split = preview && bottom - top >= size + 3 * inset;
    let y = if split { bottom - size } else { (r.top + r.bottom - size) / 2 };
    let x = (r.left + r.right - size) / 2;
    let image = RECT { left: r.left + inset, top, right: r.right - inset, bottom: if split { y - inset } else { top } };
    (image, RECT { left: x, top: y, right: x + size, bottom: y + size })
}

pub(crate) unsafe fn sw_layout(sw: HWND) {
    SW_HOVER.set(None);
    SW_ON_X.set(false);
    SW_PT.set(Some(cursor()));
    let mon = SW_MON.get();
    let (w, h) = (mon.right - mon.left, mon.bottom - mon.top);
    let n = SW.with_borrow(|(v, _)| v.len());
    let grid = panel(n, w * 9 / 10, h * 9 / 10, opt(Opt::BigAltTab) != 0, sc);
    let left = mon.left + (w - grid.width) / 2;
    let top = mon.top + (h - grid.height) / 2;
    CAPTION.set(grid.title);
    SW_CARDS.with_borrow_mut(|(_, ids)| thumbs::unregister(sw, ids));
    SW_CARDS.set((grid.tiles, (0..n).map(|_| None).collect()));
    SetWindowRgn(sw, CreateRoundRectRgn(0, 0, grid.width + 1, grid.height + 1, rr(18), rr(18)), 1);
    SetWindowPos(sw, HWND_TOPMOST, left, top, grid.width, grid.height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    let under = SW_CARDS.with_borrow(|(r, _)| thumbs::card_at(r, p.x - left, p.y - top));
    switcher_hover::reset(sw, under);
    paint::caption_changed(sw);
    load::start(sw);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_caption_and_tiles_fit_even_at_high_dpi() {
        for (n, dpi, big) in [(1, 1, false), (7, 1, true), (83, 2, true), (5, 3, false)] {
            let grid = panel(n, 720, 480, big, |v| v * dpi);
            assert!(grid.width <= 720 && grid.height <= 480);
            assert_eq!(grid.tiles.len(), n);
            for (k, tile) in grid.tiles.iter().enumerate() {
                assert!(tile.bottom < grid.title.top && tile.right < grid.width);
                assert_eq!(thumbs::card_at(&grid.tiles, tile.left, tile.top), Some(k));
            }
        }
    }

    #[test]
    fn big_tiles_and_preview_keep_icon_clear_of_close_button() {
        let small = panel(1, 1600, 900, false, |v| v);
        let big = panel(1, 1600, 900, true, |v| v);
        assert!(small.width < big.width);
        let tile = &big.tiles[0];
        let (image, icon) = content(tile, true);
        assert!(close(tile).bottom <= image.top && image.bottom <= icon.top);
    }
}
