//! Size and position of the search card, read from `HKCU\Software\WinRust\Search` (DWORD values, all optional):
//! `Width` (logical px, 480..1200, default 680), `Compact` (1 = minimalist: slimmer input, rows and padding, an accent outline),
//! `TopPercent` (0..50: the card's top edge as a share of the work area's height, default 20; 50 centres it on the screen).
//! Read again each time the card opens (`reload`), so a change in the registry applies at the next Alt+Space.
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

const KEY: &str = r"HKCU\Software\WinRust\Search";
pub(crate) const DEFAULT_W: i32 = 680;
pub(crate) const DEFAULT_TOP: i32 = 20;

static WIDTH: AtomicI32 = AtomicI32::new(DEFAULT_W);
static COMPACT: AtomicI32 = AtomicI32::new(0);
static TOP: AtomicI32 = AtomicI32::new(DEFAULT_TOP);

pub(crate) fn clamp_width(v: Option<u32>) -> i32 {
    v.map_or(DEFAULT_W, |v| v.clamp(480, 1200) as i32)
}

pub(crate) fn clamp_top(v: Option<u32>) -> i32 {
    v.map_or(DEFAULT_TOP, |v| v.min(50) as i32)
}

pub(crate) fn reload() {
    let dword = |n: &str| winrust_common::reg::get_dword(KEY, n);
    WIDTH.store(clamp_width(dword("Width")), Relaxed);
    COMPACT.store((dword("Compact") == Some(1)) as i32, Relaxed);
    TOP.store(clamp_top(dword("TopPercent")), Relaxed);
}

/// Logical pixels; multiplied by the screen scale when used.
pub(crate) fn width() -> i32 {
    WIDTH.load(Relaxed)
}

pub(crate) fn compact() -> bool {
    COMPACT.load(Relaxed) == 1
}

pub(crate) fn input_h() -> i32 {
    if compact() { 44 } else { 54 }
}

pub(crate) fn row_h() -> i32 {
    if compact() { 40 } else { 46 }
}

pub(crate) fn pad() -> i32 {
    if compact() { 4 } else { 8 }
}

/// The strip under the results that carries the key hints (a thin margin in the minimalist mode, which shows none).
pub(crate) fn foot_h() -> i32 {
    if compact() { 8 } else { 28 }
}

/// Top edge of the card inside a work area of height `work_h`.
pub(crate) fn top_offset(work_h: i32) -> i32 {
    work_h * TOP.load(Relaxed) / 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_clamped_and_default() {
        assert_eq!(clamp_width(None), DEFAULT_W);
        assert_eq!(clamp_width(Some(10)), 480);
        assert_eq!(clamp_width(Some(99_999)), 1200);
        assert_eq!(clamp_width(Some(800)), 800);
        assert_eq!(clamp_top(None), DEFAULT_TOP);
        assert_eq!(clamp_top(Some(90)), 50);
    }
}
