use super::*;
use winrust_common::style::frost::{self, Material};

thread_local! {
    static MATERIAL: Cell<Material> = const { Cell::new(Material::Solid) };
    static MOVING: Cell<bool> = const { Cell::new(false) };
    static EDITING: Cell<bool> = const { Cell::new(false) };
    static MARGINS: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    static SURFACE: RefCell<Surface> = const { RefCell::new(Surface::new()) };
}

fn margins(nav: i32, top: i32) -> [i32; 4] {
    let (left, top) = if EDITING.get() { (0, 0) } else { (nav.max(0), top) };
    [left, 0, top, sc(STATUS_H)]
}

pub(crate) unsafe fn sync(h: HWND) {
    let mut cr = RECT::default();
    GetClientRect(h, &mut cr);
    let edges = margins(NAV_LAST_NW.get(), chrome_height(cr.right));
    MARGINS.set(edges);
    let enabled = frost::config().explorer;
    if enabled || MATERIAL.get() != Material::Solid {
        MATERIAL.set(frost::apply(h, enabled, MOVING.get(), edges));
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

pub(crate) unsafe fn moving(h: HWND, on: bool) {
    MOVING.set(on);
    sync(h);
}

pub(super) unsafe fn layout(nav: HWND, width: i32, top: i32) {
    if MATERIAL.get() == Material::Solid || nav.is_null() { return; }
    let edges = margins(width, top);
    if MARGINS.replace(edges) != edges {
        frost::extend(GetParent(nav), edges);
    }
}

pub(super) unsafe fn editing(chrome: HWND, on: bool) {
    EDITING.set(on);
    if MATERIAL.get() != Material::Solid {
        let mut cr = RECT::default();
        GetClientRect(chrome, &mut cr);
        let nav = NAVWND.get() as HWND;
        layout(nav, NAV_LAST_NW.get(), cr.bottom);
        if !nav.is_null() { InvalidateRect(nav, ptr::null(), 0); }
    }
}

pub(super) fn material(chrome: bool) -> Material {
    if chrome && EDITING.get() { Material::Solid } else { MATERIAL.get() }
}

pub(super) unsafe fn begin(dc: HDC, r: RECT, mode: Material) -> frost::Paint {
    let scope = frost::paint(mode);
    fill_rect_solid(dc, &r, pal().bg);
    if mode == Material::Solid { winrust_common::style::backdrop(dc, r, sc(100) as f32 / 100.0); }
    scope
}

// GDI clears the high byte even for opaque text. Only untouched background becomes transparent.
fn composite(pixels: &mut [u32], bg: u32, alpha: u8) {
    let [r, g, b, _] = bg.to_le_bytes();
    let key = u32::from_le_bytes([b, g, r, 0]);
    let scale = |v: u8| (u32::from(v) * u32::from(alpha) / 255) as u8;
    let clear = u32::from_le_bytes([scale(b), scale(g), scale(r), alpha]);
    for p in pixels {
        *p = if *p & 0x00ff_ffff == key { clear } else { *p | 0xff00_0000 };
    }
}

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Surface {
    const fn new() -> Self {
        Self { dc: ptr::null_mut(), bmp: ptr::null_mut(), bits: ptr::null_mut(), width: 0, height: 0 }
    }

    unsafe fn reserve(&mut self, wdc: HDC, w: i32, h: i32) -> bool {
        if w <= self.width && h <= self.height { return true; }
        if self.dc.is_null() { self.dc = CreateCompatibleDC(wdc); }
        if self.dc.is_null() { return false; }
        let (width, height) = (w.max(self.width), h.max(self.height));
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = ptr::null_mut();
        let bmp = CreateDIBSection(wdc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if bmp.is_null() { return false; }
        if SelectObject(self.dc, bmp).is_null() { DeleteObject(bmp); return false; }
        if !self.bmp.is_null() { DeleteObject(self.bmp); }
        (self.bmp, self.bits, self.width, self.height) = (bmp, bits.cast(), width, height);
        true
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_null() { DeleteDC(self.dc); }
            if !self.bmp.is_null() { DeleteObject(self.bmp); }
        }
    }
}

pub(super) unsafe fn show(wdc: HDC, dc: HDC, r: RECT, mode: Material) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 { return; }
    let drawn = mode != Material::Solid && SURFACE.with_borrow_mut(|s| {
        if !s.reserve(wdc, w, h) || BitBlt(s.dc, 0, 0, w, h, dc, r.left, r.top, SRCCOPY) == 0 { return false; }
        GdiFlush();
        let stride = s.width as usize;
        let pixels = std::slice::from_raw_parts_mut(s.bits, stride * h as usize);
        let (bg, alpha) = (pal().bg, mode.background_alpha());
        for row in pixels.chunks_exact_mut(stride) { composite(&mut row[..w as usize], bg, alpha); }
        BitBlt(wdc, r.left, r.top, w, h, s.dc, 0, 0, SRCCOPY) != 0
    });
    if !drawn { BitBlt(wdc, r.left, r.top, w, h, dc, r.left, r.top, SRCCOPY); }
}

#[cfg(test)]
mod tests {
    use super::composite;

    #[test]
    fn only_the_background_fades() {
        let mut row = [0x123456, 0, 0xffffff, 0x80402010];
        composite(&mut row, 0x563412, 0);
        assert_eq!(row, [0, 0xff000000, 0xffffffff, 0xff402010]);
        let mut blur = [0x804020];
        composite(&mut blur, 0x204080, 128);
        assert_eq!(blur, [0x80402010]);
    }
}
