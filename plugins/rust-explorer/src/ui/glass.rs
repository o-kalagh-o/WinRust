use super::*;
use winrust_common::style::frost::{self, Material};

thread_local! {
    static MATERIAL: Cell<Material> = const { Cell::new(Material::Solid) };
    static OWNER: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static SURFACE: RefCell<Surface> = const { RefCell::new(Surface::new()) };
}

// A left DWM margin also crosses the caption, toolbar and status strip.
// Extend once over the whole window and use the stable drag material even at rest.
pub(crate) unsafe fn sync(h: HWND) {
    let enabled = frost::config().explorer;
    if enabled || MATERIAL.get() != Material::Solid {
        let mode = frost::apply(h, enabled, true, [-1; 4]);
        OWNER.set(if mode == Material::Solid { ptr::null_mut() } else { h });
        MATERIAL.set(mode);
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

pub(crate) fn material() -> Material { MATERIAL.get() }

pub(crate) unsafe fn for_window(h: HWND) -> Material {
    let root = OWNER.get();
    if !root.is_null() && GetAncestor(h, GA_ROOT) == root { material() } else { Material::Solid }
}

pub(crate) unsafe fn begin(dc: HDC, r: RECT, mode: Material) -> frost::Paint {
    let scope = frost::paint_for(mode, frost::Surface::Explorer);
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

pub(crate) unsafe fn show(wdc: HDC, dc: HDC, r: RECT, mode: Material) {
    let mut clipped = RECT::default();
    let r = if GetClipBox(wdc, &mut clipped) == 0 { r } else {
        rc(r.left.max(clipped.left), r.top.max(clipped.top), r.right.min(clipped.right), r.bottom.min(clipped.bottom))
    };
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 { return; }
    let drawn = mode != Material::Solid && SURFACE.with_borrow_mut(|s| {
        if !s.reserve(wdc, w, h) || BitBlt(s.dc, 0, 0, w, h, dc, r.left, r.top, SRCCOPY) == 0 { return false; }
        GdiFlush();
        let stride = s.width as usize;
        let pixels = std::slice::from_raw_parts_mut(s.bits, stride * h as usize);
        let (bg, alpha) = (pal().bg, mode.background_alpha_for(frost::Surface::Explorer));
        for row in pixels.chunks_exact_mut(stride) { composite(&mut row[..w as usize], bg, alpha); }
        BitBlt(wdc, r.left, r.top, w, h, s.dc, 0, 0, SRCCOPY) != 0
    });
    if !drawn { BitBlt(wdc, r.left, r.top, w, h, dc, r.left, r.top, SRCCOPY); }
}

// The list owns its scrolling and hit testing. Print the dirty rows into the same
// alpha pass as the toolbar, excluding native child windows with their own paint.
pub(super) unsafe fn paint_list(list: HWND) -> bool {
    let mode = for_window(list);
    if mode == Material::Solid || overlays::in_layout(list) { return false; }
    thread_local! { static LIST: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() }; }
    let mut bounds = RECT::default();
    GetClientRect(list, &mut bounds);
    if bounds.right <= 0 || bounds.bottom <= 0 { return false; }
    let screen = GetDC(list);
    if screen.is_null() { return false; }
    let dc = LIST.with(|b| b.get(screen, bounds.right, bounds.bottom));
    ReleaseDC(list, screen);
    if dc.is_null() { return false; }
    let mut ps = PAINTSTRUCT::default();
    let wdc = BeginPaint(list, &mut ps);
    let r = ps.rcPaint;
    if r.right > r.left && r.bottom > r.top {
        let saved = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        let _tone = begin(dc, r, mode);
        DefSubclassProc(list, WM_PRINTCLIENT, dc as usize, (PRF_CLIENT | PRF_ERASEBKGND) as isize);
        RestoreDC(dc, saved);
        for msg in [LVM_GETHEADER, LVM_GETEDITCONTROL] {
            let child = SendMessageW(list, msg, 0, 0) as HWND;
            let mut rect = RECT::default();
            if !child.is_null() && IsWindowVisible(child) != 0 && GetWindowRect(child, &mut rect) != 0 {
                MapWindowPoints(ptr::null_mut(), list, &mut rect as *mut RECT as *mut POINT, 2);
                ExcludeClipRect(wdc, rect.left, rect.top, rect.right, rect.bottom);
            }
        }
        show(wdc, dc, r, mode);
    }
    EndPaint(list, &ps);
    true
}

// Native EDIT paints its own caret and selection. Restore alpha without touching RGB.
pub(crate) unsafe fn opaque_edit(h: HWND) {
    if for_window(h) == Material::Solid { return; }
    let mut r = RECT::default();
    if GetClientRect(h, &mut r) == 0 || r.right <= 0 || r.bottom <= 0 { return; }
    let dc = GetDC(h);
    if dc.is_null() { return; }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = 1;
    info.bmiHeader.biHeight = 1;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mask = 0xff00_0000u32;
    StretchDIBits(dc, 0, 0, r.right, r.bottom, 0, 0, 1, 1, &mask as *const u32 as _, &info, DIB_RGB_COLORS, SRCPAINT);
    ReleaseDC(h, dc);
}

#[cfg(test)]
mod tests {
    use super::composite;

    #[test]
    fn only_the_background_fades() {
        let mut row = [0x123456, 0, 0xffffff, 0x80402010];
        composite(&mut row, 0x563412, 0);
        assert_eq!(row, [0, 0xff000000, 0xffffffff, 0xff402010]);
        let mut glass = [0xff123456, 0x123456, 0x00010203];
        composite(&mut glass, 0x563412, 128);
        assert_eq!(glass, [0x80091a2b, 0x80091a2b, 0xff010203]);
        let mut blur = [0x804020];
        composite(&mut blur, 0x204080, 128);
        assert_eq!(blur, [0x80402010]);
    }
}
