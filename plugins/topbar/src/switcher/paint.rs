//! Switcher chrome uses the same buffered glass surface as hover previews.
//! DWM owns the live images, so animate the tint, not the window opacity.
use super::*;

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
    let Some(w) = SW.with_borrow(|(wins, i)| wins.get(*i).copied()) else { return };
    let mut title = win_title(w);
    if title.trim().is_empty() {
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        title = i18n::proc::exe_name(pid).unwrap_or_default();
    }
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
    if let Some(frame) = preview_material::Frame::new(host, dc, bounds, ps.rcPaint, opt(Opt::PreviewGlass) != 0) {
        let mem = frame.dc();
        let clip = frame.paint();
        let p = pal();
        let t = START.get().map_or(1.0, |start| ease((now_ms().saturating_sub(start) as f32 / FADE_MS as f32).min(1.0)));
        let inner = inset(bounds, 1);
        fill(mem, bounds, mix(p.bg, p.line, 0.55 + 0.45 * t), sc(18));
        fill(mem, inner, p.bg, sc(18));
        crate::paint::atmosphere::paper(mem, inner, sc(18));
        SetBkMode(mem, TRANSPARENT as i32);
        for (k, &tile) in tiles.iter().enumerate() {
            if !thumbs::rects_intersect(tile, clip) { continue; }
            let on = selected == Some(k);
            let pointed = hover == Some(k);
            let base = mix(p.bg, p.text, 0.035 + 0.025 * t);
            let color = if on { mix(base, p.accent, 0.12 + 0.12 * t) }
                else if pointed { mix(base, p.text, 0.08) } else { base };
            let radius = sc(12).min((tile.bottom - tile.top) / 3);
            let edge = if on { mix(base, p.accent, 0.55 + 0.35 * t) } else { mix(color, p.text, 0.07) };
            fill(mem, tile, edge, radius);
            let stroke = if on { sc(2) } else { 1 };
            if tile.bottom - tile.top > 2 * stroke {
                fill(mem, inset(tile, stroke), color, (radius - stroke).max(0));
            }
            frame.opaque(tile, radius);
            let (_, icon) = layout::content(&tile, ids.get(k).is_some_and(Option::is_some));
            thumbs::draw_icon(host, mem, k, icon);
            let x = layout::close(&tile);
            if (on || pointed) && x.right > x.left {
                let hot = pointed && SW_ON_X.get();
                if hot { fill(mem, x, 0x001C_2BC4, sc(5)); }
                thumbs::close_glyph(mem, x, clip, if hot { 0x00FF_FFFF } else { p.text });
            }
        }
        let caption = layout::caption();
        if thumbs::rects_intersect(caption, clip) {
            let font = CreateFontW(-sc(16), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
            let old = SelectObject(mem, font);
            TITLE.with_borrow(|title| thumbs::text_clipped(mem, title, caption, clip, mix(p.bg, p.text, 0.8 + 0.2 * t), DT_CENTER));
            SelectObject(mem, old);
            DeleteObject(font);
        }
        frame.present(dc);
    }
    EndPaint(host, &ps);
}

fn inset(r: RECT, n: i32) -> RECT {
    RECT { left: r.left + n, top: r.top + n, right: r.right - n, bottom: r.bottom - n }
}
