//! Size and place of the search card, in logical pixels (multiplied by the screen scale when used).
//! The defaults give a compact Spotlight-style card; `%APPDATA%\WinRust\search-launcher.txt` can change any of them,
//! one `key = value` per line (`#` starts a comment), read again when the card picks up a style change:
//!   width, input_height, row_height, padding, footer_height, rows, input_font, title_font, subtitle_font,
//!   hint_font, icon_size, top_percent (how far down the screen the card opens), hints (on / off: the shortcut bar)
use std::sync::RwLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    pub(crate) width: i32,
    pub(crate) input_h: i32,
    pub(crate) row_h: i32,
    pub(crate) pad: i32,
    pub(crate) foot_h: i32,
    pub(crate) rows: usize,
    pub(crate) input_font: i32,
    pub(crate) title_font: i32,
    pub(crate) sub_font: i32,
    pub(crate) hint_font: i32,
    pub(crate) icon: i32,
    pub(crate) top_pct: i32,
    pub(crate) hints: bool,
}

impl Layout {
    pub(crate) const DEFAULT: Layout = Layout {
        width: 560,
        input_h: 48,
        row_h: 40,
        pad: 6,
        foot_h: 24,
        rows: 7,
        input_font: 16,
        title_font: 14,
        sub_font: 11,
        hint_font: 11,
        icon: 22,
        top_pct: 20,
        hints: true,
    };

    /// The defaults with every valid line of `text` applied; values are kept within sane bounds.
    pub(crate) fn parse(text: &str) -> Layout {
        let mut l = Layout::DEFAULT;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("");
            let Some((k, v)) = line.split_once(['=', ':']) else { continue };
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            if k == "hints" {
                match v.to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" | "yes" | "show" => l.hints = true,
                    "off" | "false" | "0" | "no" | "hide" => l.hints = false,
                    _ => {}
                }
                continue;
            }
            let Ok(n) = v.parse::<i32>() else { continue };
            match k.as_str() {
                "width" => l.width = n.clamp(360, 1400),
                "input_height" => l.input_h = n.clamp(32, 96),
                "row_height" => l.row_h = n.clamp(28, 80),
                "padding" => l.pad = n.clamp(2, 24),
                "footer_height" => l.foot_h = n.clamp(16, 48),
                "rows" => l.rows = n.clamp(3, 15) as usize,
                "input_font" => l.input_font = n.clamp(10, 32),
                "title_font" => l.title_font = n.clamp(9, 24),
                "subtitle_font" => l.sub_font = n.clamp(8, 20),
                "hint_font" => l.hint_font = n.clamp(8, 18),
                "icon_size" => l.icon = n.clamp(16, 48),
                "top_percent" => l.top_pct = n.clamp(0, 60),
                _ => {}
            }
        }
        l
    }

    /// Logical (top, bottom) of the title and of the subtitle inside a row, the pair centred vertically.
    pub(crate) fn text_rows(&self) -> ((i32, i32), (i32, i32)) {
        let (t, s) = (self.title_font * 4 / 3, self.sub_font * 4 / 3);
        let top = ((self.row_h - t - s) / 2).max(0);
        ((top, top + t), (top + t, top + t + s))
    }
}

static CURRENT: RwLock<Layout> = RwLock::new(Layout::DEFAULT);

fn path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").filter(|a| !a.is_empty()).map(|a| std::path::PathBuf::from(a).join(r"WinRust\search-launcher.txt"))
}

/// Reads the settings file again (no file: the defaults).
pub(crate) fn reload() {
    let l = path().and_then(|p| std::fs::read_to_string(p).ok()).map_or(Layout::DEFAULT, |t| Layout::parse(&t));
    if let Ok(mut c) = CURRENT.write() {
        *c = l;
    }
}

pub(crate) fn get() -> Layout {
    CURRENT.read().map_or(Layout::DEFAULT, |c| *c)
}

pub(crate) fn card_w() -> i32 {
    get().width
}
pub(crate) fn input_hgt() -> i32 {
    get().input_h
}
pub(crate) fn row_hgt() -> i32 {
    get().row_h
}
pub(crate) fn card_pad() -> i32 {
    get().pad
}
/// The shortcut bar's height; with the bar hidden only a little padding stays below the last row.
pub(crate) fn foot_hgt() -> i32 {
    let l = get();
    if l.hints { l.foot_h } else { l.pad }
}
pub(crate) fn max_rows() -> usize {
    get().rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_gives_the_defaults() {
        assert_eq!(Layout::parse(""), Layout::DEFAULT);
        assert_eq!(Layout::parse("# only a comment\n\nnonsense"), Layout::DEFAULT);
    }

    #[test]
    fn values_are_read_and_clamped() {
        let l = Layout::parse("width = 600\nrow_height: 44 # roomy\nrows = 99\nhints = off\ninput_font = x\nicon_size=2");
        assert_eq!((l.width, l.row_h, l.rows, l.hints, l.input_font, l.icon), (600, 44, 15, false, 16, 16));
    }

    #[test]
    fn row_text_fits_inside_the_row() {
        for l in [Layout::DEFAULT, Layout::parse("row_height = 28\ntitle_font = 24\nsubtitle_font = 20")] {
            let ((t0, t1), (s0, s1)) = l.text_rows();
            assert!(t0 >= 0 && t0 < t1 && t1 == s0 && s0 < s1);
        }
        let ((t0, _), (_, s1)) = Layout::DEFAULT.text_rows();
        assert_eq!(t0, Layout::DEFAULT.row_h - s1); // centred
    }
}
