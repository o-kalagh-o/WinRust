//! Wallpaper accent: while the toggle is on, the custom accent colour follows the desktop wallpaper's
//! vibrant dominant colour. Turning it on applies at once; after that a watcher thread (started by
//! `style::broadcast` / `style::reload`, so the always-running bar picks it up without a topbar hook)
//! re-checks every 4 s and a `WM_SETTINGCHANGE` / `SPI_SETDESKWALLPAPER` notice applies sooner.
//! Either way the picture is re-read only when its stamp (path + TranscodedWallpaper mtime/size)
//! changed and stayed put for a 450 ms debounce. The toggle persists in the registry.

use std::{
    path::PathBuf,
    sync::{Mutex, Once},
    time::{Duration, SystemTime},
};

const KEY: &str = r"HKCU\Software\WinRust\WallpaperAccent";
const DESKTOP: &str = r"HKCU\Control Panel\Desktop";
const POLL: Duration = Duration::from_secs(4);
const DEBOUNCE: Duration = Duration::from_millis(450);

/// The toggle, as the rust-settings switch shows it.
pub fn enabled() -> bool {
    crate::reg::get_dword(KEY, "Enabled") == Some(1)
}

/// Persists the toggle. Turning it on extracts the wallpaper colour and applies it at once (and starts
/// the watcher); turning it off leaves the accent as it is, for "Back to the theme's colors" to undo.
pub fn set_enabled(on: bool) -> bool {
    if !crate::reg::set_dword(KEY, "Enabled", u32::from(on)) {
        return false;
    }
    if on {
        ensure_watcher();
        *LAST.lock().unwrap() = None; // apply even if this wallpaper was already handled
        apply();
    }
    true
}

/// Uninstall: the toggle goes, so a watcher still running in another program stops applying.
/// The accent colour itself stays; the titlebar restore puts the Windows values back.
pub fn restore() {
    let _ = crate::reg::delete_tree(KEY);
    *LAST.lock().unwrap() = None;
}

/// The wallpaper file Windows reports: `SPI_GETDESKWALLPAPER`, else the `WallPaper` registry value.
fn reported_path() -> Option<String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    let mut buf = [0u16; 1024];
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr().cast(), 0) } != 0;
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let spi = ok.then(|| String::from_utf16_lossy(&buf[..n])).filter(|s| !s.trim().is_empty());
    spi.or_else(|| crate::reg::get_text(DESKTOP, "WallPaper")).map(|s| expand(&s)).filter(|s| !s.trim().is_empty())
}

/// `%VAR%`s in a registry path, expanded the way Explorer expands them.
fn expand(s: &str) -> String {
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
    let src: Vec<u16> = s.encode_utf16().chain([0]).collect();
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize > buf.len() {
        return s.into();
    }
    String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])
}

/// Explorer's decoded copy of the current wallpaper: the truth for a slideshow or Spotlight, whose
/// reported path is a folder or a stale picture, and the fallback when the reported file is gone.
fn transcoded() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
}

/// The picture to extract from: the reported one, unless Windows rotates it (slideshow / Spotlight)
/// or it is missing, when the transcoded copy is what is actually on screen.
fn source() -> Option<PathBuf> {
    let rotating = matches!(crate::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers", "BackgroundType"), Some(2 | 3));
    let reported = reported_path().map(PathBuf::from).filter(|p| p.is_file());
    let copy = transcoded().filter(|p| p.is_file());
    if rotating { copy.or(reported) } else { reported.or(copy) }
}

/// What identifies the current wallpaper for change detection: the reported path, and the
/// transcoded copy's and the source file's (mtime, size). A slideshow turn changes the copy
/// even when the reported path does not move.
type Stamp = (Option<String>, Option<(u64, u32, u64)>, Option<(u64, u32, u64)>);

fn file_stamp(p: Option<&PathBuf>) -> Option<(u64, u32, u64)> {
    let m = std::fs::metadata(p?).ok()?;
    let t = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some((t.as_secs(), t.subsec_nanos(), m.len()))
}

fn stamp() -> Stamp {
    (reported_path(), file_stamp(transcoded().as_ref()), file_stamp(source().as_ref()))
}

/// Decodes the picture with GDI+ and samples it on a grid of at most about 128x128 points
/// (the downsample), as (r, g, b) triples. None when GDI+ cannot read it (a solid colour, a lock).
fn sample(path: &PathBuf) -> Option<Vec<(u8, u8, u8)>> {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    unsafe {
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        input.GdiplusVersion = 1;
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != 0 {
            return None;
        }
        let mut img = std::ptr::null_mut();
        let mut out = None;
        if GdipLoadImageFromFile(wide.as_ptr(), &mut img) == 0 && !img.is_null() {
            let (mut w, mut h) = (0u32, 0u32);
            GdipGetImageWidth(img, &mut w);
            GdipGetImageHeight(img, &mut h);
            if w > 0 && h > 0 {
                let (sx, sy) = ((w / 128).max(1), (h / 128).max(1));
                let mut px = Vec::with_capacity(128 * 128);
                let mut y = sy / 2;
                while y < h {
                    let mut x = sx / 2;
                    while x < w {
                        let mut argb = 0u32;
                        if GdipBitmapGetPixel(img.cast(), x as i32, y as i32, &mut argb) == 0 && argb >> 24 >= 128 {
                            px.push(((argb >> 16) as u8, (argb >> 8) as u8, argb as u8));
                        }
                        x += sx;
                    }
                    y += sy;
                }
                out = Some(px);
            }
            GdipDisposeImage(img);
        }
        GdiplusShutdown(token);
        out
    }
}

/// (hue 0..360, saturation 0..1, lightness 0..1) of an RGB triple.
fn hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = 60.0 * if max == r { ((g - b) / d) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (if h < 0.0 { h + 360.0 } else { h }, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let ch = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (ch(r), ch(g), ch(b))
}

/// The vibrant dominant colour of sampled pixels, as a COLORREF. Near-black, near-white and grey
/// pixels do not vote; the rest vote by hue bucket, weighted by saturation, so a small vivid subject
/// beats a large dull background. The winner's average is nudged to a usable accent lightness.
/// None when nothing vibrant is there (a grey wallpaper keeps the accent it had).
pub fn vibrant_dominant(pixels: &[(u8, u8, u8)]) -> Option<u32> {
    // per 15-degree hue bucket: total weight and the weighted channel sums
    let mut buckets = [[0f64; 4]; 24];
    for &(r, g, b) in pixels {
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        if max < 28 || min > 232 || max - min < 28 {
            continue; // black, white, grey
        }
        let (h, s, l) = hsl(r, g, b);
        if s < 0.18 {
            continue;
        }
        let w = f64::from(s * s) * (1.0 - (f64::from(l) - 0.55).abs() * 0.7).max(0.25);
        let bucket = &mut buckets[(h / 15.0) as usize % 24];
        bucket[0] += w;
        bucket[1] += w * f64::from(r);
        bucket[2] += w * f64::from(g);
        bucket[3] += w * f64::from(b);
    }
    let best = buckets.iter().max_by(|a, b| a[0].total_cmp(&b[0]))?;
    if best[0] <= 0.0 {
        return None;
    }
    let avg = |i: usize| (best[i] / best[0]).round() as u8;
    let (h, s, l) = hsl(avg(1), avg(2), avg(3));
    let (r, g, b) = from_hsl(h, s.max(0.45), l.clamp(0.34, 0.62));
    Some(super::rgb(r, g, b))
}

/// The current wallpaper's accent colour, if it has a vibrant one.
pub fn extract() -> Option<u32> {
    vibrant_dominant(&sample(&source()?)?)
}

static LAST: Mutex<Option<Stamp>> = Mutex::new(None); // the stamp last applied (or found colourless)

/// Extracts and sets the custom accent (slot 4), broadcasting the repaint (which also syncs the
/// titlebar accent). A wallpaper with no vibrant colour, or one that cannot be read yet, changes
/// nothing. true when an accent was applied.
pub fn apply() -> bool {
    let Some(accent) = extract() else { return false };
    super::try_set_custom_color(4, Some(accent)).is_ok()
}

/// Applies for `stamp` unless that exact wallpaper was already handled: the watcher and the
/// `WM_SETTINGCHANGE` notice race, and only the first of them may extract.
fn apply_once(stamp: Stamp) -> bool {
    {
        let mut last = LAST.lock().unwrap();
        if last.as_ref() == Some(&stamp) {
            return false;
        }
        *last = Some(stamp); // claimed before extracting, so the other path stands down
    }
    apply()
}

/// Waits out the debounce (Windows writes the transcoded copy in pieces), then applies if the
/// stamp is still the one that changed. Runs on the caller's thread; callers spawn.
fn settle(mut seen: Stamp) {
    loop {
        std::thread::sleep(DEBOUNCE);
        let next = stamp();
        if next == seen {
            break;
        }
        seen = next;
    }
    if enabled() {
        apply_once(seen);
    }
}

/// A `WM_SETTINGCHANGE` arrived: `wp` is its wParam. Only `SPI_SETDESKWALLPAPER` matters, and
/// only while the toggle is on. true when an apply was scheduled. The bar's window procedure
/// can call this too; the watcher below is the fallback for programs that never see the notice.
pub fn on_setting_change(wp: usize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::SPI_SETDESKWALLPAPER;
    if cfg!(test) || wp != SPI_SETDESKWALLPAPER as usize || !enabled() {
        return false;
    }
    let stamp = stamp();
    std::thread::spawn(move || settle(stamp));
    true
}

/// Starts the fallback watcher once per process, if the toggle is on. Hooked into
/// `style::broadcast` and `style::reload`, so the bar (which reloads on every style broadcast)
/// runs it for as long as it lives; a one-line call at topbar startup would also cover a bar
/// that starts after the toggle was turned on and never sees a broadcast.
pub fn ensure_watcher() {
    static STARTED: Once = Once::new();
    if cfg!(test) || !enabled() {
        return;
    }
    STARTED.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(POLL);
            if !enabled() {
                continue; // only ON polls the wallpaper; the flag itself is one registry read
            }
            let stamp = stamp();
            let stale = LAST.lock().unwrap().as_ref() != Some(&stamp); // guard drops here, settle re-locks
            if stale {
                settle(stamp);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(c: u32) -> (u8, u8, u8) {
        (c as u8, (c >> 8) as u8, (c >> 16) as u8) // COLORREF is 0x00BBGGRR
    }

    #[test]
    fn a_vivid_subject_beats_grey_black_and_white() {
        let mut px = vec![(128, 128, 128); 400];
        px.extend(vec![(0, 0, 0); 200]);
        px.extend(vec![(255, 255, 255); 200]);
        px.extend(vec![(200, 30, 40); 60]); // the subject
        let (r, g, b) = channels(vibrant_dominant(&px).unwrap());
        assert!(r > 150 && g < 110 && b < 120, "rgb({r}, {g}, {b})");
    }

    #[test]
    fn the_dominant_hue_wins_and_grey_alone_has_no_accent() {
        let mut px = vec![(30, 90, 210); 120]; // blue field
        px.extend(vec![(220, 40, 40); 30]); // a little red
        px.extend(vec![(90, 95, 100); 300]); // dull grey-blue, must not vote
        let (r, g, b) = channels(vibrant_dominant(&px).unwrap());
        assert!(b > 140 && b > r + 60, "rgb({r}, {g}, {b})");
        assert_eq!(vibrant_dominant(&[(128, 128, 128); 50]), None);
        assert_eq!(vibrant_dominant(&[(10, 10, 12), (245, 245, 245)]), None);
        assert_eq!(vibrant_dominant(&[]), None);
    }

    #[test]
    fn a_dark_or_pale_winner_is_nudged_to_a_usable_lightness() {
        let dark = channels(vibrant_dominant(&[(90, 10, 10); 40]).unwrap());
        let pale = channels(vibrant_dominant(&[(240, 190, 190); 40]).unwrap());
        assert!(dark.0 > 110, "dark {dark:?}"); // lifted, still red
        assert!(pale.0 < 245 && pale.0 > pale.1, "pale {pale:?}"); // deepened, still red
        // COLORREF byte order: pure red is 0x000000FF, pure blue 0x00FF0000
        assert_eq!(channels(super::super::rgb(255, 0, 0)), (255, 0, 0));
        assert_eq!(super::super::rgb(0, 0, 255), 0x00FF_0000);
    }
}
