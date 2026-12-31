//! Personal appearance overrides. The original style and its taskbar settings stay intact.
use crate::{Op, Row, note};
use winrust_common::style::{self as st, Style, atmos::{self, Config, NAMES}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Appearance { Theme, Landscape, Transparency, Grain, BarGlass, ExplorerGlass, Tone(frost::Surface), Opacity(frost::Surface), Tint(frost::Surface), Strength(frost::Surface), HoverRadius }
use st::frost;
use frost::Surface::{Explorer, Topbar};

fn tone(light: bool) -> &'static str {
    if light { tr!("rust_settings.light") } else { tr!("rust_settings.dark") }
}

const OPACITY: [u8; 15] = [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90];
const TINT: [u8; 9] = [5, 10, 15, 18, 20, 25, 30, 40, frost::MAX_STRENGTH];
const RADIUS: [u8; 18] = [frost::AUTO_RADIUS, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
use Appearance::*;

fn surface_name(surface: frost::Surface) -> &'static str {
    match surface {
        Topbar => tr!("rust_settings.glass_topbar"),
        Explorer => tr!("rust_settings.glass_explorer"),
    }
}

fn glass_label(surface: frost::Surface, text: &'static str) -> String { format!("{}: {text}", surface_name(surface)) }

fn glass(surface: frost::Surface) -> frost::GlassConfig { frost::surface_config(surface) }

fn surface_enabled(surface: frost::Surface) -> bool {
    match surface { Topbar => frost::config().topbar, Explorer => frost::config().explorer }
}

fn radius_name(radius: u8) -> String {
    if radius == frost::AUTO_RADIUS { tr!("rust_settings.default").into() } else { format!("{radius} px") }
}

fn glass_mut(c: &mut frost::Config, surface: frost::Surface) -> &mut frost::GlassConfig {
    match surface { Topbar => &mut c.topbar_glass, Explorer => &mut c.explorer_glass }
}

fn set_tint(c: &mut frost::Config, surface: frost::Surface) {
    let glass = glass_mut(c, surface);
    glass.tint = !glass.tint;
}

fn set_tone(c: &mut frost::Config, surface: frost::Surface, light: bool) { glass_mut(c, surface).light = light; }
fn set_opacity(c: &mut frost::Config, surface: frost::Surface, opacity: u8) { glass_mut(c, surface).opacity = opacity; }
fn set_strength(c: &mut frost::Config, surface: frost::Surface, strength: u8) { glass_mut(c, surface).strength = strength; }

// Preserve the original fine steps and all previous selections, then offer
// stronger levels without making the user scroll through 100 entries.
fn grain_levels() -> impl Iterator<Item = u16> {
    (0..=100).step_by(5).chain((125..=atmos::MAX_GRAIN).step_by(25))
}

pub(crate) fn appearance_rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.winrust_appearance").into()),
        Row::Cycle(tr!("rust_settings.theme").into(), theme_name, Op::Appearance(Theme)),
        Row::Cycle(tr!("rust_settings.winrust_style").into(), || st::style().title().into(), Op::Gallery),
        Row::Switch(tr!("rust_settings.pixel_landscape").into(), || atmos::current().map(|_| atmos::config().scenery), Op::Appearance(Landscape)),
        Row::Cycle(tr!("rust_settings.transparency").into(), || percent(atmos::config().transparency), Op::Appearance(Transparency)),
        Row::Cycle(tr!("rust_settings.glass_grain").into(), || percent(atmos::config().grain), Op::Appearance(Grain)),
        Row::Switch(tr!("rust_settings.frosted_glass_topbar").into(), || Some(frost::config().topbar), Op::Appearance(BarGlass)),
        Row::Cycle(glass_label(Topbar, tr!("rust_settings.glass_tone")), || if surface_enabled(Topbar) { tone(glass(Topbar).light).into() } else { "—".into() }, Op::Appearance(Tone(Topbar))),
        Row::Cycle(glass_label(Topbar, tr!("rust_settings.glass_opacity")), || if surface_enabled(Topbar) { format!("{} %", glass(Topbar).opacity) } else { "—".into() }, Op::Appearance(Opacity(Topbar))),
        Row::Switch(glass_label(Topbar, tr!("rust_settings.glass_accent_tint")), || surface_enabled(Topbar).then(|| glass(Topbar).tint), Op::Appearance(Tint(Topbar))),
        Row::Cycle(glass_label(Topbar, tr!("rust_settings.glass_tint_strength")), || if surface_enabled(Topbar) { format!("{} %", glass(Topbar).strength) } else { "—".into() }, Op::Appearance(Strength(Topbar))),
        Row::Switch(tr!("rust_settings.frosted_glass_explorer").into(), || Some(frost::config().explorer), Op::Appearance(ExplorerGlass)),
        Row::Cycle(glass_label(Explorer, tr!("rust_settings.glass_tone")), || if surface_enabled(Explorer) { tone(glass(Explorer).light).into() } else { "—".into() }, Op::Appearance(Tone(Explorer))),
        Row::Cycle(glass_label(Explorer, tr!("rust_settings.glass_opacity")), || if surface_enabled(Explorer) { format!("{} %", glass(Explorer).opacity) } else { "—".into() }, Op::Appearance(Opacity(Explorer))),
        Row::Switch(glass_label(Explorer, tr!("rust_settings.glass_accent_tint")), || surface_enabled(Explorer).then(|| glass(Explorer).tint), Op::Appearance(Tint(Explorer))),
        Row::Cycle(glass_label(Explorer, tr!("rust_settings.glass_tint_strength")), || if surface_enabled(Explorer) { format!("{} %", glass(Explorer).strength) } else { "—".into() }, Op::Appearance(Strength(Explorer))),
        Row::Cycle(tr!("rust_settings.taskbar_item_highlight_radius").into(), || radius_name(frost::config().radius), Op::Appearance(HoverRadius)),
    ]
}

fn original() -> &'static str {
    tr!("rust_settings.original")
}

fn theme_name() -> String {
    if st::style() != Style::Normal {
        return tr!("rust_settings.requires_normal_style").into();
    }
    let preset = atmos::config().preset as usize;
    preset.checked_sub(1).and_then(|i| NAMES.get(i)).copied().unwrap_or_else(original).into()
}

fn percent(v: impl std::fmt::Display) -> String {
    if atmos::current().is_some() { format!("{v} %") } else { "—".into() }
}

impl Appearance {
    pub(crate) fn listed(self) -> bool {
        match self {
            Theme => st::style() == Style::Normal,
            Transparency | Grain => atmos::current().is_some(),
            Tone(surface) | Opacity(surface) | Tint(surface) | Strength(surface) => surface_enabled(surface),
            HoverRadius => true,
            _ => false,
        }
    }

    fn picker(self, cfg: Config) -> Option<(Vec<String>, Option<usize>)> {
        match self {
            Theme => {
                let labels = std::iter::once(original()).chain(NAMES).map(String::from).collect();
                Some((labels, Some(cfg.preset as usize)))
            }
            Transparency => Some(((0..=atmos::MAX_TRANSPARENCY).map(|v| format!("{v} %")).collect(), Some(cfg.transparency as usize))),
            Grain => Some((grain_levels().map(|v| format!("{v} %")).collect(), grain_levels().position(|v| v == cfg.grain))),
            Tone(surface) => Some((vec![tone(false).into(), tone(true).into()], Some(glass(surface).light as usize))),
            Opacity(surface) | Strength(surface) => {
                let c = glass(surface);
                let (levels, selected) = if matches!(self, Opacity(_)) { (&OPACITY[..], c.opacity) } else { (&TINT[..], c.strength) };
                Some((levels.iter().map(|v| format!("{v} %")).collect(), levels.iter().position(|&v| v == selected)))
            }
            HoverRadius => Some((RADIUS.iter().map(|&v| radius_name(v)).collect(), RADIUS.iter().position(|&v| v == frost::config().radius))),
            Landscape | BarGlass | ExplorerGlass | Tint(_) => None,
        }
    }

    pub(crate) fn choices(self) -> Option<(Vec<String>, Option<usize>)> {
        if !self.listed() { return None; }
        self.picker(atmos::config())
    }

    fn change(self, mut cfg: Config, index: Option<usize>) -> Option<Config> {
        if self != Theme && cfg.preset == 0 { return None; }
        match (self, index) {
            (Theme, Some(i)) if i <= NAMES.len() => cfg.preset = i as u8,
            (Transparency, Some(i)) if i <= atmos::MAX_TRANSPARENCY as usize => cfg.transparency = i as u8,
            (Grain, Some(i)) => cfg.grain = grain_levels().nth(i)?,
            (Landscape, None) => cfg.scenery = !cfg.scenery,
            _ => return None,
        }
        Some(cfg)
    }

    fn glass_change(self, mut c: frost::Config, index: Option<usize>) -> Option<frost::Config> {
        let enabled = |surface| match surface { Topbar => c.topbar, Explorer => c.explorer };
        match (self, index) {
            (BarGlass, None) => c.topbar = !c.topbar,
            (ExplorerGlass, None) => c.explorer = !c.explorer,
            (Tint(surface), None) if enabled(surface) => set_tint(&mut c, surface),
            (Tone(surface), Some(i @ 0..=1)) if enabled(surface) => set_tone(&mut c, surface, i == 1),
            (Opacity(surface), Some(i)) if enabled(surface) => set_opacity(&mut c, surface, *OPACITY.get(i)?),
            (Strength(surface), Some(i)) if enabled(surface) => set_strength(&mut c, surface, *TINT.get(i)?),
            (HoverRadius, Some(i)) => c.radius = *RADIUS.get(i)?,
            _ => return None,
        }
        Some(c)
    }

    pub(crate) fn apply(self, index: Option<usize>) {
        if matches!(self, BarGlass | ExplorerGlass | Tone(_) | Opacity(_) | Tint(_) | Strength(_) | HoverRadius) {
            if let Some(next) = self.glass_change(frost::config(), index) && frost::save(next).is_err() {
                note(tr!("rust_settings.glass_save_failed").into());
            }
            return;
        }
        // A style broadcast can arrive while a picker in this window is open.
        if st::style() != Style::Normal {
            note(theme_name());
            return;
        }
        let Some(next) = self.change(atmos::config(), index) else {
            note(tr!("rust_settings.choose_a_winrust_theme_first").into());
            return;
        };
        if atmos::set_config(next).is_err() {
            note(tr!("rust_settings.could_not_save_winrust_appearance_settin").into());
        }
    }
}

pub(super) fn colors_locked() -> bool {
    if atmos::current().is_none() { return false; }
    note(tr!("rust_settings.your_colors_are_preserved_select_origina").into());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_pickers_are_independent_of_the_theme() {
        let glass = frost::GlassConfig { light: false, tint: true, strength: 18, opacity: 70 };
        let c = frost::Config { topbar: true, explorer: true, topbar_glass: glass, explorer_glass: glass, radius: frost::AUTO_RADIUS };
        assert_eq!(BarGlass.glass_change(c, None), Some(frost::Config { topbar: false, ..c }));
        assert_eq!(ExplorerGlass.glass_change(c, None), Some(frost::Config { explorer: false, ..c }));
        assert!(!Tint(Topbar).glass_change(c, None).unwrap().topbar_glass.tint);
        assert!(Tone(Topbar).glass_change(c, Some(1)).unwrap().topbar_glass.light);
        assert!(Tone(Topbar).glass_change(c, Some(2)).is_none());
        assert_eq!(Opacity(Topbar).glass_change(c, Some(0)).unwrap().topbar_glass.opacity, 20);
        assert_eq!(Opacity(Explorer).glass_change(c, Some(14)).unwrap().explorer_glass.opacity, 90);
        assert!(Opacity(Topbar).glass_change(c, Some(15)).is_none());
        assert_eq!(Strength(Topbar).glass_change(c, Some(3)), Some(c));
        assert_eq!(Strength(Explorer).glass_change(c, Some(8)).unwrap().explorer_glass.strength, 50);
        assert!(Strength(Topbar).glass_change(c, Some(TINT.len())).is_none());
        assert_eq!(HoverRadius.glass_change(c, Some(0)).unwrap().radius, frost::AUTO_RADIUS);
        assert_eq!(HoverRadius.glass_change(c, Some(17)).unwrap().radius, 16);
    }

    #[test]
    fn landscape_switch_only_changes_the_scenery() {
        let rows = appearance_rows();
        assert!(matches!(rows[3], Row::Switch(_, _, Op::Appearance(Landscape))));
        let cfg = Config { preset: 2, ..Config::default() };
        assert_eq!(Landscape.change(cfg, None), Some(Config { scenery: !cfg.scenery, ..cfg }));
    }

    #[test]
    fn selecting_original_preserves_choices_and_rejects_late_popup_answers() {
        let cfg = Config { preset: 4, transparency: 15, grain: 60, ..Config::default() };
        let off = Theme.change(cfg, Some(0)).unwrap();
        assert_eq!(off.preset, 0);
        assert!(Transparency.change(off, Some(0)).is_none());
        assert!(Grain.change(off, Some(0)).is_none());
        assert!(Landscape.change(off, None).is_none());
        assert_eq!(Theme.change(off, Some(4)), Some(cfg));
    }

    #[test]
    fn picker_ranges_and_selected_indices_round_trip() {
        let cfg = Config { preset: 1, ..Config::default() };
        for (setting, len) in [(Theme, NAMES.len() + 1), (Transparency, 36), (Grain, 37)] {
            let (options, _) = setting.picker(cfg).unwrap();
            assert_eq!(options.len(), len);
            for i in 0..len {
                let changed = setting.change(cfg, Some(i)).unwrap();
                assert_eq!(setting.picker(changed).unwrap().1, Some(i));
                if setting == Transparency { assert_eq!(changed.transparency as usize, i); }
                if setting == Grain {
                    let value = if i <= 20 { i*5 } else { 100+(i-20)*25 };
                    assert_eq!(changed.grain as usize, value);
                    assert_eq!(options.get(i), Some(&format!("{value} %")));
                }
            }
            assert!(setting.change(cfg, Some(len)).is_none());
        }
    }
}
