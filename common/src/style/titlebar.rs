//! "Accent color on title bars": keeps the DWM title bar colour equal to the WinRust accent.
//! The first change saves the original DWM values under `HKCU\Software\WinRust\TitlebarAccent` (never overwritten),
//! `restore()` puts them back on uninstall. `AccentColorInactive` is left alone, so inactive windows stay muted.

use crate::reg;
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};

const DWM: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const BACKUP: &str = r"HKCU\Software\WinRust\TitlebarAccent";
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
/// The DWM values this module writes (`ColorPrevalence` is the user's own toggle).
const NAMES: [&str; 4] = ["ColorPrevalence", "AccentColor", "ColorizationColor", "ColorizationAfterglow"];

/// `AccentColor`: ABGR `0xFFBBGGRR`, which is a COLORREF with the alpha byte set.
fn abgr(c: u32) -> u32 {
    0xFF00_0000 | (c & 0x00FF_FFFF)
}

/// `ColorizationColor` / `ColorizationAfterglow`: ARGB `0xFFRRGGBB`.
fn argb(c: u32) -> u32 {
    let (r, g, b) = (c & 255, (c >> 8) & 255, (c >> 16) & 255);
    0xFF00_0000 | r << 16 | g << 8 | b
}

/// A backed up value: `v<decimal>`, or `-` when the value did not exist.
fn encode(v: Option<u32>) -> String {
    v.map_or_else(|| "-".into(), |v| format!("v{v}"))
}

/// `None`: unreadable text; `Some(None)`: the value did not exist.
fn decode(s: &str) -> Option<Option<u32>> {
    if s == "-" {
        return Some(None);
    }
    s.strip_prefix('v')?.parse().ok().map(Some)
}

fn enabled() -> bool {
    reg::get_dword(DWM, "ColorPrevalence") == Some(1)
}

fn backup() {
    if reg::get_text(BACKUP, "Saved").is_some() {
        return;
    }
    for n in NAMES {
        reg::set_text(BACKUP, n, &encode(reg::get_dword(DWM, n)));
    }
    reg::set_text(BACKUP, "Saved", "1");
}

fn announce() {
    unsafe {
        let mut out = 0usize;
        SendMessageTimeoutW(HWND_BROADCAST, WM_DWMCOLORIZATIONCOLORCHANGED, 0, 0, SMTO_ABORTIFHUNG, 200, &mut out);
        let area: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, area.as_ptr() as isize, SMTO_ABORTIFHUNG, 200, &mut out);
    }
}

fn put(name: &str, v: u32) -> bool {
    reg::get_dword(DWM, name) == Some(v) || reg::set_dword(DWM, name, v)
}

/// Writes the current WinRust accent into the DWM values while the title bar toggle is on.
pub fn sync() {
    if !enabled() {
        return;
    }
    backup();
    let c = super::pal().accent;
    let changed = [("AccentColor", abgr(c)), ("ColorizationColor", argb(c)), ("ColorizationAfterglow", argb(c))]
        .into_iter()
        .map(|(n, v)| {
            let same = reg::get_dword(DWM, n) == Some(v);
            put(n, v) && !same
        })
        .fold(false, |a, b| a | b);
    if changed {
        announce();
    }
}

/// The toggle changed (the caller has already written `ColorPrevalence`): paint with the accent, or give the original colours back.
pub fn set_enabled(on: bool) {
    if on {
        backup();
        put("ColorPrevalence", 1);
        sync();
    } else {
        put_back(false);
        announce();
    }
}

fn put_back(prevalence: bool) {
    for n in NAMES {
        if n == "ColorPrevalence" && !prevalence {
            continue;
        }
        match reg::get_text(BACKUP, n).and_then(|s| decode(&s)) {
            Some(Some(v)) => {
                reg::set_dword(DWM, n, v);
            }
            Some(None) => {
                reg::delete_value(DWM, n);
            }
            None => {}
        }
    }
}

/// Uninstall: the original DWM values come back and the backup goes away.
pub fn restore() {
    if reg::get_text(BACKUP, "Saved").is_none() {
        return;
    }
    put_back(true);
    let _ = reg::delete_tree(BACKUP);
    announce();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorref_to_dwm_formats() {
        let c = 0x00CC_8844; // COLORREF: r=0x44 g=0x88 b=0xCC
        assert_eq!(abgr(c), 0xFFCC_8844);
        assert_eq!(argb(c), 0xFF44_88CC);
    }

    #[test]
    fn backup_round_trip() {
        assert_eq!(decode(&encode(Some(0xFF11_2233))), Some(Some(0xFF11_2233)));
        assert_eq!(decode(&encode(None)), Some(None));
        assert_eq!(decode("junk"), None);
        assert_eq!(decode("vx"), None);
    }
}
