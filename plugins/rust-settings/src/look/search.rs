//! Personalization rows for the search card (`rs-launcher`): minimalist mode, width and position.
//! They write `HKCU\Software\WinRust\Search`, which the card reads each time it opens (`rust-search` `layout.rs`).
use super::*;

const KEY: &str = r"HKCU\Software\WinRust\Search";
const WIDTHS: [u32; 6] = [520, 600, 680, 800, 900, 1000];
const TOPS: [u32; 4] = [10, 20, 30, 50]; // share of the screen height above the card, in percent (50 = centred)
pub(super) const WIDTH_ID: u8 = 11;
pub(super) const TOP_ID: u8 = 12;

fn nearest(list: &[u32], v: u32) -> usize {
    (0..list.len()).min_by_key(|&i| list[i].abs_diff(v)).unwrap_or(0)
}

fn width_index() -> usize {
    nearest(&WIDTHS, winrust_common::reg::get_dword(KEY, "Width").unwrap_or(680))
}

fn top_index() -> usize {
    nearest(&TOPS, winrust_common::reg::get_dword(KEY, "TopPercent").unwrap_or(20))
}

fn top_names() -> Vec<String> {
    vec![
        t!("Выше", "High", ar: "عالٍ", ja: "高め", pt: "Alto", zh: "偏上", es: "Alto", de: "Hoch", fr: "Haut", tr: "Yüksek", tw: "偏上", ko: "높게", uk: "Вище", pl: "Wysoko").into(),
        t!("Сверху (по умолчанию)", "Upper (default)", ar: "علوي (افتراضي)", ja: "上寄り (既定)", pt: "Superior (padrão)", zh: "靠上（默认）", es: "Arriba (predeterminado)", de: "Oben (Standard)", fr: "Haut (par défaut)", tr: "Üst (varsayılan)", tw: "靠上（預設）", ko: "위쪽 (기본)", uk: "Зверху (типово)", pl: "Górna (domyślnie)").into(),
        t!("Ниже", "Lower", ar: "أدنى", ja: "やや下", pt: "Mais baixo", zh: "偏下", es: "Más abajo", de: "Tiefer", fr: "Plus bas", tr: "Daha alt", tw: "偏下", ko: "낮게", uk: "Нижче", pl: "Niżej").into(),
        t!("По центру", "Centered", ar: "في الوسط", ja: "中央", pt: "No centro", zh: "居中", es: "Al centro", de: "Zentriert", fr: "Au centre", tr: "Ortada", tw: "置中", ko: "가운데", uk: "По центру", pl: "Na środku").into(),
    ]
}

fn width_text() -> String {
    format!("{} px", WIDTHS[width_index()])
}

fn top_text() -> String {
    top_names().swap_remove(top_index())
}

pub(crate) fn rows() -> Vec<Row> {
    let compact = t!("Минималистичный поиск", "Minimalist search", ar: "بحث بسيط", ja: "ミニマルな検索", pt: "Pesquisa minimalista", zh: "极简搜索", es: "Búsqueda minimalista", de: "Minimalistische Suche", fr: "Recherche minimaliste", tr: "Minimal arama", tw: "極簡搜尋", ko: "미니멀 검색", uk: "Мінімалістичний пошук", pl: "Minimalistyczne wyszukiwanie");
    let width = t!("Ширина окна поиска", "Search window width", ar: "عرض نافذة البحث", ja: "検索ウィンドウの幅", pt: "Largura da pesquisa", zh: "搜索窗口宽度", es: "Ancho de la búsqueda", de: "Breite des Suchfensters", fr: "Largeur de la recherche", tr: "Arama penceresi genişliği", tw: "搜尋視窗寬度", ko: "검색 창 너비", uk: "Ширина вікна пошуку", pl: "Szerokość okna wyszukiwania");
    let top = t!("Положение окна поиска", "Search window position", ar: "موضع نافذة البحث", ja: "検索ウィンドウの位置", pt: "Posição da pesquisa", zh: "搜索窗口位置", es: "Posición de la búsqueda", de: "Position des Suchfensters", fr: "Position de la recherche", tr: "Arama penceresi konumu", tw: "搜尋視窗位置", ko: "검색 창 위치", uk: "Розташування вікна пошуку", pl: "Położenie okna wyszukiwania");
    vec![
        Row::Toggle { label: compact.into(), key: r"Software\WinRust\Search", name: "Compact", on_when: 1, default: 0 },
        Row::Cycle(width.into(), width_text, Op::Look(WIDTH_ID)),
        Row::Cycle(top.into(), top_text, Op::Look(TOP_ID)),
    ]
}

pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    if id == WIDTH_ID {
        (WIDTHS.iter().map(|w| format!("{w} px")).collect(), Some(width_index()))
    } else {
        (top_names(), Some(top_index()))
    }
}

pub(super) fn choose(id: u8, i: usize) -> bool {
    let (name, list) = if id == WIDTH_ID { ("Width", &WIDTHS[..]) } else { ("TopPercent", &TOPS[..]) };
    list.get(i).is_none_or(|&v| winrust_common::reg::set_dword(KEY, name, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_picks_the_closest_option() {
        assert_eq!(nearest(&WIDTHS, 680), 2);
        assert_eq!(nearest(&WIDTHS, 5000), 5);
        assert_eq!(nearest(&TOPS, 0), 0);
        assert_eq!(nearest(&TOPS, 45), 3);
    }
}
