//! Placement and available space for button popups.

use crate::layout_metrics::{CONTROL, SPACE, scaled, scaled_px};
use gpui::{Anchor, Pixels, Styled as _, Window, px};
use gpui_component::{menu::PopupMenu, popover::Popover};

/// Align the top edges and leave one gap to the left of the rail button.
pub(crate) fn beside_rail_button(popover: Popover) -> Popover {
    popover
        .anchor(Anchor::TopRight)
        .mr(scaled(CONTROL + SPACE))
        .top(scaled(-CONTROL))
}

/// Reserve the frame, window margins, popover padding and the upward offset.
pub(crate) fn rail_content_height(window: &Window) -> Pixels {
    let padding = gpui_component::window_paddings(window);
    window.viewport_size().height
        - padding.top
        - padding.bottom
        - scaled_px(CONTROL + 2. * SPACE + 24., window.rem_size())
}

/// The stock popover starts a quarter rem below the button. Leave the
/// positioner's window margin at the bottom, inside the window shadow.
pub(crate) fn below_button(window: &Window, bottom: Pixels) -> Pixels {
    let padding = gpui_component::window_paddings(window);
    (window.viewport_size().height - padding.bottom - bottom - px(8.) - window.rem_size() * 0.25)
        .max(px(0.))
}

/// The stock scrollable menu caps its height at half the window on each
/// draw, so it stays below the toolbar even when the open window shrinks.
pub(crate) fn toolbar_menu(menu: PopupMenu) -> PopupMenu {
    menu.scrollable(true)
}

/// Reveal a row when focus enters it. A later wheel scroll must still work
/// while the same control keeps focus.
pub(crate) fn item_focus(
    id: impl Into<gpui::ElementId>,
    index: usize,
    scroll: &gpui::ScrollHandle,
    window: &mut Window,
    cx: &mut gpui::App,
) -> gpui::FocusHandle {
    let state = window.use_keyed_state(id, cx, |_, cx| {
        (cx.focus_handle(), std::cell::Cell::new(false))
    });
    let (focus, previous) = state.read(cx);
    let focused = focus.contains_focused(window, cx);
    if !previous.replace(focused) && focused {
        scroll.scroll_to_item(index);
    }
    focus.clone()
}
