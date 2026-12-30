//! DWM owns the blur. Only the hand-painted parts of a window use the glass palette.
use super::{ACCENT_DISABLED, ACCENT_ENABLE_ACRYLICBLURBEHIND, ACCENT_ENABLE_BLURBEHIND, HWND, policy};
use crate::style::{self, Cached, mix, rgb};
use std::{cell::Cell, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub topbar: bool,
    pub explorer: bool,
    pub light: bool,
    pub opacity: u8,
    pub tint: bool,
    pub strength: u8,
}

const DEFAULT: Config = Config { topbar: false, explorer: false, light: false, opacity: 70, tint: true, strength: 18 };
pub const MAX_STRENGTH: u8 = 50;
const FILE: &str = "frosted.txt";
static SETTINGS: Cached<Config> = Cached::new(FILE, DEFAULT);

fn parse(text: &str) -> Config {
    let mut c = DEFAULT;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let Ok(n) = value.trim().parse::<u32>() else { continue };
        match key.trim() {
            "topbar" => c.topbar = n != 0,
            "explorer" => c.explorer = n != 0,
            "light" => c.light = n != 0,
            "opacity" => c.opacity = n.clamp(20, 90) as u8,
            "tint" => c.tint = n != 0,
            "strength" => c.strength = n.min(u32::from(MAX_STRENGTH)) as u8,
            _ => {}
        }
    }
    c
}

fn encode(c: Config) -> String {
    format!("topbar={}\nexplorer={}\nlight={}\nopacity={}\ntint={}\nstrength={}\n",
        c.topbar as u8, c.explorer as u8, c.light as u8, c.opacity, c.tint as u8, c.strength)
}

pub fn config() -> Config { SETTINGS.get(|s| parse(s.unwrap_or_default())) }
pub(in crate::style) fn reload() { SETTINGS.invalidate(); }

pub fn save(c: Config) -> io::Result<()> {
    let text = encode(c);
    style::write_file(FILE, &text)?;
    SETTINGS.store(parse(&text));
    style::broadcast();
    Ok(())
}

fn tone(light: bool) -> u32 {
    if light { rgb(242, 242, 245) } else { rgb(20, 20, 24) }
}

fn color(c: Config, accent: u32) -> u32 {
    let amount = if c.tint { c.strength.min(MAX_STRENGTH) } else { 0 };
    mix(tone(c.light), accent, f32::from(amount) / 100.0)
}

fn alpha(opacity: u8) -> u8 { ((u32::from(opacity.clamp(20, 90)) * 255 + 50) / 100) as u8 }
pub(super) fn pack(tint: u32, a: u8) -> u32 { (tint & 0x00ff_ffff) | (u32::from(a) << 24) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material { Solid, Acrylic, Blur }

impl Material {
    // The client supplies the same tint on both paths; Acrylic only supplies the blur.
    pub fn background_alpha(self) -> u8 {
        match self { Self::Solid => 255, Self::Acrylic | Self::Blur => alpha(config().opacity) }
    }
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmExtendFrameIntoClientArea(hwnd: HWND, margins: *const [i32; 4]) -> i32;
}

/// # Safety
/// `hwnd` is a live top-level window. Margins are left, right, top and bottom in pixels.
pub unsafe fn extend(hwnd: HWND, margins: [i32; 4]) -> bool {
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) >= 0 }
}

fn use_acrylic(win11: bool, prefer_blur: bool) -> bool { win11 && !prefer_blur }

/// # Safety
/// `hwnd` is a live non-layered top-level window belonging to this thread.
pub unsafe fn apply(hwnd: HWND, enabled: bool, prefer_blur: bool, margins: [i32; 4]) -> Material {
    unsafe {
        if enabled && extend(hwnd, margins) {
            // On Windows 10 Acrylic can report success but show a solid system accent.
            if use_acrylic(crate::win11(), prefer_blur) && policy(hwnd, ACCENT_ENABLE_ACRYLICBLURBEHIND, pack(0, 1)) {
                return Material::Acrylic;
            }
            if policy(hwnd, ACCENT_ENABLE_BLURBEHIND, 0) { return Material::Blur; }
        }
        policy(hwnd, ACCENT_DISABLED, 0);
        extend(hwnd, [0; 4]);
    }
    Material::Solid
}

thread_local! { static TONE: Cell<Option<&'static style::Pal>> = const { Cell::new(None) }; }

#[must_use]
pub struct Paint(Option<&'static style::Pal>);

pub fn paint(material: Material) -> Paint {
    let current = (material != Material::Solid).then(|| {
        let base = style::palette::theme_palette();
        style::palette::cached_palette(base, overrides(config(), style::shared_accent()))
    });
    Paint(TONE.replace(current))
}

impl Drop for Paint {
    fn drop(&mut self) { TONE.set(self.0); }
}

pub(in crate::style) fn palette() -> Option<&'static style::Pal> { TONE.get() }
pub fn painting_glass() -> bool { TONE.get().is_some() }

fn overrides(c: Config, accent: u32) -> [u32; 8] {
    let mut colors = [u32::MAX; 8];
    colors[0] = color(c, accent);
    colors[4] = accent;
    colors[5] = if c.light { rgb(16, 16, 20) } else { rgb(252, 252, 255) };
    colors[6] = mix(colors[0], colors[5], 0.8);
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_tones_and_accent() {
        let dark = Config { tint: false, ..DEFAULT };
        assert_eq!(color(dark, 0xff), 0x181414);
        assert_eq!(color(Config { light: true, ..dark }, 0), 0xf5f2f2);
        assert_eq!(color(DEFAULT, rgb(120, 20, 124)), rgb(38, 20, 42));
        assert_eq!(color(Config { strength: 255, ..DEFAULT }, rgb(120, 20, 124)), rgb(70, 20, 74));
        let red = rgb(220, 20, 24);
        assert_eq!(overrides(DEFAULT, red)[4], red);
        assert_eq!(color(Config { strength: 5, ..DEFAULT }, red), rgb(30, 20, 24));
        assert_eq!(color(Config { strength: 50, ..DEFAULT }, red), rgb(120, 20, 24));
    }

    #[test]
    fn solid_child_restores_the_parent_tone() {
        let _outer = paint(Material::Blur);
        assert!(painting_glass());
        {
            let _child = paint(Material::Solid);
            assert!(!painting_glass());
        }
        assert!(painting_glass());
    }

    #[test]
    fn blur_does_not_change_on_win10_or_when_pinned() {
        assert!(!use_acrylic(false, false));
        assert!(!use_acrylic(false, true));
        assert!(!use_acrylic(true, true));
        assert!(use_acrylic(true, false));
    }

    #[test]
    fn clamped_alpha_and_abgr() {
        assert_eq!([0, 20, 50, 90, 255].map(alpha), [51, 51, 128, 230, 230]);
        assert_eq!(pack(rgb(1, 2, 3), 128), 0x8003_0201);
        assert_eq!(pack(u32::MAX, 1), 0x01ff_ffff);
    }

    #[test]
    fn settings_round_trip() {
        let c = Config { topbar: true, explorer: true, light: true, opacity: 40, tint: false, strength: 12 };
        assert_eq!(parse(&encode(c)), c);
        assert_eq!(parse(""), DEFAULT);
        assert_eq!(parse("opacity=980\nstrength=80"), Config { opacity: 90, strength: MAX_STRENGTH, ..DEFAULT });
    }
}
