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
            "strength" => c.strength = n.min(25) as u8,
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
    let amount = if c.tint { c.strength.min(25) } else { 0 };
    mix(tone(c.light), accent, f32::from(amount) / 100.0)
}

fn alpha(opacity: u8) -> u8 { ((u32::from(opacity.clamp(20, 90)) * 255 + 50) / 100) as u8 }
pub(super) fn pack(tint: u32, a: u8) -> u32 { (tint & 0x00ff_ffff) | (u32::from(a) << 24) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material { Solid, Acrylic, Blur }

impl Material {
    // BlurBehind ignores GradientColor; supply the tint in the client pixels instead.
    pub fn background_alpha(self) -> u8 {
        match self { Self::Solid => 255, Self::Acrylic => 0, Self::Blur => alpha(config().opacity) }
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

/// # Safety
/// `hwnd` is a live non-layered top-level window belonging to this thread.
pub unsafe fn apply(hwnd: HWND, enabled: bool, moving: bool, margins: [i32; 4]) -> Material {
    unsafe {
        if enabled && extend(hwnd, margins) {
            let c = config();
            let gradient = pack(color(c, style::pal().accent), alpha(c.opacity));
            if !moving && policy(hwnd, ACCENT_ENABLE_ACRYLICBLURBEHIND, gradient) { return Material::Acrylic; }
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
        style::palette::cached_palette(base, overrides(config(), base.accent))
    });
    Paint(TONE.replace(current))
}

impl Drop for Paint {
    fn drop(&mut self) { TONE.set(self.0); }
}

pub(in crate::style) fn palette() -> Option<&'static style::Pal> { TONE.get() }

fn overrides(c: Config, accent: u32) -> [u32; 8] {
    let mut colors = [u32::MAX; 8];
    colors[0] = color(c, accent);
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
        assert_eq!(color(Config { strength: 255, ..DEFAULT }, rgb(120, 20, 124)), rgb(45, 20, 49));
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
        assert_eq!(parse("opacity=980\nstrength=80"), Config { opacity: 90, strength: 25, ..DEFAULT });
    }
}
