//! Selecting page text with the Select tool to copy it, as in Acrobat:
//! press and drag across text, double-click a word, triple-click a
//! paragraph, Shift-click to extend; Copy puts the text on the clipboard.
//! A drag continues across pages, and Select All selects the current
//! page's text, then the whole PDF's. Markups and form fields above the
//! text take the press first, and a press away from text still draws a
//! selection box.

use super::*;
use crate::pdf_text_edit::PageTextEdit;
use crate::pdf_text_selection::{
    PAGE_END, PAGE_START, SelectableLine, TextPosition, end_of, hit, nearest, paragraph_at,
    selectable_lines_with_tables, selection_quads, selection_text, word_at,
};
use gpui::ClipboardItem;
use std::collections::BTreeMap;

/// How far beyond a line's box a press still starts selecting it, in
/// pixels.
const TEXT_SELECTION_TOLERANCE_PX: f64 = 3.;

/// How near the viewport's edge a text drag scrolls the view, in pixels.
const TEXT_DRAG_SCROLL_EDGE_PX: f32 = 24.;
/// The fastest a text drag scrolls the view, in pixels a step.
const TEXT_DRAG_SCROLL_MAX_PX: f32 = 40.;
/// How often a text drag near the edge scrolls the view.
const TEXT_DRAG_SCROLL_STEP: Duration = Duration::from_millis(16);
/// How many pages' text Copy asks the worker for at once.
const TEXT_COPY_READ_AHEAD: usize = 4;

gpui::actions!(
    document_workspace,
    [
        /// Selects every markup on the current page (Cmd+Shift+A, or
        /// Ctrl+Shift+A): Select All itself selects page text.
        SelectAllMarkups
    ]
);

pub(super) fn init_text_selection_actions(cx: &mut App) {
    cx.bind_keys([
        #[cfg(target_os = "macos")]
        KeyBinding::new(
            "cmd-shift-a",
            SelectAllMarkups,
            Some(DOCUMENT_WORKSPACE_CONTEXT),
        ),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new(
            "ctrl-shift-a",
            SelectAllMarkups,
            Some(DOCUMENT_WORKSPACE_CONTEXT),
        ),
    ]);
}

/// A place in a document's text: a page and a place in its lines.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct TextPlace {
    pub page: u32,
    pub position: TextPosition,
}

/// What Select All last selected, for the next Select All to grow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SelectAllStep {
    Page,
    Document,
}

/// Selected page text, from `anchor` (where it began) to `focus`, in
/// reading order: page by page, and in each page its lines' order. Pages
/// between the two are selected whole.
#[derive(Clone)]
pub(super) struct TextSelection {
    pub document_id: DocumentId,
    pub epoch: u64,
    /// Each page's lines as they were when the selection first reached it.
    /// The pages between the ends are read as they are needed.
    pub lines: BTreeMap<u32, Arc<Vec<SelectableLine>>>,
    pub anchor: TextPlace,
    pub focus: TextPlace,
    /// The press that began it is still held.
    pub dragging: bool,
    /// Made by Select All, and not changed since.
    pub select_all: Option<SelectAllStep>,
    /// Copy waits for the worker to read pages' text.
    pub copy_pending: bool,
}

impl TextSelection {
    fn new(
        document_id: DocumentId,
        epoch: u64,
        page: u32,
        lines: Arc<Vec<SelectableLine>>,
        (anchor, focus): (TextPosition, TextPosition),
    ) -> Self {
        Self {
            document_id,
            epoch,
            lines: BTreeMap::from([(page, lines)]),
            anchor: TextPlace {
                page,
                position: anchor,
            },
            focus: TextPlace {
                page,
                position: focus,
            },
            dragging: false,
            select_all: None,
            copy_pending: false,
        }
    }

    /// The selection's first and last places, in reading order.
    fn ends(&self) -> (TextPlace, TextPlace) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    fn pages(&self) -> std::ops::RangeInclusive<u32> {
        let (start, end) = self.ends();
        start.page..=end.page
    }

    /// What is selected on `page`: from where to where in its lines.
    fn on_page(&self, page: u32) -> Option<(TextPosition, TextPosition)> {
        let (start, end) = self.ends();
        if !(start.page..=end.page).contains(&page) {
            return None;
        }
        let from = if page == start.page {
            start.position
        } else {
            PAGE_START
        };
        let to = if page == end.page {
            end.position
        } else {
            PAGE_END
        };
        Some((from, to))
    }

    /// Whether any text is selected: some is, on the pages read so far, or
    /// the selection runs over pages not read yet.
    fn has_text(&self) -> bool {
        self.pages().any(|page| {
            let Some(lines) = self.lines.get(&page) else {
                return true;
            };
            self.on_page(page)
                .is_some_and(|(from, to)| !selection_quads(lines, from, to).is_empty())
        })
    }

    /// The selected text of every page in order, a line break between
    /// lines and between pages; `None` while a page is not read yet,
    /// unless `partial`, which leaves out the pages not read.
    fn text(&self, partial: bool) -> Option<String> {
        let mut pages = Vec::new();
        for page in self.pages() {
            let Some(lines) = self.lines.get(&page) else {
                if partial {
                    continue;
                }
                return None;
            };
            let (from, to) = self.on_page(page)?;
            let text = selection_text(lines, from, to);
            if !text.is_empty() {
                pages.push(text);
            }
        }
        Some(pages.join("\n"))
    }
}

/// A Select All, a text drag and its scrolling, while they wait for the
/// worker or the pointer.
#[derive(Default)]
pub(super) struct TextSelectionDrive {
    /// Select All waits for the worker to read this page's text.
    select_all_pending: Option<(DocumentId, u32)>,
    /// Where the pointer of a text drag is, in window pixels.
    pointer: Option<gpui::Point<Pixels>>,
    /// Scrolls the view while a text drag is near its edge.
    scroll_task: Option<Task<()>>,
    scrolling: bool,
}

/// A page's lines for selecting, kept until its text or edits change.
pub(super) type SelectableTextCache = HashMap<
    (DocumentId, u32),
    (
        u64,
        Arc<crate::pdf_text_edit::PageTextLayer>,
        Vec<PageTextEdit>,
        (
            Vec<crate::pdf_tables::PageTableEdit>,
            Vec<crate::pdf_content_moves::ContentMove>,
        ),
        Arc<Vec<SelectableLine>>,
    ),
>;

impl DocumentWorkspace {
    /// The page's lines as it shows them, reading its text from the worker
    /// the first time.
    pub(super) fn selectable_text(
        &mut self,
        document_id: DocumentId,
        page_index: u32,
        cx: &mut Context<Self>,
    ) -> Option<(u64, Arc<Vec<SelectableLine>>)> {
        let epoch = self.session(document_id, cx)?.read(cx).resource_epoch;
        let (layer, blocks) = self.page_text_blocks(document_id, page_index, cx)?;
        let edits = self
            .page_text_edits_of(document_id, cx)
            .into_iter()
            .filter(|edit| edit.page_index == page_index)
            .collect::<Vec<_>>();
        let tables = (
            self.page_table_edits_of(document_id, cx)
                .into_iter()
                .filter(|edit| edit.page_index == page_index)
                .collect::<Vec<_>>(),
            self.shown_page_content_moves(document_id, page_index, cx),
        );
        if let Some((cached_epoch, cached_layer, cached_edits, cached_tables, lines)) =
            self.selectable_text.get(&(document_id, page_index))
            && *cached_epoch == epoch
            && Arc::ptr_eq(cached_layer, &layer)
            && *cached_edits == edits
            && *cached_tables == tables
        {
            return Some((epoch, lines.clone()));
        }
        let lines = Arc::new(selectable_lines_with_tables(
            &layer, &blocks, &edits, &tables.0, &tables.1,
        ));
        self.selectable_text.insert(
            (document_id, page_index),
            (epoch, layer.clone(), edits, tables, lines.clone()),
        );
        Some((epoch, lines))
    }

    /// Text under a point that a press would select: none under a markup.
    fn text_selection_hit(
        &mut self,
        interaction: &PageInteraction,
        point: PdfPoint,
        cx: &mut Context<Self>,
    ) -> Option<(u64, Arc<Vec<SelectableLine>>, TextPosition)> {
        if self.markup_under_point(interaction, point, cx) {
            return None;
        }
        let tolerance = interaction
            .transform
            .tolerance_points(TEXT_SELECTION_TOLERANCE_PX)
            .unwrap_or(1.);
        let (epoch, lines) =
            self.selectable_text(interaction.document_id, interaction.page_index, cx)?;
        let position = hit(&lines, (point.x, point.y), tolerance)?;
        Some((epoch, lines, position))
    }

    /// Whether a press at `point` would select page text: the hit test that
    /// hover and press share.
    pub(super) fn text_selection_hit_at(
        &mut self,
        interaction: &PageInteraction,
        point: PdfPoint,
        cx: &mut Context<Self>,
    ) -> bool {
        self.text_selection_hit(interaction, point, cx).is_some()
    }

    /// Hover feedback over page text with the Select tool, where no markup
    /// or form field is. Hover and press share one hit test.
    pub(super) fn update_text_selection_hover(
        &mut self,
        interaction: &PageInteraction,
        point: Option<PdfPoint>,
        cx: &mut Context<Self>,
    ) -> bool {
        let hovered = point
            .and_then(|point| self.text_selection_hit(interaction, point, cx))
            .map(|_| interaction.document_id);
        if self.text_selection_hover != hovered {
            self.text_selection_hover = hovered;
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(super) fn text_selection_cursor(&self, document_id: DocumentId) -> Option<CursorStyle> {
        let dragging = self
            .text_selection
            .as_ref()
            .is_some_and(|selection| selection.document_id == document_id && selection.dragging);
        (dragging || self.text_selection_hover == Some(document_id)).then_some(CursorStyle::IBeam)
    }

    /// A Select-tool press in page text: place the start of a selection
    /// there (a word on double click, its paragraph on triple), or extend
    /// the selection to it with Shift, from any page. Returns false,
    /// leaving the press to markup selection, when no text is there.
    pub(super) fn begin_text_selection_press(
        &mut self,
        interaction: PageInteraction,
        point: PdfPoint,
        click_count: usize,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        self.text_selection_drive.select_all_pending = None;
        let Some((epoch, lines, position)) = self.text_selection_hit(&interaction, point, cx)
        else {
            self.clear_text_selection(cx);
            return false;
        };
        let page = interaction.page_index;
        let extending = modifiers.shift
            && self.text_selection.as_ref().is_some_and(|selection| {
                selection.document_id == interaction.document_id
                    && selection.epoch == epoch
                    && selection
                        .lines
                        .get(&page)
                        .is_none_or(|known| Arc::ptr_eq(known, &lines))
            });
        // Selecting text clears a markup selection, as pressing the page
        // does.
        if let Some(session) = self.session(interaction.document_id, cx).cloned() {
            session.update(cx, |session, cx| {
                session
                    .annotations
                    .clear_selection(interaction.document_id.value());
                cx.notify();
            });
        }
        if extending && let Some(selection) = self.text_selection.as_mut() {
            selection.lines.entry(page).or_insert(lines);
            selection.focus = TextPlace { page, position };
            selection.dragging = click_count == 1;
            selection.select_all = None;
            selection.copy_pending = false;
        } else {
            let ends = match click_count {
                2 => word_at(&lines, position),
                count if count >= 3 => paragraph_at(&lines, position),
                _ => (position, position),
            };
            let mut selection =
                TextSelection::new(interaction.document_id, epoch, page, lines, ends);
            selection.dragging = click_count == 1;
            self.text_selection = Some(selection);
        }
        cx.notify();
        true
    }

    /// Extends the selection while the press that began it is held: to the
    /// place under the pointer on any page in view, and scrolls the view
    /// while the pointer is near its edge.
    pub(super) fn update_text_selection_drag(
        &mut self,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self
            .text_selection
            .as_ref()
            .is_some_and(|selection| selection.dragging)
        {
            return false;
        }
        self.text_selection_drive.pointer = Some(position);
        self.extend_text_selection_to_pointer(cx);
        self.arm_text_drag_scroll(cx);
        true
    }

    /// Moves the dragged selection's focus to the place under the pointer:
    /// on the page in view under it, or, from the gap between pages or
    /// beyond them, on the nearest page (its start above it, its end below).
    fn extend_text_selection_to_pointer(&mut self, cx: &mut Context<Self>) {
        let Some(position) = self.text_selection_drive.pointer else {
            return;
        };
        let Some(document_id) = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.dragging)
            .map(|selection| selection.document_id)
        else {
            return;
        };
        let distance = |bounds: &Bounds<Pixels>| {
            let outside = |value: Pixels, low: Pixels, high: Pixels| {
                f32::from(if value < low {
                    low - value
                } else if value > high {
                    value - high
                } else {
                    px(0.)
                })
            };
            outside(position.x, bounds.left(), bounds.right()).hypot(outside(
                position.y,
                bounds.top(),
                bounds.bottom(),
            ))
        };
        let Some(interaction) = self
            .page_interactions
            .values()
            .filter(|interaction| interaction.document_id == document_id)
            .min_by(|a, b| {
                distance(&a.bounds)
                    .total_cmp(&distance(&b.bounds))
                    .then(a.page_index.cmp(&b.page_index))
            })
            .copied()
        else {
            return;
        };
        let page = interaction.page_index;
        let known = self
            .text_selection
            .as_ref()
            .and_then(|selection| selection.lines.get(&page).cloned());
        let lines = match known {
            Some(lines) => lines,
            None => {
                let Some((epoch, lines)) = self.selectable_text(document_id, page, cx) else {
                    // Its text is still being read: the next move, or the
                    // read, extends the selection there.
                    return;
                };
                if self
                    .text_selection
                    .as_ref()
                    .is_none_or(|selection| selection.epoch != epoch)
                {
                    return;
                }
                lines
            }
        };
        let place = if position.y < interaction.bounds.top() {
            Some(PAGE_START)
        } else if position.y > interaction.bounds.bottom() {
            Some(end_of(&lines))
        } else {
            Self::interaction_point(interaction, position, false)
                .and_then(|point| nearest(&lines, (point.x, point.y)))
        };
        let Some(place) = place else {
            return;
        };
        if let Some(selection) = self.text_selection.as_mut() {
            selection.lines.entry(page).or_insert(lines);
            let focus = TextPlace {
                page,
                position: place,
            };
            if selection.focus != focus {
                selection.focus = focus;
                selection.select_all = None;
                selection.copy_pending = false;
                cx.notify();
            }
        }
    }

    /// How far a text drag at the pointer scrolls the view in one step:
    /// faster the further the pointer is into the edge band or past it.
    fn text_drag_scroll_step(&self) -> Option<(DocumentId, f32, f32)> {
        let selection = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.dragging)?;
        let pointer = self.text_selection_drive.pointer?;
        let viewport = self.viewport_bounds.get(&selection.document_id)?;
        let step = |value: Pixels, low: Pixels, high: Pixels| {
            let (value, low, high) = (f32::from(value), f32::from(low), f32::from(high));
            if high - low < TEXT_DRAG_SCROLL_EDGE_PX * 3. {
                return 0.;
            }
            let into = if value < low + TEXT_DRAG_SCROLL_EDGE_PX {
                value - (low + TEXT_DRAG_SCROLL_EDGE_PX)
            } else if value > high - TEXT_DRAG_SCROLL_EDGE_PX {
                value - (high - TEXT_DRAG_SCROLL_EDGE_PX)
            } else {
                return 0.;
            };
            (into / 2.).clamp(-TEXT_DRAG_SCROLL_MAX_PX, TEXT_DRAG_SCROLL_MAX_PX)
        };
        let x = step(pointer.x, viewport.left(), viewport.right());
        let y = step(pointer.y, viewport.top(), viewport.bottom());
        (x != 0. || y != 0.).then_some((selection.document_id, x, y))
    }

    /// Starts scrolling the view while a text drag is near its edge.
    fn arm_text_drag_scroll(&mut self, cx: &mut Context<Self>) {
        if self.text_selection_drive.scrolling || self.text_drag_scroll_step().is_none() {
            return;
        }
        self.text_selection_drive.scrolling = true;
        self.text_selection_drive.scroll_task = Some(cx.spawn(async move |workspace, cx| {
            loop {
                cx.background_executor().timer(TEXT_DRAG_SCROLL_STEP).await;
                let scrolling = workspace
                    .update(cx, |workspace, cx| workspace.text_drag_scroll_tick(cx))
                    .unwrap_or(false);
                if !scrolling {
                    break;
                }
            }
        }));
    }

    /// One step of a text drag's scrolling; false when it stops.
    fn text_drag_scroll_tick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((document_id, x, y)) = self.text_drag_scroll_step() else {
            self.text_selection_drive.scrolling = false;
            return false;
        };
        let Some(session) = self.session(document_id, cx).cloned() else {
            self.text_selection_drive.scrolling = false;
            return false;
        };
        let (scroll_x, scroll_y) = session.read(cx).viewer.wheel_scroll_target(-x, -y);
        self.set_viewport_scroll(document_id, scroll_x, scroll_y, cx);
        self.extend_text_selection_to_pointer(cx);
        true
    }

    pub(super) fn finish_text_selection_drag(&mut self, cx: &mut Context<Self>) -> bool {
        self.text_selection_drive.pointer = None;
        self.text_selection_drive.scrolling = false;
        self.text_selection_drive.scroll_task = None;
        match self.text_selection.as_mut() {
            Some(selection) if selection.dragging => {
                selection.dragging = false;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(super) fn clear_text_selection(&mut self, cx: &mut Context<Self>) {
        self.text_selection_drive.select_all_pending = None;
        if self.text_selection.take().is_some() {
            cx.notify();
        }
    }

    /// Whether Select All selects page text in the document: with the
    /// Select tool, Edit PDF off.
    pub(super) fn select_all_takes_page_text(&self, document_id: DocumentId, cx: &App) -> bool {
        !self.content_edit_mode(document_id)
            && !self.pan_tool_active
            && self.annotation_tool(document_id, cx) == Some(AnnotationTool::Select)
    }

    /// Whether the current page has text that Select All selects, as far
    /// as it is read.
    pub(super) fn current_page_has_selectable_text(
        &self,
        document_id: DocumentId,
        cx: &App,
    ) -> bool {
        let Some(page) = self
            .session(document_id, cx)
            .map(|session| session.read(cx).current_page())
        else {
            return false;
        };
        self.select_all_takes_page_text(document_id, cx)
            && self
                .loaded_page_text(document_id, page)
                .is_some_and(|(layer, _, _)| !layer.lines.is_empty())
    }

    /// Select All with page text: the current page's text, or the whole
    /// PDF's when the current page's text is what the last Select All
    /// selected. Returns false, for Select All to select markups, when the
    /// page has no text.
    pub(super) fn select_all_page_text(
        &mut self,
        document_id: DocumentId,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(session) = self.session(document_id, cx) else {
            return false;
        };
        let (page, epoch, page_count) = {
            let session = session.read(cx);
            (
                session.current_page(),
                session.resource_epoch,
                session.page_sizes.len(),
            )
        };
        let Some(last_page) = u32::try_from(page_count)
            .ok()
            .and_then(|n| n.checked_sub(1))
        else {
            return false;
        };
        if let Some(selection) = self.text_selection.as_mut().filter(|selection| {
            selection.document_id == document_id && selection.epoch == epoch && !selection.dragging
        }) {
            match selection.select_all {
                Some(SelectAllStep::Page) if selection.anchor.page == page => {
                    selection.anchor = TextPlace {
                        page: 0,
                        position: PAGE_START,
                    };
                    selection.focus = TextPlace {
                        page: last_page,
                        position: PAGE_END,
                    };
                    selection.select_all = Some(SelectAllStep::Document);
                    selection.copy_pending = false;
                    cx.notify();
                    return true;
                }
                Some(SelectAllStep::Document) => return true,
                _ => {}
            }
        }
        match self.selectable_text(document_id, page, cx) {
            Some((epoch, lines)) if !lines.is_empty() => {
                if let Some(session) = self.session(document_id, cx).cloned() {
                    session.update(cx, |session, cx| {
                        session.annotations.clear_selection(document_id.value());
                        cx.notify();
                    });
                }
                let end = end_of(&lines);
                let mut selection =
                    TextSelection::new(document_id, epoch, page, lines, (PAGE_START, end));
                selection.select_all = Some(SelectAllStep::Page);
                self.text_selection = Some(selection);
                self.text_selection_drive.select_all_pending = None;
                cx.notify();
                true
            }
            Some(_) => false,
            // The worker is reading the page: Select All finishes when it
            // has.
            None if self.page_text_pending(document_id, page) => {
                self.text_selection_drive.select_all_pending = Some((document_id, page));
                true
            }
            None => false,
        }
    }

    /// Edit ▸ Select All Markups: every markup on the current page.
    pub(super) fn select_all_markups_from_action(
        &mut self,
        _: &SelectAllMarkups,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_focused_input(cx) {
            return;
        }
        let Some(document_id) = self.active_document_id else {
            return;
        };
        let Some(page_index) = self
            .session(document_id, cx)
            .map(|session| session.read(cx).current_page())
        else {
            return;
        };
        self.end_armed_selection_box(document_id, cx);
        self.clear_text_selection(cx);
        self.select_all_annotations_on_page(document_id, page_index, cx);
    }

    /// The worker has read a page's text: a waiting Select All, Copy or
    /// drag goes on.
    pub(super) fn page_text_read_for_selection(
        &mut self,
        document_id: DocumentId,
        cx: &mut Context<Self>,
    ) {
        if let Some((pending, page)) = self.text_selection_drive.select_all_pending
            && pending == document_id
            && !self.page_text_pending(document_id, page)
        {
            self.text_selection_drive.select_all_pending = None;
            let current = self
                .session(document_id, cx)
                .map(|session| session.read(cx).current_page());
            if current == Some(page)
                && self.active_document_id == Some(document_id)
                && !self.select_all_page_text(document_id, cx)
            {
                self.select_all_annotations_on_page(document_id, page, cx);
            }
        }
        let Some(selection) = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.document_id == document_id)
        else {
            return;
        };
        if selection.dragging {
            self.extend_text_selection_to_pointer(cx);
        }
        if self
            .text_selection
            .as_ref()
            .is_some_and(|selection| selection.copy_pending)
        {
            self.finish_text_copy(cx);
        }
    }

    /// Reads the selected pages' lines that are not read yet, a few at a
    /// time from the worker. True once every selected page is read.
    fn read_selected_pages(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((document_id, epoch, missing)) = self.text_selection.as_ref().map(|selection| {
            (
                selection.document_id,
                selection.epoch,
                selection
                    .pages()
                    .filter(|page| !selection.lines.contains_key(page))
                    .collect::<Vec<_>>(),
            )
        }) else {
            return true;
        };
        let mut reading = 0;
        let mut complete = true;
        for page in missing {
            if reading >= TEXT_COPY_READ_AHEAD {
                return false;
            }
            let lines = match self.selectable_text(document_id, page, cx) {
                Some((read_epoch, lines)) if read_epoch == epoch => lines,
                Some(_) => return false,
                None if self.page_text_pending(document_id, page) => {
                    reading += 1;
                    complete = false;
                    continue;
                }
                // A page whose text cannot be read has none to copy.
                None => Arc::new(Vec::new()),
            };
            if let Some(selection) = self.text_selection.as_mut() {
                selection.lines.insert(page, lines);
            }
        }
        complete
    }

    /// Copies the selection once every selected page's text is read.
    fn finish_text_copy(&mut self, cx: &mut Context<Self>) {
        if !self.read_selected_pages(cx) {
            return;
        }
        let Some(selection) = self.text_selection.as_mut() else {
            return;
        };
        let document_id = selection.document_id;
        let waited = selection.copy_pending;
        selection.copy_pending = false;
        let Some(text) = selection.text(false) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if waited {
            self.set_status(
                document_id,
                "Copied the selected text.".into(),
                StatusSeverity::Info,
            );
            cx.notify();
        }
    }

    /// Whether page text is selected in a document.
    pub(super) fn has_selected_page_text(&self, document_id: DocumentId, cx: &App) -> bool {
        let Some(selection) = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.document_id == document_id)
        else {
            return false;
        };
        self.session(document_id, cx)
            .is_some_and(|session| session.read(cx).resource_epoch == selection.epoch)
            && selection.has_text()
    }

    /// The selected text in a document, when there is any: of the pages
    /// read so far.
    pub fn selected_page_text(&self, document_id: DocumentId, cx: &App) -> Option<String> {
        let selection = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.document_id == document_id)?;
        let epoch = self.session(document_id, cx)?.read(cx).resource_epoch;
        if selection.epoch != epoch {
            return None;
        }
        selection.text(true).filter(|text| !text.is_empty())
    }

    /// Copies selected page text, in reading order page by page. Pages not
    /// read yet are read from the worker first, and the text is copied
    /// when they are. Returns false when none is selected.
    pub(super) fn copy_selected_page_text(
        &mut self,
        document_id: DocumentId,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.has_selected_page_text(document_id, cx) {
            return false;
        }
        if let Some(selection) = self.text_selection.as_mut() {
            selection.copy_pending = true;
        }
        if self.read_selected_pages(cx) {
            if let Some(selection) = self.text_selection.as_mut() {
                selection.copy_pending = false;
            }
            self.finish_text_copy(cx);
        } else {
            self.set_status(
                document_id,
                "Reading the PDF's text to copy it…".into(),
                StatusSeverity::Info,
            );
            cx.notify();
        }
        true
    }

    /// The selection's highlight, drawn over the pages in view only. Their
    /// text is read from the worker as they come into view.
    pub(super) fn text_selection_overlays(
        &mut self,
        document_id: DocumentId,
        cx: &mut Context<Self>,
    ) -> Vec<page_text::PageTextOverlay> {
        let Some((epoch, range)) = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.document_id == document_id)
            .map(|selection| (selection.epoch, selection.pages()))
        else {
            return Vec::new();
        };
        let Some(session) = self.session(document_id, cx) else {
            return Vec::new();
        };
        let (current_epoch, visible) = {
            let session = session.read(cx);
            (
                session.resource_epoch,
                session
                    .viewer
                    .plan_snapshot()
                    .map(|plan| plan.visible_pages.clone())
                    .unwrap_or_default(),
            )
        };
        if current_epoch != epoch {
            return Vec::new();
        }
        let mut overlays = Vec::new();
        for page in visible {
            let Ok(page) = u32::try_from(page) else {
                continue;
            };
            if !range.contains(&page) {
                continue;
            }
            let known = self
                .text_selection
                .as_ref()
                .and_then(|selection| selection.lines.get(&page).cloned());
            let lines = match known {
                Some(lines) => lines,
                None => match self.selectable_text(document_id, page, cx) {
                    Some((read_epoch, lines)) if read_epoch == epoch => {
                        if let Some(selection) = self.text_selection.as_mut() {
                            selection.lines.insert(page, lines.clone());
                        }
                        lines
                    }
                    _ => continue,
                },
            };
            let Some((from, to)) = self
                .text_selection
                .as_ref()
                .and_then(|selection| selection.on_page(page))
            else {
                continue;
            };
            let quads = selection_quads(&lines, from, to);
            if quads.is_empty() {
                continue;
            }
            overlays.push(page_text::PageTextOverlay {
                page_index: page,
                selection: quads,
                ..Default::default()
            });
        }
        overlays
    }
}
