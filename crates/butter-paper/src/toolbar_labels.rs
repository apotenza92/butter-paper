//! Text labels under the viewer toolbar's controls: View ▸ Show Toolbar
//! Labels, on until the user turns it off.
//!
//! Each labelled slot is a control (or a joined group of controls) with one
//! line of small secondary text centred under it. A label never wraps and
//! never truncates: a label wider than its control makes the slot wider, so
//! each label sits under its own control and labels never touch. A click on
//! a label does what a click on the control above it does. Under a joined
//! pair of equal buttons (Undo and Redo, Fit Width and Fit Page), each half
//! of the label acts as the button above it.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

/// The line a label takes under the controls: the bar grows by this much
/// while labels show (8 + 32 + 16 + 8).
pub const LABEL_LINE: f32 = 16.;
/// The space at each side of a label wider than its control, so labels
/// never touch, in points.
pub const LABEL_SIDE_SPACE: f32 = 4.;
/// The label text size, in rems: the theme's extra-small text.
pub const LABEL_TEXT_REMS: f32 = 0.75;

/// The application-wide copy of the Show Toolbar Labels setting. Labels
/// show when it is unset.
#[derive(Clone, Copy, Debug)]
pub struct ToolbarLabels(pub bool);

impl Default for ToolbarLabels {
    fn default() -> Self {
        Self(true)
    }
}

impl gpui::Global for ToolbarLabels {}

impl ToolbarLabels {
    /// Whether the setting shows labels.
    pub fn shown(cx: &App) -> bool {
        cx.try_global::<Self>().copied().unwrap_or_default().0
    }

    /// Turns the setting over in every window and returns its new value.
    /// The caller saves it with the other application preferences.
    pub fn toggle(cx: &mut App) -> bool {
        let shown = !Self::shown(cx);
        cx.set_global(Self(shown));
        cx.refresh_windows();
        shown
    }
}

/// The height of the row the viewer toolbar is in, in points at the
/// default interface size: a bar, and the label line while labels show.
/// The panel headers and the tool rail's header beside the toolbar take
/// this height too, so their lines continue the toolbar's line.
pub fn toolbar_row_height(cx: &App) -> f32 {
    crate::layout_metrics::BAR + toolbar_row_extra(cx)
}

/// What the label line adds to the toolbar row, in points.
pub fn toolbar_row_extra(cx: &App) -> f32 {
    if ToolbarLabels::shown(cx) {
        LABEL_LINE
    } else {
        0.
    }
}

/// The width `text` takes as a toolbar label, in the window's pixels.
pub fn label_width(text: &str, window: &Window, cx: &App) -> Pixels {
    let font_size = gpui::rems(LABEL_TEXT_REMS).to_pixels(window.rem_size());
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::font(cx.theme().font_family.clone()),
        ..Default::default()
    };
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), font_size, &[run], None)
        .width
}

/// The room a label adds beside a control `control` wide: nothing while the
/// label with its side space fits under the control.
pub fn label_room(label: Pixels, control: Pixels, rem: Pixels) -> Pixels {
    let needed = label + crate::layout_metrics::scaled_px(2. * LABEL_SIDE_SPACE, rem);
    (needed - control).max(px(0.))
}

/// The debug selector of the label text in slot `slot`.
pub fn label_id(slot: &str) -> String {
    format!("{slot}-label")
}

/// The debug selector of part `index` of the label line in slot `slot`: the
/// part under the control (or the joined button) it acts as.
pub fn label_zone_id(slot: &str, index: usize) -> String {
    format!("{slot}-label-zone-{index}")
}

/// What a click on one part of a label line does.
pub type LabelClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One part of a label line: the part under one control. `None` makes the
/// part inert, as for a disabled control.
pub struct LabelZone(pub Option<LabelClick>);

impl LabelZone {
    pub fn new(
        enabled: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self(enabled.then(|| Rc::new(on_click) as LabelClick))
    }
}

/// The label line of a slot: the text centred, and over it the parts that
/// act as the controls above them. While labels hide (the narrowest form)
/// the line stays, empty, so the controls never move up or down.
/// `enabled` is false while the control (or every member of the group) is
/// disabled: the label is then dimmed with it.
pub fn label_line(
    slot: &'static str,
    label: Option<SharedString>,
    enabled: bool,
    zones: Vec<LabelZone>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let foreground = theme.foreground;
    let line = h_flex()
        .id(SharedString::from(format!("{slot}-label-line")))
        .relative()
        .self_stretch()
        .justify_center()
        .h(crate::layout_metrics::scaled(LABEL_LINE));
    let Some(label) = label else {
        return line;
    };
    line.child(
        div()
            .id(SharedString::from(label_id(slot)))
            .debug_selector(move || label_id(slot))
            .flex_none()
            .px(crate::layout_metrics::scaled(LABEL_SIDE_SPACE))
            .whitespace_nowrap()
            .text_size(gpui::rems(LABEL_TEXT_REMS))
            .line_height(crate::layout_metrics::scaled(LABEL_LINE))
            // Secondary text, as the reference toolbar's labels; dimmed
            // with its control. Hovering or pressing the slot brings it to
            // the text colour, so the label follows its control.
            .map(|text| {
                if enabled {
                    text.text_color(theme.muted_foreground)
                        .group_hover(slot, move |style| style.text_color(foreground))
                        .group_active(slot, move |style| style.text_color(foreground))
                } else {
                    text.text_color(theme.muted_foreground.opacity(0.5))
                }
            })
            .child(label),
    )
    .child(
        h_flex()
            .absolute()
            .inset_0()
            .children(zones.into_iter().enumerate().map(|(index, zone)| {
                let part = div()
                    .id(SharedString::from(label_zone_id(slot, index)))
                    .debug_selector(move || label_zone_id(slot, index))
                    .flex_1()
                    .h_full();
                match zone.0 {
                    Some(on_click) => part
                        // As a toolbar button: a press takes no focus.
                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.prevent_default();
                        })
                        .on_click(move |event, window, cx| on_click(event, window, cx)),
                    None => part,
                }
            })),
    )
}

/// A labelled slot: `control` with its label line under it, the slot as
/// wide as the wider of the two. `control` stays centred over the label.
pub fn labelled_slot(
    slot: &'static str,
    control: impl IntoElement,
    line: Option<gpui::Stateful<gpui::Div>>,
) -> gpui::Stateful<gpui::Div> {
    v_flex()
        .id(slot)
        .debug_selector(move || slot.into())
        .group(slot)
        .flex_shrink_0()
        .items_center()
        .child(control)
        .children(line)
}

/// A labelled slot whose control opens a menu: the whole slot, control and
/// label line, is the menu's trigger, so a press on the label opens the
/// menu as a press on the control does. The control shows selected while
/// the menu is open.
#[derive(IntoElement)]
pub struct MenuSlot {
    base: gpui::Stateful<gpui::Div>,
    button: gpui_component::button::Button,
    line: Option<gpui::Stateful<gpui::Div>>,
    selected: bool,
}

impl MenuSlot {
    pub fn new(
        slot: &'static str,
        button: gpui_component::button::Button,
        line: Option<gpui::Stateful<gpui::Div>>,
    ) -> Self {
        Self {
            base: v_flex()
                .id(slot)
                .debug_selector(move || slot.into())
                .group(slot)
                .flex_shrink_0()
                .items_center(),
            button,
            line,
            selected: false,
        }
    }
}

impl gpui_component::Selectable for MenuSlot {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl gpui::Styled for MenuSlot {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl gpui::InteractiveElement for MenuSlot {
    fn interactivity(&mut self) -> &mut gpui::Interactivity {
        self.base.interactivity()
    }
}

impl gpui::RenderOnce for MenuSlot {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        use gpui_component::Selectable as _;
        self.base
            .child(self.button.selected(self.selected))
            .children(self.line)
    }
}

impl gpui_component::menu::DropdownMenu for MenuSlot {}
