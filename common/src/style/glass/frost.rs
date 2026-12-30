//! DWM owns the blur. Only the hand-painted parts of a window use the glass palette.
use super::{ACCENT_DISABLED, ACCENT_ENABLE_ACRYLICBLURBEHIND, ACCENT_ENABLE_BLURBEHIND, HWND, policy};
use crate::style::{self, Cached, mix, rgb};
use std::{cell::Cell, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassConfig {
    pub light: bool,
    pub opacity: u8,
    pub tint: bool,
    pub strength: u8,
}

const DEFAULT_GLASS: GlassConfig = GlassConfig { light: false, opacity: 70, tint: true, strength: 18 };
pub const AUTO_RADIUS: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub topbar: bool,
    pub explorer: bool,
    pub topbar_glass: GlassConfig,
    pub explorer_glass: GlassConfig,
    pub radius: u8,
}

const DEFAULT: Config = Config { topbar: false, explorer: false, topbar_glass: DEFAULT_GLASS, explorer_glass: DEFAULT_GLASS, radius: AUTO_RADIUS };
pub const MAX_STRENGTH: u8 = 50;
const FILE: &str = "frosted.txt";
static SETTINGS: Cached<Config> = Cached::new(FILE, DEFAULT);

fn set_glass(g: &mut GlassConfig, key: &str, n: u32) {
    match key {
        "light" => g.light = n != 0,
        "opacity" => g.opacity = n.clamp(20, 90) as u8,
        "tint" => g.tint = n != 0,
        "strength" => g.strength = n.min(u32::from(MAX_STRENGTH)) as u8,
        _ => {}
    }
}

fn parse(text: &str) -> Config {
    let entries = text.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        Some((key.trim(), value.trim().parse::<u32>().ok()?))
    });
    // Shared keys are fallbacks, even if they occur after a surface override.
    let mut legacy = DEFAULT_GLASS;
    for (key, n) in entries.clone() { set_glass(&mut legacy, key, n); }
    let mut c = Config { topbar_glass: legacy, explorer_glass: legacy, ..DEFAULT };
    for (key, n) in entries {
        match key {
            "topbar" => c.topbar = n != 0,
            "explorer" => c.explorer = n != 0,
            "radius" => c.radius = if n == u32::from(AUTO_RADIUS) { AUTO_RADIUS } else { n.min(16) as u8 },
            _ => {
                if let Some(k) = key.strip_prefix("topbar_") { set_glass(&mut c.topbar_glass, k, n); }
                if let Some(k) = key.strip_prefix("explorer_") { set_glass(&mut c.explorer_glass, k, n); }
            }
        }
    }
    c
}

fn encode(c: Config) -> String {
    format!("topbar={}\nexplorer={}\ntopbar_light={}\ntopbar_opacity={}\ntopbar_tint={}\ntopbar_strength={}\nexplorer_light={}\nexplorer_opacity={}\nexplorer_tint={}\nexplorer_strength={}\nradius={}\n",
        c.topbar as u8, c.explorer as u8,
        c.topbar_glass.light as u8, c.topbar_glass.opacity, c.topbar_glass.tint as u8, c.topbar_glass.strength,
        c.explorer_glass.light as u8, c.explorer_glass.opacity, c.explorer_glass.tint as u8, c.explorer_glass.strength,
        c.radius)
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

fn color(c: GlassConfig, accent: u32) -> u32 {
    let amount = if c.tint { c.strength.min(MAX_STRENGTH) } else { 0 };
    mix(tone(c.light), accent, f32::from(amount) / 100.0)
}

fn alpha(opacity: u8) -> u8 { ((u32::from(opacity.clamp(20, 90)) * 255 + 50) / 100) as u8 }
pub(super) fn pack(tint: u32, a: u8) -> u32 { (tint & 0x00ff_ffff) | (u32::from(a) << 24) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material { Solid, Acrylic, Blur }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface { Topbar, Explorer }

fn glass(c: Config, surface: Surface) -> GlassConfig {
    match surface { Surface::Topbar => c.topbar_glass, Surface::Explorer => c.explorer_glass }
}

pub fn surface_config(surface: Surface) -> GlassConfig { glass(config(), surface) }

impl Material {
    // The client supplies the same tint on both paths; Acrylic only supplies the blur.
    pub fn background_alpha(self) -> u8 {
        self.background_alpha_for(Surface::Topbar)
    }

    pub fn background_alpha_for(self, surface: Surface) -> u8 {
        match self { Self::Solid => 255, Self::Acrylic | Self::Blur => alpha(glass(config(), surface).opacity) }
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
    paint_for(material, Surface::Topbar)
}

pub fn paint_for(material: Material, surface: Surface) -> Paint {
    let current = (material != Material::Solid).then(|| {
        let base = style::palette::theme_palette();
        style::palette::cached_palette(base, overrides(glass(config(), surface), style::shared_accent()))
    });
    Paint(TONE.replace(current))
}

impl Drop for Paint {
    fn drop(&mut self) { TONE.set(self.0); }
}

pub(in crate::style) fn palette() -> Option<&'static style::Pal> { TONE.get() }
pub fn painting_glass() -> bool { TONE.get().is_some() }

fn overrides(c: GlassConfig, accent: u32) -> [u32; 8] {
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
        let dark = GlassConfig { tint: false, ..DEFAULT_GLASS };
        assert_eq!(color(dark, 0xff), 0x181414);
        assert_eq!(color(GlassConfig { light: true, ..dark }, 0), 0xf5f2f2);
        assert_eq!(color(DEFAULT_GLASS, rgb(120, 20, 124)), rgb(38, 20, 42));
        assert_eq!(color(GlassConfig { strength: 255, ..DEFAULT_GLASS }, rgb(120, 20, 124)), rgb(70, 20, 74));
        let red = rgb(220, 20, 24);
        assert_eq!(overrides(DEFAULT_GLASS, red)[4], red);
        assert_eq!(color(GlassConfig { strength: 5, ..DEFAULT_GLASS }, red), rgb(30, 20, 24));
        assert_eq!(color(GlassConfig { strength: 50, ..DEFAULT_GLASS }, red), rgb(120, 20, 24));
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
        let old = parse("topbar=1\nexplorer=1\nlight=1\nopacity=40\ntint=0\nstrength=12");
        let shared = GlassConfig { light: true, opacity: 40, tint: false, strength: 12 };
        assert_eq!((old.topbar_glass, old.explorer_glass, old.radius), (shared, shared, AUTO_RADIUS));
        let mixed = parse("topbar_opacity=35\nopacity=40\ntint=0\nexplorer_tint=1");
        assert_eq!((mixed.topbar_glass.opacity, mixed.explorer_glass.opacity), (35, 40));
        assert!(!mixed.topbar_glass.tint && mixed.explorer_glass.tint);
        let c = Config { explorer_glass: DEFAULT_GLASS, radius: 0, ..old };
        assert_eq!(parse("radius=17").radius, 16);
        assert_eq!(parse(&encode(old)), old);
        assert_eq!(parse(&encode(c)), c);
        assert_eq!(parse(""), DEFAULT);
        let migrated = parse("opacity=980\nstrength=80");
        assert_eq!(migrated.topbar_glass.opacity, 90);
        assert_eq!(migrated.explorer_glass.opacity, 90);
        assert_eq!(migrated.topbar_glass.strength, MAX_STRENGTH);
        assert_eq!(migrated.explorer_glass.strength, MAX_STRENGTH);
    }
}
