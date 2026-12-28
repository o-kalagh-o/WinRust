//! "Accent color from wallpaper": the dominant vibrant colour of the desktop picture becomes the WinRust accent.
//! The picture is shrunk to a small grid (GDI+ decodes it, GDI shrinks it) and the pixels vote in hue buckets,
//! weighted by saturation and brightness; near-black, near-white and grey pixels do not vote.
use std::{path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW},
};

const GRID: i32 = 48;
const BUCKETS: usize = 12;
const KEY: &str = r"HKCU\Software\WinRust";
const FLAG: &str = "AccentFromWallpaper";

/// Hue (0..360), saturation and value (0..1) of an RGB colour.
fn hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = rf.max(gf).max(bf);
    let d = max - rf.min(gf).min(bf);
    let h = if d == 0.0 {
        0.0
    } else if max == rf {
        60.0 * ((gf - bf) / d).rem_euclid(6.0)
    } else if max == gf {
        60.0 * ((bf - rf) / d + 2.0)
    } else {
        60.0 * ((rf - gf) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

/// The vibrant colour most of `pixels` (RGB) lean to as a COLORREF (`0x00BBGGRR`); None when every pixel is black, white or grey.
pub fn dominant(pixels: &[[u8; 3]]) -> Option<u32> {
    let mut score = [0f32; BUCKETS];
    let mut sum = [[0f32; 3]; BUCKETS];
    for &[r, g, b] in pixels {
        let (h, s, v) = hsv(r, g, b);
        if v < 0.2 || s < 0.25 || (v > 0.92 && s < 0.35) {
            continue;
        }
        let i = (h / (360.0 / BUCKETS as f32)) as usize % BUCKETS;
        let w = s * v;
        score[i] += w;
        for (acc, c) in sum[i].iter_mut().zip([r, g, b]) {
            *acc += c as f32 * w;
        }
    }
    let best = (0..BUCKETS).max_by(|&a, &b| score[a].total_cmp(&score[b]))?;
    if score[best] <= 0.0 {
        return None;
    }
    let [r, g, b] = sum[best].map(|c| c / score[best]);
    // a dark picture still gives a readable accent: lift the brightest channel to at least 150
    let lift = (150.0 / r.max(g).max(b)).max(1.0);
    let ch = |c: f32| (c * lift).round().min(255.0) as u32;
    Some(ch(r) | ch(g) << 8 | ch(b) << 16)
}

/// The path of the current desktop wallpaper (empty, solid-colour desktops give None).
pub fn path() -> Option<String> {
    let mut buf = [0u16; 520];
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr().cast(), 0) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (ok != 0 && n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// The picture shrunk to `GRID` x `GRID` pixels.
fn sample(p: &Path) -> Option<Vec<[u8; 3]>> {
    let src = crate::wallpaper::bitmap(p);
    if src == 0 {
        return None;
    }
    unsafe {
        let mut bm: BITMAP = std::mem::zeroed();
        let got = GetObjectW(src as _, std::mem::size_of::<BITMAP>() as i32, (&mut bm as *mut BITMAP).cast());
        let mut out = None;
        if got != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 {
            out = shrink(src, bm.bmWidth, bm.bmHeight);
        }
        DeleteObject(src as _);
        out
    }
}

unsafe fn shrink(src: isize, w: i32, h: i32) -> Option<Vec<[u8; 3]>> {
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: GRID,
            biHeight: -GRID,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let (from, to) = (CreateCompatibleDC(null_mut()), CreateCompatibleDC(null_mut()));
        let mut bits = null_mut();
        let dib = CreateDIBSection(to, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut out = None;
        if !dib.is_null() && !bits.is_null() {
            let (old_from, old_to) = (SelectObject(from, src as _), SelectObject(to, dib));
            SetStretchBltMode(to, HALFTONE);
            if StretchBlt(to, 0, 0, GRID, GRID, from, 0, 0, w, h, SRCCOPY) != 0 {
                let px = std::slice::from_raw_parts(bits as *const u8, (GRID * GRID * 4) as usize);
                out = Some(px.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect());
            }
            SelectObject(from, old_from);
            SelectObject(to, old_to);
        }
        if !dib.is_null() {
            DeleteObject(dib);
        }
        DeleteDC(from);
        DeleteDC(to);
        out
    }
}

/// The accent colour of the current wallpaper; None without a readable picture or a vibrant colour in it.
pub fn current() -> Option<u32> {
    dominant(&sample(Path::new(&path()?))?)
}

/// Whether the Settings switch is on.
pub fn enabled() -> bool {
    crate::reg::get_dword(KEY, FLAG) == Some(1)
}

/// Makes the wallpaper colour the accent (the broadcast repaints the WinRust windows and the title bars follow).
/// Does nothing when the colour cannot be found or is the accent already: the user's colour stays.
pub fn apply() -> bool {
    let Some(c) = current() else { return false };
    if super::custom_colors().is_some_and(|o| o[4] == c) {
        return true;
    }
    super::try_set_custom_color(4, Some(c)).is_ok()
}

/// A new wallpaper was set: follow it while the switch is on.
pub fn refresh() {
    if enabled() {
        apply();
    }
}

type Stamp = Option<(std::time::SystemTime, u64)>;

fn stamp(p: &Path) -> Stamp {
    std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())))
}

/// What identifies the picture on screen: its path, and the time and size of that file and of Windows' own copy of it
/// (`TranscodedWallpaper`), which a program that rewrites the same file in place changes too.
fn signature() -> (String, Stamp, Stamp) {
    let p = path().unwrap_or_default();
    let copy = std::env::var_os("APPDATA").map(|d| Path::new(&d).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
    (p.clone(), stamp(Path::new(&p)), copy.and_then(|c| stamp(&c)))
}

/// The wallpaper changed since the last call while the switch is on: the accent follows it. Cheap enough for a timer
/// every few seconds (a registry read while the switch is off, a few file stats while it is on).
pub fn poll() -> bool {
    static LAST: std::sync::Mutex<Option<(String, Stamp, Stamp)>> = std::sync::Mutex::new(None);
    if !enabled() {
        return false;
    }
    let now = signature();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref() == Some(&now) {
        return false;
    }
    *last = Some(now);
    drop(last);
    apply()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_black_and_white_give_nothing() {
        let px = [[0, 0, 0], [255, 255, 255], [128, 128, 128], [30, 28, 29], [250, 250, 248]];
        assert_eq!(dominant(&px), None);
        assert_eq!(dominant(&[]), None);
    }

    #[test]
    fn the_biggest_vibrant_group_wins() {
        let mut px = vec![[0, 0, 0]; 50];
        px.extend(vec![[220, 30, 40]; 20]);
        px.extend(vec![[30, 60, 230]; 5]);
        let c = dominant(&px).unwrap();
        assert_eq!(c & 255, 220); // red channel of a COLORREF
        assert_eq!(c >> 16, 40);
    }

    #[test]
    fn greys_do_not_outvote_a_colour() {
        let mut px = vec![[120, 120, 120]; 500];
        px.push([10, 200, 90]);
        assert_eq!(dominant(&px), Some(10 | 200 << 8 | 90 << 16));
    }

    #[test]
    fn a_dark_colour_is_lifted() {
        let c = dominant(&[[0, 0, 60]; 4]).unwrap();
        assert_eq!(c >> 16, 150);
    }
}
