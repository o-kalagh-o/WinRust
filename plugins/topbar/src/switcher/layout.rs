use super::*;
use styles::{Item, Style, View};

thread_local! {
    static STYLE: Cell<Style> = const { Cell::new(Style::Mac) };
    static VIEW: Cell<View> = const { Cell::new(View { first: 0, columns: 0, rows: 0 }) };
    static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
    static CAPTION: Cell<RECT> = const { Cell::new(styles::EMPTY) };
    static DPI: Cell<i32> = const { Cell::new(96) };
}

#[link(name = "shcore")]
unsafe extern "system" {
    fn GetDpiForMonitor(monitor: HMONITOR, kind: i32, horizontal: *mut u32, vertical: *mut u32) -> i32;
}

pub(crate) fn alt_tab_style() -> Style { Style::decode(opt(Opt::AltTabStyle)) }
pub(super) fn style() -> Style { STYLE.get() }
pub(super) fn view() -> View { VIEW.get() }
pub(super) fn caption() -> RECT { CAPTION.get() }
pub(super) fn scale(px: i32) -> i32 { (px * DPI.get() + 48) / 96 }
pub(super) fn item(slot: usize) -> Option<Item> { ITEMS.with_borrow(|items| items.get(slot).copied()) }

pub(super) fn begin() {
    STYLE.set(alt_tab_style());
    VIEW.set(View::default());
}

pub(super) fn close_at(index: usize, x: i32, y: i32) -> bool {
    let Some(card) = index.checked_sub(view().first).and_then(item) else { return false };
    let hit = card.close;
    x >= hit.left && x < hit.right && y >= hit.top && y < hit.bottom
}

pub(super) unsafe fn paint_visible(host: HWND) {
    SW.with_borrow(|(wins, selected)| SW_CARDS.with_borrow(|(rects, ids)| {
        let range = view().range(wins.len().min(rects.len()));
        let slot = |index| range.contains(&index).then(|| index - range.start);
        let selected = slot(*selected);
        let hover = SW_HOVER.get().and_then(slot);
        if style() == Style::Windows11 && !range.is_empty() {
            thumbs::paint(host, &wins[range.clone()], &rects[range], ids, selected, hover);
        } else {
            paint::grid(host, &rects[range], ids, selected, hover);
        }
    }));
}

unsafe fn release_cards(sw: HWND) {
    load::stop();
    SW_CARDS.with_borrow_mut(|(rects, ids)| {
        if !ids.is_empty() { thumbs::unregister(sw, ids); }
        rects.clear();
    });
}

pub(super) unsafe fn clear(sw: HWND) {
    release_cards(sw);
    load::clear();
    ITEMS.take();
    VIEW.set(View::default());
    CAPTION.set(styles::EMPTY);
}

pub(crate) unsafe fn sw_layout(sw: HWND) {
    let (count, selected) = SW.with_borrow(|(wins, selected)| (wins.len(), *selected));
    if count == 0 { return; }
    release_cards(sw);
    SW_HOVER.set(None);
    SW_ON_X.set(false);
    SW_PT.set(Some(cursor()));
    let mon = SW_MON.get();
    let (width, height) = (mon.right - mon.left, mon.bottom - mon.top);
    let center = POINT { x: mon.left + width / 2, y: mon.top + height / 2 };
    let monitor = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
    let (mut horizontal, mut vertical) = (0, 0);
    let ok = GetDpiForMonitor(monitor, 0, &mut horizontal, &mut vertical) == 0;
    DPI.set(if ok && horizontal > 0 { horizontal as i32 } else { sc(96) });
    let previews = style() == Style::Windows11;
    let panel = styles::panel(style(), count, selected, view().first, width * 9 / 10, height * 9 / 10,
        previews && opt(Opt::BigAltTab) != 0, scale);
    let left = mon.left + (width - panel.width) / 2;
    let top = mon.top + (height - panel.height) / 2;
    let mut rects = vec![styles::EMPTY; count];
    for (index, card) in panel.view.range(count).zip(&panel.items) { rects[index] = card.tile; }
    let ids = if previews { (0..panel.items.len()).map(|_| None).collect() } else { Vec::new() };
    VIEW.set(panel.view);
    CAPTION.set(panel.caption);
    ITEMS.set(panel.items);
    SW_CARDS.set((rects, ids));
    let radius = rr(18).min(panel.width).min(panel.height);
    SetWindowRgn(sw, CreateRoundRectRgn(0, 0, panel.width + 1, panel.height + 1, radius, radius), 1);
    SetWindowPos(sw, HWND_TOPMOST, left, top, panel.width, panel.height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let (x, y) = cursor();
    let under = SW_CARDS.with_borrow(|(rects, _)| thumbs::card_at(rects, x - left, y - top));
    switcher_hover::reset(sw, under);
    paint::caption_changed(sw);
    load::start(sw);
}
