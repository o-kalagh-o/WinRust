//! "Accent color from wallpaper": the vivid colour of the desktop picture becomes the WinRust accent override
//! (`colors.txt`, accent slot), so the WinRust UI and, through `broadcast()`, the title bars follow the wallpaper.
//! The switch is `wallpaper-accent.txt` (`1` = on) in %ProgramData%\WinRust beside the other look files.
//! `watch()` (run by the bar) re-reads the picture when it changes: on `poke()` (WM_SETTINGCHANGE /
//! SPI_SETDESKWALLPAPER) and, while the switch is on, every few seconds by the path, size and time of the picture and
//! of Explorer's TranscodedWallpaper, which some apps overwrite in place without telling anyone.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, SystemTime},
};

const FILE: &str = "wallpaper-accent.txt";
const ACCENT: usize = 4; // the accent's slot in `COLOR_NAMES`
const SIDE: i32 = 48; // the picture is read at 48 x 48: enough for its colours, cheap for a 4K one
const POLL: Duration = Duration::from_secs(4);
const SETTLE: Duration = Duration::from_millis(450); // a picture still being written settles first

/// Whether the switch is on.
pub fn enabled() -> bool {
    super::read_file(FILE).is_some_and(|s| s.trim() == "1")
}

/// Turns the switch on or off. On takes the wallpaper's colour at once (on a thread: decoding a big picture takes a moment).
pub fn try_set_enabled(on: bool) -> io::Result<()> {
    super::write_file(FILE, if on { "1" } else { "0" })?;
    if on {
        let _ = std::thread::Builder::new().name("wallpaper-accent".into()).spawn(|| { apply(); });
    }
    poke();
    Ok(())
}

/// The desktop picture: `SPI_GETDESKWALLPAPER`, else `HKCU\Control Panel\Desktop\WallPaper`, else Explorer's decoded copy.
pub fn wallpaper_path() -> Option<PathBuf> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    let mut buf = [0u16; 1024];
    let spi = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr().cast(), 0) } != 0;
    let spi = spi.then(|| String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]));
    let reg = || crate::reg::get_text(r"HKCU\Control Panel\Desktop", "WallPaper");
    spi.filter(|s| !s.trim().is_empty()).or_else(reg).map(PathBuf::from).filter(|p| p.is_file()).or_else(|| transcoded().filter(|p| p.is_file()))
}

fn transcoded() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
}

/// What changes when another picture is chosen or the picture is rewritten in place.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Stamp {
    path: Option<PathBuf>,
    file: Option<(u64, SystemTime)>,
    copy: Option<(u64, SystemTime)>,
}

fn meta(p: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

pub fn stamp() -> Stamp {
    let path = wallpaper_path();
    let file = path.as_deref().and_then(meta);
    Stamp { path, file, copy: transcoded().as_deref().and_then(meta) }
}

/// The wallpaper's accent as COLORREF (0x00BBGGRR, like `pal().accent`); None for a solid colour, a picture GDI+ cannot
/// read, or one with no vivid colour (black, white, greys).
pub fn extract() -> Option<u32> {
    let p = wallpaper_path()?;
    pick(&pixels(&p)?)
}

/// The picture scaled down to SIDE x SIDE, as 0x00RRGGBB values (a 32-bit DIB's BGRA bytes read as little-endian).
fn pixels(p: &Path) -> Option<Vec<u32>> {
    use windows_sys::Win32::Graphics::Gdi::*;
    let src = crate::wallpaper::bitmap(p) as HBITMAP;
    if src.is_null() {
        return None;
    }
    unsafe {
        let mut bm: BITMAP = std::mem::zeroed();
        let ok = GetObjectW(src, size_of::<BITMAP>() as i32, (&mut bm as *mut BITMAP).cast()) != 0 && bm.bmWidth > 0 && bm.bmHeight > 0;
        let mut out = None;
        if ok {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIDE, biHeight: -SIDE, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let (sdc, ddc) = (CreateCompatibleDC(std::ptr::null_mut()), CreateCompatibleDC(std::ptr::null_mut()));
            let mut bits = std::ptr::null_mut();
            let dst = CreateDIBSection(ddc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !dst.is_null() && !bits.is_null() && !sdc.is_null() && !ddc.is_null() {
                let (os, od) = (SelectObject(sdc, src), SelectObject(ddc, dst));
                SetStretchBltMode(ddc, HALFTONE);
                if StretchBlt(ddc, 0, 0, SIDE, SIDE, sdc, 0, 0, bm.bmWidth, bm.bmHeight, SRCCOPY) != 0 {
                    GdiFlush();
                    let n = (SIDE * SIDE) as usize;
                    out = Some(std::slice::from_raw_parts(bits as *const u32, n).iter().map(|v| v & 0x00FF_FFFF).collect());
                }
                SelectObject(sdc, os);
                SelectObject(ddc, od);
            }
            if !dst.is_null() { DeleteObject(dst); }
            if !sdc.is_null() { DeleteDC(sdc); }
            if !ddc.is_null() { DeleteDC(ddc); }
        }
        DeleteObject(src);
        out
    }
}

/// (hue 0..360, saturation 0..1, value 0..1) of 0x00RRGGBB.
fn hsv(px: u32) -> (f32, f32, f32) {
    let (r, g, b) = (((px >> 16) & 255) as f32 / 255.0, ((px >> 8) & 255) as f32 / 255.0, (px & 255) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max <= 0.0 { 0.0 } else { d / max }, max)
}

/// A pixel counts when it is neither near black, near white nor a grey.
fn vivid(px: u32) -> bool {
    let (_, s, v) = hsv(px);
    let [b, g, r, _] = px.to_le_bytes();
    let luma = (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000;
    v >= 0.18 && luma <= 235 && s >= 0.22
}

const BINS: usize = 24;

/// The dominant vivid colour of `px` (0x00RRGGBB): the hue band with the most saturated, bright weight, averaged
/// over its pixels. Returned as COLORREF (0x00BBGGRR). None when no pixel is vivid enough.
pub fn pick(px: &[u32]) -> Option<u32> {
    let mut weight = [0f32; BINS];
    let mut sum = [[0f32; 3]; BINS];
    for &p in px.iter().filter(|&&p| vivid(p)) {
        let (h, s, v) = hsv(p);
        let bin = ((h / 360.0 * BINS as f32) as usize).min(BINS - 1);
        let w = s * s * v; // saturated, bright pixels speak loudest
        weight[bin] += w;
        for (i, shift) in [16, 8, 0].into_iter().enumerate() {
            sum[bin][i] += ((p >> shift) & 255) as f32 * w;
        }
    }
    // a band and its neighbours: one hue split over two bins still wins over a scattered one
    let score = |i: usize| weight[i] * 1.0 + 0.5 * (weight[(i + BINS - 1) % BINS] + weight[(i + 1) % BINS]);
    let best = (0..BINS).filter(|&i| weight[i] > 0.0).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
    let c = sum[best].map(|v| (v / weight[best]).round().clamp(0.0, 255.0) as u32);
    Some(c[0] | c[1] << 8 | c[2] << 16)
}

/// Takes the wallpaper's colour as the accent when it differs from the one shown; true when it changed.
pub fn apply() -> bool {
    let Some(c) = extract() else { return false };
    let current = super::custom_colors().map(|o| o[ACCENT]).filter(|&v| v != u32::MAX);
    current != Some(c) && super::try_set_custom_color(ACCENT, Some(c)).is_ok()
}

static WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// The wallpaper may have changed (WM_SETTINGCHANGE with SPI_SETDESKWALLPAPER, or the switch flipped): check now.
pub fn poke() {
    let (m, cv) = &WAKE;
    *m.lock().unwrap_or_else(|e| e.into_inner()) = true;
    cv.notify_one();
}

/// Waits for a poke or the poll interval; true when poked.
fn wait() -> bool {
    let (m, cv) = &WAKE;
    let g = m.lock().unwrap_or_else(|e| e.into_inner());
    let (mut g, _) = cv.wait_timeout_while(g, POLL, |poked| !*poked).unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *g)
}

/// Starts the watcher thread once per process (the bar, which always runs). It sleeps unless the switch is on.
pub fn watch() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("wallpaper-accent-watch".into()).spawn(|| {
            let mut last: Option<Stamp> = None;
            loop {
                let poked = wait();
                if !enabled() {
                    last = None; // switched on later: the first check takes the picture as it is then
                    continue;
                }
                let now = stamp();
                if !poked && last.as_ref() == Some(&now) {
                    continue;
                }
                std::thread::sleep(SETTLE);
                let settled = stamp();
                if settled != now {
                    poke(); // still being written: look again on the next round
                    continue;
                }
                if last.as_ref() != Some(&settled) || poked {
                    apply();
                }
                last = Some(settled);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn px(r: u32, g: u32, b: u32) -> u32 {
        r << 16 | g << 8 | b
    }

    #[test]
    fn the_dominant_vivid_colour_wins_and_comes_back_as_colorref() {
        // mostly a dark sky, some white clouds, grey rocks, and an orange sunset band
        let mut img = vec![px(8, 10, 20); 1200];
        img.extend(vec![px(250, 250, 250); 500]);
        img.extend(vec![px(128, 128, 128); 400]);
        img.extend(vec![px(240, 120, 20); 200]);
        img.extend(vec![px(30, 90, 200); 60]);
        let c = pick(&img).unwrap();
        assert_eq!(c, 240 | 120 << 8 | 20 << 16); // COLORREF 0x00BBGGRR
        assert_eq!(c, crate::style::rgb(240, 120, 20));
    }

    #[test]
    fn black_white_and_grey_pictures_have_no_accent() {
        assert_eq!(pick(&[]), None);
        assert_eq!(pick(&vec![px(0, 0, 0); 100]), None);
        assert_eq!(pick(&vec![px(255, 255, 255); 100]), None);
        assert_eq!(pick(&[px(120, 120, 125), px(30, 30, 30), px(245, 245, 240)]), None);
    }

    #[test]
    fn a_hue_band_is_averaged_and_neighbouring_bins_count_together() {
        let img = [px(200, 0, 0), px(220, 0, 0), px(0, 180, 0)];
        assert_eq!(pick(&img), Some(crate::style::rgb(210, 0, 0)));
        assert!(vivid(px(200, 40, 40)) && !vivid(px(200, 190, 190)) && !vivid(px(20, 5, 5)));
        let (h, s, v) = hsv(px(0, 0, 255));
        assert!((h - 240.0).abs() < 0.01 && (s - 1.0).abs() < 0.01 && (v - 1.0).abs() < 0.01);
    }
}
