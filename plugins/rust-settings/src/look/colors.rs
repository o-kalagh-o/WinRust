//! Hide unavailable custom colours without touching saved overrides. Keep the
//! page's row model in sync with hit testing, scrolling and sidebar search.
use super::*;

fn heading() -> &'static str {
    t!("Свои цвета", "Your colors", ar: "ألوانك", ja: "カスタム カラー", pt: "Suas cores", zh: "自定义颜色", cs: "Vlastní barvy", es: "Tus colores", de: "Eigene Farben", fr: "Vos couleurs", tr: "Renkleriniz", tw: "自訂色彩", ko: "사용자 색상", uk: "Власні кольори")
}

pub(crate) fn original_hint() -> &'static str {
    t!("Тема → Исходная", "Theme → Original", ar: "السمة ← الأصلية", ja: "テーマ → 元の設定", pt: "Tema → Original", zh: "主题 → 原始", cs: "Motiv → Původní", es: "Tema → Original", de: "Design → Original", fr: "Thème → Origine", tr: "Tema → Özgün", tw: "佈景主題 → 原始", ko: "테마 → 원래 설정", uk: "Тема → Початкова")
}

fn controls(locked: bool) -> Vec<Row> {
    if locked {
        let label = t!("Изменить цвета", "Edit colors", ar: "تعديل الألوان", ja: "色を編集", pt: "Editar cores", zh: "编辑颜色", cs: "Upravit barvy", es: "Editar colores", de: "Farben ändern", fr: "Modifier les couleurs", tr: "Renkleri düzenle", tw: "編輯色彩", ko: "색상 편집", uk: "Змінити кольори");
        let hint = original_hint();
        return vec![Row::Info(label.into(), hint.into())];
    }
    vec![Row::Swatches(0), Row::Swatches(1), wallpaper_accent_row(), Row::Item(t!("Вернуть цвета темы", "Back to the theme's colors", ar: "العودة إلى ألوان السمة", ja: "テーマの色に戻す", pt: "Voltar às cores do tema", zh: "恢复主题颜色", cs: "Obnovit barvy motivu", es: "Volver a los colores del tema", de: "Zurück zu den Farben des Designs", fr: "Rétablir les couleurs du thème", tr: "Temanın renklerine dön", tw: "還原為佈景主題色彩", ko: "테마 색상으로 되돌리기", uk: "Повернути кольори теми").into(), String::new(), Cmd::ResetColors)]
}

/// The wallpaper-accent switch, under the swatches it overrides: on, the accent follows the wallpaper.
fn wallpaper_accent_row() -> Row {
    Row::Hint(
        Box::new(Row::Switch(
            t!("Акцентный цвет из обоев", "Accent color from wallpaper", ar: "لون التمييز من الخلفية", ja: "壁紙からアクセント カラー", pt: "Cor de destaque do papel de parede", zh: "从壁纸获取强调色", es: "Color de énfasis del fondo de pantalla", de: "Akzentfarbe aus dem Hintergrundbild", fr: "Couleur d’accentuation du fond d’écran", tr: "Duvar kâğıdından vurgu rengi", tw: "從桌布取得輔色", ko: "배경 화면에서 강조 색상", uk: "Колір акценту зі шпалер", pl: "Kolor akcentu z tapety").into(),
            || Some(st::wallpaper_accent::enabled()),
            Op::WallpaperAccent,
        )),
        t!("Акцентный цвет сам подстраивается под обои рабочего стола", "The accent color follows the desktop wallpaper by itself", ar: "يتبع لون التمييز خلفية سطح المكتب تلقائيًا", ja: "アクセント カラーがデスクトップの壁紙に自動で合わせます", pt: "A cor de destaque segue o papel de parede automaticamente", zh: "强调色会自动跟随桌面壁纸", es: "El color de énfasis sigue el fondo de pantalla automáticamente", de: "Die Akzentfarbe folgt dem Desktophintergrund automatisch", fr: "La couleur d’accentuation suit le fond d’écran automatiquement", tr: "Vurgu rengi masaüstü duvar kâğıdını otomatik izler", tw: "輔色會自動跟隨桌面桌布", ko: "강조 색상이 바탕 화면 배경을 자동으로 따릅니다", uk: "Колір акценту сам підлаштовується під шпалери", pl: "Kolor akcentu sam dopasowuje się do tapety").into(),
    )
}

pub(crate) fn rows() -> Vec<Row> {
    let mut rows = vec![Row::Header(heading().into())];
    rows.extend(controls(st::atmos::current().is_some()));
    rows
}

// Splice just this section. The gallery and the other controls retain their state.
fn update(rows: &mut Vec<Row>, locked: bool) -> bool {
    let Some(i) = rows.iter().position(|r| matches!(r, Row::Header(s) if s == heading())) else { return false };
    let start = i + 1;
    let count = match &rows[start..] {
        [Row::Swatches(0), Row::Swatches(1), Row::Hint(..), Row::Item(_, _, Cmd::ResetColors), ..] if locked => 4,
        [Row::Info(..), ..] if !locked => 1,
        _ => return false,
    };
    rows.splice(start..start + count, controls(locked));
    true
}

pub(crate) fn sync() -> bool {
    let locked = st::atmos::current().is_some();
    APP.with_borrow_mut(|a| {
        let Some(i) = a.pages.iter_mut().position(|p| update(&mut p.rows, locked)) else { return false };
        a.nav_hover = None;
        if a.home || i != a.page { return false; }
        // Positions of search hits and open lists below the controls have changed.
        (a.hover, a.keyed, a.pick, a.found, a.armed) = (None, None, None, None, None);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_controls_follow_the_preset_without_collapsing_the_gallery() {
        let mut page = appearance_rows();
        set_gallery(&mut page, Some(true));
        page.push(Row::Header(heading().into()));
        page.extend(controls(false));
        page.extend(personal_rows());
        let n = page.len();
        assert!(update(&mut page, true));
        assert!(!update(&mut page, true));
        assert_eq!(page.len(), n - 3);
        assert!(!page.iter().any(|r| matches!(r, Row::Swatches(_) | Row::Item(_, _, Cmd::ResetColors))));
        assert!(!page.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::WallpaperAccent)))));
        assert!(page.iter().any(|r| matches!(r, Row::Info(..))));
        assert!(update(&mut page, false));
        assert!(!update(&mut page, false));
        assert_eq!(page.len(), n);
        assert_eq!(page.iter().filter(|r| matches!(r, Row::Swatches(_))).count(), 2);
        assert!(page.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::WallpaperAccent)))));
        assert_eq!(page.iter().filter(|r| matches!(r, Row::Styles(_))).count(), GALLERY_SLOTS as usize);
        assert!(page.iter().any(|r| matches!(r, Row::Cycle(_, _, Op::Look(7)))));
    }
}
