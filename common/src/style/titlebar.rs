//! Windows title bars in the WinRust accent: while "Accent color on title bars" (`DWM\ColorPrevalence`) is on, the
//! accent the user picked in WinRust goes to DWM and to Explorer's accent, so title bars stop showing Windows' blue.
//! The values found before the first change are kept once under `HKCU\Software\WinRust\TitlebarAccent` (never
//! overwritten) and `restore()` puts them back on uninstall, the way `adaptive_brightness` does.
//! `AccentColorInactive` is left alone, so inactive windows stay muted.

use std::sync::Mutex;
use windows_sys::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE},
};

const DWM: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const ACCENT: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
const BACKUP_KEY: &str = r"HKCU\Software\WinRust\TitlebarAccent";
const PREVALENCE: &str = "ColorPrevalence";
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;

/// Every value this module writes: (key, value name, name of its backup entry).
const VALUES: [(&str, &str, &str); 5] = [
    (DWM, PREVALENCE, "DWM.ColorPrevalence"),
    (DWM, "AccentColor", "DWM.AccentColor"),
    (DWM, "ColorizationColor", "DWM.ColorizationColor"),
    (DWM, "ColorizationAfterglow", "DWM.ColorizationAfterglow"),
    (ACCENT, "AccentColorMenu", "Accent.AccentColorMenu"),
];

/// One writer at a time: several WinRust programs may broadcast a look change at once.
static LOCK: Mutex<()> = Mutex::new(());

/// COLORREF (0x00BBGGRR) as DWM's opaque ABGR (0xFFBBGGRR): `AccentColor`, `AccentColorMenu`.
pub(crate) const fn abgr(c: u32) -> u32 {
    0xFF00_0000 | (c & 0x00FF_FFFF)
}

/// COLORREF (0x00BBGGRR) as DWM's opaque ARGB (0xFFRRGGBB): `ColorizationColor`, `ColorizationAfterglow`.
pub(crate) const fn argb(c: u32) -> u32 {
    0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF)
}

/// A backup entry: the old DWORD in hex, or `missing` when Windows had no value (restore then deletes ours).
pub(crate) fn encode(old: Option<u32>) -> String {
    old.map_or_else(|| "missing".into(), |v| format!("dword:{v:08x}"))
}

/// The entry back: Some(None) = there was no value, None = not a backup entry of ours.
pub(crate) fn decode(s: &str) -> Option<Option<u32>> {
    let s = s.trim();
    if s == "missing" {
        return Some(None);
    }
    let hex = s.strip_prefix("dword:").filter(|h| !h.is_empty() && h.len() <= 8 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    u32::from_str_radix(hex, 16).ok().map(Some)
}

/// The DWORDs the title bars want for accent `c`, in the order of `VALUES` (`ColorPrevalence` first).
pub(crate) fn targets(c: u32, on: bool) -> [u32; 5] {
    [u32::from(on), abgr(c), argb(c), argb(c), abgr(c)]
}

/// Saves each value as it is now, once: an entry that is already there (an earlier run's) is kept as it is.
fn ensure_backup() -> bool {
    let mut ok = true;
    for (key, name, entry) in VALUES {
        if crate::reg::get_text(BACKUP_KEY, entry).and_then(|s| decode(&s)).is_some() {
            continue;
        }
        ok &= crate::reg::set_text(BACKUP_KEY, entry, &encode(crate::reg::get_dword(key, name)));
    }
    ok
}

fn enabled() -> bool {
    crate::reg::get_dword(DWM, PREVALENCE) == Some(1)
}

/// Writes the values `want` (skipping `ColorPrevalence` unless `with_switch`); true when anything changed.
fn write(want: [u32; 5], with_switch: bool) -> bool {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let todo: Vec<usize> = (0..VALUES.len())
        .filter(|&i| (i > 0 || with_switch) && crate::reg::get_dword(VALUES[i].0, VALUES[i].1) != Some(want[i]))
        .collect();
    if todo.is_empty() || !ensure_backup() {
        return false; // nothing to do, or no backup to undo it with: leave Windows' values alone
    }
    let mut wrote = false;
    for i in todo {
        wrote |= crate::reg::set_dword(VALUES[i].0, VALUES[i].1, want[i]);
    }
    wrote
}

/// Puts the WinRust accent on the title bars when Windows is set to colour them; does nothing otherwise.
/// Called by `style::broadcast()` after the caches hold the new look, so `pal()` is the accent just chosen.
pub fn sync() {
    if !enabled() {
        return;
    }
    let accent = super::pal().accent;
    run(move || {
        if write(targets(accent, true), false) {
            notify(accent);
        }
    });
}

/// The "Accent color on title bars" switch: saves the old values first, then turns it on with our accent, or off.
pub fn set_enabled(on: bool) -> bool {
    let accent = super::pal().accent;
    let changed = {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if !ensure_backup() {
            return false;
        }
        crate::reg::set_dword(DWM, PREVALENCE, u32::from(on))
    };
    if !changed {
        return false;
    }
    run(move || {
        if on {
            write(targets(accent, true), false);
        }
        notify(accent);
    });
    true
}

/// Uninstall: every saved value goes back (one that was missing is deleted again), then the backup goes.
pub fn restore() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved = crate::reg::values(BACKUP_KEY);
    if saved.is_empty() {
        let _ = crate::reg::delete_tree(BACKUP_KEY);
        return;
    }
    let mut all = true;
    for (key, name, entry) in VALUES {
        let Some((_, ty, data)) = saved.iter().find(|(n, ..)| n.eq_ignore_ascii_case(entry)) else { continue };
        let back = match crate::reg::text(*ty, data).and_then(|s| decode(&s)) {
            Some(Some(v)) => crate::reg::set_dword(key, name, v),
            Some(None) => crate::reg::delete_value(key, name),
            None => true, // not ours: nothing to put back
        };
        all &= back && crate::reg::delete_value(BACKUP_KEY, entry);
    }
    if all {
        let _ = crate::reg::delete_tree(BACKUP_KEY);
    }
    let color = crate::reg::get_dword(DWM, "ColorizationColor").unwrap_or(0xFF00_78D7);
    // argb -> COLORREF for `notify`, which converts back
    notify((color >> 16 & 0xFF) | (color & 0xFF00) | (color & 0xFF) << 16);
}

/// On a thread of its own: the broadcast waits on every top-level window, and the UI thread must not.
fn run(f: impl FnOnce() + Send + 'static) {
    if std::thread::Builder::new().name("titlebar-accent".into()).spawn(f).is_err() {
        // no thread (out of memory): skip this sync, the next look change tries again
    }
}

/// Tells DWM and the open windows: the colorization (undocumented `DwmSetColorizationParameters`, what Settings
/// uses, when dwmapi has it), `WM_DWMCOLORIZATIONCOLORCHANGED`, and `WM_SETTINGCHANGE` "ImmersiveColorSet".
fn notify(accent: u32) {
    dwm_colorize(argb(accent));
    let set: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    unsafe {
        PostMessageW(HWND_BROADCAST, WM_DWMCOLORIZATIONCOLORCHANGED, argb(accent) as WPARAM, 1);
        let mut res = 0usize;
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, set.as_ptr() as LPARAM, SMTO_ABORTIFHUNG, 300, &mut res);
    }
}

#[repr(C)]
#[derive(Default)]
struct ColorizationParams {
    color: u32,
    afterglow: u32,
    intensity: u32,
    afterglow_balance: u32,
    blur_balance: u32,
    reflection: u32,
    opaque: i32,
}

/// dwmapi's ordinals 127 (get) and 131 (set): the colour DWM draws title bars in changes at once, without a sign-out.
fn dwm_colorize(color: u32) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    type Get = unsafe extern "system" fn(*mut ColorizationParams) -> i32;
    type Set = unsafe extern "system" fn(*const ColorizationParams, u32) -> i32;
    let name: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
    unsafe {
        let dll = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if dll.is_null() {
            return;
        }
        let (Some(get), Some(set)) = (GetProcAddress(dll, 127usize as *const u8), GetProcAddress(dll, 131usize as *const u8)) else { return };
        let get: Get = std::mem::transmute::<unsafe extern "system" fn() -> isize, Get>(get);
        let set: Set = std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(set);
        let mut p = ColorizationParams::default();
        if get(&mut p) < 0 {
            return;
        }
        p.color = color;
        p.afterglow = color;
        set(&p, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::rgb;

    #[test]
    fn colorref_converts_to_dwm_abgr_and_argb() {
        let c = rgb(0x12, 0x34, 0x56); // 0x00563412
        assert_eq!(c, 0x0056_3412);
        assert_eq!(abgr(c), 0xFF56_3412);
        assert_eq!(argb(c), 0xFF12_3456);
        assert_eq!(argb(rgb(255, 0, 0)), 0xFFFF_0000);
        assert_eq!(abgr(rgb(255, 0, 0)), 0xFF00_00FF);
        assert_eq!(abgr(0xAB00_0000 | rgb(1, 2, 3)), 0xFF03_0201); // a stray high byte is not the alpha
        assert_eq!(targets(rgb(0, 120, 215), true), [1, 0xFFD7_7800, 0xFF00_78D7, 0xFF00_78D7, 0xFFD7_7800]);
        assert_eq!(targets(rgb(0, 120, 215), false)[0], 0);
    }

    #[test]
    fn backup_entries_round_trip_and_reject_junk() {
        assert_eq!(encode(Some(0xFF00_78D7)), "dword:ff0078d7");
        assert_eq!(decode("dword:ff0078d7"), Some(Some(0xFF00_78D7)));
        assert_eq!(decode(&encode(Some(0))), Some(Some(0)));
        assert_eq!(decode(&encode(None)), Some(None));
        assert_eq!(decode(" missing\r\n"), Some(None));
        for bad in ["", "dword:", "dword:xyz", "dword:123456789", "0x1", "Missing", "dword:-1"] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn every_written_value_has_its_own_backup_entry() {
        let mut names: Vec<&str> = VALUES.iter().map(|v| v.2).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), VALUES.len());
        assert_eq!(VALUES[0].1, PREVALENCE);
        assert!(!VALUES.iter().any(|v| v.1 == "AccentColorInactive"));
    }
}
