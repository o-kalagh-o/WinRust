//! topbar: the accent follows the wallpaper while "Accent color from wallpaper" is on, however the wallpaper changed.
//! A wallpaper change announced by Windows waits a moment (the file is still being written); a slow timer also catches
//! programs that rewrite the same file without the announcement. `common::style::wallpaper_accent::poll` does the work.
use super::*;

const POLL_TIMER: usize = 71;
const SETTLE_TIMER: usize = 72;

pub(super) unsafe fn start(hwnd: HWND) {
    unsafe { SetTimer(hwnd, POLL_TIMER, 4000, None) };
}

/// `WM_SETTINGCHANGE` with `SPI_SETDESKWALLPAPER` (0x14): read again in half a second.
pub(super) unsafe fn on_setting(hwnd: HWND, wp: WPARAM) {
    if wp == 0x14 && i18n::style::wallpaper_accent::enabled() {
        unsafe { SetTimer(hwnd, SETTLE_TIMER, 450, None) };
    }
}

pub(super) unsafe fn on_timer(hwnd: HWND, id: WPARAM) -> bool {
    match id {
        POLL_TIMER => {}
        SETTLE_TIMER => unsafe { _ = KillTimer(hwnd, SETTLE_TIMER) },
        _ => return false,
    }
    // the file stats run off the bar's thread
    crate::shared::spawn(|| _ = i18n::style::wallpaper_accent::poll());
    true
}
