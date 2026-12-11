use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _,
    button::{Button, DropdownButton},
    h_flex,
    menu::PopupMenuItem,
};

use crate::accessible_button::accessible_described_icon_button;

pub const CONTINUOUS_PRIMARY_ID: &str = "continuous-view-primary";
pub const SINGLE_PAGE_PRIMARY_ID: &str = "single-page-view-primary";
pub const TWO_PAGES_CONTINUOUS_PRIMARY_ID: &str = "two-pages-continuous-view-primary";
pub const TWO_PAGES_PRIMARY_ID: &str = "two-pages-view-primary";
/// The two joined groups of page views in the view bar: the views that
/// scroll (Continuous and Two Pages Continuous), and the views that show one
/// page or pair at a time (Single Page and Two Pages). Each group ends in a
/// mouse-wheel button that both of its views share.
pub const SCROLLING_VIEWS_GROUP_ID: &str = "viewer-scrolling-views";
pub const PAGED_VIEWS_GROUP_ID: &str = "viewer-paged-views";
pub const SCROLLING_VIEWS_WHEEL_ID: &str = "viewer-scrolling-views-wheel";
pub const PAGED_VIEWS_WHEEL_ID: &str = "viewer-paged-views-wheel";
/// The one view button of each group in the view bar's compact form. It
/// shows the group's view with as many pages across as the view in use.
pub const SCROLLING_VIEWS_VIEW_ID: &str = "viewer-scrolling-views-view";
pub const PAGED_VIEWS_VIEW_ID: &str = "viewer-paged-views-view";
/// Each group's split button in the view bar's very compact form: the view
/// button and a chevron. The chevron's menu holds the group's views and
/// its mouse-wheel setting.
pub const SCROLLING_VIEWS_MENU_ID: &str = "viewer-scrolling-views-menu";
pub const PAGED_VIEWS_MENU_ID: &str = "viewer-paged-views-menu";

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

    /// The second line of the compact view button's tooltip while the view
    /// is in use: a click shows the other view of its group.
    pub const fn compact_click_hint(self) -> &'static str {
        if self.pairs() {
            "Click again to show one page across"
        } else {
            "Click again to show two pages across"
        }
    }

    /// The default mouse-wheel setting of the view: the views that scroll
    /// scroll with the wheel, the others zoom. The two views of a group
    /// (see [`Self::scrolls`]) share one setting.
    pub const fn default_wheel(self) -> WheelBehavior {
        if self.scrolls() {
            WheelBehavior::Scroll
        } else {
            WheelBehavior::Zoom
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

    fn primary_id(&self) -> &'static str {
        match self.mode {
            PageViewMode::Continuous => CONTINUOUS_PRIMARY_ID,
            PageViewMode::SinglePage => SINGLE_PAGE_PRIMARY_ID,
            PageViewMode::TwoPagesContinuous => TWO_PAGES_CONTINUOUS_PRIMARY_ID,
            PageViewMode::TwoPages => TWO_PAGES_PRIMARY_ID,
        }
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
        view_button_of(self, cx.entity(), cx)
    }
}

/// The toolbar button of `control`'s view: its icon, selected while it is
/// the view. A click switches to the view; a double-click also applies the
/// view's fit.
pub fn view_button(control: &Entity<PageViewControl>, cx: &App) -> Button {
    view_button_of(control.read(cx), control.clone(), cx)
}

/// [`view_button`] from the control's state, for its own render.
fn view_button_of(state: &PageViewControl, control: Entity<PageViewControl>, cx: &App) -> Button {
    let disabled = state.disabled;
    let icon_color = if disabled {
        cx.theme().muted_foreground.opacity(0.5)
    } else {
        cx.theme().button_foreground
    };
    let selected = state.selected && !disabled;
    let primary_id = state.primary_id();
    let mode = state.mode;
    let label = mode.label();
    accessible_described_icon_button(
        Button::new(primary_id)
            .debug_selector(move || primary_id.into())
            .accessibility_id(primary_id)
            .outline()
            .tooltip_with_description(label, mode.double_click_hint(), None)
            .child(crate::viewer_icons::page_view_icon(mode, icon_color))
            .selected(selected)
            .toggled(selected)
            .disabled(disabled)
            .on_click(move |event: &ClickEvent, _, cx| {
                control.update(cx, |this, cx| {
                    if event.click_count() == 2 {
                        this.activate_fit(cx);
                    } else {
                        this.activate(cx);
                    }
                });
            }),
        label,
        mode.double_click_hint(),
    )
}

/// The one view button of a group of page views in the view bar's compact
/// form (`id`). It shows `shown`, the group's view with as many pages
/// across as the view in use. A click on it switches to `shown`; a click
/// while `shown` is the view switches to `other`, the group's other view.
/// A double-click also applies the fit of the view it shows then.
pub fn compact_view_button(
    id: &'static str,
    shown: Entity<PageViewControl>,
    other: Option<Entity<PageViewControl>>,
    cx: &App,
) -> Button {
    let state = shown.read(cx);
    let disabled = state.disabled;
    let icon_color = if disabled {
        cx.theme().muted_foreground.opacity(0.5)
    } else {
        cx.theme().button_foreground
    };
    let selected = state.selected && !disabled;
    let mode = state.mode;
    let label = mode.label();
    let hint = if selected && other.is_some() {
        mode.compact_click_hint()
    } else {
        mode.double_click_hint()
    };
    accessible_described_icon_button(
        Button::new(id)
            .debug_selector(move || id.into())
            .accessibility_id(id)
            .outline()
            .tooltip_with_description(label, hint, None)
            .child(crate::viewer_icons::page_view_icon(mode, icon_color))
            .selected(selected)
            .toggled(selected)
            .disabled(disabled)
            .on_click(move |event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    // The first click switched the view: fit the view in
                    // use in this group.
                    let in_use = other
                        .iter()
                        .find(|control| control.read(cx).is_selected())
                        .cloned()
                        .unwrap_or_else(|| shown.clone());
                    in_use.update(cx, |this, cx| this.activate_fit(cx));
                } else if shown.read(cx).is_selected()
                    && let Some(other) = &other
                {
                    other.update(cx, |this, cx| this.activate(cx));
                } else {
                    shown.update(cx, |this, cx| this.activate(cx));
                }
            }),
        label,
        hint,
    )
}

/// A group of page views in the view bar's very compact form (`id`): the
/// view button of `shown` (see [`compact_view_button`]; here a click on it
/// only switches to `shown`) and a chevron. The chevron's menu holds the
/// group's views (`controls`), with the check on the view in use, then the
/// group's "Mouse Wheel" setting, Zoom or Scroll.
pub fn very_compact_view_group(
    id: &'static str,
    view_id: &'static str,
    shown: Entity<PageViewControl>,
    controls: Vec<Entity<PageViewControl>>,
    cx: &App,
) -> DropdownButton {
    let state = shown.read(cx);
    let disabled = state.disabled;
    let selected = state.selected && !disabled;
    let views: Vec<(PageViewMode, bool, Entity<PageViewControl>)> = controls
        .iter()
        .map(|control| {
            let control_state = control.read(cx);
            (
                control_state.mode,
                control_state.selected && !disabled,
                control.clone(),
            )
        })
        .collect();
    let behavior = controls[0].read(cx).wheel_behavior;
    DropdownButton::new(id)
        .outline()
        .button(compact_view_button(view_id, shown, None, cx))
        .selected(selected)
        .disabled(disabled)
        .dropdown_menu(move |menu, _, _| {
            let mut menu = menu.check_side(gpui_component::Side::Right);
            for (mode, checked, control) in &views {
                let control = control.clone();
                menu = menu.item(PopupMenuItem::new(mode.label()).checked(*checked).on_click(
                    move |_, _, cx| {
                        control.update(cx, |control, cx| control.activate(cx));
                    },
                ));
            }
            menu = menu.separator().label("Mouse Wheel");
            for (label, icon, value) in [
                ("Zoom", IconName::Search, WheelBehavior::Zoom),
                ("Scroll", IconName::ChevronsUpDown, WheelBehavior::Scroll),
            ] {
                let controls = controls.clone();
                menu = menu.item(
                    PopupMenuItem::new(label)
                        .icon(icon)
                        .checked(behavior == value)
                        .on_click(move |_, _, cx| {
                            for control in &controls {
                                control.update(cx, |control, cx| {
                                    control.set_wheel_behavior(value, cx);
                                });
                            }
                        }),
                );
            }
            menu
        })
}

/// The mouse-wheel button of a group of page views (`controls`, the
/// group's first view first): a mouse and what the wheel does in the
/// group's views, a magnifier for Zoom or up and down arrows for Scroll.
/// A click switches the setting of both views.
pub fn wheel_button(id: &'static str, controls: Vec<Entity<PageViewControl>>, cx: &App) -> Button {
    let first = controls[0].read(cx);
    let behavior = first.wheel_behavior;
    let disabled = first.disabled;
    let scrolls = first.mode.scrolls();
    let icon_color = if disabled {
        cx.theme().muted_foreground.opacity(0.5)
    } else {
        cx.theme().button_foreground
    };
    let (name, hint, accessible) = wheel_button_text(behavior, scrolls);
    let next = match behavior {
        WheelBehavior::Zoom => WheelBehavior::Scroll,
        WheelBehavior::Scroll => WheelBehavior::Zoom,
    };
    let glyph = match behavior {
        WheelBehavior::Zoom => IconName::Search,
        WheelBehavior::Scroll => IconName::ChevronsUpDown,
    };
    accessible_described_icon_button(
        Button::new(id)
            .debug_selector(move || id.into())
            .accessibility_id(id)
            .outline()
            .compact()
            // The icon shows the setting: a hover background reads as a
            // selected state, so the button keeps its background.
            .hover_highlight(false)
            .child(
                h_flex()
                    .gap_0p5()
                    .items_center()
                    .text_color(icon_color)
                    .child(
                        gpui_component::Icon::default()
                            .path(crate::application_assets::MOUSE_WHEEL_ICON)
                            .text_color(icon_color),
                    )
                    .child(gpui_component::Icon::new(glyph).text_color(icon_color)),
            )
            .tooltip_with_description(name, hint, None)
            .disabled(disabled)
            .on_click(move |_, _, cx| {
                for control in &controls {
                    control.update(cx, |control, cx| control.set_wheel_behavior(next, cx));
                }
            }),
        accessible,
        hint,
    )
}

/// The wheel button's tooltip name, its second line and its accessible
/// name, for `behavior` in the views that scroll (`scrolls`) or the views
/// that show one page or pair at a time.
pub const fn wheel_button_text(
    behavior: WheelBehavior,
    scrolls: bool,
) -> (&'static str, &'static str, &'static str) {
    match (behavior, scrolls) {
        (WheelBehavior::Zoom, true) => (
            "Mouse Wheel: Zoom",
            "Click to scroll with the wheel in the continuous views",
            "Mouse Wheel, Zoom",
        ),
        (WheelBehavior::Scroll, true) => (
            "Mouse Wheel: Scroll",
            "Click to zoom with the wheel in the continuous views",
            "Mouse Wheel, Scroll",
        ),
        (WheelBehavior::Zoom, false) => (
            "Mouse Wheel: Zoom",
            "Click to scroll with the wheel in the page-at-a-time views",
            "Mouse Wheel, Zoom",
        ),
        (WheelBehavior::Scroll, false) => (
            "Mouse Wheel: Scroll",
            "Click to zoom with the wheel in the page-at-a-time views",
            "Mouse Wheel, Scroll",
        ),
    }
}
