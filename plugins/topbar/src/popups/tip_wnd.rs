//! Tooltip and volume OSD window procedure.

use super::*;
use super::vol_osd::paint_vol_osd;

pub(crate) unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if TIP_OSD.get().is_some() {
        match msg {
            WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_ERASEBKGND => return 1,
            _ => {}
        }
    }
    if msg == WM_ERASEBKGND {
        return 1; // the paint below covers every pixel: an erase between the fade's frames would flash
    }
    if msg != WM_PAINT {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    if let Some(kind) = TIP_OSD.get() {
        paint_vol_osd(hwnd, wdc, r, kind);
        EndPaint(hwnd, &ps);
        return 0;
    }
    if mac() {
        // a label of glass over the dock (liquid.rs)
        if r.right <= 0 || r.bottom <= 0 {
            EndPaint(hwnd, &ps);
            return 0;
        }
        let (bmp, bits) = mac::dib(wdc, r.right, r.bottom);
        let dc = CreateCompatibleDC(wdc);
        if dc.is_null() || bmp.is_null() || bits.is_null() {
            if !bmp.is_null() { DeleteObject(bmp); }
            if !dc.is_null() { DeleteDC(dc); }
            EndPaint(hwnd, &ps);
            return 0;
        }
        let old = SelectObject(dc, bmp);
        liquid::base(hwnd, bits, r.right, r.bottom, sc(9), liquid::Mat::Label, false);
        let f = tip_font();
        let of = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        let tr = RECT { left: sc(8), top: sc(5), right: r.right - sc(8), bottom: r.bottom - sc(5) };
        TIP.with_borrow(|s| winrust_common::dwrite::draw_text(dc, s, tr, pal().text, DT_CENTER | DT_NOPREFIX | DT_WORDBREAK));
        SelectObject(dc, of);
        DeleteObject(f);
        liquid::present(hwnd, dc, bits, r.right, r.bottom);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
        return 0;
    }
    // the paint lands on a memory picture and goes to the screen as one Blt, so the text never flickers
    let (bmp, _) = mac::dib(wdc, r.right, r.bottom);
    let mdc = CreateCompatibleDC(wdc);
    let old = SelectObject(mdc, bmp);
    fill(mdc, r, pal().line, sc(8));
    fill(mdc, RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 }, pal().bg, sc(8));
    let f = tip_font();
    let of = SelectObject(mdc, f);
    SetBkMode(mdc, TRANSPARENT as i32);
    let tr = RECT { left: sc(8), top: sc(5), right: r.right - sc(8), bottom: r.bottom - sc(5) };
    TIP.with_borrow(|s| winrust_common::dwrite::draw_text(mdc, s, tr, pal().text, DT_LEFT | DT_NOPREFIX | DT_WORDBREAK));
    SelectObject(mdc, of);
    DeleteObject(f);
    BitBlt(wdc, 0, 0, r.right, r.bottom, mdc, 0, 0, SRCCOPY);
    SelectObject(mdc, old);
    DeleteObject(bmp);
    DeleteDC(mdc);
    EndPaint(hwnd, &ps);
    0
}


/// The pointer is over the tip window.
pub(crate) fn pointer_on_tip() -> bool {
    let tw = TIPWND.get();
    if tw.is_null() || unsafe { IsWindowVisible(tw) == 0 } {
        return false;
    }
    unsafe {
        let (mut pt, mut tr): (POINT, RECT) = (zeroed(), zeroed());
        GetCursorPos(&mut pt);
        GetWindowRect(tw, &mut tr);
        pt.x >= tr.left && pt.x < tr.right && pt.y >= tr.top && pt.y < tr.bottom
    }
}

/// The tip repaints (its text changed while it is up).
pub(crate) fn repaint_tip() {
    unsafe { InvalidateRect(TIPWND.get(), null(), 0) }; // no erase: the paint covers every pixel itself
}

/// Says `msg` above the bar for a moment.
pub(crate) unsafe fn say(bar: HWND, msg: String) {
    KillTimer(bar, 2);
    if show_tip(msg, crate::barmon::left() + crate::barmon::width() / 2) {
        SetTimer(bar, 6, 2500, None); // timer 6 hides the tip
    }
}
