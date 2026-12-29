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
