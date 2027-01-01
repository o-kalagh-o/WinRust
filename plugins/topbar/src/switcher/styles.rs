use super::{RECT, thumbs};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style { Mac, Vertical, Windows11, Gnome }

impl Style {
    pub(super) fn decode(raw: u32) -> Self {
        match raw { 1 => Self::Vertical, 2 => Self::Windows11, 3 => Self::Gnome, _ => Self::Mac }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct View {
    pub first: usize,
    pub columns: usize,
    pub rows: usize,
}

impl View {
    pub fn scroll(self, style: Style, count: usize, selected: usize) -> usize {
        if count == 0 || self.columns == 0 || self.rows == 0 { return 0; }
        let stride = if style == Style::Mac { 1 } else { self.columns };
        let lines = self.columns * self.rows / stride;
        let line = selected.min(count - 1) / stride;
        let last = count.div_ceil(stride).saturating_sub(lines);
        (self.first / stride).clamp((line + 1).saturating_sub(lines), line.min(last)) * stride
    }

    pub fn range(self, count: usize) -> std::ops::Range<usize> {
        self.first.min(count)..(self.first + self.columns * self.rows).min(count)
    }
}

pub(super) const EMPTY: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };

#[derive(Clone, Copy)]
pub(super) struct Item {
    pub tile: RECT,
    pub close: RECT,
    pub icon: RECT,
    pub label: RECT,
    pub preview: RECT,
}

pub(super) struct Panel {
    pub width: i32,
    pub height: i32,
    pub caption: RECT,
    pub items: Vec<Item>,
    pub view: View,
}

pub(super) fn panel(style: Style, count: usize, selected: usize, first: usize, width: i32, height: i32,
    big: bool, scale: impl Fn(i32) -> i32) -> Panel {
    let width = width.max(1);
    let height = height.max(1);
    let pad = scale(16).min(width / 8).min(height / 8);
    let band = if style == Style::Mac { scale(36).min(height / 4) } else { 0 };
    let available = (width - 2 * pad, height - 2 * pad - band);
    let gap = scale(if style == Style::Vertical { 4 } else { 10 }).min(available.0.min(available.1) / 8);
    let (logical_width, logical_height) = match style {
        Style::Mac => (128, 132),
        Style::Vertical => (390, 44),
        Style::Windows11 => {
            let factor = if big { 5 } else { 3 };
            (thumbs::CARD_W * factor / 2, thumbs::CARD_H * factor / 2)
        }
        Style::Gnome => (156, 148),
    };
    let tile_width = scale(logical_width).clamp(1, available.0);
    let tile_height = scale(logical_height).clamp(1, available.1);
    let fit = |space: i32, size: i32| ((space + gap) / (size + gap)) as usize;
    let columns = if style == Style::Vertical { 1 } else { fit(available.0, tile_width).min(count.max(1)) };
    let rows = if style == Style::Mac { 1 } else { fit(available.1, tile_height).min(count.max(1).div_ceil(columns)) };
    let mut view = View { first, columns, rows };
    view.first = view.scroll(style, count, selected);
    let visible = view.range(count).len();
    let span = |slots: usize, size: i32| slots as i32 * (size + gap) - gap;
    let inner_width = span(columns, tile_width);
    let inner_height = span(rows, tile_height);
    let tiles = if columns > 1 && rows > 1 {
        thumbs::grid(visible, inner_width, inner_height, tile_width, tile_height, gap).0
    } else {
        (0..visible).map(|slot| {
            let offset = columns.saturating_sub(visible) as i32 * (tile_width + gap) / 2;
            let left = offset + (slot % columns) as i32 * (tile_width + gap);
            let top = (slot / columns) as i32 * (tile_height + gap);
            RECT { left, top, right: left + tile_width, bottom: top + tile_height }
        }).collect()
    };
    let items = tiles.into_iter().map(|mut tile| {
        tile.left += pad;
        tile.right += pad;
        tile.top += pad;
        tile.bottom += pad;
        item(style, tile, &scale)
    }).collect();
    let bottom = pad + inner_height;
    let caption = RECT { left: pad, top: bottom, right: pad + inner_width, bottom: bottom + band };
    Panel { width: inner_width + 2 * pad, height: bottom + band + pad, caption, items, view }
}

pub(super) fn centered(area: RECT, limit: i32) -> RECT {
    let size = limit.min(area.right - area.left).min(area.bottom - area.top).max(0);
    let left = (area.left + area.right - size) / 2;
    let top = (area.top + area.bottom - size) / 2;
    RECT { left, top, right: left + size, bottom: top + size }
}

fn item(style: Style, tile: RECT, scale: &impl Fn(i32) -> i32) -> Item {
    let side = (tile.right - tile.left).min(tile.bottom - tile.top);
    let margin = scale(6).min(side / 8);
    let left = tile.left + margin;
    let right = tile.right - margin;
    let top = tile.top + margin;
    let bottom = tile.bottom - margin;
    let hit = scale(24).min((side / 2).max(1));
    let close_top = if style == Style::Vertical { (top + bottom - hit) / 2 } else { top };
    let close = RECT { left: right - hit, top: close_top, right, bottom: close_top + hit };
    let mut result = Item { tile, close, icon: EMPTY, label: EMPTY, preview: EMPTY };
    match style {
        Style::Mac | Style::Gnome => {
            let mut area = RECT { left, top: close.bottom, right, bottom };
            if style == Style::Gnome {
                area.bottom -= scale(30).min((area.bottom - area.top) / 3);
                result.label = RECT { left, top: area.bottom, right, bottom };
            }
            result.icon = centered(area, scale(if style == Style::Mac { 96 } else { 76 }));
        }
        Style::Vertical | Style::Windows11 => {
            let header = if style == Style::Vertical { bottom } else { close.bottom };
            let size = (close.left - left).min(header - top).min(scale(28));
            result.icon = centered(RECT { left, top, right: left + size, bottom: header }, size);
            let end = (close.left - margin).max(result.icon.right);
            result.label = RECT { left: (result.icon.right + margin).min(end), top, right: end, bottom: header };
            if style == Style::Windows11 {
                result.preview = RECT { left, top: (header + margin).min(bottom), right, bottom };
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use Style::*;

    #[test]
    fn missing_or_unknown_style_is_mac_even_with_large_cards() {
        assert_eq!([0, 1, 2, 3, 4, u32::MAX].map(Style::decode), [Mac, Vertical, Windows11, Gnome, Mac, Mac]);
        for style in [Mac, Vertical, Gnome, Windows11] {
            let size = |big| panel(style, 1, 0, 0, 1920, 1080, big, |px| px).width;
            assert_eq!(size(true) > size(false), style == Windows11);
        }
    }

    #[test]
    fn high_dpi_and_tiny_displays_fit_and_keep_close_separate() {
        for style in [Mac, Vertical, Windows11, Gnome] {
            for (width, height, dpi) in [(1, 1, 1), (51, 33, 3), (720, 480, 2), (1920, 1080, 1)] {
                let grid = panel(style, 97, 96, 0, width, height, false, |px| px * dpi);
                assert!(grid.width <= width && grid.height <= height);
                assert_eq!(grid.view.range(97).last(), Some(96));
                assert_eq!(grid.view.range(97).len(), grid.items.len());
                for item in grid.items {
                    let tile = item.tile;
                    assert!(tile.left >= 0 && tile.top >= 0 && tile.right <= grid.width && tile.bottom <= grid.caption.top);
                    assert!(item.close.right > item.close.left && item.close.bottom > item.close.top);
                    for area in [item.icon, item.preview, item.label] {
                        if area.right <= area.left || area.bottom <= area.top { continue; }
                        assert!(area.left >= tile.left && area.right <= tile.right && area.top >= tile.top && area.bottom <= tile.bottom);
                        assert!(!thumbs::rects_intersect(area, item.close));
                    }
                    assert_eq!(item.preview.right > 0, style == Windows11);
                }
            }
        }
    }

    #[test]
    fn wrapped_styles_fill_the_first_row_and_center_the_partial_row() {
        for style in [Windows11, Gnome] {
            let single = panel(style, 1, 0, 0, 1600, 900, false, |px| px);
            let width = 32 + 3 * (single.width - 32) + 20;
            let grid = panel(style, 5, 0, 0, width, 1200, false, |px| px);
            assert_eq!(grid.view.columns, 3);
            assert_eq!(grid.items[0].tile.top, grid.items[2].tile.top);
            assert!(grid.items[3].tile.top > grid.items[2].tile.bottom);
            assert!(grid.items[3].tile.left > grid.items[0].tile.left);
        }
    }

    #[test]
    fn sliding_view_stays_still_until_selection_crosses_an_edge() {
        let view = View { first: 3, columns: 4, rows: 1 };
        assert_eq!([0, 2, 3, 6, 7, 9].map(|index| view.scroll(Mac, 10, index)), [0, 2, 3, 3, 4, 6]);
        let view = View { first: 4, columns: 4, rows: 2 };
        assert_eq!([0, 3, 4, 11, 12].map(|index| view.scroll(Gnome, 13, index)), [0, 0, 4, 4, 8]);
        assert_eq!(view.scroll(Windows11, 8, 7), 0);
        assert_eq!(view.scroll(Windows11, 0, 0), 0);
    }
}
