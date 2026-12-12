use std::{cell::Cell, collections::HashMap, rc::Rc};

use gpui::{
    Anchor, App, AppContext as _, Bounds, ClickEvent, Context, DispatchPhase, Entity, EventEmitter,
    FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    accesskit::Live, canvas, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, ElementExt as _, Icon, IconName, Selectable as _,
    Sizable as _, StyledExt as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    dialog::Cancel,
    h_flex,
    popover::Popover,
    select::{Select, SelectEvent, SelectState},
    tab::{Tab, TabBar},
    v_flex,
};

use crate::accessible_button::{
    accessible_described_icon_button, accessible_icon_button, close_icon_button,
};
use crate::application_assets::NEW_DOCUMENT_ICON;
use crate::template_preview::{
    PaperOrientation, TemplatePreview, group_by_paper_size, orientation_toggle,
    template_control_row, template_preview_card,
};

pub const DOCUMENT_TAB_BAR_ID: &str = "document-tab-bar";
pub const DOCUMENT_TAB_SURFACE_ID: &str = "document-tab-surface";
pub const DOCUMENT_TAB_LIST_ID: &str = "document-tab-list";
pub const DOCUMENT_TAB_CONTENT_ID: &str = "document-tab-content";
pub const DOCUMENT_TAB_ACTIONS_ID: &str = "document-tab-actions";
pub const DOCUMENT_TAB_OPEN_ID: &str = "document-tab-open";
pub const TEMPLATE_CONTROL_GROUP_ID: &str = "document-tab-template-controls";
pub const TEMPLATE_PRIMARY_ID: &str = "document-tab-new-pdf";
pub const TEMPLATE_PICKER_ID: &str = "document-tab-template-picker";
/// The template menu button's tooltip and accessible label, and the title of
/// the panel it opens.
pub const TEMPLATE_PICKER_LABEL: &str = "Select default template";
pub const TEMPLATE_PICKER_POPOVER_ID: &str = "template-picker";
pub const TEMPLATE_MANAGE_ID: &str = "template-picker-manage";
pub const TEMPLATE_PICKER_CLOSE_ID: &str = "template-picker-close";
pub const TEMPLATE_SAVE_DOCUMENT_ID: &str = "template-picker-save-document";
pub const TEMPLATE_PICKER_LIST_ID: &str = "template-picker-list";
pub const TEMPLATE_PICKER_PREVIEW_ID: &str = "template-picker-preview";
pub const TEMPLATE_PICKER_PAPER_SIZE_ID: &str = "template-picker-paper-size";
pub const TEMPLATE_PICKER_ORIENTATION_ID: &str = "template-picker-orientation";
/// Electron's picker is 560 px wide; the native footer's extra Save Document
/// as Template action needs a little more room.
/// Wide enough that each half keeps the 348px the list had beside the old
/// fixed 240px preview, so descriptions do not wrap and six rows still fit.
pub const TEMPLATE_PICKER_WIDTH: f32 = 708.;
/// Each of the picker's two equal columns, either side of the 12px gap.
pub const TEMPLATE_PICKER_COLUMN_WIDTH: f32 = (TEMPLATE_PICKER_WIDTH - 12.) / 2.;
pub const DOCUMENT_TAB_LIST_ACCESSIBLE_NAME: &str = "Open documents";
pub const DOCUMENT_TAB_REORDER_STATUS_ID: &str = "document-tab-reorder-status";
pub const DOCUMENT_TAB_REORDER_KEYSHORTCUTS: &str = "Alt+Shift+ArrowLeft Alt+Shift+ArrowRight";
pub const DOCUMENT_TAB_REORDER_DESCRIPTION: &str = if cfg!(target_os = "macos") {
    "Drag to reorder. Press ⌥⇧← or ⌥⇧→ to move this tab."
} else {
    "Drag to reorder. Press Alt+Shift+Left or Alt+Shift+Right to move this tab."
};
pub const DOCUMENT_TAB_POINTER_DRAG_THRESHOLD: f64 = 6.;
pub const DOCUMENT_TAB_POINTER_PRIMARY_GAP: &str =
    "GPUI exposes one native mouse pointer and no browser-style isPrimary flag";
pub const DOCUMENT_TAB_POINTER_CANCEL_GAP: &str = "GPUI exposes mouse up and Escape but no public pointer-cancel, resize, or visibility event parity seam";
pub const DOCUMENT_TAB_POINTER_AUTOSCROLL_GAP: &str = "Electron leaves dnd-kit ancestor auto-scroll enabled; the GPUI edge-scroll surface is deferred";
pub const DIRTY_CLOSE_CONFIRMATION_ID: &str = "confirmation-popover";
pub const DIRTY_CLOSE_TITLE_ID: &str = "dirty-close-confirmation-title";
pub const DIRTY_CLOSE_DESCRIPTION_ID: &str = "dirty-close-confirmation-description";
pub const DIRTY_CLOSE_CANCEL_ID: &str = "dirty-close-confirmation-cancel";
pub const DIRTY_CLOSE_DISCARD_ID: &str = "dirty-close-confirmation-discard";
pub const DIRTY_CLOSE_SAVE_ID: &str = "dirty-close-confirmation-save";
pub const DIRTY_CLOSE_DESCRIPTION: &str =
    "Your changes will be lost if you close this tab without saving.";
/// The smallest cap that preserves the frozen 380 px strip with its existing
/// dirty `structural-details` label. Electron requests truncation but declares
/// no per-tab pixel cap, so this is an explicit reversible native mapping.
pub const DOCUMENT_TAB_MAX_WIDTH: f32 = 190.;
const DOCUMENT_TAB_CLOSE_SIZE: f32 = 24.;
pub const DOCUMENT_TAB_HOVER_MASK_WIDTH: f32 = 34.;
pub const DOCUMENT_TAB_HOVER_MASK_SOLID_TAIL: f32 = 14.;
pub const DOCUMENT_TAB_CLOSE_FOCUS_MASK_GAP: &str =
    "Pinned GPUI Component Button does not expose its internal FocusHandle to sibling content";

pub fn dirty_close_title(document_name: &str) -> String {
    format!("Save changes to {document_name}?")
}

pub fn document_tab_id(tab_id: &str) -> String {
    format!("document-tab-{tab_id}")
}

pub fn document_tab_close_id(tab_id: &str) -> String {
    format!("document-tab-close-{tab_id}")
}

pub fn document_tab_label_id(tab_id: &str) -> String {
    format!("document-tab-label-{tab_id}")
}

pub fn document_tab_hover_mask_id(tab_id: &str) -> String {
    format!("document-tab-hover-mask-{tab_id}")
}

pub fn document_tab_drag_id(tab_id: &str) -> String {
    format!("document-tab-drag-{tab_id}")
}

pub fn document_tab_drop_target_id(tab_id: &str) -> String {
    format!("document-tab-drop-target-{tab_id}")
}

pub fn document_tab_close_accessible_label(document_name: &str) -> String {
    format!("Close {document_name}")
}

fn document_tab_group_id(tab_id: &str) -> String {
    format!("document-tab-group-{tab_id}")
}

pub fn format_document_tab_label(document_name: &str) -> &str {
    let Some(suffix) = document_name.get(document_name.len().saturating_sub(4)..) else {
        return document_name;
    };
    if suffix.eq_ignore_ascii_case(".pdf") {
        let label = &document_name[..document_name.len() - 4];
        if !label.is_empty() {
            return label;
        }
    }
    document_name
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TemplateDefinition {
    pub id: &'static str,
    pub name: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemplateCatalogItem {
    pub id: String,
    pub name: String,
    pub preview: TemplatePreview,
}

impl TemplateCatalogItem {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            preview: TemplatePreview::for_built_in(&id),
            id,
            name: name.into(),
        }
    }

    pub fn with_preview(mut self, preview: TemplatePreview) -> Self {
        self.preview = preview;
        self
    }
}

impl From<TemplateDefinition> for TemplateCatalogItem {
    fn from(template: TemplateDefinition) -> Self {
        Self::new(template.id, template.name)
    }
}

pub fn template_picker_item_id(template_id: &str) -> String {
    format!("template-picker-item-{template_id}")
}

/// Built-in templates in `template_library::BUILT_IN_TEMPLATE_IDS` order: each
/// paper at A3 landscape, then at A4 portrait.
pub const BUILT_IN_TEMPLATES: [TemplateDefinition; 12] = [
    TemplateDefinition {
        id: "built-in-blank",
        name: "Blank Paper",
    },
    TemplateDefinition {
        id: "built-in-dots",
        name: "Dot Grid",
    },
    TemplateDefinition {
        id: "built-in-grid",
        name: "Square Grid",
    },
    TemplateDefinition {
        id: "built-in-lined",
        name: "Ruled Paper",
    },
    TemplateDefinition {
        id: "built-in-isometric",
        name: "Isometric Grid",
    },
    TemplateDefinition {
        id: "built-in-triangle",
        name: "Triangle Grid",
    },
    TemplateDefinition {
        id: "built-in-blank-a4",
        name: "Blank Paper",
    },
    TemplateDefinition {
        id: "built-in-dots-a4",
        name: "Dot Grid",
    },
    TemplateDefinition {
        id: "built-in-grid-a4",
        name: "Square Grid",
    },
    TemplateDefinition {
        id: "built-in-lined-a4",
        name: "Ruled Paper",
    },
    TemplateDefinition {
        id: "built-in-isometric-a4",
        name: "Isometric Grid",
    },
    TemplateDefinition {
        id: "built-in-triangle-a4",
        name: "Triangle Grid",
    },
];

pub const TEMPLATE_ITEM_IDS: [&str; 12] = [
    "template-picker-item-built-in-blank",
    "template-picker-item-built-in-dots",
    "template-picker-item-built-in-grid",
    "template-picker-item-built-in-lined",
    "template-picker-item-built-in-isometric",
    "template-picker-item-built-in-triangle",
    "template-picker-item-built-in-blank-a4",
    "template-picker-item-built-in-dots-a4",
    "template-picker-item-built-in-grid-a4",
    "template-picker-item-built-in-lined-a4",
    "template-picker-item-built-in-isometric-a4",
    "template-picker-item-built-in-triangle-a4",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentDocumentTab {
    pub id: String,
    pub name: String,
    pub dirty: bool,
}

/// What asked for a document from a template. Only the primary button does:
/// the picker chooses the default template and makes no document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TemplateCreationOrigin {
    Primary,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TemplateCreationEvent {
    pub template_id: String,
    pub origin: TemplateCreationOrigin,
    /// The paper turned this way, when the picker turned it from the
    /// template's own orientation.
    pub orientation: Option<PaperOrientation>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveDocumentAsTemplateCommand {
    pub tab_id: String,
    pub document_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DocumentTabBarCommand {
    ManageTemplates,
    SaveDocumentAsTemplate(SaveDocumentAsTemplateCommand),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TemplateSplitEvent {
    OpenChanged(bool),
    /// The picker made `template_id`, turned to `orientation` when that
    /// turns its paper, the default template.
    DefaultChanged {
        template_id: String,
        orientation: Option<PaperOrientation>,
    },
    CreateRequested {
        template_id: String,
        origin: TemplateCreationOrigin,
        /// The paper turned this way, when the picker turned it from the
        /// template's own orientation.
        orientation: Option<PaperOrientation>,
    },
    ManageRequested,
    SaveDocumentAsTemplateRequested,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentTabActivationOrigin {
    Pointer,
    Keyboard,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DocumentTabEvent {
    Selected {
        tab_id: String,
        origin: DocumentTabActivationOrigin,
    },
    CleanClosed {
        tab_id: String,
        was_active: bool,
        post_close_active_tab_id: Option<String>,
    },
    DirtyCloseDeferred {
        tab_id: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentTabReorderEvent {
    pub tab_id: String,
    pub from_ix: usize,
    pub to_ix: usize,
    pub origin: DocumentTabReorderOrigin,
    pub announcement: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentTabReorderOrigin {
    Keyboard,
    Pointer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocumentTabPointerDragState {
    pub tab_id: String,
    pub start: Point<Pixels>,
    pub current: Point<Pixels>,
    pub activated: bool,
    pub over_tab_id: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirtyCloseConfirmationIntent {
    Cancel,
    Discard,
    Save,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirtyCloseConfirmationEvent {
    pub tab_id: String,
    pub intent: DirtyCloseConfirmationIntent,
}

/// Owns the retained picker state and emits semantic template intents without
/// creating, naming, selecting, or closing document tabs.
///
/// The primary button makes a document from the default template; the picker
/// (Select default template) chooses that default. A choice there, of a
/// template, paper size or orientation, is the default at once.
pub struct TemplateSplitControl {
    picker_open: bool,
    templates: Vec<TemplateCatalogItem>,
    /// The default template: what the primary button makes.
    last_template_id: String,
    /// The way the default template is turned, when it is not its own way.
    default_orientation: Option<PaperOrientation>,
    /// The paper size whose templates the picker lists.
    paper_size: String,
    /// Created on first render, which owns the window a Select needs.
    paper_size_select: Option<Entity<SelectState<Vec<SharedString>>>>,
    paper_size_select_synced: Option<(Vec<SharedString>, SharedString)>,
    _paper_size_subscription: Option<Subscription>,
    /// Which way the listed paper is turned: the default template's way.
    orientation: PaperOrientation,
    creating: bool,
    save_document_enabled: bool,
    picker_bottom: Rc<Cell<Pixels>>,
    picker_focus: FocusHandle,
    /// Holds the template rows, so arrow keys stay among them.
    picker_list_focus: FocusHandle,
}

impl TemplateSplitControl {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let templates = BUILT_IN_TEMPLATES.map(TemplateCatalogItem::from).to_vec();
        let paper_size = templates[0].preview.paper_size();
        let orientation = templates[0]
            .preview
            .orientation()
            .unwrap_or(PaperOrientation::Landscape);
        Self {
            picker_open: false,
            templates,
            last_template_id: BUILT_IN_TEMPLATES[0].id.into(),
            default_orientation: None,
            orientation,
            paper_size,
            paper_size_select: None,
            paper_size_select_synced: None,
            _paper_size_subscription: None,
            creating: false,
            save_document_enabled: false,
            picker_bottom: Rc::default(),
            picker_focus: cx.focus_handle(),
            picker_list_focus: cx.focus_handle(),
        }
    }

    /// The paper sizes among the templates, in the order the picker offers
    /// them: standard sheets, then custom sizes, then imported PDFs.
    pub fn paper_sizes(&self) -> Vec<String> {
        group_by_paper_size(self.templates.iter().map(|template| &template.preview))
            .into_iter()
            .map(|(size, _)| size)
            .collect()
    }

    /// The paper size whose templates the picker lists.
    pub fn paper_size(&self) -> &str {
        &self.paper_size
    }

    /// The templates the picker lists for its paper size.
    pub fn visible_templates(&self) -> Vec<&TemplateCatalogItem> {
        self.templates
            .iter()
            .filter(|template| template.preview.paper_size() == self.paper_size)
            .collect()
    }

    /// Which way the picker turns the listed paper: the default template's
    /// way.
    pub fn orientation(&self) -> PaperOrientation {
        self.orientation
    }

    /// The way the default template is turned, when it is not its own way:
    /// how the primary button makes it.
    pub fn default_orientation(&self) -> Option<PaperOrientation> {
        self.default_orientation
    }

    /// Turns the listed paper, and the default template with it.
    pub fn set_orientation(&mut self, orientation: PaperOrientation, cx: &mut Context<Self>) {
        if self.orientation != orientation {
            self.orientation = orientation;
            let id = self.last_template_id.clone();
            self.make_default(id, cx);
        }
    }

    /// Whether the default template's paper can be turned: imported PDFs
    /// keep their own pages.
    pub fn orientation_available(&self) -> bool {
        self.template(&self.last_template_id)
            .preview
            .orientation()
            .is_some()
    }

    fn template(&self, template_id: &str) -> &TemplateCatalogItem {
        self.templates
            .iter()
            .find(|template| template.id == template_id)
            .unwrap_or(&self.templates[0])
    }

    /// The template's own orientation, which a paper size starts with.
    fn natural_orientation(&self, template_id: &str) -> PaperOrientation {
        self.template(template_id)
            .preview
            .orientation()
            .unwrap_or(self.orientation)
    }

    /// The orientation to create `template_id` with, when the picker turned
    /// its paper.
    fn turned_orientation(&self, template_id: &str) -> Option<PaperOrientation> {
        let natural = self.template(template_id).preview.orientation()?;
        (natural != self.orientation).then_some(self.orientation)
    }

    fn paper_size_of(&self, template_id: &str) -> String {
        self.template(template_id).preview.paper_size()
    }

    /// Makes `template_id` the default template, turned the way the picker
    /// shows its paper, and says so.
    fn make_default(&mut self, template_id: String, cx: &mut Context<Self>) {
        let template_id = self.template(&template_id).id.clone();
        self.default_orientation = self.turned_orientation(&template_id);
        self.paper_size = self.paper_size_of(&template_id);
        self.last_template_id = template_id.clone();
        cx.emit(TemplateSplitEvent::DefaultChanged {
            template_id,
            orientation: self.default_orientation,
        });
        cx.notify();
    }

    /// Makes `template_id` the default template, turned the way the picker
    /// shows the listed paper: a click on its row.
    pub fn select_template(&mut self, template_id: &str, cx: &mut Context<Self>) {
        if template_id == self.last_template_id {
            return;
        }
        self.make_default(template_id.to_owned(), cx);
    }

    /// Lists the templates of `paper_size` and makes the one most like the
    /// default the new default: the same template name (Dot Grid A3 → Dot
    /// Grid A4), else the same pattern, else the first in that size. It is
    /// turned the way its templates are.
    pub fn select_paper_size(&mut self, paper_size: &str, cx: &mut Context<Self>) {
        if paper_size == self.paper_size {
            return;
        }
        let current = self.template(&self.last_template_id).clone();
        let candidates = self
            .templates
            .iter()
            .filter(|template| template.preview.paper_size() == paper_size)
            .collect::<Vec<_>>();
        let Some(first) = candidates.first() else {
            return;
        };
        let successor = candidates
            .iter()
            .find(|template| template.name == current.name)
            .or_else(|| {
                candidates.iter().find(|template| {
                    template.preview.pattern_kind() == current.preview.pattern_kind()
                })
            })
            .unwrap_or(first)
            .id
            .clone();
        self.orientation = self.natural_orientation(&successor);
        self.make_default(successor, cx);
    }

    fn sync_paper_size_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let select = match &self.paper_size_select {
            Some(select) => select.clone(),
            None => {
                let select =
                    cx.new(|cx| SelectState::new(Vec::<SharedString>::new(), None, window, cx));
                self._paper_size_subscription = Some(cx.subscribe_in(
                    &select,
                    window,
                    |control, _, event: &SelectEvent<Vec<SharedString>>, _, cx| {
                        if let SelectEvent::Confirm(Some(paper_size)) = event {
                            control.select_paper_size(paper_size, cx);
                        }
                    },
                ));
                self.paper_size_select = Some(select.clone());
                select
            }
        };
        let wanted = (
            self.paper_sizes()
                .into_iter()
                .map(SharedString::from)
                .collect::<Vec<_>>(),
            SharedString::from(self.paper_size.clone()),
        );
        if self.paper_size_select_synced.as_ref() == Some(&wanted) {
            return;
        }
        select.update(cx, |select, cx| {
            select.set_items(wanted.0.clone(), window, cx);
            select.set_selected_value(&wanted.1, window, cx);
        });
        self.paper_size_select_synced = Some(wanted);
    }

    pub fn is_picker_open(&self) -> bool {
        self.picker_open
    }

    pub fn templates(&self) -> &[TemplateCatalogItem] {
        &self.templates
    }

    /// The template the picker shows selected: the default template.
    pub fn selected_template_id(&self) -> String {
        self.last_template_id.clone()
    }

    /// The default template: what the primary button makes.
    pub fn last_template_id(&self) -> String {
        self.last_template_id.clone()
    }

    pub fn is_creating(&self) -> bool {
        self.creating
    }

    pub fn picker_focus_handle(&self) -> FocusHandle {
        self.picker_focus.clone()
    }

    pub fn set_creating(&mut self, creating: bool, cx: &mut Context<Self>) {
        if self.creating == creating {
            return;
        }
        self.creating = creating;
        cx.notify();
    }

    pub fn set_save_document_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.save_document_enabled == enabled {
            return;
        }
        self.save_document_enabled = enabled;
        cx.notify();
    }

    /// Takes the library's templates and its default: the last-used template,
    /// turned to `default_orientation` when that turns its paper.
    pub fn apply_template_catalog(
        &mut self,
        templates: Vec<TemplateCatalogItem>,
        durable_last_used_id: impl Into<String>,
        default_orientation: Option<PaperOrientation>,
        cx: &mut Context<Self>,
    ) {
        if templates.is_empty() {
            return;
        }
        let requested = durable_last_used_id.into();
        let last_used = templates
            .iter()
            .find(|template| template.id == requested)
            .unwrap_or(&templates[0])
            .clone();
        self.templates = templates;
        self.paper_size = last_used.preview.paper_size();
        let natural = last_used.preview.orientation();
        self.default_orientation =
            default_orientation.filter(|orientation| natural.is_some_and(|n| n != *orientation));
        if let Some(natural) = natural {
            self.orientation = self.default_orientation.unwrap_or(natural);
        }
        self.last_template_id = last_used.id;
        cx.notify();
    }

    /// What the primary button makes: a document from the default template.
    pub fn last_template_label(&self) -> String {
        format!(
            "New {} document",
            self.template(&self.last_template_id).name
        )
    }

    /// The primary button's tooltip and accessible label: what a click
    /// makes, from the default template.
    pub fn last_template_tooltip(&self) -> String {
        format!(
            "New from template: {}",
            self.template(&self.last_template_id).name
        )
    }

    /// The primary button tooltip's second line: the default template's
    /// paper size, orientation and pattern, worded as the picker's row is.
    pub fn last_template_description(&self) -> String {
        let template = self.template(&self.last_template_id);
        match self.default_orientation {
            Some(orientation) => template.preview.oriented(orientation).detail(),
            None => template.preview.detail(),
        }
    }

    /// Creates a document from the default template, as the primary button
    /// does.
    pub fn create_from_last_template(&mut self, cx: &mut Context<Self>) {
        let template_id = self.template(&self.last_template_id).id.clone();
        self.picker_open = false;
        cx.emit(TemplateSplitEvent::CreateRequested {
            template_id,
            origin: TemplateCreationOrigin::Primary,
            orientation: self.default_orientation,
        });
        cx.notify();
    }
}

/// The key context of Select default template's rows.
pub const TEMPLATE_PICKER_LIST_CONTEXT: &str = "TemplatePickerList";

/// Frees Up, Down, Enter and Space among the template rows. The panel opens
/// inside the document workspace, whose bindings for those keys (scroll the
/// page, finish a path) would otherwise take them before the rows' own key
/// handling: Up and Down move among the rows, Enter and Space choose one.
pub fn bind_template_picker_keys(cx: &mut App) {
    cx.bind_keys(
        ["up", "down", "enter", "space"].map(|key| {
            gpui::KeyBinding::new(key, gpui::NoAction, Some(TEMPLATE_PICKER_LIST_CONTEXT))
        }),
    );
}

/// Moves keyboard focus to the next (`forward`) or previous template row in
/// `list`, staying among the rows.
fn focus_adjacent_row(list: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
    if !list.contains_focused(window, cx) {
        return;
    }
    if forward {
        window.focus_next(cx);
    } else {
        window.focus_prev(cx);
    }
    if !list.contains_focused(window, cx) {
        // Past the first or last row: stay on it.
        if forward {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
    }
}

impl EventEmitter<TemplateSplitEvent> for TemplateSplitControl {}

impl Render for TemplateSplitControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::overlay_state::begin_overlay_render(cx);
        self.sync_paper_size_select(window, cx);
        let primary_control = cx.entity().downgrade();
        // Says what a click makes: the default template's name, and below it
        // its paper, worded as the picker's row is.
        let primary_label = self.last_template_tooltip();
        let primary_description = self.last_template_description();
        let primary = accessible_described_icon_button(
            Button::new(TEMPLATE_PRIMARY_ID)
                .outline()
                .rounded_r_none()
                .debug_selector(|| TEMPLATE_PRIMARY_ID.into())
                .accessibility_id(TEMPLATE_PRIMARY_ID)
                .icon(Icon::default().path(NEW_DOCUMENT_ICON))
                .disabled(self.creating)
                .tooltip_with_description(primary_label.clone(), primary_description.clone(), None)
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = primary_control.update(cx, |control, cx| {
                        control.create_from_last_template(cx);
                    });
                }),
            primary_label,
            primary_description,
        );

        let picker = accessible_icon_button(
            Button::new(TEMPLATE_PICKER_ID)
                .outline()
                .rounded_l_none()
                .border_l_0()
                .debug_selector(|| TEMPLATE_PICKER_ID.into())
                .accessibility_id(TEMPLATE_PICKER_ID)
                // The template library, not a menu caret: it is the second
                // of two dropdowns side by side.
                .icon(Icon::default().path(crate::application_assets::TEMPLATE_LIBRARY_ICON))
                .tooltip(TEMPLATE_PICKER_LABEL),
            TEMPLATE_PICKER_LABEL,
        );

        let picker_bottom = self.picker_bottom.clone();
        let picker_control = cx.entity().downgrade();
        let picker_content_control = cx.entity().downgrade();
        let picker_open_focus = self.picker_focus.clone();
        let picker_content_focus = self.picker_focus.clone();
        let picker_list_focus = self.picker_list_focus.clone();
        let selected_template_id = self.last_template_id.clone();
        let templates = self.templates.clone();
        let visible_templates = self
            .visible_templates()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let paper_size_select = self.paper_size_select.clone();
        let orientation = self.orientation;
        let orientation_available = self.orientation_available();
        let orientation_control = cx.entity().downgrade();
        let creating = self.creating;
        let save_document_enabled = self.save_document_enabled;
        let picker = Popover::new("document-tab-template-picker-popover")
            .anchor(Anchor::TopLeft)
            .open(crate::overlay_state::sync_overlay_open("template-picker", self.picker_open, cx))
            .track_focus(&self.picker_focus)
            .on_open_change(move |open, window, cx| {
                let picker_focus = picker_open_focus.clone();
                let _ = picker_control.update(cx, |control, cx| {
                    control.picker_open = *open;
                    if *open {
                        // The default template's size, turned its way.
                        control.paper_size = control.paper_size_of(&control.last_template_id);
                        control.orientation = control.default_orientation.unwrap_or(
                            control.natural_orientation(&control.last_template_id),
                        );
                        picker_focus.focus(window, cx);
                    }
                    cx.emit(TemplateSplitEvent::OpenChanged(*open));
                    cx.notify();
                });
            })
            .trigger(picker)
            .content(move |_, window, cx| {
                let close_popover = cx.entity();
                // Reserve the popover padding and the margin on both sides.
                // Keep the list wide enough for the orientation buttons.
                let padding = gpui_component::window_paddings(window);
                let rem = window.rem_size();
                let scaled = |value| crate::layout_metrics::scaled_px(value, rem);
                let width = scaled(TEMPLATE_PICKER_WIDTH).min(
                    window.viewport_size().width - padding.left - padding.right - scaled(40.),
                );
                let height = crate::popup_placement::below_button(window, picker_bottom.get()) - scaled(24.);
                let preview_width = width - scaled(TEMPLATE_PICKER_COLUMN_WIDTH + 12.);
                let selected = templates
                    .iter()
                    .find(|template| template.id == selected_template_id)
                    .unwrap_or(&templates[0])
                    .clone();
                let selected_preview = selected.preview.oriented(orientation);
                let scroll = window.use_keyed_state("template-row-scroll", cx, |_, _| ScrollHandle::new());
                let scroll = scroll.read(cx).clone();
                let template_rows = visible_templates.clone().into_iter().enumerate().map(|(index, template)| {
                    let stable_id = template_picker_item_id(&template.id);
                    let control = picker_content_control.clone();
                    let is_selected = selected_template_id == template.id;
                    // Rows describe the paper as it would be made, turned.
                    let description = template.preview.oriented(orientation).detail();
                    // A list row's stock states, as a List's rows show them:
                    // hover fills with the list hover colour; the default
                    // template has the list's selected fill and edge, and a
                    // tick; keyboard focus draws the stock focus ring.
                    let row_colors = ButtonCustomVariant::new(cx)
                        .hover(cx.theme().list_hover)
                        .active(cx.theme().list_active);
                    let focus = crate::popup_placement::item_focus(
                        format!("focus-{stable_id}"), index, &scroll, window, cx,
                    );
                    let room = px(crate::layout_metrics::FOCUS_RING_ROOM);
                    v_flex().track_focus(&focus).tab_stop(false).flex_none().m(-room).p(room).child(accessible_icon_button(
                        Button::new(stable_id.clone())
                            .debug_selector({
                                let stable_id = stable_id.clone();
                                move || stable_id.clone()
                            })
                            .accessibility_id(stable_id)
                            .custom(row_colors)
                            .selected(is_selected)
                            .toggled(is_selected)
                            .w_full()
                            .h_auto()
                            // The edge takes a pixel of the stock padding, so
                            // a row is the same height in every state.
                            .py(crate::layout_metrics::scaled(5.))
                            .border_1()
                            .border_color(if is_selected {
                                cx.theme().list_active_border
                            } else {
                                cx.theme().transparent
                            })
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap_2()
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_start()
                                            .gap_0p5()
                                            .child(
                                                gpui::div()
                                                    .text_sm()
                                                    .font_medium()
                                                    .child(template.name.clone()),
                                            )
                                            .child(
                                                gpui::div()
                                                    .text_xs()
                                                    .whitespace_normal()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(description),
                                            ),
                                    )
                                    .when(is_selected, |row| {
                                        row.child(
                                            gpui_component::Icon::new(IconName::Check).small(),
                                        )
                                    }),
                            )
                            // A click, Enter or Space makes it the default;
                            // the picker stays open for its size and way.
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let _ = control.update(cx, |control, cx| {
                                    control.select_template(&template.id, cx);
                                });
                            }),
                        template.name.clone(),
                    ))
                }).collect::<Vec<_>>();

                let manage_control = picker_content_control.clone();
                let save_document_control = picker_content_control.clone();
                let list_key_focus = picker_list_focus.clone();

                v_flex()
                    .id(TEMPLATE_PICKER_POPOVER_ID)
                    .debug_selector(|| TEMPLATE_PICKER_POPOVER_ID.into())
                    .track_focus(&picker_content_focus)
                    .tab_group()
                    .w(width)
                    .max_h(height)
                    .gap_3()
                    .child(crate::property_controls::popover_header(
                        TEMPLATE_PICKER_LABEL,
                        close_icon_button(TEMPLATE_PICKER_CLOSE_ID, "Close").on_click(
                            move |_: &ClickEvent, window, cx| {
                                close_popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                            },
                        ),
                    ))
                    .child(
                        h_flex()
                            .min_h_0()
                            .items_stretch()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .gap_2()
                                    .when_some(paper_size_select.clone(), |column, select| {
                                        column.child(template_control_row(
                                            TEMPLATE_PICKER_PAPER_SIZE_ID,
                                            "Paper size",
                                            Select::new(&select),
                                        ))
                                    })
                                    .child(template_control_row(
                                        TEMPLATE_PICKER_ORIENTATION_ID,
                                        "Orientation",
                                        orientation_toggle(
                                            TEMPLATE_PICKER_ORIENTATION_ID,
                                            orientation,
                                            !orientation_available,
                                            {
                                                let control = orientation_control.clone();
                                                move |orientation, _, cx| {
                                                    let _ = control.update(cx, |control, cx| {
                                                        control.set_orientation(orientation, cx)
                                                    });
                                                }
                                            },
                                        ),
                                    ))
                                    .child(
                                        v_flex()
                                            .id(TEMPLATE_PICKER_LIST_ID)
                                            .debug_selector(|| TEMPLATE_PICKER_LIST_ID.into())
                                            .track_focus(&picker_list_focus)
                                            // Up and Down move among the rows;
                                            // Enter or Space chooses one. Its
                                            // key context frees those keys from
                                            // the workspace's bindings.
                                            .key_context(TEMPLATE_PICKER_LIST_CONTEXT)
                                            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                                                let forward = match event.keystroke.key.as_str() {
                                                    "down" => true,
                                                    "up" => false,
                                                    _ => return,
                                                };
                                                if event.keystroke.modifiers.modified() {
                                                    return;
                                                }
                                                focus_adjacent_row(
                                                    &list_key_focus,
                                                    forward,
                                                    window,
                                                    cx,
                                                );
                                                cx.stop_propagation();
                                            })
                                            .min_w_0()
                                            .min_h_0()
                                            // Show up to six rows. Scroll the rest.
                                            .h(crate::layout_metrics::scaled(
                                                356. + 2. * crate::layout_metrics::FOCUS_RING_ROOM,
                                            ))
                                            // The list scrolls, so it clips: room
                                            // inside its edge keeps a focused
                                            // row's ring whole.
                                            .m(px(-crate::layout_metrics::FOCUS_RING_ROOM))
                                            .p(px(crate::layout_metrics::FOCUS_RING_ROOM))
                                            .overflow_y_scroll()
                                            .track_scroll(&scroll)
                                            .gap_1()
                                            .children(template_rows),
                                    ),
                            )
                            // The preview takes the remaining width.
                            .child(
                                v_flex()
                                    .id("template-preview-scroll")
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .child(template_preview_card(
                                        &selected_preview,
                                        selected.name.clone(),
                                        TEMPLATE_PICKER_PREVIEW_ID,
                                        true,
                                        f32::from(preview_width),
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new(TEMPLATE_MANAGE_ID)
                                            .debug_selector(|| TEMPLATE_MANAGE_ID.into())
                                            .accessibility_id(TEMPLATE_MANAGE_ID)
                                            .outline()
                                            .icon(IconName::Settings2)
                                            .label("Manage Templates…")
                                            .on_click(move |_: &ClickEvent, _, cx| {
                                                let _ = manage_control.update(cx, |control, cx| {
                                                    control.picker_open = false;
                                                    cx.emit(TemplateSplitEvent::OpenChanged(false));
                                                    cx.emit(TemplateSplitEvent::ManageRequested);
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new(TEMPLATE_SAVE_DOCUMENT_ID)
                                            .debug_selector(|| TEMPLATE_SAVE_DOCUMENT_ID.into())
                                            .accessibility_id(TEMPLATE_SAVE_DOCUMENT_ID)
                                            .ghost()
                                            .label("Save Document as Template…")
                                            .disabled(creating || !save_document_enabled)
                                            .on_click(move |_: &ClickEvent, _, cx| {
                                                let _ = save_document_control.update(cx, |control, cx| {
                                                    control.picker_open = false;
                                                    cx.emit(TemplateSplitEvent::OpenChanged(false));
                                                    cx.emit(
                                                        TemplateSplitEvent::SaveDocumentAsTemplateRequested,
                                                    );
                                                    cx.notify();
                                                });
                                            }),
                                    ),
                            ),
                    )
            });

        // Join stock Buttons using public corner/edge helpers. DropdownButton's menu-only
        // API cannot host this retained Select default template Popover; keep that
        // behaviour without introducing a custom control or changing the library.
        h_flex()
            .id(TEMPLATE_CONTROL_GROUP_ID)
            .debug_selector(|| TEMPLATE_CONTROL_GROUP_ID.into())
            .flex_shrink_0()
            .child(primary)
            .child(picker)
            .on_prepaint({
                let bottom = self.picker_bottom.clone();
                move |bounds, _, _| bottom.set(bounds.bottom())
            })
    }
}

/// Owns the isolated Document Tab Bar composition and retained template state.
/// It emits deterministic experiment events and never touches production
/// document or template storage.
pub struct DocumentTabBarTemplateSeam {
    tabs: Vec<ExperimentDocumentTab>,
    active_tab_ix: usize,
    template_control: Entity<TemplateSplitControl>,
    _template_subscription: Subscription,
    picker_open: bool,
    templates: Vec<TemplateCatalogItem>,
    selected_template_id: String,
    last_template_id: String,
    creating: bool,
    creation_events: Vec<TemplateCreationEvent>,
    manage_requests: usize,
    save_document_as_template_commands: Vec<SaveDocumentAsTemplateCommand>,
    tab_events: Vec<DocumentTabEvent>,
    reorder_events: Vec<DocumentTabReorderEvent>,
    reorder_announcement: String,
    pointer_drag: Option<DocumentTabPointerDragState>,
    suppress_pointer_click_tab_id: Option<String>,
    pending_dirty_close_id: Option<String>,
    confirmation_busy: bool,
    confirmation_events: Vec<DirtyCloseConfirmationEvent>,
    confirmation_return_focus: Option<FocusHandle>,
    confirmation_needs_initial_focus: bool,
    hovered_tab_id: Option<String>,
    hovered_close_tab_id: Option<String>,
    tab_focus_handles: HashMap<String, FocusHandle>,
    tab_bounds: HashMap<String, Rc<Cell<Bounds<Pixels>>>>,
    focus_handle: FocusHandle,
    picker_focus: FocusHandle,
    confirmation_focus: FocusHandle,
    scroll_handle: ScrollHandle,
}

impl DocumentTabBarTemplateSeam {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let tabs = vec![
            ExperimentDocumentTab {
                id: "site-plan".into(),
                name: "site-plan".into(),
                dirty: false,
            },
            ExperimentDocumentTab {
                id: "structural-details".into(),
                name: "structural-details".into(),
                dirty: true,
            },
        ];
        let tab_focus_handles = tabs
            .iter()
            .map(|tab| (tab.id.clone(), cx.focus_handle()))
            .collect();
        let tab_bounds = tabs
            .iter()
            .map(|tab| (tab.id.clone(), Rc::new(Cell::new(Bounds::default()))))
            .collect();
        let template_control = cx.new(TemplateSplitControl::new);
        template_control.update(cx, |control, cx| {
            control.set_save_document_enabled(true, cx);
        });
        let picker_focus = template_control.read(cx).picker_focus_handle();
        let template_subscription = cx.subscribe(
            &template_control,
            |control, _, event: &TemplateSplitEvent, cx| {
                match event {
                    TemplateSplitEvent::OpenChanged(open) => control.picker_open = *open,
                    TemplateSplitEvent::DefaultChanged { template_id, .. } => {
                        control.selected_template_id = template_id.clone();
                        control.last_template_id = template_id.clone();
                    }
                    TemplateSplitEvent::CreateRequested {
                        template_id,
                        origin,
                        orientation,
                    } => {
                        control.create_mock_from_template(template_id, *origin, *orientation, cx);
                        return;
                    }
                    TemplateSplitEvent::ManageRequested => {
                        control.manage_requests += 1;
                        cx.emit(DocumentTabBarCommand::ManageTemplates);
                    }
                    TemplateSplitEvent::SaveDocumentAsTemplateRequested => {
                        if let Some(tab) = control.tabs.get(control.active_tab_ix) {
                            let command = SaveDocumentAsTemplateCommand {
                                tab_id: tab.id.clone(),
                                document_name: tab.name.clone(),
                            };
                            control
                                .save_document_as_template_commands
                                .push(command.clone());
                            cx.emit(DocumentTabBarCommand::SaveDocumentAsTemplate(command));
                        }
                    }
                }
                cx.notify();
            },
        );
        Self {
            tabs,
            active_tab_ix: 0,
            template_control,
            _template_subscription: template_subscription,
            picker_open: false,
            templates: BUILT_IN_TEMPLATES.map(TemplateCatalogItem::from).to_vec(),
            selected_template_id: BUILT_IN_TEMPLATES[0].id.into(),
            last_template_id: BUILT_IN_TEMPLATES[0].id.into(),
            creating: false,
            creation_events: Vec::new(),
            manage_requests: 0,
            save_document_as_template_commands: Vec::new(),
            tab_events: Vec::new(),
            reorder_events: Vec::new(),
            reorder_announcement: String::new(),
            pointer_drag: None,
            suppress_pointer_click_tab_id: None,
            pending_dirty_close_id: None,
            confirmation_busy: false,
            confirmation_events: Vec::new(),
            confirmation_return_focus: None,
            confirmation_needs_initial_focus: false,
            hovered_tab_id: None,
            hovered_close_tab_id: None,
            tab_focus_handles,
            tab_bounds,
            focus_handle: cx.focus_handle(),
            picker_focus,
            confirmation_focus: cx.focus_handle(),
            scroll_handle: ScrollHandle::new(),
        }
    }

    pub fn tabs(&self) -> &[ExperimentDocumentTab] {
        &self.tabs
    }

    pub fn active_tab_index(&self) -> usize {
        self.active_tab_ix
    }

    pub fn active_tab_id(&self) -> Option<&str> {
        self.tabs.get(self.active_tab_ix).map(|tab| tab.id.as_str())
    }

    pub fn tab_events(&self) -> &[DocumentTabEvent] {
        &self.tab_events
    }

    pub fn reorder_events(&self) -> &[DocumentTabReorderEvent] {
        &self.reorder_events
    }

    pub fn reorder_announcement(&self) -> &str {
        &self.reorder_announcement
    }

    pub fn pointer_drag(&self) -> Option<&DocumentTabPointerDragState> {
        self.pointer_drag.as_ref()
    }

    pub fn pending_dirty_close_id(&self) -> Option<&str> {
        self.pending_dirty_close_id.as_deref()
    }

    pub fn is_confirmation_busy(&self) -> bool {
        self.confirmation_busy
    }

    pub fn confirmation_events(&self) -> &[DirtyCloseConfirmationEvent] {
        &self.confirmation_events
    }

    pub fn confirmation_focus_handle(&self) -> FocusHandle {
        self.confirmation_focus.clone()
    }

    pub fn hovered_tab_id(&self) -> Option<&str> {
        self.hovered_tab_id.as_deref()
    }

    pub fn hovered_close_tab_id(&self) -> Option<&str> {
        self.hovered_close_tab_id.as_deref()
    }

    pub fn tab_focus_handle(&self, tab_id: &str) -> Option<FocusHandle> {
        self.tab_focus_handles.get(tab_id).cloned()
    }

    pub fn is_picker_open(&self) -> bool {
        self.picker_open
    }

    pub fn selected_template_id(&self) -> String {
        self.selected_template_id.clone()
    }

    pub fn last_template_id(&self) -> String {
        self.last_template_id.clone()
    }

    pub fn is_creating(&self) -> bool {
        self.creating
    }

    pub fn creation_events(&self) -> &[TemplateCreationEvent] {
        &self.creation_events
    }

    pub fn manage_requests(&self) -> usize {
        self.manage_requests
    }

    pub fn save_document_as_template_commands(&self) -> &[SaveDocumentAsTemplateCommand] {
        &self.save_document_as_template_commands
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn picker_focus_handle(&self) -> FocusHandle {
        self.picker_focus.clone()
    }

    pub fn template_control(&self) -> Entity<TemplateSplitControl> {
        self.template_control.clone()
    }

    pub fn apply_template_catalog(
        &mut self,
        templates: Vec<TemplateCatalogItem>,
        durable_last_used_id: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        if templates.is_empty() {
            return;
        }
        let durable_last_used_id = durable_last_used_id.into();
        let selected = templates
            .iter()
            .find(|template| template.id == durable_last_used_id)
            .unwrap_or(&templates[0])
            .id
            .clone();
        self.selected_template_id = selected.clone();
        self.last_template_id = selected;
        self.templates = templates.clone();
        self.template_control.update(cx, |control, cx| {
            control.apply_template_catalog(templates, durable_last_used_id, None, cx);
        });
        cx.notify();
    }

    pub fn set_creating(&mut self, creating: bool, cx: &mut Context<Self>) {
        self.creating = creating;
        self.template_control.update(cx, |control, cx| {
            control.set_creating(creating, cx);
        });
        cx.notify();
    }

    pub fn set_tab_dirty(&mut self, tab_id: &str, dirty: bool, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            tab.dirty = dirty;
            cx.notify();
        }
    }

    pub fn set_tab_name(&mut self, tab_id: &str, name: impl Into<String>, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            tab.name = name.into();
            cx.notify();
        }
    }

    pub fn set_confirmation_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        if self.pending_dirty_close_id.is_some() && self.confirmation_busy != busy {
            self.confirmation_busy = busy;
            cx.notify();
        }
    }

    fn record_confirmation_intent(
        &mut self,
        intent: DirtyCloseConfirmationIntent,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.confirmation_busy {
            return false;
        }
        let Some(tab_id) = self.pending_dirty_close_id.clone() else {
            return false;
        };
        self.confirmation_events
            .push(DirtyCloseConfirmationEvent { tab_id, intent });
        match intent {
            DirtyCloseConfirmationIntent::Cancel | DirtyCloseConfirmationIntent::Discard => {
                self.pending_dirty_close_id = None;
                self.confirmation_needs_initial_focus = false;
            }
            DirtyCloseConfirmationIntent::Save => {
                self.confirmation_busy = true;
            }
        }
        cx.notify();
        true
    }

    fn cancel_confirmation(&mut self, cx: &mut Context<Self>) -> Option<FocusHandle> {
        if !self.record_confirmation_intent(DirtyCloseConfirmationIntent::Cancel, cx) {
            return None;
        }
        self.confirmation_return_focus.take()
    }

    fn select_tab(
        &mut self,
        tab_id: &str,
        origin: DocumentTabActivationOrigin,
        cx: &mut Context<Self>,
    ) -> Option<FocusHandle> {
        let selected = self.tabs.iter().position(|tab| tab.id == tab_id)?;
        if selected != self.active_tab_ix {
            self.active_tab_ix = selected;
            self.tab_events.push(DocumentTabEvent::Selected {
                tab_id: tab_id.to_owned(),
                origin,
            });
            cx.notify();
        }
        self.tab_focus_handles.get(tab_id).cloned()
    }

    /// Applies the experiment-owned keyboard reorder command by stable tab ID.
    /// This mutates retained compatibility state only; it never persists order
    /// or touches a production document session.
    pub fn move_tab_by_keyboard(
        &mut self,
        tab_id: &str,
        direction: isize,
        cx: &mut Context<Self>,
    ) -> Option<FocusHandle> {
        let from_ix = self.tabs.iter().position(|tab| tab.id == tab_id)?;
        let to_ix = from_ix.checked_add_signed(direction)?;
        if to_ix >= self.tabs.len() {
            return None;
        }
        let target_tab_id = self.tabs[to_ix].id.clone();
        self.commit_tab_reorder(
            tab_id,
            &target_tab_id,
            DocumentTabReorderOrigin::Keyboard,
            cx,
        );
        self.tab_focus_handles.get(tab_id).cloned()
    }

    fn commit_tab_reorder(
        &mut self,
        tab_id: &str,
        target_tab_id: &str,
        origin: DocumentTabReorderOrigin,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from_ix) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return false;
        };
        let Some(to_ix) = self.tabs.iter().position(|tab| tab.id == target_tab_id) else {
            return false;
        };
        if from_ix == to_ix {
            return false;
        }

        let active_tab_id = self.active_tab_id().map(str::to_owned);
        let moved_tab = self.tabs.remove(from_ix);
        let moved_name = moved_tab.name.clone();
        self.tabs.insert(to_ix, moved_tab);
        if let Some(active_tab_id) = active_tab_id {
            self.active_tab_ix = self
                .tabs
                .iter()
                .position(|tab| tab.id == active_tab_id)
                .expect("reordering must preserve the active tab identity");
        }

        let announcement = format!(
            "Moved {moved_name} to position {} of {}.",
            to_ix + 1,
            self.tabs.len()
        );
        self.reorder_announcement = announcement.clone();
        self.reorder_events.push(DocumentTabReorderEvent {
            tab_id: tab_id.to_owned(),
            from_ix,
            to_ix,
            origin,
            announcement,
        });
        cx.notify();
        true
    }

    fn begin_pointer_drag(
        &mut self,
        tab_id: &str,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.tabs.iter().any(|tab| tab.id == tab_id) {
            return false;
        }
        self.suppress_pointer_click_tab_id = None;
        self.pointer_drag = Some(DocumentTabPointerDragState {
            tab_id: tab_id.to_owned(),
            start: position,
            current: position,
            activated: false,
            over_tab_id: tab_id.to_owned(),
        });
        cx.notify();
        true
    }

    fn closest_tab_to_dragged_center(
        &self,
        tab_id: &str,
        delta: gpui::Point<Pixels>,
    ) -> Option<String> {
        let source = self.tab_bounds.get(tab_id)?.get();
        let dragged_center = source.center() + delta;
        self.tabs
            .iter()
            .filter_map(|tab| {
                let bounds = self.tab_bounds.get(&tab.id)?.get();
                let offset = bounds.center() - dragged_center;
                Some((tab.id.clone(), offset.magnitude()))
            })
            .min_by(|left, right| left.1.total_cmp(&right.1))
            .map(|(tab_id, _)| tab_id)
    }

    /// Mirrors the exact installed dnd-kit distance sensor. The activating
    /// move starts the drag but is not applied until a later pointer move.
    fn update_pointer_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(snapshot) = self.pointer_drag.clone() else {
            return false;
        };
        let delta = position - snapshot.start;
        if !snapshot.activated {
            if delta.magnitude() <= DOCUMENT_TAB_POINTER_DRAG_THRESHOLD {
                return false;
            }
            if let Some(drag) = self.pointer_drag.as_mut() {
                drag.activated = true;
            }
            cx.notify();
            return true;
        }

        let over_tab_id = self
            .closest_tab_to_dragged_center(&snapshot.tab_id, delta)
            .unwrap_or_else(|| snapshot.tab_id.clone());
        if let Some(drag) = self.pointer_drag.as_mut() {
            drag.current = position;
            drag.over_tab_id = over_tab_id;
        }
        cx.notify();
        true
    }

    fn finish_pointer_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.pointer_drag.take() else {
            return false;
        };
        if !drag.activated {
            // Popover outside-dismiss runs during capture, before an ordinary
            // tab click completes. Keep the dirty target pending while the
            // six-pixel sensor is armed, then apply the frozen outside-click
            // cancellation if the pointer releases without activating.
            let _ = self.cancel_confirmation(cx);
            return false;
        }
        self.suppress_pointer_click_tab_id = Some(drag.tab_id.clone());
        let reordered = self.commit_tab_reorder(
            &drag.tab_id,
            &drag.over_tab_id,
            DocumentTabReorderOrigin::Pointer,
            cx,
        );
        if !reordered {
            cx.notify();
        }
        true
    }

    pub fn cancel_pointer_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.pointer_drag.take() else {
            return false;
        };
        if drag.activated {
            self.suppress_pointer_click_tab_id = Some(drag.tab_id);
        }
        cx.notify();
        true
    }

    fn take_suppressed_pointer_click(&mut self, tab_id: &str) -> bool {
        if self.suppress_pointer_click_tab_id.as_deref() != Some(tab_id) {
            return false;
        }
        self.suppress_pointer_click_tab_id = None;
        true
    }

    fn drag_shift_for_tab(&self, tab_id: &str) -> Pixels {
        let Some(drag) = self.pointer_drag.as_ref().filter(|drag| drag.activated) else {
            return px(0.);
        };
        let Some(source_ix) = self.tabs.iter().position(|tab| tab.id == drag.tab_id) else {
            return px(0.);
        };
        let Some(over_ix) = self.tabs.iter().position(|tab| tab.id == drag.over_tab_id) else {
            return px(0.);
        };
        let Some(ix) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return px(0.);
        };
        let Some(source_bounds) = self.tab_bounds.get(&drag.tab_id).map(|bounds| bounds.get())
        else {
            return px(0.);
        };

        if ix == source_ix {
            let Some(target_bounds) = self
                .tab_bounds
                .get(&drag.over_tab_id)
                .map(|bounds| bounds.get())
            else {
                return px(0.);
            };
            return if source_ix < over_ix {
                target_bounds.right() - source_bounds.right()
            } else {
                target_bounds.left() - source_bounds.left()
            };
        }

        if ix > source_ix && ix <= over_ix {
            let current = self.tab_bounds[tab_id].get();
            let previous = self.tab_bounds[&self.tabs[ix - 1].id].get();
            return -(source_bounds.size.width + (current.left() - previous.right()));
        }

        if ix < source_ix && ix >= over_ix {
            let current = self.tab_bounds[tab_id].get();
            let next = self.tab_bounds[&self.tabs[ix + 1].id].get();
            return source_bounds.size.width + (next.left() - current.right());
        }

        px(0.)
    }

    fn request_close_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) -> Option<FocusHandle> {
        let closing_ix = self.tabs.iter().position(|tab| tab.id == tab_id)?;
        if self.tabs[closing_ix].dirty {
            if self.confirmation_busy || self.pending_dirty_close_id.as_deref() == Some(tab_id) {
                return None;
            }
            self.pending_dirty_close_id = Some(tab_id.to_owned());
            self.confirmation_needs_initial_focus = true;
            self.tab_events.push(DocumentTabEvent::DirtyCloseDeferred {
                tab_id: tab_id.to_owned(),
            });
            cx.notify();
            return None;
        }

        let was_active = closing_ix == self.active_tab_ix;
        self.tabs.remove(closing_ix);
        self.tab_focus_handles.remove(tab_id);
        self.tab_bounds.remove(tab_id);
        if self.hovered_tab_id.as_deref() == Some(tab_id) {
            self.hovered_tab_id = None;
        }
        if self.hovered_close_tab_id.as_deref() == Some(tab_id) {
            self.hovered_close_tab_id = None;
        }
        if self.tabs.is_empty() {
            self.active_tab_ix = 0;
        } else if was_active {
            self.active_tab_ix = closing_ix.min(self.tabs.len() - 1);
        } else if closing_ix < self.active_tab_ix {
            self.active_tab_ix -= 1;
        }

        let post_close_active_tab_id = self.active_tab_id().map(str::to_owned);
        self.tab_events.push(DocumentTabEvent::CleanClosed {
            tab_id: tab_id.to_owned(),
            was_active,
            post_close_active_tab_id: post_close_active_tab_id.clone(),
        });
        cx.notify();

        if was_active {
            post_close_active_tab_id
                .as_deref()
                .and_then(|id| self.tab_focus_handles.get(id).cloned())
        } else {
            None
        }
    }

    fn create_mock_from_template(
        &mut self,
        template_id: &str,
        origin: TemplateCreationOrigin,
        orientation: Option<PaperOrientation>,
        cx: &mut Context<Self>,
    ) {
        let template = self
            .templates
            .iter()
            .find(|template| template.id == template_id)
            .cloned()
            .unwrap_or_else(|| TemplateCatalogItem::from(BUILT_IN_TEMPLATES[0]));
        let sequence = self.creation_events.len() + 1;
        let tab_id = format!("template-document-{sequence}");
        self.tab_focus_handles
            .insert(tab_id.clone(), cx.focus_handle());
        self.tab_bounds
            .insert(tab_id.clone(), Rc::new(Cell::new(Bounds::default())));
        self.tabs.push(ExperimentDocumentTab {
            id: tab_id,
            name: template.name,
            dirty: true,
        });
        self.active_tab_ix = self.tabs.len() - 1;
        self.last_template_id = template.id.clone();
        self.selected_template_id = template.id.clone();
        self.picker_open = false;
        self.creation_events.push(TemplateCreationEvent {
            template_id: template.id,
            origin,
            orientation,
        });
        cx.notify();
    }
}

impl EventEmitter<DocumentTabBarCommand> for DocumentTabBarTemplateSeam {}

impl Render for DocumentTabBarTemplateSeam {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::overlay_state::begin_overlay_render(cx);
        let tab_ids: Vec<String> = self.tabs.iter().map(|tab| tab.id.clone()).collect();
        let tab_count = self.tabs.len();
        let mut rendered_tabs = Vec::with_capacity(tab_count);
        for (ix, tab) in self.tabs.clone().into_iter().enumerate() {
            let selector = document_tab_id(&tab.id);
            let accessibility_id = selector.clone();
            let tab_debug_selector = selector.clone();
            let close_selector = document_tab_close_id(&tab.id);
            let label_selector = document_tab_label_id(&tab.id);
            let hover_mask_selector = document_tab_hover_mask_id(&tab.id);
            let drag_selector = document_tab_drag_id(&tab.id);
            let drop_target_selector = document_tab_drop_target_id(&tab.id);
            let group_id = document_tab_group_id(&tab.id);
            let is_active = ix == self.active_tab_ix;
            let is_drag_activated = self
                .pointer_drag
                .as_ref()
                .is_some_and(|drag| drag.activated);
            let is_dragged = self
                .pointer_drag
                .as_ref()
                .is_some_and(|drag| drag.activated && drag.tab_id == tab.id);
            let is_drop_target = self
                .pointer_drag
                .as_ref()
                .is_some_and(|drag| drag.activated && drag.over_tab_id == tab.id);
            let drag_shift = self.drag_shift_for_tab(&tab.id);
            let tab_bounds_cell = self
                .tab_bounds
                .get(&tab.id)
                .expect("every retained document tab must own a bounds cell")
                .clone();
            let pointer_down_bounds = tab_bounds_cell.clone();
            let tab_focus = self
                .tab_focus_handles
                .get(&tab.id)
                .expect("every retained document tab must own a focus handle")
                .clone();
            let close_control = cx.entity().downgrade();
            let close_tab_id = tab.id.clone();
            let close_debug_selector = close_selector.clone();
            let close_accessibility_id = close_selector.clone();
            let close_hover_control = cx.entity().downgrade();
            let close_hover_tab_id = tab.id.clone();
            let close_exit_control = close_hover_control.clone();
            let close_exit_tab_id = close_hover_tab_id.clone();
            let dirty = tab.dirty;
            let close_label = document_tab_close_accessible_label(&tab.name);
            let close = Button::new(close_selector)
                .small()
                .ghost()
                .debug_selector(move || close_debug_selector.clone())
                .accessibility_id(close_accessibility_id)
                .icon(IconName::Close)
                .tooltip(close_label.clone())
                .tab_stop(is_active)
                .opacity(0.)
                .group_hover(group_id.clone(), |style| style.opacity(1.))
                .focus(|style| style.opacity(1.))
                // Managed tooltips already own the Button's on_hover callback.
                .on_mouse_move(move |_, _, cx| {
                    let _ = close_hover_control.update(cx, |control, cx| {
                        if control.hovered_close_tab_id.as_deref()
                            != Some(close_hover_tab_id.as_str())
                        {
                            control.hovered_close_tab_id = Some(close_hover_tab_id.clone());
                            cx.notify();
                        }
                    });
                })
                .on_mouse_exit(move |_, _, cx| {
                    let _ = close_exit_control.update(cx, |control, cx| {
                        if control.hovered_close_tab_id.as_deref()
                            == Some(close_exit_tab_id.as_str())
                        {
                            control.hovered_close_tab_id = None;
                            cx.notify();
                        }
                    });
                })
                .on_click(move |event: &ClickEvent, window: &mut Window, cx| {
                    let keyboard_activation = matches!(event, ClickEvent::Keyboard(_));
                    if dirty && !keyboard_activation {
                        // The real Popover trigger owns dirty-close pointer
                        // activation on mouse down. Do not duplicate that
                        // state transition when the Button emits its click.
                        cx.stop_propagation();
                        return;
                    }
                    let return_focus = keyboard_activation.then(|| window.focused(cx)).flatten();
                    let successor_focus = close_control
                        .update(cx, |control, cx| {
                            let pointer_is_over_close = control.hovered_close_tab_id.as_deref()
                                == Some(close_tab_id.as_str());
                            if !pointer_is_over_close && !keyboard_activation {
                                return None;
                            }
                            if dirty {
                                if control.confirmation_busy
                                    || control.pending_dirty_close_id.as_deref()
                                        == Some(close_tab_id.as_str())
                                {
                                    return None;
                                }
                                control.confirmation_return_focus = return_focus.clone();
                                control.request_close_tab(&close_tab_id, cx);
                                return Some(control.confirmation_focus.clone());
                            }
                            control.request_close_tab(&close_tab_id, cx)
                        })
                        .ok()
                        .flatten();
                    if let Some(successor_focus) = successor_focus {
                        successor_focus.focus(window, cx);
                    }
                    cx.stop_propagation();
                });
            let close = accessible_icon_button(close, close_label);

            let close = if tab.dirty {
                let document_name = tab.name.clone();
                let confirmation_open = self.pending_dirty_close_id.as_deref() == Some(&tab.id);
                let confirmation_busy = self.confirmation_busy && confirmation_open;
                let confirmation_needs_initial_focus =
                    self.confirmation_needs_initial_focus && confirmation_open;
                if confirmation_needs_initial_focus {
                    self.confirmation_needs_initial_focus = false;
                }
                let confirmation_focus = self.confirmation_focus.clone();
                let open_confirmation_focus = confirmation_focus.clone();
                let content_confirmation_focus = confirmation_focus.clone();
                let confirmation_tab_id = tab.id.clone();
                let open_control = cx.entity().downgrade();
                let content_control = cx.entity().downgrade();
                let trigger_mouse_button = if self.hovered_close_tab_id.as_deref() == Some(&tab.id)
                    && !confirmation_busy
                {
                    MouseButton::Left
                } else {
                    MouseButton::Right
                };
                Popover::new(format!("document-tab-dirty-close-popover-{}", tab.id))
                    .anchor(Anchor::TopRight)
                    .open(crate::overlay_state::sync_overlay_open(
                        format!("tab-dirty-close-{}", tab.id),
                        confirmation_open,
                        cx,
                    ))
                    .mouse_button(trigger_mouse_button)
                    .overlay_closable(!confirmation_busy)
                    .track_focus(&confirmation_focus)
                    .on_open_change(move |open, window, cx| {
                        let confirmation_focus = open_confirmation_focus.clone();
                        if *open {
                            let _ = open_control.update(cx, |control, cx| {
                                control.request_close_tab(&confirmation_tab_id, cx);
                                confirmation_focus.focus(window, cx);
                            });
                            return;
                        }

                        let return_focus = open_control
                            .update(cx, |control, cx| {
                                if control.pointer_drag.is_some() {
                                    // The owner-document bridge has already
                                    // armed this pointer. Activation decides
                                    // whether this remains an outside click or
                                    // becomes a drag that preserves the target.
                                    return None;
                                }
                                control.cancel_confirmation(cx)
                            })
                            .ok()
                            .flatten();
                        if let Some(return_focus) = return_focus {
                            return_focus.focus(window, cx);
                        }
                    })
                    .w_80()
                    .trigger(close)
                    .content(move |_, window, cx| {
                        if confirmation_needs_initial_focus {
                            let confirmation_focus = content_confirmation_focus.clone();
                            window.defer(cx, move |window, cx| {
                                confirmation_focus.focus(window, cx);
                                window.focus_next(cx);
                            });
                        }
                        let popover = cx.entity();
                        let cancel_popover = popover.clone();
                        let discard_popover = popover.clone();
                        let cancel_control = content_control.clone();
                        let discard_control = content_control.clone();
                        let save_control = content_control.clone();
                        v_flex()
                            .id(DIRTY_CLOSE_CONFIRMATION_ID)
                            .debug_selector(|| DIRTY_CLOSE_CONFIRMATION_ID.into())
                            .track_focus(&confirmation_focus)
                            .tab_group()
                            .when(confirmation_busy, |this| {
                                this.on_action(|_: &Cancel, _, cx| cx.stop_propagation())
                            })
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .gap_3()
                            .child(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        gpui::div()
                                            .id(DIRTY_CLOSE_TITLE_ID)
                                            .debug_selector(|| DIRTY_CLOSE_TITLE_ID.into())
                                            .w_full()
                                            .whitespace_normal()
                                            .font_semibold()
                                            .child(dirty_close_title(&document_name)),
                                    )
                                    .child(
                                        gpui::div()
                                            .id(DIRTY_CLOSE_DESCRIPTION_ID)
                                            .debug_selector(|| DIRTY_CLOSE_DESCRIPTION_ID.into())
                                            .w_full()
                                            .whitespace_normal()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(DIRTY_CLOSE_DESCRIPTION),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new(DIRTY_CLOSE_CANCEL_ID)
                                            .debug_selector(|| DIRTY_CLOSE_CANCEL_ID.into())
                                            .accessibility_id(DIRTY_CLOSE_CANCEL_ID)
                                            .outline()
                                            .label("Cancel")
                                            .disabled(confirmation_busy)
                                            .on_click(move |_: &ClickEvent, window, cx| {
                                                if cancel_control
                                                    .read_with(cx, |control, _| {
                                                        control.confirmation_busy
                                                    })
                                                    .unwrap_or(true)
                                                {
                                                    return;
                                                }
                                                cancel_popover.update(cx, |popover, cx| {
                                                    popover.dismiss(window, cx)
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new(DIRTY_CLOSE_DISCARD_ID)
                                            .debug_selector(|| DIRTY_CLOSE_DISCARD_ID.into())
                                            .accessibility_id(DIRTY_CLOSE_DISCARD_ID)
                                            .danger()
                                            .label("Discard")
                                            .disabled(confirmation_busy)
                                            .on_click(move |_: &ClickEvent, window, cx| {
                                                let return_focus = discard_control
                                                    .update(cx, |control, cx| {
                                                        if control.record_confirmation_intent(
                                                            DirtyCloseConfirmationIntent::Discard,
                                                            cx,
                                                        ) {
                                                            control.confirmation_return_focus.take()
                                                        } else {
                                                            None
                                                        }
                                                    })
                                                    .ok()
                                                    .flatten();
                                                discard_popover.update(cx, |popover, cx| {
                                                    popover.dismiss(window, cx)
                                                });
                                                if let Some(return_focus) = return_focus {
                                                    return_focus.focus(window, cx);
                                                }
                                            }),
                                    )
                                    .child(
                                        Button::new(DIRTY_CLOSE_SAVE_ID)
                                            .debug_selector(|| DIRTY_CLOSE_SAVE_ID.into())
                                            .accessibility_id(DIRTY_CLOSE_SAVE_ID)
                                            .primary()
                                            .label(if confirmation_busy {
                                                "Saving…"
                                            } else {
                                                "Save"
                                            })
                                            .loading(confirmation_busy)
                                            .on_click(move |_: &ClickEvent, _, cx| {
                                                let _ = save_control.update(cx, |control, cx| {
                                                    control.record_confirmation_intent(
                                                        DirtyCloseConfirmationIntent::Save,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    ),
                            )
                    })
                    .into_any_element()
            } else {
                close.into_any_element()
            };

            let pointer_control = cx.entity().downgrade();
            let pointer_tab_id = tab.id.clone();
            let pointer_focus = tab_focus.clone();
            let pointer_down_control = cx.entity().downgrade();
            let pointer_down_tab_id = tab.id.clone();
            let pointer_down_focus = tab_focus.clone();
            let hover_control = cx.entity().downgrade();
            let hover_tab_id = tab.id.clone();
            let keyboard_control = cx.entity().downgrade();
            let keyboard_tab_id = tab.id.clone();
            let keyboard_ids = tab_ids.clone();
            let keyboard_focus_handles = self.tab_focus_handles.clone();
            let visual_label = format_document_tab_label(&tab.name);
            let accessibility_label = if tab.dirty {
                format!("{visual_label}, Unsaved changes")
            } else {
                visual_label.to_owned()
            };
            let visual_label = if tab.dirty {
                format!("* {visual_label}")
            } else {
                visual_label.to_owned()
            };
            let compact_visual_label = gpui::div()
                .min_w_0()
                .mx(crate::layout_metrics::scaled(-3.))
                .whitespace_nowrap()
                .text_ellipsis()
                .child(visual_label);
            let label_debug_selector = label_selector.clone();
            // The pinned Tab does not expose an ID for its internal text box.
            // This zero-impact tracer follows the allocated label region while
            // the real Tab label keeps ownership of shaping and ellipsis.
            let label_trace = gpui::div()
                .id(label_selector)
                .debug_selector(move || label_debug_selector.clone())
                .absolute()
                .left(crate::layout_metrics::scaled(10.))
                .right(crate::layout_metrics::scaled(10.))
                .top_0()
                .bottom_0();
            let bounds_trace = canvas(
                move |bounds, _, _| {
                    if !is_drag_activated {
                        tab_bounds_cell.set(bounds);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .left_0()
            .right_0()
            .top_0()
            .bottom_0();
            let drag_debug_selector = drag_selector.clone();
            let drag_trace = is_dragged.then(|| {
                gpui::div()
                    .id(drag_selector)
                    .debug_selector(move || drag_debug_selector.clone())
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom_0()
            });
            let drop_debug_selector = drop_target_selector.clone();
            let drop_target_trace = is_drop_target.then(|| {
                gpui::div()
                    .id(drop_target_selector)
                    .debug_selector(move || drop_debug_selector.clone())
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom_0()
            });
            let show_hover_mask = self.hovered_tab_id.as_deref() == Some(tab.id.as_str());
            let hover_mask_debug_selector = hover_mask_selector.clone();
            let mask_background = if is_active {
                cx.theme().tokens.tab_active.color
            } else {
                cx.theme().background
            };
            let hover_mask = show_hover_mask.then(|| {
                let fade_end = (DOCUMENT_TAB_HOVER_MASK_WIDTH - DOCUMENT_TAB_HOVER_MASK_SOLID_TAIL)
                    / DOCUMENT_TAB_HOVER_MASK_WIDTH;
                gpui::div()
                    .id(hover_mask_selector)
                    .debug_selector(move || hover_mask_debug_selector.clone())
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(crate::layout_metrics::scaled(DOCUMENT_TAB_HOVER_MASK_WIDTH))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(mask_background.opacity(0.), 0.),
                        linear_color_stop(mask_background, fade_end),
                    ))
            });

            let rendered_tab = Tab::new()
                .debug_selector(move || tab_debug_selector.clone())
                .accessibility_id(accessibility_id)
                .aria_description(DOCUMENT_TAB_REORDER_DESCRIPTION)
                .aria_keyshortcuts(DOCUMENT_TAB_REORDER_KEYSHORTCUTS)
                .aria_label(accessibility_label)
                .child(compact_visual_label)
                .child(label_trace)
                .child(bounds_trace)
                .children(drag_trace)
                .children(drop_target_trace)
                .children(hover_mask)
                .child(
                    gpui::div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .child(close),
                )
                .group(group_id)
                .when(drag_shift != px(0.), |this| {
                    this.relative().left(drag_shift)
                })
                .track_focus(&tab_focus.tab_stop(is_active))
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    let bounds = pointer_down_bounds.get();
                    let close_half = px(DOCUMENT_TAB_CLOSE_SIZE / 2.);
                    let pointer_over_close = event.position.x
                        >= bounds.right() - px(DOCUMENT_TAB_CLOSE_SIZE)
                        && (event.position.y - bounds.center().y).abs() <= close_half;
                    if pointer_over_close {
                        return;
                    }
                    let armed = pointer_down_control
                        .update(cx, |control, cx| {
                            if control.pointer_drag.is_some() {
                                return false;
                            }
                            control.begin_pointer_drag(&pointer_down_tab_id, event.position, cx)
                        })
                        .unwrap_or(false);
                    if armed {
                        pointer_down_focus.focus(window, cx);
                    }
                })
                .on_hover(move |hovered, _, cx| {
                    let _ = hover_control.update(cx, |control, cx| {
                        if *hovered {
                            control.hovered_tab_id = Some(hover_tab_id.clone());
                        } else if control.hovered_tab_id.as_deref() == Some(hover_tab_id.as_str()) {
                            control.hovered_tab_id = None;
                        }
                        cx.notify();
                    });
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let modifiers = event.keystroke.modifiers;
                    if modifiers.alt && modifiers.shift {
                        let direction = match event.keystroke.key.as_str() {
                            "left" => Some(-1),
                            "right" => Some(1),
                            _ => None,
                        };
                        let Some(direction) = direction else {
                            return;
                        };
                        let target_focus = keyboard_control
                            .update(cx, |control, cx| {
                                control.move_tab_by_keyboard(&keyboard_tab_id, direction, cx)
                            })
                            .ok()
                            .flatten();
                        if let Some(target_focus) = target_focus {
                            target_focus.focus(window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if modifiers.alt || modifiers.control || modifiers.platform || tab_count == 0 {
                        return;
                    }
                    let target_ix = match event.keystroke.key.as_str() {
                        "left" => Some((ix + tab_count - 1) % tab_count),
                        "right" => Some((ix + 1) % tab_count),
                        "home" => Some(0),
                        "end" => Some(tab_count - 1),
                        _ => None,
                    };
                    let Some(target_ix) = target_ix else {
                        return;
                    };
                    let target_id = keyboard_ids[target_ix].clone();
                    let target_focus = keyboard_focus_handles.get(&target_id).cloned();
                    let _ = keyboard_control.update(cx, |control, cx| {
                        control.select_tab(&target_id, DocumentTabActivationOrigin::Keyboard, cx);
                    });
                    if let Some(target_focus) = target_focus {
                        target_focus.focus(window, cx);
                    }
                    cx.stop_propagation();
                })
                .on_click(move |_: &ClickEvent, window, cx| {
                    let suppressed = pointer_control
                        .update(cx, |control, _| {
                            let active_drag = control.pointer_drag.as_ref().is_some_and(|drag| {
                                drag.activated && drag.tab_id == pointer_tab_id
                            });
                            active_drag || control.take_suppressed_pointer_click(&pointer_tab_id)
                        })
                        .unwrap_or(false);
                    if suppressed {
                        cx.stop_propagation();
                        return;
                    }
                    let _ = pointer_control.update(cx, |control, cx| {
                        control.select_tab(
                            &pointer_tab_id,
                            DocumentTabActivationOrigin::Pointer,
                            cx,
                        );
                    });
                    pointer_focus.focus(window, cx);
                });
            rendered_tabs.push(rendered_tab);
        }

        let tabs = TabBar::new("document-tabs")
            .small()
            .max_width(px(DOCUMENT_TAB_MAX_WIDTH))
            .selected_index(self.active_tab_ix)
            .children(rendered_tabs);

        let actions = h_flex()
            .id(DOCUMENT_TAB_ACTIONS_ID)
            .debug_selector(|| DOCUMENT_TAB_ACTIONS_ID.into())
            .flex_shrink_0()
            .gap_2()
            .child(accessible_icon_button(
                Button::new(DOCUMENT_TAB_OPEN_ID)
                    .small()
                    .debug_selector(|| DOCUMENT_TAB_OPEN_ID.into())
                    .accessibility_id(DOCUMENT_TAB_OPEN_ID)
                    .icon(IconName::Plus)
                    .tooltip("Open PDF"),
                "Open PDF",
            ))
            .child(self.template_control.clone());

        let reorder_announcement = self.reorder_announcement.clone();
        let reorder_status = gpui::div()
            .id(DOCUMENT_TAB_REORDER_STATUS_ID)
            .debug_selector(|| DOCUMENT_TAB_REORDER_STATUS_ID.into())
            .accessibility_id(DOCUMENT_TAB_REORDER_STATUS_ID)
            .role(Role::Status)
            .aria_label(reorder_announcement)
            .a11y_synthetic_children(|builder| builder.parent_node().set_live(Live::Polite))
            .absolute()
            .left_0()
            .bottom_0()
            .size(px(1.))
            .overflow_hidden()
            .opacity(0.);

        // dnd-kit observes the owner document instead of calling DOM pointer
        // capture. This zero-size paint bridge is the pinned GPUI equivalent:
        // stable rendered tab bounds arm pointer down before a Popover's
        // outside-dismiss listener, then the bridge observes the window stream
        // until release or cancellation.
        let down_control = cx.entity().downgrade();
        let move_control = cx.entity().downgrade();
        let up_control = cx.entity().downgrade();
        let pointer_event_bridge = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let focus = down_control
                        .update(cx, |control, cx| {
                            let tab_id = control.tabs.iter().find_map(|tab| {
                                let bounds = control.tab_bounds.get(&tab.id)?.get();
                                let close_half = px(DOCUMENT_TAB_CLOSE_SIZE / 2.);
                                let pointer_over_close = event.position.x
                                    >= bounds.right() - px(DOCUMENT_TAB_CLOSE_SIZE)
                                    && (event.position.y - bounds.center().y).abs() <= close_half;
                                (bounds.contains(&event.position) && !pointer_over_close)
                                    .then(|| tab.id.clone())
                            });
                            let tab_id = tab_id?;
                            let focus = control.tab_focus_handles.get(&tab_id).cloned();
                            control
                                .begin_pointer_drag(&tab_id, event.position, cx)
                                .then_some(focus)
                                .flatten()
                        })
                        .ok()
                        .flatten();
                    if let Some(focus) = focus {
                        // Browser pointer down focuses the sortable trigger.
                        // Preserve that activator identity without adding the
                        // keyboard command's post-commit restoration step.
                        focus.focus(window, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        let _ = move_control.update(cx, |control, cx| {
                            control.cancel_pointer_drag(cx);
                        });
                        return;
                    }
                    let activated = move_control
                        .update(cx, |control, cx| {
                            control.update_pointer_drag(event.position, cx)
                        })
                        .unwrap_or(false);
                    if activated {
                        window.prevent_default();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = up_control.update(cx, |control, cx| {
                            control.finish_pointer_drag(cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .left_0()
        .bottom_0()
        .size(px(1.));
        let root_cancel_control = cx.entity().downgrade();

        h_flex()
            .id(DOCUMENT_TAB_BAR_ID)
            .debug_selector(|| DOCUMENT_TAB_BAR_ID.into())
            .tab_group()
            .w_full()
            .min_w_0()
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                let canceled = root_cancel_control
                    .update(cx, |control, cx| control.cancel_pointer_drag(cx))
                    .unwrap_or(false);
                if canceled {
                    cx.stop_propagation();
                }
            })
            .p_2()
            .child(pointer_event_bridge)
            .child(
                h_flex()
                    .id(DOCUMENT_TAB_SURFACE_ID)
                    .debug_selector(|| DOCUMENT_TAB_SURFACE_ID.into())
                    .w_full()
                    .min_w_0()
                    .child(
                        h_flex()
                            .id(DOCUMENT_TAB_LIST_ID)
                            .debug_selector(|| DOCUMENT_TAB_LIST_ID.into())
                            .w_full()
                            .min_w_0()
                            .overflow_x_scroll()
                            .track_scroll(&self.scroll_handle)
                            .child(
                                h_flex()
                                    .id(DOCUMENT_TAB_CONTENT_ID)
                                    .debug_selector(|| DOCUMENT_TAB_CONTENT_ID.into())
                                    .w_auto()
                                    .min_w_full()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_2()
                                    .child(h_flex().flex_shrink_0().child(tabs))
                                    .child(actions),
                            ),
                    ),
            )
            .child(reorder_status)
    }
}
