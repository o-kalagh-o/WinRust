//! Personalization rows for the search card (`rs-launcher`): minimalist mode, width and position.
//! They write `HKCU\Software\WinRust\Search`, which the card reads each time it opens (`rust-search` `layout.rs`).
use super::*;

const KEY: &str = r"HKCU\Software\WinRust\Search";
const WIDTHS: [u32; 6] = [520, 600, 680, 800, 900, 1000];
const TOPS: [u32; 4] = [10, 20, 30, 50]; // share of the screen height above the card, in percent (50 = centred)
pub(super) const WIDTH_ID: u8 = 11;
pub(super) const TOP_ID: u8 = 12;

fn nearest(list: &[u32], v: u32) -> usize {
    (0..list.len()).min_by_key(|&i| list[i].abs_diff(v)).unwrap_or(0)
}

fn width_index() -> usize {
    nearest(&WIDTHS, winrust_common::reg::get_dword(KEY, "Width").unwrap_or(680))
}

fn top_index() -> usize {
    nearest(&TOPS, winrust_common::reg::get_dword(KEY, "TopPercent").unwrap_or(20))
}

fn top_names() -> Vec<String> {
    vec![
        tr!("rust_settings.search_high").into(),
        tr!("rust_settings.search_upper_default").into(),
        tr!("rust_settings.search_lower").into(),
        tr!("rust_settings.centered").into(),
    ]
}

fn width_text() -> String {
    format!("{} px", WIDTHS[width_index()])
}

fn top_text() -> String {
    top_names().swap_remove(top_index())
}

pub(crate) fn rows() -> Vec<Row> {
    let compact = tr!("rust_settings.minimalist_search");
    let width = tr!("rust_settings.search_window_width");
    let top = tr!("rust_settings.search_window_position");
    vec![
        Row::Toggle { label: compact.into(), key: r"Software\WinRust\Search", name: "Compact", on_when: 1, default: 0 },
        Row::Cycle(width.into(), width_text, Op::Look(WIDTH_ID)),
        Row::Cycle(top.into(), top_text, Op::Look(TOP_ID)),
    ]
}

pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    if id == WIDTH_ID {
        (WIDTHS.iter().map(|w| format!("{w} px")).collect(), Some(width_index()))
    } else {
        (top_names(), Some(top_index()))
    }
}

pub(super) fn choose(id: u8, i: usize) -> bool {
    let (name, list) = if id == WIDTH_ID { ("Width", &WIDTHS[..]) } else { ("TopPercent", &TOPS[..]) };
    list.get(i).is_none_or(|&v| winrust_common::reg::set_dword(KEY, name, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_picks_the_closest_option() {
        assert_eq!(nearest(&WIDTHS, 680), 2);
        assert_eq!(nearest(&WIDTHS, 5000), 5);
        assert_eq!(nearest(&TOPS, 0), 0);
        assert_eq!(nearest(&TOPS, 45), 3);
    }
}
