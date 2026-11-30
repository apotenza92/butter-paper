use gpui::{
    ClickEvent, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _,
    button::{Button, DropdownButton},
    h_flex,
    menu::PopupMenuItem,
};

use crate::accessible_button::accessible_described_icon_button;

pub const CONTINUOUS_SPLIT_ID: &str = "continuous-view-split";
pub const CONTINUOUS_PRIMARY_ID: &str = "continuous-view-primary";
pub const SINGLE_PAGE_SPLIT_ID: &str = "single-page-view-split";
pub const SINGLE_PAGE_PRIMARY_ID: &str = "single-page-view-primary";
pub const TWO_PAGES_CONTINUOUS_SPLIT_ID: &str = "two-pages-continuous-view-split";
pub const TWO_PAGES_CONTINUOUS_PRIMARY_ID: &str = "two-pages-continuous-view-primary";
pub const TWO_PAGES_SPLIT_ID: &str = "two-pages-view-split";
pub const TWO_PAGES_PRIMARY_ID: &str = "two-pages-view-primary";
/// The label of the indented "Cover Page Alone" item in a View menu.
pub const COVER_ALONE_SUB_OPTION_ID: &str = "cover-page-alone-sub-option";

/// A checked sub-option of a two-page view as a menu item. It is disabled
/// unless its view is the view (`enabled`): the setting keeps its value and
/// applies again in a two-page view. `indented` shows it as a sub-option
/// under the menu's view item: a stock element item, inset by one icon
/// column, that keeps the keyboard selection, the check mark and the name.
/// Its element carries the `id` debug selector.
fn sub_option_menu_item(
    id: &'static str,
    label: &'static str,
    checked: bool,
    enabled: bool,
    indented: bool,
    on_click: impl Fn(&mut gpui::App) + 'static,
) -> PopupMenuItem {
    let item = if indented {
        PopupMenuItem::element(move |_, _| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .role(gpui::accesskit::Role::Label)
                .aria_label(label)
                .flex_1()
                .child(label)
        })
        .inset(true)
    } else {
        PopupMenuItem::new(label)
    };
    item.checked(checked)
        .disabled(!enabled)
        .on_click(move |_, _, cx| on_click(cx))
}

/// "Cover Page Alone", the two-page views' shared option, as a menu item
/// that turns it on or off on `control` (see [`sub_option_menu_item`]).
pub(crate) fn cover_alone_menu_item(
    control: Entity<PageViewControl>,
    cover_alone: bool,
    enabled: bool,
    indented: bool,
) -> PopupMenuItem {
    sub_option_menu_item(
        COVER_ALONE_SUB_OPTION_ID,
        "Cover Page Alone",
        cover_alone,
        enabled,
        indented,
        move |cx| {
            control.update(cx, |control, cx| {
                control.set_cover_alone(!cover_alone, cx);
            });
        },
    )
}

/// The four page views. Two of them show one page across (Continuous and
/// Single Page) and two show pairs (Two Pages Continuous and Two Pages).
/// Two of them scroll through every page or pair (Continuous and Two Pages
/// Continuous) and two show one page or pair at a time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageViewMode {
    Continuous,
    SinglePage,
    /// Pages side by side in pairs, scrolled continuously as rows.
    TwoPagesContinuous,
    /// Pages side by side in pairs, one pair at a time.
    TwoPages,
}

impl PageViewMode {
    /// Every mode, in the toolbar's order.
    pub const ALL: [Self; 4] = [
        Self::Continuous,
        Self::SinglePage,
        Self::TwoPagesContinuous,
        Self::TwoPages,
    ];

    /// Whether the view scrolls through every page or pair (Continuous and
    /// Two Pages Continuous), rather than showing one at a time.
    pub const fn scrolls(self) -> bool {
        matches!(self, Self::Continuous | Self::TwoPagesContinuous)
    }

    /// Whether the view shows the pages side by side in pairs.
    pub const fn pairs(self) -> bool {
        matches!(self, Self::TwoPagesContinuous | Self::TwoPages)
    }

    /// The view with the same number of pages across that scrolls
    /// (`scrolls`) or shows one page or pair at a time.
    pub const fn with_scrolling(self, scrolls: bool) -> Self {
        match (self.pairs(), scrolls) {
            (false, true) => Self::Continuous,
            (false, false) => Self::SinglePage,
            (true, true) => Self::TwoPagesContinuous,
            (true, false) => Self::TwoPages,
        }
    }

    /// Whether a double-click on the view's button fits the width: the
    /// views that scroll fit the width, the others fit the page.
    pub const fn fits_width(self) -> bool {
        self.scrolls()
    }

    /// The command's name, as the toolbar and menus give it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Continuous => "Continuous View",
            Self::SinglePage => "Single Page View",
            Self::TwoPagesContinuous => "Two Pages Continuous View",
            Self::TwoPages => "Two Pages View",
        }
    }

    /// The second line of the view button's tooltip: what a double-click
    /// does.
    pub const fn double_click_hint(self) -> &'static str {
        if self.fits_width() {
            "Double-click to fit width"
        } else {
            "Double-click to fit page"
        }
    }

    /// The default mouse-wheel setting of the view.
    pub const fn default_wheel(self) -> WheelBehavior {
        match self {
            Self::Continuous => WheelBehavior::Scroll,
            _ => WheelBehavior::Zoom,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelBehavior {
    Scroll,
    Zoom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageViewControlEvent {
    Activated(PageViewMode),
    FitActivated(PageViewMode),
    WheelBehaviorChanged(PageViewMode, WheelBehavior),
    /// The two-page views' "Cover Page Alone" was turned on or off.
    CoverAloneChanged(bool),
}

/// Retains one page-view control's presentation and interaction state. The
/// toolbar owns the exclusive page-view selection and responds to `Activated`.
pub struct PageViewControl {
    mode: PageViewMode,
    primary_activations: usize,
    fit_activations: usize,
    wheel_behavior: WheelBehavior,
    selected: bool,
    disabled: bool,
    /// The two-page views: whether the first page shows alone.
    cover_alone: bool,
}

impl PageViewControl {
    /// Preserve the original compatibility seam: the default constructor is
    /// the Continuous control.
    pub fn new() -> Self {
        Self::continuous()
    }

    /// The control of `mode`, with the view's default mouse-wheel setting.
    pub fn for_mode(mode: PageViewMode) -> Self {
        Self {
            mode,
            primary_activations: 0,
            fit_activations: 0,
            wheel_behavior: mode.default_wheel(),
            selected: mode == PageViewMode::Continuous,
            disabled: false,
            cover_alone: false,
        }
    }

    pub fn continuous() -> Self {
        Self::for_mode(PageViewMode::Continuous)
    }

    pub fn single_page() -> Self {
        Self::for_mode(PageViewMode::SinglePage)
    }

    pub fn two_pages_continuous() -> Self {
        Self::for_mode(PageViewMode::TwoPagesContinuous)
    }

    pub fn two_pages() -> Self {
        Self::for_mode(PageViewMode::TwoPages)
    }

    pub fn cover_alone(&self) -> bool {
        self.cover_alone
    }

    /// Synchronizes the document's cover setting without reporting it back.
    pub fn sync_cover_alone(&mut self, cover_alone: bool, cx: &mut Context<Self>) {
        if self.cover_alone != cover_alone {
            self.cover_alone = cover_alone;
            cx.notify();
        }
    }

    /// "Cover Page Alone" chosen in the menu.
    pub fn set_cover_alone(&mut self, cover_alone: bool, cx: &mut Context<Self>) {
        if self.disabled || self.cover_alone == cover_alone {
            return;
        }
        self.cover_alone = cover_alone;
        cx.emit(PageViewControlEvent::CoverAloneChanged(cover_alone));
        cx.notify();
    }

    pub fn mode(&self) -> PageViewMode {
        self.mode
    }

    pub fn primary_activations(&self) -> usize {
        self.primary_activations
    }

    pub fn wheel_behavior(&self) -> WheelBehavior {
        self.wheel_behavior
    }

    pub fn fit_activations(&self) -> usize {
        self.fit_activations
    }

    pub fn fit_width_activations(&self) -> usize {
        if self.mode.fits_width() {
            self.fit_activations
        } else {
            0
        }
    }

    pub fn fit_page_activations(&self) -> usize {
        if !self.mode.fits_width() {
            self.fit_activations
        } else {
            0
        }
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub fn set_selected(&mut self, selected: bool, cx: &mut Context<Self>) {
        if self.selected == selected {
            return;
        }
        self.selected = selected;
        cx.notify();
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled && (!disabled || !self.selected) {
            return;
        }
        self.disabled = disabled;
        if disabled {
            self.selected = false;
        }
        cx.notify();
    }

    /// Synchronizes application-owned wheel state without reporting a user
    /// intent back to the owner.
    pub fn sync_wheel_behavior(&mut self, behavior: WheelBehavior, cx: &mut Context<Self>) {
        if self.wheel_behavior == behavior {
            return;
        }
        self.wheel_behavior = behavior;
        cx.notify();
    }

    pub fn activate(&mut self, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.primary_activations = self.primary_activations.saturating_add(1);
        self.selected = true;
        cx.emit(PageViewControlEvent::Activated(self.mode));
        cx.notify();
    }

    pub fn activate_fit(&mut self, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.fit_activations = self.fit_activations.saturating_add(1);
        self.selected = true;
        cx.emit(PageViewControlEvent::FitActivated(self.mode));
        cx.notify();
    }

    pub fn set_wheel_behavior(&mut self, behavior: WheelBehavior, cx: &mut Context<Self>) {
        if self.disabled || self.wheel_behavior == behavior {
            return;
        }
        self.wheel_behavior = behavior;
        cx.emit(PageViewControlEvent::WheelBehaviorChanged(
            self.mode, behavior,
        ));
        cx.notify();
    }

    fn split_id(&self) -> &'static str {
        match self.mode {
            PageViewMode::Continuous => CONTINUOUS_SPLIT_ID,
            PageViewMode::SinglePage => SINGLE_PAGE_SPLIT_ID,
            PageViewMode::TwoPagesContinuous => TWO_PAGES_CONTINUOUS_SPLIT_ID,
            PageViewMode::TwoPages => TWO_PAGES_SPLIT_ID,
        }
    }

    fn primary_id(&self) -> &'static str {
        match self.mode {
            PageViewMode::Continuous => CONTINUOUS_PRIMARY_ID,
            PageViewMode::SinglePage => SINGLE_PAGE_PRIMARY_ID,
            PageViewMode::TwoPagesContinuous => TWO_PAGES_CONTINUOUS_PRIMARY_ID,
            PageViewMode::TwoPages => TWO_PAGES_PRIMARY_ID,
        }
    }

    fn label(&self) -> &'static str {
        self.mode.label()
    }
}

impl Default for PageViewControl {
    fn default() -> Self {
        Self::new()
    }
}

impl EventEmitter<PageViewControlEvent> for PageViewControl {}

impl Render for PageViewControl {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current_behavior = self.wheel_behavior;
        let disabled = self.disabled;
        let icon_color = if disabled {
            cx.theme().muted_foreground.opacity(0.5)
        } else {
            cx.theme().button_foreground
        };
        let selected = self.selected && !disabled;
        let split_id = self.split_id();
        let primary_id = self.primary_id();
        let probe_id = match self.mode {
            PageViewMode::Continuous => "continuous-view-split-probe",
            PageViewMode::SinglePage => "single-page-view-split-probe",
            PageViewMode::TwoPagesContinuous => "two-pages-continuous-view-split-probe",
            PageViewMode::TwoPages => "two-pages-view-split-probe",
        };
        let label = self.label();
        let icon = crate::viewer_icons::page_view_icon(self.mode, icon_color);
        let zoom_control = cx.entity().clone();
        let scroll_control = cx.entity().clone();
        let cover_control = cx.entity().clone();
        let mode = self.mode;
        let cover_alone = self.cover_alone;

        h_flex()
            .id(probe_id)
            .debug_selector(move || split_id.into())
            .relative()
            .child(
                DropdownButton::new(split_id)
                    .outline()
                    .button(accessible_described_icon_button(
                        Button::new(primary_id)
                            .debug_selector(move || primary_id.into())
                            .accessibility_id(primary_id)
                            .tooltip_with_description(label, mode.double_click_hint(), None)
                            .child(icon)
                            .selected(selected)
                            .toggled(selected)
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                                if event.click_count() == 2 {
                                    this.activate_fit(cx);
                                } else {
                                    this.activate(cx);
                                }
                            })),
                        label,
                        mode.double_click_hint(),
                    ))
                    .selected(selected)
                    .disabled(disabled)
                    .dropdown_menu(move |menu, _, _| {
                        let zoom_control = zoom_control.clone();
                        let scroll_control = scroll_control.clone();
                        let cover_control = cover_control.clone();
                        menu.check_side(gpui_component::Side::Right)
                            .when(mode.pairs(), |menu| {
                                // Disabled until this view is the view, and
                                // then indented as the view's sub-option, so
                                // it does not look like a heading.
                                menu.item(cover_alone_menu_item(
                                    cover_control,
                                    cover_alone,
                                    selected,
                                    !selected,
                                ))
                                .separator()
                            })
                            .label("Mouse Wheel")
                            .item(
                                PopupMenuItem::new("Zoom")
                                    .icon(IconName::Search)
                                    .checked(current_behavior == WheelBehavior::Zoom)
                                    .on_click(move |_, _, cx| {
                                        zoom_control.update(cx, |control, cx| {
                                            control.set_wheel_behavior(WheelBehavior::Zoom, cx);
                                        });
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("Scroll")
                                    .icon(IconName::ChevronsUpDown)
                                    .checked(current_behavior == WheelBehavior::Scroll)
                                    .on_click(move |_, _, cx| {
                                        scroll_control.update(cx, |control, cx| {
                                            control.set_wheel_behavior(WheelBehavior::Scroll, cx);
                                        });
                                    }),
                            )
                    }),
            )
            // Both halves are selected, so the divider between them is
            // drawn in a visible colour, over the buttons.
            .when(selected, |split| {
                split.child(crate::toolbar_group::selected_seam(cx))
            })
    }
}
