//! Search card size and place: `%APPDATA%\WinRust\search-card.txt`, re-read on every open (like the pins and mods),
//! one `key=value` per line, `#` starts a comment. Every key is optional; unknown keys and bad values are ignored:
//!   width=600            card width, logical px (420..=960)
//!   input_height=52      search field height, logical px (40..=72; `height` works too)
//!   row_height=46        result row height, logical px (36..=64)
//!   hints=off            the footer key hints: on/off (off still shows the recent/result count)
//!   top_percent=18       card top as a percent of the work area height (0..=80)
//!   offset_x=0           shift from the centred place, logical px (-2000..=2000)
//!   offset_y=0           shift from `top_percent`, logical px (-2000..=2000)

#[derive(Clone, Copy)]
pub(crate) struct Card {
    pub(crate) width: i32,
    pub(crate) input_h: i32,
    pub(crate) row_h: i32,
    pub(crate) hints: bool,
    pub(crate) top_percent: i32,
    pub(crate) offset_x: i32,
    pub(crate) offset_y: i32,
}

impl Default for Card {
    fn default() -> Self {
        Card { width: 600, input_h: 52, row_h: 46, hints: false, top_percent: 18, offset_x: 0, offset_y: 0 }
    }
}

impl Card {
    /// Footer height under the rows: the key hints when shown, else just room for the recent/result count.
    pub(crate) fn foot_h(&self, total: usize, recent: bool, force_hints: bool) -> i32 {
        if self.hints || force_hints {
            26
        } else if total > super::MAX_ROWS || recent {
            22
        } else {
            super::PAD
        }
    }
}

pub(crate) fn load() -> Card {
    let text = std::env::var_os("APPDATA")
        .and_then(|a| std::fs::read_to_string(std::path::PathBuf::from(a).join(r"WinRust\search-card.txt")).ok())
        .unwrap_or_default();
    parse(&text)
}

pub(crate) fn parse(text: &str) -> Card {
    let mut card = Card::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        let num = |lo: i32, hi: i32| value.parse::<i32>().ok().map(|v| v.clamp(lo, hi));
        match key.as_str() {
            "width" => card.width = num(420, 960).unwrap_or(card.width),
            "input_height" | "height" => card.input_h = num(40, 72).unwrap_or(card.input_h),
            "row_height" => card.row_h = num(36, 64).unwrap_or(card.row_h),
            "top_percent" | "position_top_percent" => card.top_percent = num(0, 80).unwrap_or(card.top_percent),
            "offset_x" => card.offset_x = num(-2000, 2000).unwrap_or(card.offset_x),
            "offset_y" => card.offset_y = num(-2000, 2000).unwrap_or(card.offset_y),
            "hints" => card.hints = matches!(value.to_ascii_lowercase().as_str(), "on" | "true" | "1" | "yes"),
            _ => {}
        }
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_compact_card() {
        let c = parse("");
        assert_eq!((c.width, c.input_h, c.row_h, c.hints, c.top_percent), (600, 52, 46, false, 18));
    }

    #[test]
    fn keys_parse_clamp_and_ignore_junk() {
        let c = parse("# mine\nwidth=720\nheight=200\nrow_height=20\nhints=on\ntop_percent=25\noffset_x=-40\noffset_y=12\nbogus=1\nwidth=oops\n");
        assert_eq!((c.width, c.input_h, c.row_h, c.hints, c.top_percent, c.offset_x, c.offset_y), (720, 72, 36, true, 25, -40, 12));
        assert!(!parse("hints=off").hints);
    }

    #[test]
    fn footer_only_takes_room_it_needs() {
        let c = Card::default();
        assert_eq!(c.foot_h(3, false, false), super::PAD);
        assert_eq!(c.foot_h(9, false, false), 22);
        assert_eq!(c.foot_h(3, true, false), 22);
        assert_eq!(c.foot_h(3, false, true), 26);
        assert_eq!(parse("hints=on").foot_h(3, false, false), 26);
    }
}
