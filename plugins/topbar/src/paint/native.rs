use super::*;
use i18n::style::frost::{self, Material};

const KEY: *const u16 = windows_sys::w!("WinRust.BarMaterial");

pub(crate) unsafe fn material(hwnd: HWND) -> Material {
    match GetPropW(hwnd, KEY) as usize {
        1 => Material::Acrylic,
        2 => Material::Blur,
        _ => Material::Solid,
    }
}

// DWM needs a redirected window, not the bar's UpdateLayeredWindow surface.
pub(crate) unsafe fn sync(hwnd: HWND) -> bool {
    let layered = WS_EX_LAYERED as isize;
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let want = !style().glass() && frost::config().topbar;
    let old = material(hwnd);
    if want && ex & layered != 0 { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !layered); }
    if want && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & layered == 0 {
        let next = frost::apply(hwnd, true, false, [-1; 4]);
        if next != Material::Solid {
            let tag = if next == Material::Acrylic { 1usize } else { 2 };
            if SetPropW(hwnd, KEY, tag as _) != 0 {
                InvalidateRect(hwnd, null(), 0);
                return true;
            }
            frost::apply(hwnd, false, false, [0; 4]);
        }
    } else if old != Material::Solid {
        frost::apply(hwnd, false, false, [0; 4]);
    }
    if old != Material::Solid { RemovePropW(hwnd, KEY); }
    if want || old != Material::Solid { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | layered); }
    false
}

fn diameter(short: i32, radius: i32, dock: bool, native: bool, dwm: bool) -> i32 {
    if dock && (native || !dwm) { short }
    else if native { short.min(radius * 2) }
    else { 0 }
}

// DWM can accept the corner hint without clipping a redirected popup's blur.
pub(crate) unsafe fn corners(hwnd: HWND, dock: bool) {
    let square = mac() || style().square();
    let native = material(hwnd) != Material::Solid;
    let preference: i32 = if square { 1 } else if dock || native { 2 } else { 0 };
    let dwm = DwmSetWindowAttribute(hwnd, 33, &preference as *const i32 as _, 4) >= 0;
    let mut r = RECT::default();
    if GetWindowRect(hwnd, &mut r) == 0 { return; }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let d = if square { 0 } else { diameter(w.min(h), sc(8), dock, native, dwm) };
    if d <= 0 {
        SetWindowRgn(hwnd, null_mut(), 1);
    } else {
        let mask = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
        if !mask.is_null() && SetWindowRgn(hwnd, mask, 1) == 0 { DeleteObject(mask); }
    }
}

pub(super) unsafe fn background(dc: HDC, wdc: HDC, cr: RECT, native: bool) {
    if native {
        fill(dc, cr, pal().bg, 0);
    } else {
        BitBlt(dc, 0, 0, cr.right, cr.bottom, super::surface::bg_layer(wdc, cr), 0, 0, SRCCOPY);
    }
}

pub(crate) unsafe fn begin(hwnd: HWND) -> (frost::Paint, u8, bool) {
    let mode = material(hwnd);
    let native = mode != Material::Solid;
    let alpha = if native { mode.background_alpha() } else { bar_alpha() };
    (frost::paint(mode), alpha, native)
}

#[cfg(test)]
mod tests {
    use super::diameter;

    #[test]
    fn native_glass_always_clips_even_when_dwm_accepts_rounding() {
        for dwm in [false, true] {
            assert_eq!(diameter(44, 8, true, true, dwm), 44);
            assert_eq!(diameter(44, 8, false, true, dwm), 16);
            assert_eq!(diameter(44, 8, false, false, dwm), 0);
        }
        assert_eq!(diameter(44, 8, true, false, true), 0);
        assert_eq!(diameter(44, 8, true, false, false), 44);
    }
}
