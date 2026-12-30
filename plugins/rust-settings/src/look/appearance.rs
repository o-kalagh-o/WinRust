//! Personal appearance overrides. The original style and its taskbar settings stay intact.
use crate::{Op, Row, note};
use winrust_common::style::{self as st, Style, atmos::{self, Config, NAMES}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Appearance { Theme, Landscape, Transparency, Grain, BarGlass, ExplorerGlass, Tone(frost::Surface), Opacity(frost::Surface), Tint(frost::Surface), Strength(frost::Surface), HoverRadius }
use st::frost;
use frost::Surface::{Explorer, Topbar};

fn tone(light: bool) -> &'static str {
    if light { t!("Светлый", "Light") } else { t!("Тёмный", "Dark") }
}

const OPACITY: [u8; 15] = [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90];
const TINT: [u8; 9] = [5, 10, 15, 18, 20, 25, 30, 40, frost::MAX_STRENGTH];
const RADIUS: [u8; 18] = [frost::AUTO_RADIUS, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
use Appearance::*;

fn surface_name(surface: frost::Surface) -> &'static str {
    match surface {
        Topbar => t!("Панель задач", "Topbar", ar: "شريط المهام", ja: "タスクバー", pt: "Barra de tarefas", zh: "任务栏", cs: "Hlavní panel", es: "Barra de tareas", de: "Taskleiste", fr: "Barre des tâches", tr: "Görev çubuğu", tw: "工作列", ko: "작업 표시줄", uk: "Панель завдань"),
        Explorer => t!("Rust Explorer", "Rust Explorer", ar: "Rust Explorer", ja: "Rust Explorer", pt: "Rust Explorer", zh: "Rust Explorer", cs: "Rust Explorer", es: "Rust Explorer", de: "Rust Explorer", fr: "Rust Explorer", tr: "Rust Explorer", tw: "Rust Explorer", ko: "Rust Explorer", uk: "Rust Explorer"),
    }
}

fn glass_label(surface: frost::Surface, text: &'static str) -> String { format!("{}: {text}", surface_name(surface)) }

fn glass(surface: frost::Surface) -> frost::GlassConfig { frost::surface_config(surface) }

fn surface_enabled(surface: frost::Surface) -> bool {
    match surface { Topbar => frost::config().topbar, Explorer => frost::config().explorer }
}

fn radius_name(radius: u8) -> String {
    if radius == frost::AUTO_RADIUS { t!("За замовчуванням", "Default", ar: "افتراضي", ja: "既定", pt: "Padrão", zh: "默认", cs: "Výchozí", es: "Predeterminado", de: "Standard", fr: "Par défaut", tr: "Varsayılan", tw: "預設", ko: "기본값", uk: "За замовчуванням").into() } else { format!("{radius} px") }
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
        Row::Header(t!("Оформление WinRust", "WinRust appearance", ar: "مظهر WinRust", ja: "WinRust の外観", pt: "Aparência do WinRust", zh: "WinRust 外观", cs: "Vzhled WinRustu", es: "Apariencia de WinRust", de: "WinRust-Darstellung", fr: "Apparence de WinRust", tr: "WinRust görünümü", tw: "WinRust 外觀", ko: "WinRust 모양", uk: "Вигляд WinRust").into()),
        Row::Cycle(t!("Тема", "Theme", ar: "السمة", ja: "テーマ", pt: "Tema", zh: "主题", cs: "Motiv", es: "Tema", de: "Design", fr: "Thème", tr: "Tema", tw: "佈景主題", ko: "테마", uk: "Тема").into(), theme_name, Op::Appearance(Theme)),
        Row::Cycle(t!("Стиль WinRust", "WinRust style", ar: "نمط WinRust", ja: "WinRust のスタイル", pt: "Estilo WinRust", zh: "WinRust 风格", cs: "Styl WinRustu", es: "Estilo WinRust", de: "WinRust-Stil", fr: "Style WinRust", tr: "WinRust stili", tw: "WinRust 風格", ko: "WinRust 스타일", uk: "Стиль WinRust").into(), || st::style().title().into(), Op::Gallery),
        Row::Switch(t!("Пиксельный пейзаж", "Pixel landscape", ar: "منظر طبيعي بالبكسل", ja: "ドット絵の風景", pt: "Paisagem pixelada", zh: "像素风景", cs: "Pixelová krajina", es: "Paisaje pixelado", de: "Pixellandschaft", fr: "Paysage pixelisé", tr: "Piksel manzarası", tw: "像素風景", ko: "픽셀 풍경", uk: "Піксельний пейзаж").into(), || atmos::current().map(|_| atmos::config().scenery), Op::Appearance(Landscape)),
        Row::Cycle(t!("Прозрачность", "Transparency", ar: "الشفافية", ja: "透明度", pt: "Transparência", zh: "透明度", cs: "Průhlednost", es: "Transparencia", de: "Transparenz", fr: "Transparence", tr: "Saydamlık", tw: "透明度", ko: "투명도", uk: "Прозорість").into(), || percent(atmos::config().transparency), Op::Appearance(Transparency)),
        Row::Cycle(t!("Зернистость", "Glass grain", ar: "تحبب الزجاج", ja: "ガラスの粒状感", pt: "Granulação do vidro", zh: "磨砂颗粒", cs: "Zrnitost skla", es: "Grano del vidrio", de: "Glaskörnung", fr: "Grain du verre", tr: "Cam dokusu", tw: "磨砂顆粒", ko: "유리 입자감", uk: "Зернистість").into(), || percent(atmos::config().grain), Op::Appearance(Grain)),
        Row::Switch(t!("Матовое стекло на панели задач", "Frosted glass on Topbar", ar: "زجاج مطفأ على شريط المهام", ja: "タスクバーのすりガラス", pt: "Vidro fosco na barra de tarefas", zh: "任务栏磨砂玻璃", cs: "Matné sklo na hlavním panelu", es: "Vidrio esmerilado en la barra de tareas", de: "Milchglas auf der Taskleiste", fr: "Verre dépoli sur la barre des tâches", tr: "Görev çubuğunda buzlu cam", tw: "工作列磨砂玻璃", ko: "작업 표시줄 서리 유리", uk: "Мате скло на панелі завдань").into(), || Some(frost::config().topbar), Op::Appearance(BarGlass)),
        Row::Cycle(glass_label(Topbar, t!("Тон скла", "Glass tone", ar: "درجة لون الزجاج", ja: "ガラスの色調", pt: "Tom do vidro", zh: "玻璃色调", cs: "Tón skla", es: "Tono del vidrio", de: "Glasfarbton", fr: "Teinte du verre", tr: "Cam tonu", tw: "玻璃色調", ko: "유리 색조", uk: "Тон скла")).into(), || if surface_enabled(Topbar) { tone(glass(Topbar).light).into() } else { "—".into() }, Op::Appearance(Tone(Topbar))),
        Row::Cycle(glass_label(Topbar, t!("Непрозорість скла", "Glass opacity", ar: "عتامة الزجاج", ja: "ガラスの不透明度", pt: "Opacidade do vidro", zh: "玻璃不透明度", cs: "Neprůhlednost skla", es: "Opacidad del vidrio", de: "Glasdeckkraft", fr: "Opacité du verre", tr: "Cam opaklığı", tw: "玻璃不透明度", ko: "유리 불투명도", uk: "Непрозорість скла")).into(), || if surface_enabled(Topbar) { format!("{} %", glass(Topbar).opacity) } else { "—".into() }, Op::Appearance(Opacity(Topbar))),
        Row::Switch(glass_label(Topbar, t!("Тонувати скло акцентним кольором", "Tint glass with Accent color", ar: "تلوين الزجاج بلون التمييز", ja: "アクセント色でガラスを着色", pt: "Tingir o vidro com a cor de destaque", zh: "使用强调色为玻璃着色", cs: "Tónovat sklo barvou zvýraznění", es: "Teñir el vidrio con el color de énfasis", de: "Glas mit Akzentfarbe tönen", fr: "Teinter le verre avec la couleur d’accentuation", tr: "Camı vurgu rengiyle renklendir", tw: "使用強調色為玻璃著色", ko: "강조 색으로 유리 색조 지정", uk: "Тонувати скло кольором акценту")).into(), || surface_enabled(Topbar).then(|| glass(Topbar).tint), Op::Appearance(Tint(Topbar))),
        Row::Cycle(glass_label(Topbar, t!("Сила тонування скла", "Glass tint strength", ar: "قوة تلوين الزجاج", ja: "ガラスの着色強度", pt: "Intensidade da tonalidade do vidro", zh: "玻璃着色强度", cs: "Síla tónování skla", es: "Intensidad del tinte del vidrio", de: "Glastönungsstärke", fr: "Intensité de teinte du verre", tr: "Cam tonlama gücü", tw: "玻璃著色強度", ko: "유리 색조 강도", uk: "Сила тонування скла")).into(), || if surface_enabled(Topbar) { format!("{} %", glass(Topbar).strength) } else { "—".into() }, Op::Appearance(Strength(Topbar))),
        Row::Switch(t!("Матовое стекло в Rust Explorer", "Frosted glass on Rust Explorer", ar: "زجاج مطفأ في Rust Explorer", ja: "Rust Explorer のすりガラス", pt: "Vidro fosco no Rust Explorer", zh: "Rust Explorer 磨砂玻璃", cs: "Matné sklo v Rust Exploreru", es: "Vidrio esmerilado en Rust Explorer", de: "Milchglas in Rust Explorer", fr: "Verre dépoli dans Rust Explorer", tr: "Rust Explorer'da buzlu cam", tw: "Rust Explorer 磨砂玻璃", ko: "Rust Explorer 서리 유리", uk: "Мате скло в Rust Explorer").into(), || Some(frost::config().explorer), Op::Appearance(ExplorerGlass)),
        Row::Cycle(glass_label(Explorer, t!("Тон скла", "Glass tone", ar: "درجة لون الزجاج", ja: "ガラスの色調", pt: "Tom do vidro", zh: "玻璃色调", cs: "Tón skla", es: "Tono del vidrio", de: "Glasfarbton", fr: "Teinte du verre", tr: "Cam tonu", tw: "玻璃色調", ko: "유리 색조", uk: "Тон скла")).into(), || if surface_enabled(Explorer) { tone(glass(Explorer).light).into() } else { "—".into() }, Op::Appearance(Tone(Explorer))),
        Row::Cycle(glass_label(Explorer, t!("Непрозорість скла", "Glass opacity", ar: "عتامة الزجاج", ja: "ガラスの不透明度", pt: "Opacidade do vidro", zh: "玻璃不透明度", cs: "Neprůhlednost skla", es: "Opacidad del vidrio", de: "Glasdeckkraft", fr: "Opacité du verre", tr: "Cam opaklığı", tw: "玻璃不透明度", ko: "유리 불투명도", uk: "Непрозорість скла")).into(), || if surface_enabled(Explorer) { format!("{} %", glass(Explorer).opacity) } else { "—".into() }, Op::Appearance(Opacity(Explorer))),
        Row::Switch(glass_label(Explorer, t!("Тонувати скло акцентним кольором", "Tint glass with Accent color", ar: "تلوين الزجاج بلون التمييز", ja: "アクセント色でガラスを着色", pt: "Tingir o vidro com a cor de destaque", zh: "使用强调色为玻璃着色", cs: "Tónovat sklo barvou zvýraznění", es: "Teñir el vidrio con el color de énfasis", de: "Glas mit Akzentfarbe tönen", fr: "Teinter le verre avec la couleur d’accentuation", tr: "Camı vurgu rengiyle renklendir", tw: "使用強調色為玻璃著色", ko: "강조 색으로 유리 색조 지정", uk: "Тонувати скло кольором акценту")).into(), || surface_enabled(Explorer).then(|| glass(Explorer).tint), Op::Appearance(Tint(Explorer))),
        Row::Cycle(glass_label(Explorer, t!("Сила тонування скла", "Glass tint strength", ar: "قوة تلوين الزجاج", ja: "ガラスの着色強度", pt: "Intensidade da tonalidade do vidro", zh: "玻璃着色强度", cs: "Síla tónování skla", es: "Intensidad del tinte del vidrio", de: "Glastönungsstärke", fr: "Intensité de teinte du verre", tr: "Cam tonlama gücü", tw: "玻璃著色強度", ko: "유리 색조 강도", uk: "Сила тонування скла")).into(), || if surface_enabled(Explorer) { format!("{} %", glass(Explorer).strength) } else { "—".into() }, Op::Appearance(Strength(Explorer))),
        Row::Cycle(t!("Радіус підсвічування кнопок", "Taskbar item highlight radius", ar: "نصف قطر تمييز عناصر شريط المهام", ja: "タスクバー項目のハイライト半径", pt: "Raio do destaque dos itens da barra de tarefas", zh: "任务栏项目高亮半径", cs: "Poloměr zvýraznění položek hlavního panelu", es: "Radio del resaltado de elementos de la barra de tareas", de: "Radius der Taskleisten-Hervorhebung", fr: "Rayon de surbrillance des éléments de la barre des tâches", tr: "Görev çubuğu öğesi vurgulama yarıçapı", tw: "工作列項目醒目提示半徑", ko: "작업 표시줄 항목 강조 반지름", uk: "Радіус підсвічування елементів панелі завдань").into(), || radius_name(frost::config().radius), Op::Appearance(HoverRadius)),
    ]
}

fn original() -> &'static str {
    t!("Исходная", "Original", ar: "الأصلية", ja: "元の設定", pt: "Original", zh: "原始", cs: "Původní", es: "Original", de: "Original", fr: "Origine", tr: "Özgün", tw: "原始", ko: "원래 설정", uk: "Початкова")
}

fn theme_name() -> String {
    if st::style() != Style::Normal {
        return t!("Нужен стиль «Обычный»", "Requires Normal style", ar: "يتطلب النمط العادي", ja: "通常スタイルが必要です", pt: "Requer o estilo Normal", zh: "需要普通风格", cs: "Vyžaduje normální styl", es: "Requiere estilo Normal", de: "Stil Normal erforderlich", fr: "Style Normal requis", tr: "Normal stil gerekir", tw: "需要一般風格", ko: "일반 스타일 필요", uk: "Потрібен стиль «Звичайний»").into();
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
        match (self, index) {
            (BarGlass, None) => c.topbar = !c.topbar,
            (ExplorerGlass, None) => c.explorer = !c.explorer,
            (Tint(surface), None) if surface_enabled(surface) => set_tint(&mut c, surface),
            (Tone(surface), Some(i @ 0..=1)) if surface_enabled(surface) => set_tone(&mut c, surface, i == 1),
            (Opacity(surface), Some(i)) if surface_enabled(surface) => set_opacity(&mut c, surface, *OPACITY.get(i)?),
            (Strength(surface), Some(i)) if surface_enabled(surface) => set_strength(&mut c, surface, *TINT.get(i)?),
            (HoverRadius, Some(i)) => c.radius = *RADIUS.get(i)?,
            _ => return None,
        }
        Some(c)
    }

    pub(crate) fn apply(self, index: Option<usize>) {
        if matches!(self, BarGlass | ExplorerGlass | Tone(_) | Opacity(_) | Tint(_) | Strength(_) | HoverRadius) {
            if let Some(next) = self.glass_change(frost::config(), index) && frost::save(next).is_err() {
                note(t!("Не удалось сохранить настройки стекла.", "Could not save glass settings.").into());
            }
            return;
        }
        // A style broadcast can arrive while a picker in this window is open.
        if st::style() != Style::Normal {
            note(theme_name());
            return;
        }
        let Some(next) = self.change(atmos::config(), index) else {
            note(t!("Сначала выберите тему WinRust.", "Choose a WinRust theme first.", ar: "اختر سمة WinRust أولاً.", ja: "先に WinRust のテーマを選択してください。", pt: "Escolha um tema do WinRust primeiro.", zh: "请先选择 WinRust 主题。", cs: "Nejprve vyberte motiv WinRustu.", es: "Primero elige un tema de WinRust.", de: "Wählen Sie zuerst ein WinRust-Design.", fr: "Choisissez d’abord un thème WinRust.", tr: "Önce bir WinRust teması seçin.", tw: "請先選取 WinRust 佈景主題。", ko: "먼저 WinRust 테마를 선택하세요.", uk: "Спочатку виберіть тему WinRust.").into());
            return;
        };
        if atmos::set_config(next).is_err() {
            note(t!("Не удалось сохранить оформление WinRust.", "Could not save WinRust appearance settings.", ar: "تعذر حفظ إعدادات مظهر WinRust.", ja: "WinRust の外観を保存できませんでした。", pt: "Não foi possível salvar a aparência do WinRust.", zh: "无法保存 WinRust 外观。", cs: "Nastavení vzhledu WinRustu se nepodařilo uložit.", es: "No se pudo guardar la apariencia de WinRust.", de: "WinRust-Darstellung konnte nicht gespeichert werden.", fr: "Impossible d’enregistrer l’apparence de WinRust.", tr: "WinRust görünümü kaydedilemedi.", tw: "無法儲存 WinRust 外觀。", ko: "WinRust 모양을 저장하지 못했습니다.", uk: "Не вдалося зберегти вигляд WinRust.").into());
        }
    }
}

pub(super) fn colors_locked() -> bool {
    if atmos::current().is_none() { return false; }
    note(t!("Ваши цвета сохранены. Для их изменения выберите тему «Исходная».", "Your colors are preserved. Select Original to edit them.", ar: "ألوانك محفوظة. اختر السمة الأصلية لتعديلها.", ja: "色は保持されています。編集するには元の設定を選んでください。", pt: "Suas cores estão salvas. Selecione Original para editá-las.", zh: "已保留自定义颜色。选择原始主题即可编辑。", cs: "Vaše barvy jsou uložené. Chcete-li je upravit, vyberte motiv Původní.", es: "Se conservan tus colores. Elige Original para editarlos.", de: "Ihre Farben bleiben erhalten. Wählen Sie zum Bearbeiten Original.", fr: "Vos couleurs sont conservées. Sélectionnez Origine pour les modifier.", tr: "Renkleriniz korunuyor. Düzenlemek için Özgün seçin.", tw: "已保留自訂色彩。選取原始佈景主題即可編輯。", ko: "색상은 유지됩니다. 편집하려면 원래 설정을 선택하세요.", uk: "Кольори збережено. Виберіть тему «Початкова», щоб змінити їх.").into());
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
        assert!(!matches!(Tint(Topbar).glass_change(c, None), Some(next) if next.topbar_glass.tint));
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
        for (setting, len) in [(Theme, 5), (Transparency, 36), (Grain, 37)] {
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
