//! Titlebar accent sync: while the user has turned it on in rust-settings, the Windows titlebar/taskbar accent
//! (`ColorPrevalence` and friends) follows the WinRust palette accent (`pal().accent`, a COLORREF 0x00BBGGRR).
//! The values Windows had before the first sync are saved once under `HKCU\Software\WinRust\TitlebarAccent`
//! (the `adaptive_brightness` pattern) so uninstall restores them, missing values included.
//! `AccentColorInactive` is deliberately left alone: inactive titlebars keep the user's own colour.

const DWM: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const EXPLORER_ACCENT: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
const BACKUP_KEY: &str = r"HKCU\Software\WinRust\TitlebarAccent";
/// Every value sync writes and restore puts back: (key, name). The backup stores each under its own name
/// (they are all distinct), as "none" when Windows had no such value, else the DWORD in decimal.
const VALUES: [(&str, &str); 5] = [
    (DWM, "ColorPrevalence"),
    (DWM, "AccentColor"),
    (DWM, "ColorizationColor"),
    (DWM, "ColorizationAfterglow"),
    (EXPLORER_ACCENT, "AccentColorMenu"),
];
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;

/// COLORREF (0x00BBGGRR) as the ABGR DWORD `AccentColor` / `AccentColorMenu` hold (alpha FF).
fn abgr(colorref: u32) -> u32 {
    0xFF00_0000 | (colorref & 0x00FF_FFFF)
}

/// COLORREF as the ARGB DWORD `ColorizationColor` / `ColorizationAfterglow` hold, keeping the alpha
/// Windows already had there (often 0xC4, the glass blend) instead of forcing the titlebar opaque.
fn argb(colorref: u32, alpha: u32) -> u32 {
    let (r, g, b) = (colorref & 0xFF, (colorref >> 8) & 0xFF, (colorref >> 16) & 0xFF);
    (alpha << 24) | (r << 16) | (g << 8) | b
}

/// The alpha to write a colorization value with: the one already there, FF when there is none (or it is 0).
fn alpha_of(current: Option<u32>) -> u32 {
    match current.map(|v| v >> 24) {
        Some(a) if a != 0 => a,
        _ => 0xFF,
    }
}

/// What a colour value should become for `accent`; None for `ColorPrevalence`, which is not a colour.
fn wanted(name: &str, accent: u32, current: Option<u32>) -> Option<u32> {
    match name {
        "AccentColor" | "AccentColorMenu" => Some(abgr(accent)),
        "ColorizationColor" | "ColorizationAfterglow" => Some(argb(accent, alpha_of(current))),
        _ => None,
    }
}

fn encode(v: Option<u32>) -> String {
    v.map_or_else(|| "none".into(), |v| v.to_string())
}

/// A backup entry back: Some(None) = the value did not exist, Some(Some(v)) = it held `v`, None = junk.
fn decode(s: &str) -> Option<Option<u32>> {
    if s == "none" { Some(None) } else { s.parse().ok().map(Some) }
}

/// Saves the current values under `key` once: an entry that already decodes is the original and is kept,
/// a missing or junk one is written from the live value. The `saved` marker goes last, so a backup cut
/// short is finished by the next call (sync has not run yet, so the live values are still the originals).
fn ensure_backup(key: &str) -> Result<bool, ()> {
    let mut created = false;
    for (src, name) in VALUES {
        if crate::reg::get_text(key, name).and_then(|s| decode(&s)).is_some() {
            continue;
        }
        if !crate::reg::set_text(key, name, &encode(crate::reg::get_dword(src, name))) {
            return Err(());
        }
        created = true;
    }
    if crate::reg::get_text(key, "saved").as_deref() != Some("1") {
        if !crate::reg::set_text(key, "saved", "1") {
            return Err(());
        }
        created = true;
    }
    Ok(created)
}

/// The user opted in through the rust-settings toggle: only then does sync touch the Windows accent.
fn opted_in() -> bool {
    crate::reg::get_text(BACKUP_KEY, "saved").as_deref() == Some("1")
}

/// Accent colour on title bars is on (`ColorPrevalence`), whoever turned it on.
pub fn enabled() -> bool {
    crate::reg::get_dword(DWM, "ColorPrevalence") == Some(1)
}

/// Writes the four colour values for `accent` where they differ. Ok(changed), Err(()) on a failed write.
fn write_colors(accent: u32) -> Result<bool, ()> {
    let mut changed = false;
    for (key, name) in VALUES {
        let current = crate::reg::get_dword(key, name);
        let Some(want) = wanted(name, accent, current) else { continue };
        if current == Some(want) {
            continue;
        }
        if !crate::reg::set_dword(key, name, want) {
            return Err(());
        }
        changed = true;
    }
    Ok(changed)
}

/// Tells DWM and the shell the accent changed, the way Windows Settings does. In a thread with a timeout:
/// a hung window can hold a broadcast for seconds, and the `ImmersiveColorSet` text must outlive the send.
fn notify(accent: u32) {
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        use std::ptr::null_mut;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
        };
        let what: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        unsafe {
            SendMessageTimeoutW(HWND_BROADCAST, WM_DWMCOLORIZATIONCOLORCHANGED, argb(accent, 0xFF) as usize, 0, SMTO_ABORTIFHUNG, 2000, null_mut());
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, null_mut());
        }
    });
}

/// Follows the palette accent with the Windows titlebar accent, once the user opted in and titlebar
/// accent is on. Called from `style::broadcast`; writes (and notifies) only where a value differs,
/// so the `ImmersiveColorSet` notice it sends cannot loop back into another sync. true = a value changed.
pub fn sync() -> bool {
    if cfg!(test) || !opted_in() || !enabled() {
        return false;
    }
    let accent = super::pal().accent;
    match write_colors(accent) {
        Ok(true) => {
            notify(accent);
            true
        }
        _ => false,
    }
}

/// The rust-settings toggle: backs the Windows values up once, sets `ColorPrevalence`, and turning it on
/// paints the titlebars in the palette accent at once. Turning it off leaves the colours as they are
/// (Windows stops showing them); uninstall is what puts the originals back. true on success.
pub fn set_enabled(on: bool) -> bool {
    if ensure_backup(BACKUP_KEY).is_err() {
        return false;
    }
    let accent = super::pal().accent;
    let mut changed = crate::reg::get_dword(DWM, "ColorPrevalence") != Some(u32::from(on));
    if changed && !crate::reg::set_dword(DWM, "ColorPrevalence", u32::from(on)) {
        return false;
    }
    if on {
        match write_colors(accent) {
            Ok(c) => changed |= c,
            Err(()) => return false,
        }
    }
    if changed {
        notify(accent);
    }
    true
}

/// Puts every backed-up value back (deleting the ones that did not exist) and drops the backup.
/// An entry that cannot be read or written keeps the backup, so a later uninstall can retry.
pub fn restore() {
    if !opted_in() && VALUES.iter().all(|(_, name)| crate::reg::get_text(BACKUP_KEY, name).is_none()) {
        return; // never synced: nothing of ours to undo
    }
    let (mut clean, mut changed) = (true, false);
    for (key, name) in VALUES {
        let Some(saved) = crate::reg::get_text(BACKUP_KEY, name).and_then(|s| decode(&s)) else {
            clean = false;
            continue;
        };
        if crate::reg::get_dword(key, name) == saved {
            continue;
        }
        let ok = match saved {
            Some(v) => crate::reg::set_dword(key, name, v),
            None => crate::reg::delete_value(key, name),
        };
        if ok {
            changed = true;
        } else {
            clean = false;
        }
    }
    if clean {
        let _ = crate::reg::delete_tree(BACKUP_KEY);
    }
    if changed {
        notify(super::pal().accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CleanKey(&'static str);
    impl Drop for CleanKey {
        fn drop(&mut self) {
            let _ = crate::reg::delete_tree(self.0);
        }
    }

    #[test]
    fn conversions_keep_the_channel_order_each_value_wants() {
        let accent = super::super::rgb(0x12, 0x34, 0x56); // COLORREF 0x00563412
        assert_eq!(accent, 0x0056_3412);
        assert_eq!(abgr(accent), 0xFF56_3412); // A, B, G, R
        assert_eq!(argb(accent, 0xFF), 0xFF12_3456); // A, R, G, B
        assert_eq!(argb(accent, 0xC4), 0xC412_3456);
        assert_eq!(alpha_of(Some(0xC411_2233)), 0xC4);
        assert_eq!(alpha_of(Some(0x0011_2233)), 0xFF);
        assert_eq!(alpha_of(None), 0xFF);
        assert_eq!(wanted("AccentColor", accent, None), Some(0xFF56_3412));
        assert_eq!(wanted("AccentColorMenu", accent, Some(0)), Some(0xFF56_3412));
        assert_eq!(wanted("ColorizationColor", accent, Some(0xC400_0000)), Some(0xC412_3456));
        assert_eq!(wanted("ColorizationAfterglow", accent, None), Some(0xFF12_3456));
        assert_eq!(wanted("ColorPrevalence", accent, None), None);
        assert_eq!(wanted("AccentColorInactive", accent, None), None); // never written
    }

    #[test]
    fn backup_encoding_round_trips_and_rejects_junk() {
        assert_eq!(encode(None), "none");
        assert_eq!(encode(Some(0)), "0");
        assert_eq!(encode(Some(0xFF56_3412)), "4283839506");
        assert_eq!(decode("none"), Some(None));
        assert_eq!(decode("0"), Some(Some(0)));
        assert_eq!(decode("4283839506"), Some(Some(0xFF56_3412)));
        for bad in ["", "None", "-1", "0x10", "4294967296", "1,2"] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn ensure_backup_preserves_the_first_saved_values() {
        let key = r"HKCU\Software\winrust-titlebar-test-3682";
        let _guard = CleanKey(key);
        let _ = crate::reg::delete_tree(key);
        assert_eq!(ensure_backup(key), Ok(true));
        let first: Vec<_> = VALUES.iter().map(|(_, n)| crate::reg::get_text(key, n)).collect();
        assert!(first.iter().all(|v| v.as_deref().and_then(decode).is_some()));
        assert_eq!(crate::reg::get_text(key, "saved").as_deref(), Some("1"));
        // a junk entry is rewritten from the live value, the good ones are kept
        assert!(crate::reg::set_text(key, "AccentColor", "junk"));
        assert_eq!(ensure_backup(key), Ok(true));
        assert_eq!(ensure_backup(key), Ok(false));
        for ((_, n), v) in VALUES.iter().zip(&first) {
            if *n != "AccentColor" {
                assert_eq!(&crate::reg::get_text(key, n), v, "{n}");
            }
        }
    }
}
