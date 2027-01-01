//! topbar: fills the Alt+Tab grid. Icons and previews come one card per message: a slow one (a busy window, a Store icon
//! not loaded yet) then holds up neither the next Tab nor the release of Alt, which used to wait for every card.

use super::*;
use std::collections::HashMap;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;
use styles::Style;

pub(super) const SW_LOAD: u32 = WM_APP + 54; // fill card wp of the layout lp

thread_local! {
    static SW_ERA: Cell<(isize, u64)> = const { Cell::new((0, 0)) }; // number of the layout being filled, and since when
    static ASSETS: RefCell<HashMap<HWND, Asset>> = RefCell::new(HashMap::new());
}

struct Asset {
    title: String,
    icon: HICON,
}

impl Drop for Asset {
    fn drop(&mut self) {
        if !self.icon.is_null() { unsafe { wm::DestroyIcon(self.icon); } }
    }
}

pub(super) fn clear() { ASSETS.with_borrow_mut(HashMap::clear); }
pub(super) fn forget(window: HWND) { ASSETS.with_borrow_mut(|assets| assets.remove(&window)); }

pub(super) unsafe fn title(window: HWND) -> String {
    let text = win_title(window);
    if !text.trim().is_empty() { return text; }
    let mut pid = 0;
    GetWindowThreadProcessId(window, &mut pid);
    i18n::proc::exe_name(pid).unwrap_or_default()
}

unsafe fn copy_icon(window: HWND) -> HICON {
    let cached = BTNS.with_borrow(|buttons| {
        let button = buttons.iter().find(|button| button.wins.contains(&window))?;
        let pinned = button.pin.and_then(|index| PINS.with_borrow(|pins| pins.get(index).map(|pin| pin.icon)));
        Some(pinned.filter(|icon| !icon.is_null()).unwrap_or(button.icon))
    });
    if let Some(icon) = cached.filter(|icon| !icon.is_null()) { return wm::CopyIcon(icon); }
    let mut handle = 0;
    wm::SendMessageTimeoutW(window, wm::WM_GETICON, wm::ICON_BIG as usize, 0,
        wm::SMTO_ABORTIFHUNG | wm::SMTO_BLOCK, 20, &mut handle);
    if handle == 0 { handle = wm::GetClassLongPtrW(window, wm::GCLP_HICON); }
    if handle == 0 { null_mut() } else { wm::CopyIcon(handle as HICON) }
}

pub(super) unsafe fn draw(slot: usize, dc: HDC, area: RECT, label: impl FnOnce(&str)) {
    let Some(window) = SW.with_borrow(|(wins, _)| wins.get(layout::view().first + slot).copied()) else { return };
    ASSETS.with_borrow(|assets| {
        let Some(asset) = assets.get(&window) else { return };
        if layout::style() != Style::Windows11 && area.right > area.left {
            let icon = if asset.icon.is_null() { wm::LoadIconW(null_mut(), wm::IDI_APPLICATION) } else { asset.icon };
            wm::DrawIconEx(dc, area.left, area.top, icon, area.right - area.left, area.bottom - area.top, 0, null_mut(), wm::DI_NORMAL);
        }
        label(&asset.title);
    });
}

/// The cards were laid out anew: fill them from the first.
pub(super) unsafe fn start(sw: HWND) {
    if SW.with_borrow(|(wins, _)| wins.is_empty()) { return; }
    let era = SW_ERA.get().0 + 1;
    SW_ERA.set((era, now_ms()));
    queue(sw, 0, era);
}

/// The grid closed: what is still on its way belongs to no card.
pub(super) fn stop() { SW_ERA.set((SW_ERA.get().0 + 1, 0)); }

unsafe fn queue(sw: HWND, from: usize, era: isize) {
    if SW_ERA.get().0 != era { return; }
    let preview = layout::style() == Style::Windows11;
    let next = SW.with_borrow(|(wins, _)| {
        let range = layout::view().range(wins.len());
        ASSETS.with_borrow(|assets| (from..range.len()).find(|&slot| preview || !assets.contains_key(&wins[range.start + slot])))
    });
    if let Some(slot) = next { PostMessageW(sw, SW_LOAD, slot, era); }
}

pub(super) unsafe fn card(sw: HWND, slot: usize, era: isize) {
    let current = || SW_ERA.get().0 == era;
    if !current() { return; }
    let Some(item) = layout::item(slot) else { return };
    let index = layout::view().first + slot;
    let Some(window) = SW.with_borrow(|(wins, _)| wins.get(index).copied()) else { return };
    let style = layout::style();
    if !ASSETS.with_borrow(|assets| assets.contains_key(&window)) {
        let title = if style == Style::Mac { String::new() } else { title(window) };
        let icon = if style == Style::Windows11 { null_mut() } else { copy_icon(window) };
        let asset = Asset { title, icon };
        if !current() { return; }
        ASSETS.with_borrow_mut(|assets| assets.insert(window, asset));
    }
    if style == Style::Windows11 {
        let Some(thumb) = thumbs::next_card_in(sw, window, item.preview, current) else { return };
        if !current() { return; }
        SW_CARDS.with_borrow_mut(|(_, ids)| ids[slot] = thumb);
    }
    invalidate_sw_cards(sw, &[Some(index)]);
    if now_ms().saturating_sub(SW_ERA.get().1) > 50 { UpdateWindow(sw); } // slow: show what there is, a paint would wait for the last card
    queue(sw, slot + 1, era);
}
