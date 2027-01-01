//! Switcher chrome uses the same buffered glass surface as hover previews.
//! DWM owns the live images, so animate the tint, not the window opacity.
use super::*;
use layout::scale;
use styles::Style;

pub(super) const FADE_TIMER: usize = 11;
const FADE_MS: u64 = 90;
thread_local! {
    static START: Cell<Option<u64>> = const { Cell::new(None) };
    static TITLE: RefCell<String> = const { RefCell::new(String::new()) };
}

pub(super) unsafe fn start(sw: HWND) {
    let style = GetClassLongW(sw, GCL_STYLE);
    if style & CS_DROPSHADOW == 0 { SetClassLongW(sw, GCL_STYLE, (style | CS_DROPSHADOW) as i32); }
    if winrust_common::motion::enabled() && SetTimer(sw, FADE_TIMER, 16, None) != 0 {
        START.set(Some(now_ms()));
    }
}

pub(super) unsafe fn stop(sw: HWND) {
    KillTimer(sw, FADE_TIMER);
    START.set(None);
    TITLE.take();
}

pub(super) unsafe fn tick(sw: HWND) {
    let Some(start) = START.get() else { return };
    if now_ms().saturating_sub(start) >= FADE_MS {
        START.set(None);
        KillTimer(sw, FADE_TIMER);
    }
    InvalidateRect(sw, null(), 0);
}

pub(crate) unsafe fn caption_changed(sw: HWND) {
    if layout::style() != Style::Mac { return; }
    let Some(w) = SW.with_borrow(|(wins, i)| wins.get(*i).copied()) else { return };
    let title = load::title(w);
    if SW.with_borrow(|(wins, i)| wins.get(*i) == Some(&w)) {
        TITLE.set(title);
        InvalidateRect(sw, &layout::caption(), 0);
    }
}

pub(crate) unsafe fn grid(
    host: HWND, tiles: &[RECT], ids: &[Option<thumbs::Thumbnail>], selected: Option<usize>, hover: Option<usize>,
) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(host, &mut ps);
    let mut bounds: RECT = zeroed();
    GetClientRect(host, &mut bounds);
    let style = layout::style();
    let glass = matches!(style, Style::Mac | Style::Windows11) || opt(Opt::PreviewGlass) != 0;
    let frame = preview_material::Frame::new(host, dc, bounds, ps.rcPaint, glass);
    let mem = frame.as_ref().map_or(dc, |surface| surface.dc());
    let clip = frame.as_ref().map_or(ps.rcPaint, |surface| surface.paint());
    let theme = pal();
    let progress = START.get().map_or(1.0, |start| ease((now_ms().saturating_sub(start) as f32 / FADE_MS as f32).min(1.0)));
    let dark = mix(0x001C_1919, theme.bg, 0.08);
    let text = mix(theme.text, 0x00FF_FFFF, 0.78);
    let radius = scale(18);
    fill(mem, bounds, mix(dark, theme.line, 0.25 + 0.15 * progress), radius);
    if bounds.right > 2 && bounds.bottom > 2 { fill(mem, inset(bounds, 1), dark, radius); }
    if let Some(surface) = &frame && !glass { surface.opaque(bounds, radius); }
    SetBkMode(mem, TRANSPARENT as i32);
    let font_height = scale(if style == Style::Mac { 16 } else { 14 });
    let font = CreateFontW(-font_height, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let old = SelectObject(mem, font);
    for (slot, &tile) in tiles.iter().enumerate() {
        if !thumbs::rects_intersect(tile, clip) { continue; }
        let Some(item) = layout::item(slot) else { continue };
        let on = selected == Some(slot);
        let pointed = hover == Some(slot);
        let side = (tile.bottom - tile.top).min(tile.right - tile.left);
        let radius = scale(12).min(side / 3);
        if on || pointed || style == Style::Windows11 {
            let base = mix(dark, text, 0.055);
            let color = if on { mix(base, theme.accent, 0.18 + 0.18 * progress) }
                else if pointed { mix(base, text, 0.1) } else { base };
            let edge = if on { mix(base, theme.accent, 0.55 + 0.35 * progress) } else { color };
            fill(mem, tile, edge, radius);
            let stroke = scale(2);
            if on && side > 2 * stroke { fill(mem, inset(tile, stroke), color, (radius - stroke).max(0)); }
        }
        if let Some(surface) = &frame { surface.opaque(tile, radius); }
        if style == Style::Windows11 {
            if item.icon.right > item.icon.left { thumbs::draw_icon(host, mem, slot, item.icon); }
            if ids.get(slot).is_none_or(Option::is_none) {
                let fallback = styles::centered(item.preview, scale(64));
                if fallback.right > fallback.left { thumbs::draw_icon(host, mem, slot, fallback); }
            }
        }
        load::draw(slot, mem, item.icon, |title| {
            if item.label.right > item.label.left {
                let align = if style == Style::Gnome { DT_CENTER } else { DT_LEFT };
                thumbs::text_clipped(mem, title, item.label, clip, text, align);
            }
        });
        if on || pointed {
            let hot = pointed && SW_ON_X.get();
            if hot { fill(mem, item.close, 0x001C_2BC4, scale(5)); }
            thumbs::close_glyph(mem, item.close, clip, if hot { 0x00FF_FFFF } else { text });
        }
    }
    let caption = layout::caption();
    if style == Style::Mac && thumbs::rects_intersect(caption, clip) {
        TITLE.with_borrow(|title| thumbs::text_clipped(mem, title, caption, clip, mix(dark, text, 0.8 + 0.2 * progress), DT_CENTER));
    }
    SelectObject(mem, old);
    DeleteObject(font);
    if let Some(surface) = frame { surface.present(dc); }
    EndPaint(host, &ps);
}

fn inset(r: RECT, n: i32) -> RECT {
    RECT { left: r.left + n, top: r.top + n, right: r.right - n, bottom: r.bottom - n }
}
