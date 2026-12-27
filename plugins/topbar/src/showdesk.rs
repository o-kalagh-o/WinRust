//! topbar: the slim Show Desktop strip at the bar's far right, right of the clock (Windows' own corner
//! button). A click toggles the desktop through the shell (`IShellDispatch4::ToggleDesktop`, what
//! Explorer's strip calls); where the shell object is not there (no Explorer), a synthetic Win+D is the
//! fallback and the bar's own hook turns it into its minimize/restore toggle.

use super::*;

/// The strip is shown: on a horizontal bar that is not the macOS dock (the dock has its hot corner),
/// unless the user switched it off in Bar settings (`Opt::NoShowDesktop`).
pub(crate) fn showdesk_on() -> bool {
    showdesk_on_of(opt(Opt::NoShowDesktop), vert(), mac_dock())
}

fn showdesk_on_of(no_show_desktop: u32, vertical: bool, dock: bool) -> bool {
    no_show_desktop == 0 && !vertical && !dock
}

/// Toggle the desktop: the shell's own call first, Win+D when it cannot be made.
pub(crate) fn toggle() {
    if !unsafe { shell_toggle() } {
        unsafe { keys(&[VK_LWIN, b'D' as u16]) };
    }
}

/// `IShellDispatch4::ToggleDesktop` on the `Shell.Application` object. False when the object or the
/// call is unavailable (Explorer is not the shell), so the caller falls back to Win+D.
unsafe fn shell_toggle() -> bool {
    use windows::Win32::UI::Shell::IShellDispatch4;
    // CLSID_Shell (Shell.Application); the windows crate has no coclass constant for it.
    let clsid = windows::core::GUID::from_u128(0x13709620_c279_11ce_a49e_444553540000);
    CoCreateInstance::<_, IShellDispatch4>(&clsid, None, CLSCTX_ALL)
        .is_ok_and(|shell| shell.ToggleDesktop().is_ok())
}

#[cfg(test)]
mod tests {
    use super::showdesk_on_of;

    #[test]
    fn the_strip_is_on_by_default_on_a_horizontal_bar() {
        assert!(showdesk_on_of(0, false, false));
        assert!(!showdesk_on_of(1, false, false)); // switched off in Bar settings
        assert!(!showdesk_on_of(0, true, false)); // a side bar has no far-right corner
        assert!(!showdesk_on_of(0, false, true)); // the dock keeps its hot corner instead
    }
}
