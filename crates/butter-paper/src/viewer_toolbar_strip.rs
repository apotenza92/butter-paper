use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, ClickEvent, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, ElementExt as _, Icon, Selectable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
    input::{Redo, Undo},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
};

use crate::accessible_button::{accessible_described_icon_button, accessible_icon_button};
use crate::cad_view_control::{CadViewControl, CadViewControlEvent};
use crate::continuous_view_control::ContinuousViewControl;
use crate::page_navigator::{PageNavigator, PageNavigatorFit};
use crate::page_view_control::{
    PageViewControl, PageViewControlEvent, PageViewMode, WheelBehavior,
};
use crate::pdf_signatures::{SignatureStatus, Verdict};
use crate::viewer_icons::{fit_page_icon, fit_width_icon};
use crate::zoom_control::ZoomControl;

pub const VIEWER_TOOLBAR_ID: &str = "viewer-toolbar";
/// The stock Lucide arrows for Undo and Redo, and the ruler the Scale
/// shows.
const UNDO_ICON: &str = "icons/undo-2.svg";
const REDO_ICON: &str = "icons/redo-2.svg";
const SCALE_ICON: &str = "icons/rail/ruler-dimension-line.svg";
pub const VIEWER_TOOLBAR_SCROLL_ID: &str = "viewer-toolbar-scroll";
pub const VIEWER_TOOLBAR_CONTENT_ID: &str = "viewer-toolbar-content";
pub const FIT_BUTTON_GROUP_ID: &str = "viewer-fit-controls";
pub const FIT_WIDTH_ID: &str = "viewer-fit-width";
pub const FIT_PAGE_ID: &str = "viewer-fit-page";
/// The Edit PDF toggle: an icon button, selected while Edit PDF is on.
pub const EDIT_PDF_ID: &str = "viewer-edit-pdf";
/// The page's Scale: one split button beside Edit PDF. Its icon half turns
/// the current page's scale on and off, and its caret drops down the Page
/// Scale panel.
pub const VIEWER_SCALE_ID: &str = "viewer-scale";
pub const VIEWER_SCALE_TOGGLE_ID: &str = "viewer-scale-toggle";
pub const VIEWER_SCALE_MENU_ID: &str = "viewer-scale-menu";
/// The scale shown beside the ruler while the page has one, in the Full
/// form.
pub const VIEWER_SCALE_VALUE_ID: &str = "viewer-scale-value";
/// Undo and Redo, at the toolbar's leading edge.
pub const VIEWER_HISTORY_GROUP_ID: &str = "viewer-history";
pub const VIEWER_UNDO_ID: &str = "viewer-undo";
pub const VIEWER_REDO_ID: &str = "viewer-redo";
/// The key context whose Undo and Redo bindings the tooltips show: the
/// document workspace's, as the Edit menu's.
const HISTORY_BINDING_CONTEXT: &str = "DocumentWorkspace";
/// The greatest width of the scale shown beside the ruler, in rems; a longer
/// scale is cut short with an ellipsis, and the tooltip names it in full.
const SCALE_VALUE_REMS: f32 = 5.75;
/// A signed document's signatures button, at the trailing edge.
pub const VIEWER_SIGNATURES_ID: &str = "viewer-signatures";
/// The page navigator, zoom and page-layout controls, centred in the
/// toolbar.
pub const VIEWER_TOOLBAR_CONTROLS_ID: &str = "viewer-toolbar-controls";
/// The frames of the page navigator and of the zoom controls.
pub const VIEWER_PAGES_GROUP_ID: &str = "viewer-pages-group";
pub const VIEWER_ZOOM_GROUP_ID: &str = "viewer-zoom-group";
/// The slots Undo and Redo, and Edit PDF and the Scale, are pinned in, at
/// the toolbar's left and right edges.
pub const VIEWER_TOOLBAR_LEFT_ID: &str = "viewer-toolbar-left";
pub const VIEWER_TOOLBAR_RIGHT_ID: &str = "viewer-toolbar-right";
/// The fit and page-view controls, beside the zoom.
pub const VIEWER_PAGE_LAYOUT_ID: &str = "viewer-page-layout";
/// The left slot: its edge inset, Undo and Redo, and the gap before the
/// page navigator, in rems.
const HISTORY_SLOT_REMS: f32 = 4.5;
/// The right slot without the scale shown: the gap after the page layout,
/// Edit PDF, the Scale's ruler and caret, and the edge inset, in rems.
const EDIT_SCALE_SLOT_REMS: f32 = 7.;
/// The room the scale shown beside the ruler adds, in rems: the label at
/// its greatest width, the gap before it and the button's padding.
const SCALE_LABEL_REMS: f32 = 6.625;
/// The inline texts before the Edit PDF and Scale buttons.
pub const EDIT_INLINE_LABEL_ID: &str = "viewer-edit-inline-label";
pub const SCALE_INLINE_LABEL_ID: &str = "viewer-scale-inline-label";
/// The room the inline "Edit:" and "Scale:" texts take, each with the gap
/// before its button, in rems: the texts at the toolbar's text size.
const INLINE_LABELS_REMS: f32 = 6.5;
/// The slot of the signatures button, a shield alone, in rems.
pub const TOOLBAR_ICON_SLOT_REMS: f32 = 2.5;
/// The zoom, fit and page-view controls other than the page navigator, with
/// the frames of the zoom and page groups and the gap before the zoom:
/// Continuous and Single Page, then the two two-page views and the Split
/// View toggle.
const VIEW_CONTROLS_REMS: f32 = 26.625 + VIEW_ADDITIONS_REMS;
/// The room the two two-page views' split buttons and the Split View toggle
/// take, each with its gap, in rems.
const VIEW_ADDITIONS_REMS: f32 = 2. * TWO_PAGES_SPLIT_REMS + SPLIT_TOGGLE_REMS;
const TWO_PAGES_SPLIT_REMS: f32 = 4.875;
const SPLIT_TOGGLE_REMS: f32 = 2.875;
/// The room Redo takes, which the narrowest form gives back.
const REDO_REMS: f32 = 2.;
/// The room Zoom Out and Zoom In take as buttons, in rems.
const ZOOM_STEPS_REMS: f32 = 4.625;
/// The room the Fit Width and Fit Page group takes, with its gap, in rems.
const FIT_GROUP_REMS: f32 = 5.1875;
/// The room merging the four page-view controls and the Split View toggle
/// into one menu button gives back, in rems.
const PAGE_VIEW_MERGE_REMS: f32 = 5.375 + VIEW_ADDITIONS_REMS;
/// The room the zoom menu gives back showing a magnifier for the zoom, in
/// rems.
const ZOOM_ICON_SAVING_REMS: f32 = 2.125;
/// The room halving the gaps between groups and the edge insets gives back,
/// in rems: the left and right insets, the centre controls' two insets and
/// their gaps either side of the zoom, and the gap between Edit PDF and the
/// Scale.
const HALF_GAPS_SAVING_REMS: f32 = 1.75;

/// The second line of Fit Width's tooltip: a double-click also turns on the
/// view that scrolls, with the same number of pages across.
pub const FIT_WIDTH_DOUBLE_CLICK_HINT: &str = "Double-click to scroll continuously";

/// The second line of Fit Page's tooltip in `mode`: a double-click also
/// turns on the view that shows one page, or one pair, at a time.
pub const fn fit_page_double_click_hint(mode: PageViewMode) -> &'static str {
    if mode.pairs() {
        "Double-click to show one pair at a time"
    } else {
        "Double-click to show one page at a time"
    }
}

/// The merged View menu button of the compact and narrowest forms.
pub const VIEWER_PAGE_VIEW_MENU_ID: &str = "viewer-page-view-menu";
/// The label of each view's indented "Mouse Wheel" submenu in the narrow
/// View menu. The menu item's inset gives the indent, not the label.
pub const MOUSE_WHEEL_SUB_OPTION_LABEL: &str = "Mouse Wheel";
/// The Split View toggle, after the page views.
pub const VIEWER_SPLIT_VIEW_ID: &str = "viewer-split-view";

/// What a toolbar of a given width has room for. The whole toolbar changes
/// form at once, and every function stays reachable by pointer and
/// keyboard:
/// - Full: every control. While it fits, only the empty gap between the
///   left group (Undo, Redo, Edit PDF, the Scale) and the right group
///   shrinks; the inline "Edit:" and "Scale:" texts go first, when keeping
///   them would leave less than the normal gap between buttons.
/// - Compact: when the gap between the two groups would become smaller
///   than the normal gap between buttons, everything collapses in one
///   step. The First, Previous, Next and Last page buttons go (the page
///   field and the page keys turn pages), Zoom Out, Zoom In and the fits
///   move into the zoom menu, the four page views and Split View merge into
///   one View menu button, and the scale shown beside the ruler goes (the
///   status bar and the Scale's tooltip name it). Redo goes too:
///   Shift+click on Undo redoes.
/// - Narrowest: only while side panels are open and Compact still does not
///   fit. The zoom menu shows a magnifier for the zoom, the page field the
///   page in view alone, and the gaps are halved. Side panels give way
///   before the toolbar gets narrower than this form for the widest
///   document (signed, four digits).
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum ViewerToolbarFit {
    Full,
    Compact,
    Narrowest,
}

impl ViewerToolbarFit {
    /// Every form, from the widest to the narrowest.
    pub const ALL: [Self; 3] = [Self::Full, Self::Compact, Self::Narrowest];

    fn navigator(self) -> PageNavigatorFit {
        match self {
            Self::Full => PageNavigatorFit::Full,
            Self::Narrowest => PageNavigatorFit::Current,
            Self::Compact => PageNavigatorFit::Indicator,
        }
    }

    /// Whether the Scale shows the page's scale beside its ruler.
    pub fn scale_shown(self) -> bool {
        self == Self::Full
    }

    /// Whether Zoom Out and Zoom In are in the zoom menu.
    pub fn steps_in_menu(self) -> bool {
        self != Self::Full
    }

    /// Whether Fit Width and Fit Page are in the zoom menu.
    pub fn fit_in_menu(self) -> bool {
        self != Self::Full
    }

    /// Whether the page-view controls are one menu button.
    pub fn view_menu(self) -> bool {
        self != Self::Full
    }

    /// Whether the zoom menu shows a magnifier, the page field the page in
    /// view alone, and the gaps between groups are halved.
    pub fn narrowest(self) -> bool {
        self == Self::Narrowest
    }

    /// Whether Redo is hidden, and Shift+click on Undo redoes.
    pub fn redo_in_undo(self) -> bool {
        self != Self::Full
    }
}

/// The right slot's room in `fit`, in rems: Edit PDF and the Scale, with
/// the scale shown where `fit` shows it.
const fn edit_scale_slot_rems(fit: ViewerToolbarFit) -> f32 {
    match fit {
        ViewerToolbarFit::Compact | ViewerToolbarFit::Narrowest => EDIT_SCALE_SLOT_REMS,
        ViewerToolbarFit::Full => EDIT_SCALE_SLOT_REMS + SCALE_LABEL_REMS,
    }
}

/// The toolbar width, in rems, that shows the toolbar as `fit` says (the
/// full form with the scale shown beside the ruler), with
/// the signatures button for a signed document, for a document of `digits`
/// page-count digits.
pub const fn viewer_toolbar_rems(fit: ViewerToolbarFit, signed: bool, digits: u32) -> f32 {
    use crate::page_navigator::{PAGE_NAVIGATOR_BUTTON_PAIR_REMS, indicator_room_rems};
    let (pairs, view_controls) = match fit {
        ViewerToolbarFit::Full => (2., VIEW_CONTROLS_REMS),
        ViewerToolbarFit::Compact => (
            0.,
            VIEW_CONTROLS_REMS - ZOOM_STEPS_REMS - FIT_GROUP_REMS - PAGE_VIEW_MERGE_REMS,
        ),
        ViewerToolbarFit::Narrowest => (
            0.,
            VIEW_CONTROLS_REMS
                - ZOOM_STEPS_REMS
                - FIT_GROUP_REMS
                - PAGE_VIEW_MERGE_REMS
                - ZOOM_ICON_SAVING_REMS
                - HALF_GAPS_SAVING_REMS,
        ),
    };
    let signatures = if signed { TOOLBAR_ICON_SLOT_REMS } else { 0. };
    let page_field = if matches!(fit, ViewerToolbarFit::Narrowest) {
        crate::page_navigator::current_indicator_min_rems(digits) + 0.375
    } else {
        indicator_room_rems(digits)
    };
    let history = if !matches!(fit, ViewerToolbarFit::Full) {
        HISTORY_SLOT_REMS - REDO_REMS
    } else {
        HISTORY_SLOT_REMS
    };
    history
        + edit_scale_slot_rems(fit)
        + view_controls
        + page_field
        + pairs * PAGE_NAVIGATOR_BUTTON_PAIR_REMS
        + signatures
}

/// The toolbar width the least document window gives with no side panel
/// open, in rems. The document window's least size (918 points wide with
/// both rails) is set from it, and stays as it was before Undo, Redo and
/// the icon toggles came.
pub const VIEWER_TOOLBAR_MIN_REMS: f32 = 48.875;

/// The narrowest toolbar any document needs, in rems: the narrowest form
/// for a signed document of a four-digit page count. Side panels give way
/// before the toolbar gets narrower.
pub const VIEWER_TOOLBAR_NARROWEST_REMS: f32 = viewer_toolbar_rems(
    ViewerToolbarFit::Narrowest,
    true,
    crate::page_navigator::PAGE_NAVIGATOR_MAX_DIGITS,
);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FitPreset {
    Width,
    Page,
}

/// What the Scale control shows for the current page.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScaleToolbarState {
    /// The page's number, from 1.
    pub page_number: u32,
    /// Whether the page has a scale (or one is being chosen for it).
    pub on: bool,
    /// The page's scale; off, the one turning it on brings back.
    pub label: Option<SharedString>,
    /// Whether the Page Scale panel is open: the caret shows pressed.
    pub menu_open: bool,
}

/// What a press on the Scale control asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScaleRequest {
    /// The icon half: the page's scale on or off.
    Toggle,
    /// The caret: the Page Scale panel.
    Menu,
}

/// The second line of Undo's tooltip in the narrowest form, where Redo is
/// hidden.
const UNDO_REDO_HINT: &str = "Shift+click to redo";

// The toolbar's Undo and Redo. They act on the document's history, even
// when a text field has the focus (owner decision); Edit ▸ Undo and Redo
// and their keys go to the focused text field first.
gpui::actions!(viewer_toolbar, [UndoDocument, RedoDocument]);

/// Whether the toolbar's Undo and Redo are available: from the document's
/// history only.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Handles a press on the Scale control, with the window it was made in.
pub type ScaleHandler = Rc<dyn Fn(ScaleRequest, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ViewerToolbarStripEvent {
    FitPresetChanged(FitPreset),
    /// The Edit PDF toggle was pressed.
    EditPdfToggled,
    /// The pointer entered or left the Scale control.
    ScaleHovered(bool),
    /// The signatures button was pressed.
    SignaturesRequested,
    /// The Split View toggle (or its item in the View menu) was pressed.
    SplitViewToggled,
}

/// Owns the representative viewer-toolbar feature state while GPUI Component
/// owns the presentation and interaction behavior of each control.
pub struct ViewerToolbarStrip {
    continuous_control: Entity<ContinuousViewControl>,
    single_page_control: Option<Entity<PageViewControl>>,
    /// Two Pages Continuous view, after Single Page.
    two_pages_continuous_control: Option<Entity<PageViewControl>>,
    /// Two Pages view, after Two Pages Continuous.
    two_pages_control: Option<Entity<PageViewControl>>,
    /// The Split View toggle after the page views, and whether it is on;
    /// `None` hides it.
    split_view: Option<bool>,
    zoom_control: Option<Entity<ZoomControl>>,
    /// The page navigator, right of the zoom percentage.
    page_navigator: Option<Entity<PageNavigator>>,
    /// The digits of the active document's page count, which size the page
    /// field.
    page_digits: u32,
    cad_view_control: Option<Entity<CadViewControl>>,
    focus_handle: FocusHandle,
    fit_preset: FitPreset,
    fit_selected: bool,
    fit_changes: usize,
    page_view_mode: PageViewMode,
    disabled: bool,
    /// The Edit PDF toggle, in the left group, and whether it is on; `None`
    /// hides it.
    edit_pdf: Option<bool>,
    /// Whether Undo and Redo are available, as the Edit menu has them.
    history: HistoryState,
    /// A signed document's signatures, which show the signatures button.
    signatures: Option<SignatureStatus>,
    /// The current page's Scale, beside Edit PDF; `None` hides it.
    scale: Option<ScaleToolbarState>,
    /// Where the Scale control was last laid out, in the window: the Page
    /// Scale panel drops down from it.
    scale_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    scale_handler: Option<ScaleHandler>,
    /// The toolbar's width as last laid out.
    width: Rc<Cell<Pixels>>,
    /// The window's rem as last laid out.
    rem: Rc<Cell<Pixels>>,
}

impl ViewerToolbarStrip {
    pub fn new(continuous_control: Entity<ContinuousViewControl>, cx: &mut Context<Self>) -> Self {
        Self {
            continuous_control,
            single_page_control: None,
            two_pages_continuous_control: None,
            two_pages_control: None,
            split_view: None,
            zoom_control: None,
            page_navigator: None,
            page_digits: 1,
            cad_view_control: None,
            focus_handle: cx.focus_handle(),
            fit_preset: FitPreset::Width,
            fit_selected: true,
            fit_changes: 0,
            page_view_mode: PageViewMode::Continuous,
            disabled: false,
            edit_pdf: None,
            history: HistoryState::default(),
            signatures: None,
            scale: None,
            scale_bounds: Rc::new(Cell::new(None)),
            scale_handler: None,
            width: Rc::new(Cell::new(Pixels::MAX)),
            rem: Rc::new(Cell::new(gpui::px(16.))),
        }
    }

    pub fn new_paired(
        continuous_control: Entity<ContinuousViewControl>,
        single_page_control: Entity<PageViewControl>,
        cx: &mut Context<Self>,
    ) -> Self {
        let single_page_for_continuous = single_page_control.clone();
        cx.subscribe(
            &continuous_control,
            move |toolbar, _, event: &PageViewControlEvent, cx| {
                match event {
                    PageViewControlEvent::Activated(PageViewMode::Continuous) => {
                        toolbar.page_view_mode = PageViewMode::Continuous;
                        single_page_for_continuous.update(cx, |control, cx| {
                            control.set_selected(false, cx);
                        });
                    }
                    PageViewControlEvent::FitActivated(PageViewMode::Continuous) => {
                        toolbar.page_view_mode = PageViewMode::Continuous;
                        toolbar.fit_preset = FitPreset::Width;
                        toolbar.fit_selected = true;
                        toolbar.fit_changes = toolbar.fit_changes.saturating_add(1);
                        single_page_for_continuous.update(cx, |control, cx| {
                            control.set_selected(false, cx);
                        });
                    }
                    PageViewControlEvent::WheelBehaviorChanged(PageViewMode::Continuous, _) => {}
                    _ => return,
                }
                cx.notify();
            },
        )
        .detach();

        let continuous_for_single_page = continuous_control.clone();
        cx.subscribe(
            &single_page_control,
            move |toolbar, _, event: &PageViewControlEvent, cx| {
                match event {
                    PageViewControlEvent::Activated(PageViewMode::SinglePage) => {
                        toolbar.page_view_mode = PageViewMode::SinglePage;
                    }
                    PageViewControlEvent::FitActivated(PageViewMode::SinglePage) => {
                        toolbar.page_view_mode = PageViewMode::SinglePage;
                        toolbar.fit_preset = FitPreset::Page;
                        toolbar.fit_selected = true;
                        toolbar.fit_changes = toolbar.fit_changes.saturating_add(1);
                    }
                    PageViewControlEvent::WheelBehaviorChanged(PageViewMode::SinglePage, _) => {}
                    _ => return,
                }
                continuous_for_single_page.update(cx, |control, cx| {
                    control.set_selected(false, cx);
                });
                cx.notify();
            },
        )
        .detach();

        Self {
            continuous_control,
            single_page_control: Some(single_page_control),
            two_pages_continuous_control: None,
            two_pages_control: None,
            split_view: None,
            zoom_control: None,
            page_navigator: None,
            page_digits: 1,
            cad_view_control: None,
            focus_handle: cx.focus_handle(),
            fit_preset: FitPreset::Width,
            fit_selected: true,
            fit_changes: 0,
            page_view_mode: PageViewMode::Continuous,
            disabled: false,
            edit_pdf: None,
            history: HistoryState::default(),
            signatures: None,
            scale: None,
            scale_bounds: Rc::new(Cell::new(None)),
            scale_handler: None,
            width: Rc::new(Cell::new(Pixels::MAX)),
            rem: Rc::new(Cell::new(gpui::px(16.))),
        }
    }

    pub fn new_with_zoom(
        continuous_control: Entity<ContinuousViewControl>,
        single_page_control: Entity<PageViewControl>,
        zoom_control: Entity<ZoomControl>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut toolbar = Self::new_paired(continuous_control, single_page_control, cx);
        toolbar.zoom_control = Some(zoom_control);
        toolbar
    }

    pub fn new_with_cad_view(
        continuous_control: Entity<ContinuousViewControl>,
        single_page_control: Entity<PageViewControl>,
        zoom_control: Entity<ZoomControl>,
        cad_view_control: Entity<CadViewControl>,
        cx: &mut Context<Self>,
    ) -> Self {
        let cad_for_continuous = cad_view_control.clone();
        cx.subscribe(
            &continuous_control,
            move |_, _, event: &PageViewControlEvent, cx| {
                if *event == PageViewControlEvent::Activated(PageViewMode::Continuous) {
                    cad_for_continuous.update(cx, |control, cx| {
                        control.set_active(false, cx);
                    });
                }
            },
        )
        .detach();

        let cad_for_single_page = cad_view_control.clone();
        cx.subscribe(
            &single_page_control,
            move |_, _, event: &PageViewControlEvent, cx| {
                if *event == PageViewControlEvent::Activated(PageViewMode::SinglePage) {
                    cad_for_single_page.update(cx, |control, cx| {
                        control.set_active(false, cx);
                    });
                }
            },
        )
        .detach();

        let continuous_for_cad = continuous_control.clone();
        let single_page_for_cad = single_page_control.clone();
        cx.subscribe(
            &cad_view_control,
            move |toolbar, _, event: &CadViewControlEvent, cx| {
                if *event != CadViewControlEvent::Activated {
                    return;
                }
                toolbar.page_view_mode = PageViewMode::Continuous;
                toolbar.fit_selected = false;
                continuous_for_cad.update(cx, |control, cx| {
                    control.set_selected(false, cx);
                });
                single_page_for_cad.update(cx, |control, cx| {
                    control.set_selected(false, cx);
                });
                cx.notify();
            },
        )
        .detach();

        let mut toolbar =
            Self::new_with_zoom(continuous_control, single_page_control, zoom_control, cx);
        toolbar.cad_view_control = Some(cad_view_control);
        toolbar
    }

    /// Shows the two-page views after Single Page: Two Pages Continuous,
    /// then Two Pages. The four page views select one another out.
    pub fn set_two_pages_controls(
        &mut self,
        two_pages_continuous_control: Entity<PageViewControl>,
        two_pages_control: Entity<PageViewControl>,
        cx: &mut Context<Self>,
    ) {
        self.two_pages_continuous_control = Some(two_pages_continuous_control.clone());
        self.two_pages_control = Some(two_pages_control.clone());
        // Each view's activation selects it and clears the others; the
        // existing Continuous and Single Page subscriptions keep their own
        // work (the fit, CAD View).
        for control in self.page_view_controls() {
            cx.subscribe(&control, |toolbar, _, event: &PageViewControlEvent, cx| {
                let mode = match event {
                    // One setting for both two-page views: the other one
                    // shows it at once.
                    PageViewControlEvent::CoverAloneChanged(cover_alone) => {
                        for (mode, other) in toolbar.page_view_modes() {
                            if mode.pairs() {
                                other.update(cx, |control, cx| {
                                    control.sync_cover_alone(*cover_alone, cx);
                                });
                            }
                        }
                        return;
                    }
                    PageViewControlEvent::Activated(mode) => *mode,
                    PageViewControlEvent::FitActivated(mode) => {
                        if mode.pairs() {
                            toolbar.fit_preset = if mode.fits_width() {
                                FitPreset::Width
                            } else {
                                FitPreset::Page
                            };
                            toolbar.fit_selected = true;
                            toolbar.fit_changes = toolbar.fit_changes.saturating_add(1);
                        }
                        *mode
                    }
                    _ => return,
                };
                toolbar.page_view_mode = mode;
                for (other_mode, other) in toolbar.page_view_modes() {
                    if other_mode != mode {
                        other.update(cx, |control, cx| control.set_selected(false, cx));
                    }
                }
                cx.notify();
            })
            .detach();
        }
        for control in [two_pages_continuous_control, two_pages_control] {
            let mode = control.read(cx).mode();
            control.update(cx, |control, cx| {
                control.set_disabled(self.disabled, cx);
                control.set_selected(!self.disabled && self.page_view_mode == mode, cx);
            });
        }
        cx.notify();
    }

    /// The page views' controls, in the toolbar's order.
    fn page_view_controls(&self) -> Vec<Entity<PageViewControl>> {
        std::iter::once(self.continuous_control.clone())
            .chain(self.single_page_control.clone())
            .chain(self.two_pages_continuous_control.clone())
            .chain(self.two_pages_control.clone())
            .collect()
    }

    /// The page views' controls with their views, in the toolbar's order.
    fn page_view_modes(&self) -> Vec<(PageViewMode, Entity<PageViewControl>)> {
        [
            (
                PageViewMode::Continuous,
                Some(self.continuous_control.clone()),
            ),
            (PageViewMode::SinglePage, self.single_page_control.clone()),
            (
                PageViewMode::TwoPagesContinuous,
                self.two_pages_continuous_control.clone(),
            ),
            (PageViewMode::TwoPages, self.two_pages_control.clone()),
        ]
        .into_iter()
        .filter_map(|(mode, control)| control.map(|control| (mode, control)))
        .collect()
    }

    /// The control of `mode`, if the toolbar shows it.
    fn page_view_control(&self, mode: PageViewMode) -> Option<Entity<PageViewControl>> {
        self.page_view_modes()
            .into_iter()
            .find_map(|(control_mode, control)| (control_mode == mode).then_some(control))
    }

    pub fn two_pages_continuous_control(&self) -> Option<&Entity<PageViewControl>> {
        self.two_pages_continuous_control.as_ref()
    }

    pub fn two_pages_control(&self) -> Option<&Entity<PageViewControl>> {
        self.two_pages_control.as_ref()
    }

    /// Shows the Split View toggle, on or off, or hides it.
    pub fn set_split_view(&mut self, split_view: Option<bool>, cx: &mut Context<Self>) {
        if self.split_view != split_view {
            self.split_view = split_view;
            cx.notify();
        }
    }

    pub fn split_view(&self) -> Option<bool> {
        self.split_view
    }

    /// Synchronizes the two-page views' wheel settings (each its own) and
    /// their shared cover setting from the document without reporting them
    /// back.
    pub fn sync_two_pages(
        &mut self,
        continuous_wheel: WheelBehavior,
        wheel: WheelBehavior,
        cover_alone: bool,
        cx: &mut Context<Self>,
    ) {
        for (control, wheel) in [
            (&self.two_pages_continuous_control, continuous_wheel),
            (&self.two_pages_control, wheel),
        ] {
            if let Some(control) = control {
                control.update(cx, |control, cx| {
                    control.sync_wheel_behavior(wheel, cx);
                    control.sync_cover_alone(cover_alone, cx);
                });
            }
        }
    }

    /// Shows `navigator` right of the zoom percentage.
    pub fn set_page_navigator(&mut self, navigator: Entity<PageNavigator>, cx: &mut Context<Self>) {
        navigator.update(cx, |navigator, cx| {
            navigator.set_disabled(self.disabled, cx)
        });
        self.page_navigator = Some(navigator);
        cx.notify();
    }

    /// A two-page view (with whether the cover shows alone), or `None`: the
    /// page navigator's Previous and Next turn a spread.
    pub fn sync_spreads(&mut self, spreads: Option<bool>, cx: &mut Context<Self>) {
        if let Some(navigator) = &self.page_navigator {
            navigator.update(cx, |navigator, cx| navigator.set_spreads(spreads, cx));
        }
    }

    /// Follows the active document's page and page count.
    pub fn sync_pages(&mut self, current_page: u32, page_count: u32, cx: &mut Context<Self>) {
        let digits = crate::page_navigator::page_count_digits(page_count);
        if self.page_digits != digits {
            self.page_digits = digits;
            cx.notify();
        }
        if let Some(navigator) = &self.page_navigator {
            navigator.update(cx, |navigator, cx| {
                navigator.set_pages(current_page, page_count, cx);
            });
        }
    }

    pub fn fit_preset(&self) -> FitPreset {
        self.fit_preset
    }

    /// Whether Fit Width or Fit Page shows selected.
    pub fn fit_selected(&self) -> bool {
        self.fit_selected
    }

    pub fn fit_changes(&self) -> usize {
        self.fit_changes
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn page_view_mode(&self) -> PageViewMode {
        self.page_view_mode
    }

    pub fn wheel_behavior(&self, mode: PageViewMode, cx: &App) -> WheelBehavior {
        self.page_view_control(mode)
            .map_or(mode.default_wheel(), |control| {
                control.read(cx).wheel_behavior()
            })
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// Shows the Edit PDF toggle, on or off, or hides it.
    pub fn set_edit_pdf(&mut self, edit_pdf: Option<bool>, cx: &mut Context<Self>) {
        if self.edit_pdf != edit_pdf {
            self.edit_pdf = edit_pdf;
            cx.notify();
        }
    }

    pub fn edit_pdf(&self) -> Option<bool> {
        self.edit_pdf
    }

    /// Enables Undo and Redo as the Edit menu's items are.
    pub fn set_history(&mut self, history: HistoryState, cx: &mut Context<Self>) {
        if self.history != history {
            self.history = history;
            cx.notify();
        }
    }

    pub fn history(&self) -> HistoryState {
        self.history
    }

    /// Shows the current page's Scale, or hides it.
    pub fn set_scale(&mut self, scale: Option<ScaleToolbarState>, cx: &mut Context<Self>) {
        if self.scale != scale {
            self.scale = scale;
            cx.notify();
        }
    }

    /// What handles a press on the Scale control.
    pub fn set_scale_handler(&mut self, handler: ScaleHandler) {
        self.scale_handler = Some(handler);
    }

    fn request_scale(&self, request: ScaleRequest, window: &mut Window, cx: &mut App) {
        if let Some(handler) = self.scale_handler.clone() {
            handler(request, window, cx);
        }
    }

    pub fn scale(&self) -> Option<&ScaleToolbarState> {
        self.scale.as_ref()
    }

    /// Where the Scale control was last laid out, in the window.
    pub fn scale_bounds(&self) -> Option<Bounds<Pixels>> {
        self.scale.as_ref().and(self.scale_bounds.get())
    }

    fn render_scale_control(
        &self,
        scale: ScaleToolbarState,
        fit: ViewerToolbarFit,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let page = scale.page_number;
        // The name and state, and on a second line what a click does.
        let (toggle_tooltip, toggle_hint): (SharedString, SharedString) =
            match (&scale.label, scale.on) {
                (Some(label), true) => (
                    format!("Page Scale on: page {page} at {label}").into(),
                    format!("Click to remove page {page}'s scale").into(),
                ),
                (Some(label), false) => (
                    "Page Scale off".into(),
                    format!("Click to bring back {label} on page {page}").into(),
                ),
                (None, _) => (
                    "Page Scale off".into(),
                    format!("Click to set page {page}'s scale").into(),
                ),
            };
        let toggle_label: SharedString = match (&scale.label, scale.on) {
            (Some(label), true) => format!("Page Scale, on, {label}"),
            _ => "Page Scale, off".to_owned(),
        }
        .into();
        let menu_tooltip: SharedString = match &scale.label {
            Some(label) if scale.on => format!("Page {page}'s scale: {label}"),
            _ => format!("Set page {page}'s scale…"),
        }
        .into();
        // While the page has a scale, a second line says what a click does.
        let menu_hint = scale
            .label
            .as_ref()
            .filter(|_| scale.on)
            .map(|_| SharedString::from("Click to change it…"));
        let menu_key_binding = crate::shortcut_label::shortcut_kbd("Shift+Alt+S");
        // The scale beside the ruler while the page has one, cut short with
        // an ellipsis when long.
        let shown = scale
            .label
            .clone()
            .filter(|_| scale.on && fit.scale_shown());
        let toggle = accessible_described_icon_button(
            Button::new(VIEWER_SCALE_TOGGLE_ID)
                .debug_selector(|| VIEWER_SCALE_TOGGLE_ID.into())
                .accessibility_id(VIEWER_SCALE_TOGGLE_ID)
                .icon(Icon::default().path(SCALE_ICON))
                .when_some(shown, |button, label| {
                    button.child(
                        div()
                            .id(VIEWER_SCALE_VALUE_ID)
                            .debug_selector(|| VIEWER_SCALE_VALUE_ID.into())
                            .max_w(rems(SCALE_VALUE_REMS))
                            .truncate()
                            .child(label),
                    )
                })
                .selected(scale.on)
                .disabled(disabled)
                .tooltip_with_description(toggle_tooltip, toggle_hint.clone(), None)
                .on_click(cx.listener(|toolbar, _: &ClickEvent, window, cx| {
                    toolbar.request_scale(ScaleRequest::Toggle, window, cx);
                })),
            toggle_label,
            toggle_hint,
        );
        let menu = accessible_icon_button(
            Button::new(VIEWER_SCALE_MENU_ID)
                .debug_selector(|| VIEWER_SCALE_MENU_ID.into())
                .accessibility_id(VIEWER_SCALE_MENU_ID)
                .dropdown_caret(true)
                // As a split button's halves: both show the scale on, and
                // the caret shows pressed while its panel is open.
                .selected(scale.on || scale.menu_open)
                .disabled(disabled)
                .map(|button| match (menu_hint, menu_key_binding) {
                    (Some(hint), key_binding) => {
                        button.tooltip_with_description(menu_tooltip, hint, key_binding)
                    }
                    (None, Some(key_binding)) => {
                        button.tooltip_with_key_binding(menu_tooltip, key_binding)
                    }
                    (None, None) => button.tooltip(menu_tooltip),
                })
                .on_click(cx.listener(|toolbar, _: &ClickEvent, window, cx| {
                    toolbar.request_scale(ScaleRequest::Menu, window, cx);
                })),
            "Page Scale menu",
        );
        let anchor = self.scale_bounds.clone();
        h_flex()
            .id(VIEWER_SCALE_ID)
            .debug_selector(|| VIEWER_SCALE_ID.into())
            .flex_shrink_0()
            .role(gpui::Role::Group)
            .aria_label("Page Scale")
            .on_prepaint(move |bounds, _, _| anchor.set(Some(bounds)))
            .on_hover(cx.listener(|_, hovered: &bool, _, cx| {
                cx.emit(ViewerToolbarStripEvent::ScaleHovered(*hovered));
            }))
            // A split button of stock outline buttons, joined as the
            // page-view controls' halves are; the group keeps each half's
            // own disabled state.
            .child(
                ButtonGroup::new("viewer-scale-split")
                    .outline()
                    .children([toggle, menu]),
            )
            .into_any_element()
    }

    /// The Edit PDF toggle: an icon button, selected while Edit PDF is on,
    /// as Fit Width is while it applies.
    fn render_edit_pdf(&self, on: bool, disabled: bool, cx: &mut Context<Self>) -> Button {
        let button = Button::new(EDIT_PDF_ID)
            .debug_selector(|| EDIT_PDF_ID.into())
            .accessibility_id(EDIT_PDF_ID)
            .outline()
            .icon(Icon::default().path(crate::application_assets::EDIT_PDF_ICON))
            .selected(on)
            .toggled(on)
            .disabled(disabled)
            .map(
                |button| match crate::shortcut_label::shortcut_kbd("Shift+T") {
                    Some(key_binding) => button.tooltip_with_key_binding("Edit PDF", key_binding),
                    None => button.tooltip("Edit PDF"),
                },
            )
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(ViewerToolbarStripEvent::EditPdfToggled);
            }));
        accessible_icon_button(button, if on { "Edit PDF, on" } else { "Edit PDF, off" })
    }

    /// Undo and Redo of the document: they send [`UndoDocument`] and
    /// [`RedoDocument`] from the toolbar, so a focused text field never
    /// takes them. A toolbar button takes no focus when pressed. In the
    /// Compact and Narrowest forms Redo goes, and Shift+click on Undo
    /// redoes; only then does Undo's tooltip say so.
    fn render_history(&self, fit: ViewerToolbarFit) -> ButtonGroup {
        let history = self.history;
        let focus = self.focus_handle.clone();
        let redo_focus = self.focus_handle.clone();
        let redo_in_undo = fit.redo_in_undo();
        let undo = Button::new(VIEWER_UNDO_ID)
            .debug_selector(|| VIEWER_UNDO_ID.into())
            .accessibility_id(VIEWER_UNDO_ID)
            .icon(Icon::default().path(UNDO_ICON))
            .map(|button| {
                if redo_in_undo {
                    button.tooltip_builder("Undo", |window, cx| {
                        gpui_component::tooltip::Tooltip::new("Undo")
                            .action(&Undo, Some(HISTORY_BINDING_CONTEXT))
                            .description(UNDO_REDO_HINT)
                            .build(window, cx)
                    })
                } else {
                    button.tooltip_with_action("Undo", &Undo, Some(HISTORY_BINDING_CONTEXT))
                }
            })
            .disabled(!history.can_undo && !(redo_in_undo && history.can_redo))
            .on_click(move |event: &ClickEvent, window, cx| {
                if redo_in_undo && event.modifiers().shift {
                    focus.dispatch_action(&RedoDocument, window, cx);
                } else if history.can_undo {
                    focus.dispatch_action(&UndoDocument, window, cx);
                }
            });
        let undo = if redo_in_undo {
            accessible_described_icon_button(undo, "Undo", UNDO_REDO_HINT)
        } else {
            accessible_icon_button(undo, "Undo")
        };
        let group = ButtonGroup::new("viewer-history-buttons").outline();
        // `children` keeps each button's own disabled state; `child` sets
        // the group's on it, and so enables Undo with no history.
        if redo_in_undo {
            return group.children([undo]);
        }
        group.children([
            undo,
            accessible_icon_button(
                Button::new(VIEWER_REDO_ID)
                    .debug_selector(|| VIEWER_REDO_ID.into())
                    .accessibility_id(VIEWER_REDO_ID)
                    .icon(Icon::default().path(REDO_ICON))
                    .tooltip_with_action("Redo", &Redo, Some(HISTORY_BINDING_CONTEXT))
                    .disabled(!history.can_redo)
                    .on_click(move |_, window, cx| {
                        redo_focus.dispatch_action(&RedoDocument, window, cx);
                    }),
                "Redo",
            ),
        ])
    }

    /// Shows the signatures button for a signed document, or hides it.
    pub fn set_signatures(&mut self, signatures: Option<SignatureStatus>, cx: &mut Context<Self>) {
        if self.signatures != signatures {
            self.signatures = signatures;
            cx.notify();
        }
    }

    pub fn signatures(&self) -> Option<SignatureStatus> {
        self.signatures
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.continuous_control.update(cx, |control, cx| {
            control.set_disabled(disabled, cx);
        });
        if let Some(single_page_control) = &self.single_page_control {
            single_page_control.update(cx, |control, cx| {
                control.set_disabled(disabled, cx);
            });
        }
        for two_pages_control in [&self.two_pages_continuous_control, &self.two_pages_control]
            .into_iter()
            .flatten()
        {
            two_pages_control.update(cx, |control, cx| {
                control.set_disabled(disabled, cx);
            });
        }
        if let Some(zoom_control) = &self.zoom_control {
            zoom_control.update(cx, |control, cx| {
                control.set_disabled(disabled, cx);
            });
        }
        if let Some(cad_view_control) = &self.cad_view_control {
            cad_view_control.update(cx, |control, cx| {
                control.set_disabled(disabled, cx);
            });
        }
        if let Some(navigator) = &self.page_navigator {
            navigator.update(cx, |navigator, cx| navigator.set_disabled(disabled, cx));
        }
        if !disabled {
            let cad_view_active = self
                .cad_view_control
                .as_ref()
                .is_some_and(|control| control.read(cx).is_active());
            self.continuous_control.update(cx, |control, cx| {
                control.set_selected(
                    self.page_view_mode == PageViewMode::Continuous && !cad_view_active,
                    cx,
                );
            });
            if let Some(single_page_control) = &self.single_page_control {
                single_page_control.update(cx, |control, cx| {
                    control.set_selected(self.page_view_mode == PageViewMode::SinglePage, cx);
                });
            }
            for (mode, control) in [
                (
                    PageViewMode::TwoPagesContinuous,
                    &self.two_pages_continuous_control,
                ),
                (PageViewMode::TwoPages, &self.two_pages_control),
            ] {
                if let Some(control) = control {
                    control.update(cx, |control, cx| {
                        control.set_selected(self.page_view_mode == mode, cx);
                    });
                }
            }
        }
        cx.notify();
    }

    /// Synchronizes the toolbar from the active document without emitting
    /// user-intent events back to the workspace.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_document_state(
        &mut self,
        mode: PageViewMode,
        fit_preset: Option<FitPreset>,
        continuous_wheel: WheelBehavior,
        single_page_wheel: WheelBehavior,
        zoom: f64,
        disabled: bool,
        cx: &mut Context<Self>,
    ) {
        let fit_selected = fit_preset.is_some();
        let fit_preset = fit_preset.unwrap_or(self.fit_preset);
        let changed = self.page_view_mode != mode
            || self.fit_preset != fit_preset
            || self.fit_selected != fit_selected;
        self.page_view_mode = mode;
        self.fit_preset = fit_preset;
        self.fit_selected = fit_selected;

        self.continuous_control.update(cx, |control, cx| {
            control.set_selected(!disabled && mode == PageViewMode::Continuous, cx);
            control.sync_wheel_behavior(continuous_wheel, cx);
        });
        if let Some(single_page_control) = &self.single_page_control {
            single_page_control.update(cx, |control, cx| {
                control.set_selected(!disabled && mode == PageViewMode::SinglePage, cx);
                control.sync_wheel_behavior(single_page_wheel, cx);
            });
        }
        for (control_mode, control) in [
            (
                PageViewMode::TwoPagesContinuous,
                &self.two_pages_continuous_control,
            ),
            (PageViewMode::TwoPages, &self.two_pages_control),
        ] {
            if let Some(control) = control {
                control.update(cx, |control, cx| {
                    control.set_selected(!disabled && mode == control_mode, cx);
                });
            }
        }
        if let Some(zoom_control) = &self.zoom_control {
            zoom_control.update(cx, |control, cx| control.set_zoom(zoom, cx));
        }
        self.set_disabled(disabled, cx);
        if changed {
            cx.notify();
        }
    }

    pub fn sync_cad_document_state(
        &mut self,
        active: bool,
        organisation: crate::cad_view_control::CadViewOrganisation,
        pages_per_lane: usize,
        cx: &mut Context<Self>,
    ) {
        // The control notifies on change, which re-renders this toolbar too.
        if let Some(control) = &self.cad_view_control {
            control.update(cx, |control, cx| {
                control.sync_retained_state(active, organisation, pages_per_lane, cx);
            });
        }
    }

    /// The narrow forms' one View button: the view in use, and a menu of
    /// the four page views, each with its options indented under it (the
    /// two-page views' Cover Page Alone, and each view's Mouse Wheel), then
    /// Split View.
    fn render_page_view_menu(&self, disabled: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.single_page_control.is_none() {
            return div().into_any_element();
        }
        let mode = self.page_view_mode;
        let icon_color = if disabled {
            cx.theme().muted_foreground.opacity(0.5)
        } else {
            cx.theme().button_foreground
        };
        let icon = crate::viewer_icons::page_view_icon(mode, icon_color);
        let label = mode.label();
        let controls = self.page_view_modes();
        let selected = controls
            .iter()
            .any(|(_, control)| control.read(cx).is_selected());
        let cover_alone = controls
            .iter()
            .find(|(view_mode, _)| view_mode.pairs())
            .is_some_and(|(_, control)| control.read(cx).cover_alone());
        let split_view = self.split_view;
        let tooltip: SharedString = match split_view {
            Some(true) => format!("View: {label}, Split View on"),
            _ => format!("View: {label}"),
        }
        .into();
        let accessible: SharedString = match split_view {
            Some(true) => format!("View, {label}, Split View on"),
            _ => format!("View, {label}"),
        }
        .into();
        let toolbar = cx.entity().downgrade();
        let button = accessible_icon_button(
            Button::new(VIEWER_PAGE_VIEW_MENU_ID)
                .debug_selector(|| VIEWER_PAGE_VIEW_MENU_ID.into())
                .accessibility_id(VIEWER_PAGE_VIEW_MENU_ID)
                .outline()
                .child(icon)
                .dropdown_caret(true)
                .tooltip(tooltip)
                .disabled(disabled),
            accessible,
        );
        if disabled {
            return button.into_any_element();
        }
        button
            .dropdown_menu(move |menu, window, cx| {
                let view = |control: Entity<PageViewControl>| {
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        control.update(cx, |control, cx| control.activate(cx));
                    }
                };
                let mut menu = menu.check_side(gpui_component::Side::Right);
                for (view_mode, control) in controls.iter() {
                    let current = selected && mode == *view_mode;
                    menu = menu.item(
                        PopupMenuItem::new(view_mode.label())
                            .checked(current)
                            .on_click(view(control.clone())),
                    );
                    // The view's options, indented under it, disabled in
                    // the other views.
                    if view_mode.pairs() {
                        menu = menu.item(crate::page_view_control::cover_alone_menu_item(
                            control.clone(),
                            cover_alone,
                            current,
                            true,
                        ));
                    }
                    menu = menu.item(Self::mouse_wheel_submenu(
                        control.clone(),
                        current,
                        window,
                        cx,
                    ));
                }
                menu = menu.separator();
                if let Some(on) = split_view {
                    let toolbar = toolbar.clone();
                    menu = menu.item(PopupMenuItem::new("Split View").checked(on).on_click(
                        move |_, _, cx| {
                            let _ = toolbar.update(cx, |_, cx| {
                                cx.emit(ViewerToolbarStripEvent::SplitViewToggled);
                            });
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }

    /// A view's "Mouse Wheel" submenu (Zoom or Scroll) in the narrow View
    /// menu, indented under the view's item. It is disabled, and does not
    /// open, unless that view is the current view (`enabled`). It is inset
    /// by one icon column, as the sub-options above it are.
    fn mouse_wheel_submenu(
        control: Entity<PageViewControl>,
        enabled: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> PopupMenuItem {
        let behavior = control.read(cx).wheel_behavior();
        let submenu = PopupMenu::build(window, cx, move |submenu, _, _| {
            let wheel = |control: Entity<PageViewControl>, behavior| {
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    control.update(cx, |control, cx| control.set_wheel_behavior(behavior, cx));
                }
            };
            submenu
                .check_side(gpui_component::Side::Right)
                .item(
                    PopupMenuItem::new("Zoom")
                        .checked(behavior == WheelBehavior::Zoom)
                        .on_click(wheel(control.clone(), WheelBehavior::Zoom)),
                )
                .item(
                    PopupMenuItem::new("Scroll")
                        .checked(behavior == WheelBehavior::Scroll)
                        .on_click(wheel(control.clone(), WheelBehavior::Scroll)),
                )
        });
        PopupMenuItem::submenu(MOUSE_WHEEL_SUB_OPTION_LABEL, submenu)
            .inset(true)
            .disabled(!enabled)
    }

    /// The Split View toggle: an icon button, selected while the document
    /// shows in two panes.
    fn render_split_view(&self, on: bool, disabled: bool, cx: &mut Context<Self>) -> Button {
        let icon_color = if disabled {
            cx.theme().muted_foreground.opacity(0.5)
        } else {
            cx.theme().button_foreground
        };
        let button = Button::new(VIEWER_SPLIT_VIEW_ID)
            .debug_selector(|| VIEWER_SPLIT_VIEW_ID.into())
            .accessibility_id(VIEWER_SPLIT_VIEW_ID)
            .outline()
            .child(crate::viewer_icons::split_view_icon(icon_color))
            .selected(on)
            .toggled(on)
            .disabled(disabled)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(ViewerToolbarStripEvent::SplitViewToggled);
            }));
        // The name, and what a click does on a second line.
        let hint = if on {
            "Click for one pane"
        } else {
            "Click for two panes of this document"
        };
        accessible_described_icon_button(
            button.tooltip_with_description("Split View", hint, None),
            if on {
                "Split View, on"
            } else {
                "Split View, off"
            },
            hint,
        )
    }

    /// The least toolbar width that shows `fit` for this toolbar's controls.
    pub fn form_width(&self, fit: ViewerToolbarFit) -> Pixels {
        viewer_toolbar_form_width(
            fit,
            self.rem.get(),
            self.signatures.is_some(),
            self.page_digits,
            self.edit_pdf.is_some(),
            self.scale_label(),
        )
    }

    /// Whether the Scale shows the page's scale beside its ruler in the full
    /// form: only while the page has one. The full form keeps room for it
    /// only then, and a scale set or removed lays the toolbar out again.
    fn scale_label(&self) -> bool {
        self.scale
            .as_ref()
            .is_some_and(|scale| scale.on && scale.label.is_some())
    }

    fn select_fit_preset(&mut self, preset: FitPreset, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.fit_preset = preset;
        self.fit_selected = true;
        self.fit_changes = self.fit_changes.saturating_add(1);
        cx.emit(ViewerToolbarStripEvent::FitPresetChanged(preset));
        cx.notify();
    }

    fn handle_fit_click(&mut self, preset: FitPreset, event: &ClickEvent, cx: &mut Context<Self>) {
        let cad_active = self
            .cad_view_control
            .as_ref()
            .is_some_and(|control| control.read(cx).is_active());
        if self.disabled || cad_active {
            return;
        }

        if event.click_count() == 2 {
            // The fit, and the view with the same number of pages across
            // that the fit belongs to: Fit Width the view that scrolls, Fit
            // Page the view that shows one page or pair at a time.
            let mode = self
                .page_view_mode
                .with_scrolling(preset == FitPreset::Width);
            if let Some(page_control) = self.page_view_control(mode) {
                page_control.update(cx, |control, cx| control.activate_fit(cx));
            } else {
                self.select_fit_preset(preset, cx);
            }
        } else {
            self.select_fit_preset(preset, cx);
        }
    }
}

/// What a toolbar `width` wide has room for; `edit_and_scale` when it
/// shows the Edit PDF toggle and the Scale (a toolbar without them needs
/// less), and `scale_label` when the current page has a scale for the
/// Scale to show beside its ruler (the full form needs that room only
/// then).
pub fn viewer_toolbar_fit(
    width: Pixels,
    rem: Pixels,
    signed: bool,
    digits: u32,
    edit_and_scale: bool,
    scale_label: bool,
) -> ViewerToolbarFit {
    ViewerToolbarFit::ALL
        .into_iter()
        .find(|fit| {
            width
                >= viewer_toolbar_form_width(*fit, rem, signed, digits, edit_and_scale, scale_label)
        })
        .unwrap_or(ViewerToolbarFit::Narrowest)
}

/// Whether the toolbar shows the inline "Edit:" and "Scale:" texts: only
/// in the widest form, and only while the free space between the two
/// groups holds them. They go before any button collapses.
pub fn viewer_toolbar_inline_labels(
    width: Pixels,
    rem: Pixels,
    signed: bool,
    digits: u32,
    edit_and_scale: bool,
    scale_label: bool,
) -> bool {
    edit_and_scale
        && width
            >= viewer_toolbar_form_width(
                ViewerToolbarFit::Full,
                rem,
                signed,
                digits,
                true,
                scale_label,
            ) + rem * INLINE_LABELS_REMS
}

/// The least toolbar width that shows `fit` (see [`viewer_toolbar_fit`]).
pub fn viewer_toolbar_form_width(
    fit: ViewerToolbarFit,
    rem: Pixels,
    signed: bool,
    digits: u32,
    edit_and_scale: bool,
    scale_label: bool,
) -> Pixels {
    let slot = if !edit_and_scale {
        edit_scale_slot_rems(fit)
    } else if fit.scale_shown() && !scale_label {
        SCALE_LABEL_REMS
    } else {
        0.
    };
    rem * (viewer_toolbar_rems(fit, signed, digits) - slot)
}

impl EventEmitter<ViewerToolbarStripEvent> for ViewerToolbarStrip {}

impl Render for ViewerToolbarStrip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.fit_preset;
        let disabled = self.disabled;
        let cad_active = self
            .cad_view_control
            .as_ref()
            .is_some_and(|control| control.read(cx).is_active());
        let fit_disabled = disabled || cad_active;
        let fit_selected = self.fit_selected && !cad_active;
        let icon_color = if disabled || cad_active {
            cx.theme().muted_foreground.opacity(0.5)
        } else {
            cx.theme().button_foreground
        };

        let fit_page_hint = fit_page_double_click_hint(self.page_view_mode);
        let fit_controls = ButtonGroup::new(FIT_BUTTON_GROUP_ID)
            .outline()
            // This revision propagates disabled state only to children added
            // after `disabled`, so the order is part of the compatibility seam.
            .disabled(fit_disabled)
            .child(accessible_described_icon_button(
                Button::new(FIT_WIDTH_ID)
                    .debug_selector(|| FIT_WIDTH_ID.into())
                    .accessibility_id(FIT_WIDTH_ID)
                    .tooltip_with_description("Fit Width", FIT_WIDTH_DOUBLE_CLICK_HINT, None)
                    .child(fit_width_icon(icon_color))
                    .selected(fit_selected && selected == FitPreset::Width)
                    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                        this.handle_fit_click(FitPreset::Width, event, cx);
                    })),
                "Fit Width",
                FIT_WIDTH_DOUBLE_CLICK_HINT,
            ))
            .child(accessible_described_icon_button(
                Button::new(FIT_PAGE_ID)
                    .debug_selector(|| FIT_PAGE_ID.into())
                    .accessibility_id(FIT_PAGE_ID)
                    .tooltip_with_description("Fit Page", fit_page_hint, None)
                    .child(fit_page_icon(icon_color))
                    .selected(fit_selected && selected == FitPreset::Page)
                    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                        this.handle_fit_click(FitPreset::Page, event, cx);
                    })),
                "Fit Page",
                fit_page_hint,
            ));

        let signed = self.signatures.is_some();
        let edit_and_scale = self.edit_pdf.is_some();
        let scale_label = self.scale_label();

        self.rem.set(window.rem_size());
        let fit = viewer_toolbar_fit(
            self.width.get(),
            window.rem_size(),
            signed,
            self.page_digits,
            edit_and_scale,
            scale_label,
        );
        let inline_labels = viewer_toolbar_inline_labels(
            self.width.get(),
            window.rem_size(),
            signed,
            self.page_digits,
            edit_and_scale,
            scale_label,
        );
        let row_height = crate::layout_metrics::BAR;
        // The narrowest form halves the gaps between groups and the edge
        // insets.
        let half = fit.narrowest();
        if let Some(navigator) = &self.page_navigator {
            navigator.update(cx, |navigator, cx| navigator.set_fit(fit.navigator(), cx));
        }
        if let Some(zoom) = &self.zoom_control {
            let toolbar = cx.entity().downgrade();
            let extras = crate::zoom_control::ZoomMenuExtras {
                steps: fit.steps_in_menu(),
                icon_only: fit == ViewerToolbarFit::Narrowest,
                fit: (fit.fit_in_menu() && !fit_disabled).then(|| {
                    crate::zoom_control::ZoomMenuFit {
                        selected: fit_selected.then_some(selected),
                        on_fit: Rc::new(move |preset, cx| {
                            let _ = toolbar.update(cx, |toolbar, cx| {
                                toolbar.select_fit_preset(preset, cx);
                            });
                        }),
                    }
                }),
            };
            zoom.update(cx, |zoom, cx| zoom.set_menu_extras(extras, cx));
        }
        let page_view_menu = (fit.view_menu() && self.single_page_control.is_some())
            .then(|| self.render_page_view_menu(disabled || cad_active, cx));
        let split_toggle = self
            .split_view
            .filter(|_| page_view_menu.is_none())
            .map(|on| self.render_split_view(on, disabled, cx));

        // Edit PDF and the page's Scale sit at the leading edge, after
        // Undo and Redo. While the toolbar is wide, a short text names each.
        let edit_pdf = self.edit_pdf.map(|on| {
            let muted = cx.theme().muted_foreground;
            let inline_text = |id: &'static str, text: &'static str| {
                div()
                    .debug_selector(|| id.into())
                    .text_sm()
                    .text_color(muted)
                    .whitespace_nowrap()
                    .child(text)
            };
            let control = h_flex()
                .gap_1()
                .items_center()
                .flex_shrink_0()
                .when(inline_labels, |group| {
                    group.child(inline_text(EDIT_INLINE_LABEL_ID, "Edit:"))
                })
                .child(self.render_edit_pdf(on, disabled, cx));
            let scale = self.scale.clone().map(|scale| {
                h_flex()
                    .gap_1()
                    .items_center()
                    .flex_shrink_0()
                    .when(inline_labels, |group| {
                        group.child(inline_text(SCALE_INLINE_LABEL_ID, "Scale:"))
                    })
                    .child(self.render_scale_control(scale, fit, disabled, cx))
            });
            h_flex()
                .map(|slot| {
                    if fit.narrowest() {
                        slot.gap_1()
                    } else {
                        slot.gap_2()
                    }
                })
                .flex_shrink_0()
                .whitespace_nowrap()
                .items_center()
                .child(control)
                .children(scale)
        });
        let has_signatures = self.signatures.is_some();
        let history = self.render_history(fit);
        // The shield alone, coloured by the verdict; its tooltip says what
        // it means, and a click lists the signatures.
        let signatures = self.signatures.map(|status| {
            let theme = cx.theme();
            let (icon, color, label) = match status {
                SignatureStatus::Checking => (
                    crate::application_assets::SIGNATURE_UNVERIFIED_ICON,
                    theme.muted_foreground,
                    "Checking signatures…",
                ),
                SignatureStatus::Checked(Verdict::Valid) => (
                    crate::application_assets::SIGNATURE_VALID_ICON,
                    theme.success,
                    "Signed",
                ),
                SignatureStatus::Checked(Verdict::Unverified) => (
                    crate::application_assets::SIGNATURE_UNVERIFIED_ICON,
                    theme.warning,
                    "Signer not verified",
                ),
                SignatureStatus::Checked(Verdict::Invalid) => (
                    crate::application_assets::SIGNATURE_INVALID_ICON,
                    theme.danger,
                    "Signature invalid",
                ),
            };
            // A checked document's second line: what the verdict means,
            // and that a click lists the signatures.
            let hint = match status {
                SignatureStatus::Checking => None,
                SignatureStatus::Checked(Verdict::Valid) => {
                    Some("The signatures are valid. Click for details")
                }
                SignatureStatus::Checked(Verdict::Unverified) => {
                    Some("A signer's identity can't be verified. Click for details")
                }
                SignatureStatus::Checked(Verdict::Invalid) => {
                    Some("The PDF changed after signing. Click for details")
                }
            };
            let button = Button::new(VIEWER_SIGNATURES_ID)
                .debug_selector(|| VIEWER_SIGNATURES_ID.into())
                .accessibility_id(VIEWER_SIGNATURES_ID)
                .ghost()
                .icon(Icon::default().path(icon).text_color(color))
                .disabled(disabled)
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                    cx.emit(ViewerToolbarStripEvent::SignaturesRequested);
                }));
            match hint {
                Some(hint) => accessible_described_icon_button(
                    button.tooltip_with_description(label, hint, None),
                    label,
                    hint,
                ),
                None => accessible_icon_button(button.tooltip(label), label),
            }
        });
        let width = self.width.clone();
        let page_digits = self.page_digits;
        let toolbar = cx.entity().downgrade();

        let history_slot = h_flex()
            .id(VIEWER_HISTORY_GROUP_ID)
            .debug_selector(|| VIEWER_HISTORY_GROUP_ID.into())
            .flex_shrink_0()
            .child(history);
        let pages_slot = self.page_navigator.clone().map(|navigator| {
            // No frame: only the page field has its input box, and the
            // page buttons, when shown, have frames of their own.
            h_flex()
                .h_8()
                .items_center()
                .id(VIEWER_PAGES_GROUP_ID)
                .debug_selector(|| VIEWER_PAGES_GROUP_ID.into())
                .flex_shrink_0()
                .child(navigator)
        });
        let zoom_slot = self.zoom_control.clone().map(|control| {
            crate::toolbar_group::toolbar_group(cx)
                .id(VIEWER_ZOOM_GROUP_ID)
                .debug_selector(|| VIEWER_ZOOM_GROUP_ID.into())
                .flex_shrink_0()
                .child(control)
        });
        let fit_slot = (!fit.fit_in_menu()).then(|| h_flex().flex_shrink_0().child(fit_controls));
        let page_views = page_view_menu.is_none().then(|| {
            let view = |control: Entity<PageViewControl>| {
                h_flex().flex_shrink_0().child(control).into_any_element()
            };
            let mut slots = vec![
                h_flex()
                    .flex_shrink_0()
                    .child(self.continuous_control.clone())
                    .into_any_element(),
            ];
            for control in [
                self.single_page_control.clone(),
                self.two_pages_continuous_control.clone(),
                self.two_pages_control.clone(),
            ]
            .into_iter()
            .flatten()
            {
                slots.push(view(control));
            }
            if let Some(toggle) = split_toggle {
                slots.push(h_flex().flex_shrink_0().child(toggle).into_any_element());
            }
            slots
        });

        h_flex()
            .on_prepaint(move |bounds, window, cx| {
                // Whether the toolbar is compact follows the width laid
                // out.
                let band = |width: Pixels| {
                    (
                        viewer_toolbar_fit(
                            width,
                            window.rem_size(),
                            signed,
                            page_digits,
                            edit_and_scale,
                            scale_label,
                        ),
                        viewer_toolbar_inline_labels(
                            width,
                            window.rem_size(),
                            signed,
                            page_digits,
                            edit_and_scale,
                            scale_label,
                        ),
                    )
                };
                let previous = band(width.replace(bounds.size.width));
                if previous != band(bounds.size.width) {
                    let toolbar = toolbar.clone();
                    window.defer(cx, move |_, cx| {
                        toolbar.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            })
            .id(VIEWER_TOOLBAR_ID)
            .debug_selector(|| VIEWER_TOOLBAR_ID.into())
            .tab_group()
            .w_full()
            // A bar: 8 + 32 + 8, its line drawn inside.
            .h(crate::layout_metrics::scaled(row_height))
            .flex_shrink_0()
            .min_w_0()
            .bg(cx.theme().background)
            .relative()
            .track_focus(&self.focus_handle)
            .child(crate::layout_metrics::inside_line(
                crate::layout_metrics::Edge::Bottom,
                cx.theme().border,
            ))
            .child(
                h_flex()
                    .id(VIEWER_TOOLBAR_SCROLL_ID)
                    .debug_selector(|| VIEWER_TOOLBAR_SCROLL_ID.into())
                    .w_full()
                    .min_w_0()
                    // Some form always fits: side panels give way before
                    // the toolbar gets narrower than the narrowest form.
                    // So the toolbar never scrolls; it clips only while a
                    // panel slides in or out.
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .id(VIEWER_TOOLBAR_CONTENT_ID)
                            .debug_selector(|| VIEWER_TOOLBAR_CONTENT_ID.into())
                            .w_auto()
                            .min_w_full()
                            .flex_shrink_0()
                            .justify_center()
                            .items_center()
                            // Alike in every form: two groups. The left
                            // group holds Undo, Redo, Edit PDF and the
                            // Scale; the right group holds the page
                            // navigator, zoom, fit and page layout, then
                            // the signatures button, flush with the right
                            // edge. The free space is between the groups.
                            .justify_between()
                            .child(
                                h_flex()
                                    .id(VIEWER_TOOLBAR_LEFT_ID)
                                    .debug_selector(|| VIEWER_TOOLBAR_LEFT_ID.into())
                                    .flex_shrink_0()
                                    .items_center()
                                    .map(|slot| {
                                        if half {
                                            slot.pl_1().gap_1()
                                        } else {
                                            slot.pl_2().gap_2()
                                        }
                                    })
                                    .child(history_slot)
                                    .children(edit_pdf),
                            )
                            .child(
                                h_flex()
                                    .id(VIEWER_TOOLBAR_RIGHT_ID)
                                    .debug_selector(|| VIEWER_TOOLBAR_RIGHT_ID.into())
                                    .flex_shrink_0()
                                    .items_center()
                                    // The controls' own inset is the gap before the signatures.
                                    // The edge inset, unless the controls'
                                    // own inset ends the toolbar.
                                    .when(has_signatures, |slot| {
                                        if half { slot.pr_1() } else { slot.pr_2() }
                                    })
                                    .child(
                                        h_flex()
                                            .id(VIEWER_TOOLBAR_CONTROLS_ID)
                                            .debug_selector(|| VIEWER_TOOLBAR_CONTROLS_ID.into())
                                            .flex_shrink_0()
                                            .justify_center()
                                            .items_center()
                                            // The edge inset matches the gap between groups,
                                            // the grid's unit; the narrowest form halves
                                            // both.
                                            .map(|controls| {
                                                if half {
                                                    controls.gap_1().px_1()
                                                } else {
                                                    controls.gap_2().px_2()
                                                }
                                            })
                                            .py_1()
                                            .children(pages_slot)
                                            .children(zoom_slot)
                                            .child(
                                                h_flex()
                                                    .id(VIEWER_PAGE_LAYOUT_ID)
                                                    .debug_selector(|| VIEWER_PAGE_LAYOUT_ID.into())
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .map(|layout| {
                                                        if half {
                                                            layout.gap_1()
                                                        } else {
                                                            layout.gap_2()
                                                        }
                                                    })
                                                    // Narrow, the fit presets are in the
                                                    // zoom menu.
                                                    .children(fit_slot)
                                                    // Narrower still, one menu button holds
                                                    // the page views.
                                                    .children(page_view_menu)
                                                    .children(page_views.into_iter().flatten())
                                                    .when_some(
                                                        self.cad_view_control.clone(),
                                                        |toolbar, control| {
                                                            toolbar.child(
                                                                h_flex()
                                                                    .flex_shrink_0()
                                                                    .child(control),
                                                            )
                                                        },
                                                    ),
                                            ),
                                    )
                                    .children(signatures),
                            ),
                    ),
            )
    }
}
