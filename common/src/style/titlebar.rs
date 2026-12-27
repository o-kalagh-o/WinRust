//! "Accent color on title bars": keeps the DWM title bar colour equal to the WinRust accent.
//! The first change saves the original DWM (and Explorer `AccentColorMenu`) values under `HKCU\Software\WinRust\TitlebarAccent` (never overwritten),
//! `restore()` puts them back on uninstall. `AccentColorInactive` is left alone, so inactive windows stay muted.

use crate::reg;
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};

const DWM: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const BACKUP: &str = r"HKCU\Software\WinRust\TitlebarAccent";
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const EXPLORER: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
/// Every value this module may change: (backup name, key, value name). `ColorPrevalence` is the user's own toggle.
/// Windows 10 rebuilds the DWM colours from `AccentColorMenu` on the broadcast, so it is written along with them.
const ITEMS: [(&str, &str, &str); 5] = [
    ("ColorPrevalence", DWM, "ColorPrevalence"),
    ("AccentColor", DWM, "AccentColor"),
    ("ColorizationColor", DWM, "ColorizationColor"),
    ("ColorizationAfterglow", DWM, "ColorizationAfterglow"),
    ("AccentColorMenu", EXPLORER, "AccentColorMenu"),
];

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

/// Saves each original once; a value that already has a backup (also one from an older version) is left as it is.
fn backup() {
    for (id, key, name) in ITEMS {
        if reg::get_text(BACKUP, id).is_none() {
            reg::set_text(BACKUP, id, &encode(reg::get_dword(key, name)));
        }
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

/// Writes `v` unless it is there already; true when the value changed.
fn put(key: &str, name: &str, v: u32) -> bool {
    reg::get_dword(key, name) != Some(v) && reg::set_dword(key, name, v)
}

/// Writes the current WinRust accent into the system accent values while the title bar toggle is on.
pub fn sync() {
    if !enabled() {
        return;
    }
    backup();
    let c = super::pal().accent;
    // the Explorer value first: Windows reads it when the broadcast arrives
    let changed = [
        (EXPLORER, "AccentColorMenu", abgr(c)),
        (DWM, "AccentColor", abgr(c)),
        (DWM, "ColorizationColor", argb(c)),
        (DWM, "ColorizationAfterglow", argb(c)),
    ]
    .into_iter()
    .fold(false, |acc, (k, n, v)| put(k, n, v) | acc);
    if changed {
        announce();
    }
}

/// The toggle changed (the caller has already written `ColorPrevalence`): paint with the accent, or give the original colours back.
pub fn set_enabled(on: bool) {
    if on {
        backup();
        put(DWM, "ColorPrevalence", 1);
        sync();
    } else {
        put_back(false);
        announce();
    }
}

fn put_back(prevalence: bool) {
    for (id, key, name) in ITEMS {
        if id == "ColorPrevalence" && !prevalence {
            continue;
        }
        match reg::get_text(BACKUP, id).and_then(|s| decode(&s)) {
            Some(Some(v)) => {
                reg::set_dword(key, name, v);
            }
            Some(None) => {
                reg::delete_value(key, name);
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
