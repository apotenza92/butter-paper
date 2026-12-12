//! Two Pages view and Split View, checked against the painted page
//! geometry: pairs, the cover alone, fits, the current page, rotation and
//! drawing on the right page; and two panes of one document, each with its
//! own view and one shared history.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use butter_paper::document_session::PaneSide;
use butter_paper::document_workspace::{
    ContinuousView, DOCUMENT_VIEWPORT_ID, DocumentId, DocumentWorkspace, FitPage, FitWidth,
    NativeDocumentOpener, NativeDocumentResource, NavigateEnd, NavigateNextPage,
    NavigatePreviousPage, OpenDocumentRequest, OpenedNativeDocument, RasterSurface,
    RotatePageRight, SPLIT_ACTIVE_RING_ID, SPLIT_DIVIDER_ID, SPLIT_OTHER_VIEWPORT_ID,
    SPLIT_PANE_LEFT_ID, SPLIT_PANE_RIGHT_ID, ThumbnailSurface, ToggleCoverPageAlone, ToggleEditPdf,
    ToggleSplitView, TwoPagesContinuousView, TwoPagesView, ZoomIn, document_edit_pdf_overlay_id,
    document_thumbnail_id, document_viewer_page_id, init_document_workspace_actions,
};
use butter_paper::native_document_view_state::ViewerZoomPreset;
use butter_paper::page_view_control::PageViewMode;
use butter_paper::pdf_text_edit::{PageTextLayer, TextEditLimits, extract_page_text};
use gpui::{
    AppContext as _, Bounds, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollWheelEvent,
    TestAppContext, VisualTestContext, point, px, size,
};
use gpui_component::Root;

const TOLERANCE: f32 = 2.;
const LETTER: (f32, f32) = (612., 792.);
const UNIFORM_PAGES: [(f32, f32); 5] = [LETTER; 5];
/// More pages than Page Thumbnails show at once.
const MANY_PAGES: [(f32, f32); 12] = [LETTER; 12];
/// Letter beside tabloid landscape, then letter beside a small card.
const MIXED_PAGES: [(f32, f32); 4] = [LETTER, (1224., 792.), LETTER, (300., 400.)];

fn raster(width: u32, height: u32) -> RasterSurface {
    RasterSurface::new(
        width.max(1),
        height.max(1),
        vec![0xff; width.max(1) as usize * height.max(1) as usize * 4],
    )
    .unwrap()
}

/// A document's release, whether it is digitally signed, and whether each
/// page has one paragraph of text for Edit PDF.
struct Resource(Arc<AtomicBool>, bool, bool);

/// A letter page with "Hello world" in 40pt Helvetica, baseline at y = 400.
fn hello_page_text(page_index: u32) -> PageTextLayer {
    use lopdf::{Document, Object, Stream, dictionary};
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let content_id = document.add_object(Stream::new(
        dictionary! {},
        b"BT /F1 40 Tf 50 400 Td (Hello world) Tj ET".to_vec(),
    ));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    let mut layer = extract_page_text(&document, 0, &TextEditLimits::default()).unwrap();
    layer.page_index = page_index;
    layer
}

impl NativeDocumentResource for Resource {
    fn worker_pid(&self) -> Option<u32> {
        Some(4343)
    }

    fn digitally_signed(&self) -> bool {
        self.1
    }

    fn render_page(&self, page_index: u32, width: u32) -> Result<RasterSurface, String> {
        Ok(raster(width, page_index + 2))
    }

    fn render_tile(
        &self,
        request: butter_paper::viewer::TileRequest,
    ) -> Result<RasterSurface, String> {
        Ok(raster(
            request.crop.width as u32,
            request.crop.height as u32,
        ))
    }

    fn page_text(&self, page_index: u32) -> Result<PageTextLayer, String> {
        if self.2 {
            Ok(hello_page_text(page_index))
        } else {
            Err("page text editing is unavailable for this document".into())
        }
    }

    fn close(&self) -> Result<(), String> {
        self.0.store(true, Ordering::Release);
        Ok(())
    }

    fn is_released(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Opens documents of these page sizes; with page text when `.1` is set.
struct Opener(&'static [(f32, f32)], bool);

impl NativeDocumentOpener for Opener {
    fn open(&self, request: &OpenDocumentRequest) -> Result<OpenedNativeDocument, String> {
        let pages = self.0;
        OpenedNativeDocument::new(
            request.path.file_name().unwrap().to_string_lossy(),
            pages.to_vec(),
            raster(32, 40),
            (0..pages.len() as u32)
                .map(|page| ThumbnailSurface::new(page, raster(8, 10)))
                .collect(),
            Arc::new(Resource(
                Arc::new(AtomicBool::new(false)),
                request
                    .path
                    .file_name()
                    .is_some_and(|name| name.as_encoded_bytes().starts_with(b"signed")),
                self.1,
            )),
        )
    }
}

struct Harness<'a> {
    cx: &'a mut VisualTestContext,
    workspace: gpui::Entity<DocumentWorkspace>,
    document: DocumentId,
}

fn setup<'a>(cx: &'a mut TestAppContext, pages: &'static [(f32, f32)]) -> Harness<'a> {
    setup_with_text(cx, pages, false)
}

fn setup_with_text<'a>(
    cx: &'a mut TestAppContext,
    pages: &'static [(f32, f32)],
    text: bool,
) -> Harness<'a> {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let slot = slot.clone();
        move |window, cx| {
            let workspace =
                cx.new(|cx| DocumentWorkspace::with_opener(Arc::new(Opener(pages, text)), cx));
            slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = slot.borrow_mut().take().unwrap();
    cx.simulate_resize(size(px(1280.), px(800.)));
    let document = workspace.update(cx, |workspace, cx| {
        workspace.open_path(PathBuf::from("pages.pdf"), cx)
    });
    cx.run_until_parked();
    let focus = workspace.read_with(cx, |workspace, _| workspace.focus_handle());
    cx.update(|window, cx| {
        window.activate_window();
        focus.focus(window, cx);
    });
    let mut harness = Harness {
        cx,
        workspace,
        document,
    };
    harness.settle();
    harness
}

impl Harness<'_> {
    /// Draws and re-plans both panes until nothing changes, as the app's
    /// next-frame refreshes do (the test platform runs none).
    fn settle(&mut self) {
        let document = self.document;
        for _ in 0..12 {
            self.cx.update(|window, cx| window.draw(cx).clear(cx));
            if let Some(viewport) = self.cx.debug_bounds(DOCUMENT_VIEWPORT_ID) {
                self.workspace.update(self.cx, |workspace, cx| {
                    let _ = workspace.refresh_viewport_async(
                        document,
                        f32::from(viewport.size.width),
                        f32::from(viewport.size.height),
                        1.,
                        cx,
                    );
                });
            }
            if let Some(viewport) = self.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID) {
                self.workspace.update(self.cx, |workspace, cx| {
                    let _ = workspace.refresh_other_pane(
                        document,
                        f32::from(viewport.size.width),
                        f32::from(viewport.size.height),
                        1.,
                        cx,
                    );
                });
            }
            self.cx.run_until_parked();
        }
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn action(&mut self, action: impl gpui::Action) {
        self.cx.dispatch_action(action);
        self.settle();
    }

    fn page_count(&mut self) -> u32 {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace
                .session(document, cx)
                .unwrap()
                .read(cx)
                .page_count() as u32
        })
    }

    /// Where each page of the active pane paints.
    fn pages(&mut self) -> Vec<(u32, Bounds<Pixels>)> {
        let document = self.document;
        (0..self.page_count())
            .filter_map(|page| {
                let id: &'static str =
                    Box::leak(document_viewer_page_id(document, page as usize).into_boxed_str());
                self.cx.debug_bounds(id).map(|bounds| (page, bounds))
            })
            .collect()
    }

    fn page(&mut self, page: u32) -> Bounds<Pixels> {
        self.pages()
            .into_iter()
            .find(|(index, _)| *index == page)
            .unwrap_or_else(|| panic!("page {page} is not painted"))
            .1
    }

    fn current_page(&mut self) -> u32 {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace
                .session(document, cx)
                .unwrap()
                .read(cx)
                .current_page()
        })
    }

    fn view(&mut self) -> butter_paper::native_document_view_state::NativeDocumentViewState {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace.document_view_state(document, cx).unwrap()
        })
    }

    fn other(
        &mut self,
    ) -> (
        butter_paper::native_document_view_state::NativeDocumentViewState,
        u32,
        (f32, f32),
    ) {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace
                .other_pane_view(document, cx)
                .expect("Split View is on")
        })
    }

    fn split(&mut self) -> Option<(PaneSide, f32)> {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace.split_view_state(document, cx)
        })
    }

    fn rectangles(&mut self) -> Vec<u32> {
        let document = self.document;
        self.workspace
            .read_with(self.cx, |workspace, cx| {
                workspace.annotation_snapshot(document, cx)
            })
            .unwrap()
            .rectangles
            .iter()
            .map(|rectangle| rectangle.page_index)
            .collect()
    }

    fn drag(&mut self, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) {
        self.cx
            .simulate_mouse_move(from, None, Modifiers::default());
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        self.cx
            .simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
        self.cx
            .simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        self.settle();
    }

    fn wheel(&mut self, at: gpui::Point<Pixels>, dy: f32) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_event(ScrollWheelEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
            ..Default::default()
        });
        self.settle();
    }
}

impl Harness<'_> {
    /// The pages the active pane paints, in order.
    fn painted(&mut self) -> Vec<u32> {
        self.pages().into_iter().map(|(page, _)| page).collect()
    }

    /// A trackpad swipe that starts a gesture (fingers land), `dy` down
    /// when negative.
    fn swipe(&mut self, dy: f32) {
        let at = self.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap().center();
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_event(ScrollWheelEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
            touch_phase: gpui::TouchPhase::Started,
            ..Default::default()
        });
        self.settle();
    }

    /// Whether `bounds` lies in the active viewport, with room for the
    /// page outline on every side.
    fn in_view(&mut self, bounds: Bounds<Pixels>) -> bool {
        let viewport = self.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
        bounds.left() >= viewport.left() + px(1.5)
            && bounds.right() <= viewport.right() - px(1.5)
            && bounds.top() >= viewport.top() + px(1.5)
            && bounds.bottom() <= viewport.bottom() - px(1.5)
    }
}

fn near(a: Pixels, b: Pixels) -> bool {
    (f32::from(a) - f32::from(b)).abs() <= TOLERANCE
}

#[gpui::test]
fn two_pages_shows_pairs_side_by_side_and_the_cover_alone(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    assert_eq!(h.view().mode(), PageViewMode::TwoPagesContinuous);
    // The view centre falls between the pair: page 1 stays current.
    assert_eq!(h.current_page(), 0);
    let (first, second) = (h.page(0), h.page(1));
    assert!(near(first.top(), second.top()), "{first:?} {second:?}");
    assert!(second.left() > first.right(), "page 2 right of page 1");
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    // The pair, Fit Width by default, fills the view across and is centred.
    assert!(near(
        first.left() - viewport.left(),
        viewport.right() - second.right()
    ));

    h.action(ToggleCoverPageAlone);
    assert!(h.view().cover_alone());
    assert_eq!(h.current_page(), 0, "the cover stays current and in view");
    let pages = h.pages();
    let cover = h.page(0);
    assert!(
        pages
            .iter()
            .all(|(page, bounds)| *page == 0 || !near(bounds.top(), cover.top())),
        "the cover shares its row: {pages:?}"
    );
    // The cover is alone in its row, so it is centred.
    assert!(
        f32::from((cover.center().x - viewport.center().x).abs()) < 2.,
        "the cover is centred: {cover:?} in {viewport:?}"
    );
    if let (Some((_, two)), Some((_, three))) = (
        pages.iter().find(|(page, _)| *page == 1),
        pages.iter().find(|(page, _)| *page == 2),
    ) {
        assert!(near(two.top(), three.top()) && three.left() > two.right());
        assert!(near(three.left(), cover.left()), "page 3 below the cover");
    }
    h.action(ToggleCoverPageAlone);
    assert!(!h.view().cover_alone());
}

#[gpui::test]
fn two_pages_fits_the_pair_and_aligns_mixed_sizes_at_their_tops(cx: &mut TestAppContext) {
    let mut h = setup(cx, &MIXED_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitWidth);
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let (letter, tabloid) = (h.page(0), h.page(1));
    assert!(near(letter.top(), tabloid.top()), "tops meet");
    assert!(
        (f32::from(tabloid.size.width) / f32::from(letter.size.width) - 2.).abs() < 0.01,
        "each page keeps its own size"
    );
    let row = f32::from(tabloid.right() - letter.left());
    // The view less its edge room on both sides.
    let room = 2. * butter_paper::viewer::PAGE_EDGE_ROOM;
    assert!(
        (row - (f32::from(viewport.size.width) - room)).abs()
            <= 0.002 * f32::from(viewport.size.width) + TOLERANCE,
        "Fit Width fits the pair: {row} in {viewport:?}"
    );

    h.action(FitPage);
    assert_eq!(h.view().zoom_preset(), ViewerZoomPreset::FitPage);
    let (letter, tabloid) = (h.page(0), h.page(1));
    for page in [letter, tabloid] {
        assert!(
            page.left() >= viewport.left() - px(TOLERANCE)
                && page.right() <= viewport.right() + px(TOLERANCE)
                && page.top() >= viewport.top() - px(TOLERANCE)
                && page.bottom() <= viewport.bottom() + px(TOLERANCE),
            "Fit Page shows the whole pair: {page:?} in {viewport:?}"
        );
    }
    assert!(near(
        letter.left() - viewport.left(),
        viewport.right() - tabloid.right()
    ));
    // The paper edges stay in view, with room for the outline round the
    // current page: at least 2 px clear on every side.
    let clear = [
        f32::from(letter.left() - viewport.left()),
        f32::from(viewport.right() - tabloid.right()),
        f32::from(letter.top() - viewport.top()),
        f32::from(viewport.bottom() - letter.bottom().max(tabloid.bottom())),
    ];
    assert!(
        clear.iter().all(|room| *room >= 1.5),
        "the row's edges are clipped: {clear:?}"
    );
}

#[gpui::test]
fn two_pages_keeps_the_page_gone_to_current_and_moves_by_rows(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    assert_eq!(h.current_page(), 0);
    // Next turns a spread: to the first page of the next row, which comes
    // into view and is current.
    h.action(NavigateNextPage);
    assert_eq!(h.current_page(), 2, "pages 3–4, page 3 current");
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let (two, three) = (h.page(2), h.page(3));
    assert!(near(two.top(), three.top()));
    assert!(
        two.top() >= viewport.top() - px(TOLERANCE)
            && two.bottom() <= viewport.bottom() + px(TOLERANCE)
    );
    h.action(NavigateNextPage);
    assert_eq!(h.current_page(), 4, "the last row: page 5 alone");
    let navigator = h
        .workspace
        .read_with(h.cx, |workspace, _| workspace.page_navigator().clone());
    assert!(!navigator.read_with(h.cx, |navigator, _| navigator.can_go_forward()));
    h.action(NavigateNextPage);
    assert_eq!(h.current_page(), 4, "no row after the last");
    h.action(NavigatePreviousPage);
    assert_eq!(h.current_page(), 2);
    h.action(NavigatePreviousPage);
    assert_eq!(h.current_page(), 0);
    assert!(!navigator.read_with(h.cx, |navigator, _| navigator.can_go_back()));
    // End goes to the first page of the last row; with the cover alone
    // (rows 1, 2–3, 4–5) that is page 4.
    h.action(NavigateEnd);
    assert_eq!(h.current_page(), 4);
    h.action(ToggleCoverPageAlone);
    h.action(NavigateEnd);
    assert_eq!(h.current_page(), 3);
    h.action(NavigatePreviousPage);
    assert_eq!(h.current_page(), 1, "pages 2–3, page 2 current");
    h.action(NavigatePreviousPage);
    assert_eq!(h.current_page(), 0, "the cover");
    h.action(ToggleCoverPageAlone);

    // The page field still goes to any page, showing its row.
    navigator.update(h.cx, |_, cx| {
        cx.emit(butter_paper::page_navigator::PageNavigatorEvent::GoTo(3))
    });
    h.settle();
    assert_eq!(h.current_page(), 3, "page 4, the right page of its row");
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let four = h.page(3);
    assert!(
        four.top() >= viewport.top() - px(TOLERANCE)
            && four.bottom() <= viewport.bottom() + px(TOLERANCE)
    );
    // Next from there turns to the next row, page 5.
    h.action(NavigateNextPage);
    assert_eq!(h.current_page(), 4);

    // Back to Continuous, the current page stays, and Next goes one page.
    h.action(ContinuousView);
    assert_eq!(h.view().mode(), PageViewMode::Continuous);
    assert_eq!(h.current_page(), 4);
    h.action(NavigatePreviousPage);
    assert_eq!(h.current_page(), 3);
}

#[gpui::test]
fn two_pages_turns_one_page_of_a_pair_on_its_own(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    // A click on the right page makes it current.
    let right = h.page(1).center();
    h.cx.simulate_click(right, Modifiers::default());
    h.settle();
    assert_eq!(h.current_page(), 1);
    h.action(RotatePageRight);
    let (left, right) = (h.page(0), h.page(1));
    assert!(left.size.height > left.size.width, "page 1 stays upright");
    assert!(
        right.size.width > right.size.height,
        "page 2 turned: {right:?}"
    );
    assert!(near(left.top(), right.top()) && right.left() > left.right());
}

#[gpui::test]
fn a_rectangle_drawn_on_the_right_page_lands_on_it(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    h.cx.simulate_keystrokes("r");
    h.settle();
    let right = h.page(1);
    let from = point(right.left() + px(40.), right.top() + px(60.));
    h.drag(from, point(from.x + px(80.), from.y + px(60.)));
    assert_eq!(h.rectangles(), vec![1]);
    // And on the left page of the pair.
    h.cx.simulate_keystrokes("r");
    h.settle();
    let left = h.page(0);
    let from = point(left.left() + px(40.), left.top() + px(60.));
    h.drag(from, point(from.x + px(80.), from.y + px(60.)));
    let mut pages = h.rectangles();
    pages.sort();
    assert_eq!(pages, vec![0, 1]);
}

#[gpui::test]
fn split_view_shows_two_panes_with_their_own_zoom_and_scroll(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(ToggleSplitView);
    assert_eq!(h.split(), Some((PaneSide::Left, 0.5)));
    let left = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap();
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    assert!(
        near(left.size.width, right.size.width),
        "{left:?} {right:?}"
    );
    let ring = h.cx.debug_bounds(SPLIT_ACTIVE_RING_ID).unwrap();
    assert!(
        near(ring.left(), left.left()),
        "the left pane is ringed active"
    );
    let other_viewport = h.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID).unwrap();
    assert!(other_viewport.left() >= right.left() - px(TOLERANCE));
    // Each view lies inside its pane's ring width, so the active ring never
    // covers the room left for the page outline.
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let inset = px(butter_paper::document_workspace::SPLIT_ACTIVE_RING_WIDTH);
    for (view, pane) in [(viewport, left), (other_viewport, right)] {
        assert!(
            view.left() >= pane.left() + inset - px(0.01)
                && view.right() <= pane.right() - inset + px(0.01)
                && view.top() >= pane.top() + inset - px(0.01)
                && view.bottom() <= pane.bottom() - inset + px(0.01),
            "the view {view:?} lies inside the ring of {pane:?}"
        );
    }
    let other_pages = h.workspace.read_with(h.cx, |workspace, cx| {
        workspace.other_pane_visible_pages(workspace.active_document_id().unwrap(), cx)
    });
    assert!(
        other_pages.is_some_and(|pages| !pages.is_empty()),
        "the other pane lays out pages"
    );

    let (other_before, _, other_scroll) = h.other();
    h.action(ZoomIn);
    h.action(ZoomIn);
    let active_zoom = h.view().zoom_percent();
    let (other_after, _, other_scroll_after) = h.other();
    assert!(active_zoom > other_after.zoom_percent() + 1.);
    assert_eq!(other_before.zoom_percent(), other_after.zoom_percent());
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let scroll_before = h.view().scroll();
    h.wheel(viewport.center(), -300.);
    assert!(
        h.view().scroll().1 > scroll_before.1,
        "the active pane scrolled"
    );
    assert_eq!(other_scroll, other_scroll_after);
    assert_eq!(h.other().2, other_scroll_after, "the other pane did not");

    h.action(ToggleSplitView);
    assert_eq!(h.split(), None);
    assert!(
        (h.view().zoom_percent() - active_zoom).abs() < 0.01,
        "the active pane's view stays"
    );
    assert!(h.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID).is_none());
}

#[gpui::test]
fn split_view_panes_share_edits_and_undo_and_the_toolbar_acts_on_the_active_one(
    cx: &mut TestAppContext,
) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(ToggleSplitView);
    h.cx.simulate_keystrokes("r");
    h.settle();
    let page = h.page(0);
    let from = point(page.left() + px(40.), page.top() + px(60.));
    h.drag(from, point(from.x + px(80.), from.y + px(60.)));
    assert_eq!(h.rectangles(), vec![0]);
    let document = h.document;
    let scene = h.workspace.read_with(h.cx, |workspace, cx| {
        workspace.thumbnail_annotation_scene(document, 0, cx)
    });
    assert_eq!(
        scene.rectangles.len(),
        1,
        "the other pane draws the same markup"
    );

    // A press in the right pane makes it active and draws nothing.
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    h.cx.simulate_keystrokes("r");
    h.settle();
    h.drag(
        right.center(),
        point(right.center().x + px(60.), right.center().y + px(40.)),
    );
    assert_eq!(h.split().map(|(side, _)| side), Some(PaneSide::Right));
    assert_eq!(h.rectangles(), vec![0], "the activating press drew nothing");
    let ring = h.cx.debug_bounds(SPLIT_ACTIVE_RING_ID).unwrap();
    assert!(
        ring.left() >= right.left() - px(TOLERANCE),
        "the ring moved right"
    );

    // Undo there undoes the edit made in the left pane.
    let dirty = |h: &mut Harness<'_>| {
        h.workspace
            .read_with(h.cx, |workspace, cx| {
                workspace.annotation_snapshot(document, cx)
            })
            .unwrap()
            .dirty
    };
    assert!(dirty(&mut h));
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.undo_annotations(document, cx).unwrap();
    });
    h.settle();
    assert!(h.rectangles().is_empty());

    // The toolbar's zoom acts on the right pane only.
    let left_zoom = h.other().0.zoom_percent();
    h.action(ZoomIn);
    assert!((h.other().0.zoom_percent() - left_zoom).abs() < 0.01);
    assert!(h.view().zoom_percent() > left_zoom + 1.);
    assert_eq!(h.view().zoom_preset(), ViewerZoomPreset::Manual);
    assert_ne!(h.other().0.zoom_preset(), ViewerZoomPreset::Manual);
}

#[gpui::test]
fn the_split_view_divider_drags_and_moves_from_the_keyboard(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(ToggleSplitView);
    let divider = h.cx.debug_bounds(SPLIT_DIVIDER_ID).unwrap();
    let left_before = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().size.width;
    let start = divider.center();
    h.drag(start, point(start.x + px(120.), start.y));
    let left_after = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().size.width;
    assert!(
        (f32::from(left_after - left_before) - 120.).abs() <= TOLERANCE,
        "{left_before:?} → {left_after:?}"
    );
    // Dragging far stops at the least pane width.
    let divider = h.cx.debug_bounds(SPLIT_DIVIDER_ID).unwrap();
    h.drag(divider.center(), point(px(1_270.), divider.center().y));
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    assert!(
        (f32::from(right.size.width) - butter_paper::document_session::MIN_PANE_WIDTH).abs()
            <= TOLERANCE,
        "{right:?}"
    );

    // The divider has the focus after the drag: Left moves it 16 px, Enter
    // puts it back in the middle.
    let before = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().size.width;
    h.cx.simulate_keystrokes("left");
    h.settle();
    let after = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().size.width;
    assert!(
        (f32::from(before - after) - 16.).abs() <= TOLERANCE,
        "{before:?} → {after:?}"
    );
    h.cx.simulate_keystrokes("enter");
    h.settle();
    let left = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap();
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    assert!(near(left.size.width, right.size.width));
    // The pages did not move because of the keys: the divider took them.
    assert_eq!(h.split().map(|(side, _)| side), Some(PaneSide::Left));
}

/// The page point at the view centre and its page, read from where the
/// pages of a viewport paint (`prefix` "other-" for the other pane).
fn centre_point(h: &mut Harness<'_>, viewport_id: &'static str, prefix: &str) -> (u32, f32, f32) {
    let viewport = h.cx.debug_bounds(viewport_id).unwrap();
    let centre = viewport.center();
    let document = h.document;
    (0..h.page_count())
        .filter_map(|page| {
            let id: &'static str = Box::leak(
                format!(
                    "{prefix}{}",
                    document_viewer_page_id(document, page as usize)
                )
                .into_boxed_str(),
            );
            h.cx.debug_bounds(id).map(|bounds| (page, bounds))
        })
        .find(|(_, bounds)| bounds.contains(&centre))
        .map(|(page, bounds)| {
            (
                page,
                f32::from(centre.x - bounds.left()) / f32::from(bounds.size.width),
                f32::from(centre.y - bounds.top()) / f32::from(bounds.size.height),
            )
        })
        .unwrap_or_else(|| panic!("no page at the centre of {viewport_id}"))
}

/// Split View on in Two Pages with the cover alone at a free zoom: the new
/// pane shows the current page's row from its top and the page in its own
/// width, not shifted by the old, wider view's centre.
#[gpui::test]
fn the_new_pane_shows_the_current_row_in_its_own_width(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(ToggleCoverPageAlone);
    let document = h.document;
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.set_view_configuration(document, PageViewMode::TwoPagesContinuous, 150., cx);
    });
    h.settle();
    // A page under the centre: pan right onto the right column.
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    h.cx.simulate_mouse_move(viewport.center(), None, Modifiers::default());
    h.cx.simulate_event(ScrollWheelEvent {
        position: viewport.center(),
        delta: ScrollDelta::Pixels(point(px(-200.), px(0.))),
        ..Default::default()
    });
    h.settle();
    let current = h.current_page();
    let before = centre_point(&mut h, DOCUMENT_VIEWPORT_ID, "");
    assert_eq!(before.0, current);
    h.action(ToggleSplitView);
    assert_eq!(h.other().1, current, "the new pane shows the current page");
    let other = h.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID).unwrap();
    let id: &'static str = Box::leak(
        format!(
            "other-{}",
            document_viewer_page_id(document, current as usize)
        )
        .into_boxed_str(),
    );
    let page =
        h.cx.debug_bounds(id)
            .expect("the current page paints in the new pane");
    assert!(
        near(page.top(), other.top()),
        "its row is at the top: {page:?} in {other:?}"
    );
    assert!(
        page.left() < other.right() && page.right() > other.left(),
        "the page is in the pane's width: {page:?} in {other:?}"
    );
    // And at Fit Width the new pane frames its row across its own width.
    h.action(FitWidth);
    h.action(ToggleSplitView);
    h.action(ToggleSplitView);
    let right = h.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID).unwrap();
    let document = h.document;
    let other_pages = (0..h.page_count())
        .filter_map(|page| {
            let id: &'static str = Box::leak(
                format!("other-{}", document_viewer_page_id(document, page as usize))
                    .into_boxed_str(),
            );
            h.cx.debug_bounds(id)
        })
        .collect::<Vec<_>>();
    assert!(!other_pages.is_empty());
    for page in other_pages {
        assert!(
            page.left() >= right.left() - px(TOLERANCE)
                && page.right() <= right.right() + px(TOLERANCE),
            "a page of the new pane is off its width: {page:?} in {right:?}"
        );
    }
}

/// Split View off at a free zoom: the wider view centres the pair across,
/// as a fit would, and keeps the height in view.
#[gpui::test]
fn split_view_off_centres_the_pair_across(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    let document = h.document;
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.set_view_configuration(document, PageViewMode::TwoPagesContinuous, 60., cx);
    });
    h.settle();
    h.action(ToggleSplitView);
    // The narrower pane is scrolled across, as the reader leaves it.
    let pane = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    h.wheel(pane.center(), 0.);
    h.cx.simulate_event(ScrollWheelEvent {
        position: pane.center(),
        delta: ScrollDelta::Pixels(point(px(-150.), px(0.))),
        ..Default::default()
    });
    h.settle();
    let scroll_y = h.view().scroll().1;
    h.action(ToggleSplitView);
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let current = h.current_page();
    let row = if current.is_multiple_of(2) {
        current
    } else {
        current - 1
    };
    let (left, right) = (h.page(row), h.page(row + 1));
    assert!(
        near(
            left.left() - viewport.left(),
            viewport.right() - right.right()
        ),
        "the pair is not centred: {left:?} {right:?} in {viewport:?}"
    );
    assert!(
        (h.view().scroll().1 - scroll_y).abs() <= TOLERANCE,
        "the height in view stays"
    );
}

/// Tab reaches the Split View divider, and the divider then takes the
/// arrow keys.
#[gpui::test]
fn tab_reaches_the_split_view_divider(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(ToggleSplitView);
    let focused = |h: &mut Harness<'_>| {
        let workspace = h.workspace.clone();
        h.cx.update(|window, cx| workspace.read(cx).split_divider_focused(window))
    };
    let mut reached = false;
    for _ in 0..80 {
        h.cx.simulate_keystrokes("tab");
        h.cx.update(|window, cx| window.draw(cx).clear(cx));
        if focused(&mut h) {
            reached = true;
            break;
        }
    }
    assert!(reached, "Tab never reached the divider");
    let before = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().size.width;
    h.cx.simulate_keystrokes("right");
    h.settle();
    let after = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().size.width;
    assert!((f32::from(after - before) - 16.).abs() <= TOLERANCE);
}

/// Split View on and off keeps the current page in both panes: each pane
/// refits to its width and brings the current page's row to the top, as a
/// go-to-page does, rather than taking the page under its new centre.
/// Two Pages, Cover page alone, Fit Page, the least window with Page
/// Thumbnails open; from page 1 and from page 5.
#[gpui::test]
fn split_view_keeps_the_current_page_in_both_panes(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.cx.simulate_resize(size(
        butter_paper::window_title_bar::DOCUMENT_WINDOW_MIN_SIZE.width,
        px(760.),
    ));
    h.settle();
    let rail =
        h.cx.debug_bounds("document-left-rail-pages")
            .unwrap()
            .center();
    h.cx.simulate_click(rail, Modifiers::default());
    h.settle();
    assert!(h.cx.debug_bounds("document-thumbnail-strip").is_some());
    h.action(TwoPagesContinuousView);
    h.action(ToggleCoverPageAlone);
    h.action(FitPage);
    let document = h.document;
    for page in [0_u32, 4] {
        let navigator = h
            .workspace
            .read_with(h.cx, |workspace, _| workspace.page_navigator().clone());
        navigator.update(h.cx, |_, cx| {
            cx.emit(butter_paper::page_navigator::PageNavigatorEvent::GoTo(page))
        });
        h.settle();
        assert_eq!(h.current_page(), page, "before Split View");
        h.action(ToggleSplitView);
        assert_eq!(
            h.current_page(),
            page,
            "the active pane keeps page {}",
            page + 1
        );
        assert_eq!(h.other().1, page, "the new pane shows page {}", page + 1);
        // Each pane shows the page's row in view.
        let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
        let shown = h.page(page);
        assert!(
            shown.top() >= viewport.top() - px(TOLERANCE) && shown.top() < viewport.bottom(),
            "page {} is not in view: {shown:?} in {viewport:?}",
            page + 1
        );
        let other = h.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID).unwrap();
        let id: &'static str = Box::leak(
            format!("other-{}", document_viewer_page_id(document, page as usize)).into_boxed_str(),
        );
        let other_shown =
            h.cx.debug_bounds(id)
                .expect("the page paints in the new pane");
        assert!(
            other_shown.top() >= other.top() - px(TOLERANCE) && other_shown.top() < other.bottom(),
            "page {} is not in view in the new pane",
            page + 1
        );
        h.action(ToggleSplitView);
        assert_eq!(
            h.current_page(),
            page,
            "Split View off keeps page {}",
            page + 1
        );
        let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
        let shown = h.page(page);
        assert!(
            shown.top() >= viewport.top() - px(TOLERANCE) && shown.top() < viewport.bottom(),
            "page {} is not in view after Split View off",
            page + 1
        );
    }
}

/// Edit PDF is the document's mode: on or off from either pane, both
/// panes draw it (the frames round the paragraphs that a click edits).
#[gpui::test]
fn edit_pdf_shows_in_both_split_view_panes_and_turns_off_in_both(cx: &mut TestAppContext) {
    let mut h = setup_with_text(cx, &UNIFORM_PAGES, true);
    h.action(ToggleSplitView);
    let document = h.document;
    let overlay = |h: &mut Harness<'_>, other: bool| {
        let id = document_edit_pdf_overlay_id(document, 0);
        let id: &'static str =
            Box::leak(if other { format!("other-{id}") } else { id }.into_boxed_str());
        h.cx.debug_bounds(id)
    };
    let edit_mode = |h: &mut Harness<'_>| {
        h.workspace
            .read_with(h.cx, |workspace, _| workspace.content_edit_mode(document))
    };
    assert!(overlay(&mut h, false).is_none());
    assert!(overlay(&mut h, true).is_none());

    // On in the left pane: both panes frame page 1's paragraph, each in
    // its own pane.
    h.action(ToggleEditPdf);
    assert!(edit_mode(&mut h));
    let active = overlay(&mut h, false).expect("the active pane draws Edit PDF");
    let other = overlay(&mut h, true).expect("the other pane draws Edit PDF");
    let left = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap();
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    assert!(
        active.right() <= left.right() + px(TOLERANCE),
        "{active:?} {left:?}"
    );
    assert!(
        other.left() >= right.left() - px(TOLERANCE),
        "{other:?} {right:?}"
    );

    // The first press in the right pane only makes it active; Edit PDF
    // stays on in both.
    h.drag(right.center(), right.center());
    assert_eq!(h.split().map(|(side, _)| side), Some(PaneSide::Right));
    assert!(edit_mode(&mut h));
    assert!(overlay(&mut h, false).is_some());
    assert!(overlay(&mut h, true).is_some());

    // Off from the right pane: off in both.
    h.action(ToggleEditPdf);
    assert!(!edit_mode(&mut h));
    assert!(overlay(&mut h, false).is_none(), "the active pane clears");
    assert!(overlay(&mut h, true).is_none(), "the other pane clears");

    // On from the right pane: both again.
    h.action(ToggleEditPdf);
    assert!(overlay(&mut h, false).is_some());
    assert!(overlay(&mut h, true).is_some());

    // A paragraph edited in the active pane shows its frame in the other
    // pane too, which holds no second text input.
    let page = h.page(0);
    let scale = f32::from(page.size.width) / 612.;
    let at = point(
        page.left() + px(70. * scale),
        page.top() + px((792. - 410.) * scale),
    );
    for click_count in [1, 2] {
        h.cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
        h.cx.simulate_event(gpui::MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
        });
    }
    h.settle();
    let editing = |h: &mut Harness<'_>| {
        h.workspace
            .read_with(h.cx, |workspace, cx| workspace.page_text_editing_text(cx))
    };
    assert_eq!(editing(&mut h).as_deref(), Some("Hello world"));
    assert!(
        overlay(&mut h, true).is_some(),
        "the other pane frames the edit"
    );
    // Typing goes to the one input, in the active pane: it replaces the
    // word the double click selected.
    h.cx.simulate_keystrokes("x");
    h.settle();
    assert_eq!(editing(&mut h).as_deref(), Some("x world"));
    assert!(overlay(&mut h, true).is_some());
}

/// Page Thumbnails follow the active Split View pane: its current page is
/// marked and in view, a thumbnail click moves that pane only, and each
/// pane keeps the list where it left it.
#[gpui::test]
fn page_thumbnails_follow_the_active_split_view_pane(cx: &mut TestAppContext) {
    let mut h = setup(cx, &MANY_PAGES);
    let rail =
        h.cx.debug_bounds("document-left-rail-pages")
            .unwrap()
            .center();
    h.cx.simulate_click(rail, Modifiers::default());
    h.settle();
    h.action(ToggleSplitView);
    let document = h.document;
    let strip =
        h.cx.debug_bounds(butter_paper::document_workspace::DOCUMENT_THUMBNAIL_STRIP_ID)
            .expect("Page Thumbnails show");
    let thumbnail = |h: &mut Harness<'_>, page: u32| -> Option<Bounds<Pixels>> {
        let id: &'static str = Box::leak(document_thumbnail_id(document, page).into_boxed_str());
        h.cx.debug_bounds(id)
            .filter(|bounds| bounds.bottom() > strip.top() && bounds.top() < strip.bottom())
    };
    let marked = |h: &mut Harness<'_>| {
        h.workspace
            .read_with(h.cx, |workspace, cx| workspace.selected_pages(document, cx))
    };
    let click = |h: &mut Harness<'_>, at: gpui::Point<Pixels>| {
        h.cx.simulate_click(at, Modifiers::default());
        h.settle();
    };
    let go_to = |h: &mut Harness<'_>, page: u32| {
        let navigator = h
            .workspace
            .read_with(h.cx, |workspace, _| workspace.page_navigator().clone());
        navigator.update(h.cx, |_, cx| {
            cx.emit(butter_paper::page_navigator::PageNavigatorEvent::GoTo(page))
        });
        h.settle();
    };
    assert!(thumbnail(&mut h, 0).is_some());

    // The right pane goes to page 10, then to page 9 from its thumbnail.
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap().center();
    click(&mut h, right);
    assert_eq!(h.split().map(|(side, _)| side), Some(PaneSide::Right));
    go_to(&mut h, 9);
    let page_9 = thumbnail(&mut h, 8).expect("page 10's neighbour shows");
    click(&mut h, page_9.center());
    assert_eq!(h.current_page(), 8, "the thumbnail moved the right pane");
    assert_eq!(h.other().1, 0, "and not the left pane");
    assert_eq!(marked(&mut h), vec![8]);
    let page_9_top = thumbnail(&mut h, 8).unwrap().top();
    assert!(thumbnail(&mut h, 0).is_none(), "page 1 is out of the list");

    // The left pane: its page 1 is marked and in the list.
    let left = h.cx.debug_bounds(SPLIT_PANE_LEFT_ID).unwrap().center();
    click(&mut h, left);
    assert_eq!(h.split().map(|(side, _)| side), Some(PaneSide::Left));
    assert_eq!(h.current_page(), 0);
    assert_eq!(marked(&mut h), vec![0], "the left pane's page is marked");
    assert!(
        thumbnail(&mut h, 0).is_some(),
        "the list shows the left pane's page"
    );

    // Scrolled in the left pane, the list stays there for the left pane.
    h.wheel(strip.center(), -250.);
    let shown_top = thumbnail(&mut h, 2).expect("page 3 shows").top();
    click(&mut h, right);
    assert_eq!(marked(&mut h), vec![8], "the right pane's page is marked");
    let back = thumbnail(&mut h, 8).expect("the list shows page 9 again");
    assert!(near(back.top(), page_9_top), "where the right pane left it");
    click(&mut h, left);
    let again = thumbnail(&mut h, 2).expect("page 3 shows again");
    assert!(near(again.top(), shown_top), "where the left pane left it");

    // Each pane keeps the thumbnails selected in it.
    let page_3 = thumbnail(&mut h, 2).unwrap().center();
    let page_4 = thumbnail(&mut h, 3).expect("page 4 shows").center();
    click(&mut h, page_3);
    h.cx.simulate_click(page_4, Modifiers::secondary_key());
    h.settle();
    assert_eq!(marked(&mut h), vec![2, 3]);
    click(&mut h, right);
    assert_eq!(marked(&mut h), vec![8], "the right pane's selection");
    click(&mut h, left);
    assert_eq!(
        marked(&mut h),
        vec![2, 3],
        "the left pane's selection again"
    );
}

/// The current page's outline (2 px outside the paper) and a dark page's
/// ring show in full at every edge of the view: each fit and each scroll
/// limit leaves the layout's edge room clear round the pages.
#[gpui::test]
fn every_view_leaves_room_for_the_page_outline_at_its_edges(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::SinglePageView;
    use butter_paper::viewer::PAGE_EDGE_ROOM;
    // The room, less float error; a scroll limit leaves it, less than a
    // pixel more after rounding.
    let room = PAGE_EDGE_ROOM - 0.01;
    let at_limit = |side: f32| side >= room && side < PAGE_EDGE_ROOM + 1.;
    let mut h = setup(cx, &UNIFORM_PAGES);
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let clear = |page: Bounds<Pixels>, view: Bounds<Pixels>| {
        [
            f32::from(page.left() - view.left()),
            f32::from(view.right() - page.right()),
            f32::from(page.top() - view.top()),
            f32::from(view.bottom() - page.bottom()),
        ]
    };
    let wheel = |h: &mut Harness, view: Bounds<Pixels>, dx: f32, dy: f32| {
        h.cx.simulate_mouse_move(view.center(), None, Modifiers::default());
        h.cx.simulate_event(ScrollWheelEvent {
            position: view.center(),
            delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
            ..Default::default()
        });
        h.settle();
    };

    // Fit Width in Continuous: room at the left and the right, and above
    // page 1 at the top of the document.
    h.action(FitWidth);
    let [left, right, top, _] = clear(h.page(0), viewport);
    assert!(
        left >= room && right >= room && at_limit(top),
        "Fit Width cuts the outline: {:?}",
        [left, right, top]
    );
    // At the end of the scroll, room below the last page.
    wheel(&mut h, viewport, 0., -100_000.);
    let [.., bottom] = clear(h.page(4), viewport);
    assert!(at_limit(bottom), "the last page's bottom: {bottom}");
    // Zoomed past the view's width, scrolled to the right edge and back
    // to the left: room at each.
    h.action(ZoomIn);
    h.action(ZoomIn);
    wheel(&mut h, viewport, -100_000., 0.);
    let current = h.current_page();
    let page = h.page(current);
    assert!(page.size.width > viewport.size.width);
    let [_, right, ..] = clear(page, viewport);
    assert!(at_limit(right), "the right edge: {right}");
    wheel(&mut h, viewport, 100_000., 0.);
    let current = h.current_page();
    let page = h.page(current);
    let [left, ..] = clear(page, viewport);
    assert!(at_limit(left), "the left edge: {left}");

    // Fit Page in Single Page and in Two Pages: room on all four sides.
    h.action(SinglePageView);
    h.action(FitPage);
    let current = h.current_page();
    let sides = clear(h.page(current), viewport);
    assert!(
        sides.iter().all(|side| *side >= room),
        "Single Page Fit Page cuts the outline: {sides:?}"
    );
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    // The last row, page 5 alone and still centred, then the pair before.
    assert_eq!(h.current_page(), 4);
    let lone = h.page(4);
    assert!(near(lone.center().x, viewport.center().x));
    for _ in 0..2 {
        let current = h.current_page();
        let top = h.page(current).top();
        let row = h
            .pages()
            .into_iter()
            .filter(|(_, page)| near(page.top(), top))
            .map(|(_, page)| page)
            .reduce(|row, page| row.union(&page))
            .unwrap();
        let sides = clear(row, viewport);
        assert!(
            sides.iter().all(|side| *side >= room),
            "Two Pages Fit Page cuts the outline: {sides:?}"
        );
        h.action(NavigatePreviousPage);
    }

    // Split View: the other pane at Fit Width leaves the room too.
    h.action(ContinuousView);
    h.action(FitWidth);
    h.action(ToggleSplitView);
    let pane = h.cx.debug_bounds(SPLIT_OTHER_VIEWPORT_ID).unwrap();
    let current = h.other().1;
    let id: &'static str = Box::leak(
        format!(
            "other-{}",
            document_viewer_page_id(h.document, current as usize)
        )
        .into_boxed_str(),
    );
    let page = h.cx.debug_bounds(id).expect("the pane paints its page");
    let [left, right, ..] = clear(page, pane);
    assert!(
        left >= room && right >= room,
        "the other pane cuts the outline: {:?}",
        [left, right]
    );
}

fn box_armed(h: &mut Harness<'_>) -> bool {
    let document = h.document;
    h.workspace.read_with(h.cx, |workspace, cx| {
        workspace.active_selection_marquee(document, cx).is_some()
    })
}

/// Presses at `from`, drags to `to` and reports whether a selection box or
/// lasso shows during the drag, then releases.
fn drag_shows_box(h: &mut Harness<'_>, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) -> bool {
    h.cx.simulate_mouse_move(from, None, Modifiers::default());
    h.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    h.cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    h.settle();
    let shown = box_armed(h);
    h.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    h.settle();
    shown
}

#[gpui::test]
fn a_press_that_activates_the_other_split_pane_starts_no_selection_box(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(ToggleSplitView);
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    let from = point(right.center().x - px(60.), right.center().y - px(40.));
    let to = point(from.x + px(80.), from.y + px(60.));
    assert!(
        !drag_shows_box(&mut h, from, to),
        "the activating press only focuses the pane"
    );
    assert_eq!(h.split().map(|(side, _)| side), Some(PaneSide::Right));
    // The next press, in the active pane, starts the box as before.
    let right = h.cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    let from = point(right.center().x - px(60.), right.center().y - px(40.));
    let to = point(from.x + px(80.), from.y + px(60.));
    assert!(
        drag_shows_box(&mut h, from, to),
        "a press in the active pane drags a box"
    );
}

#[gpui::test]
fn a_press_on_empty_space_of_the_other_page_only_makes_it_current(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    assert_eq!(h.current_page(), 0);
    let right = h.page(1);
    let from = point(right.left() + px(40.), right.top() + px(60.));
    let to = point(from.x + px(80.), from.y + px(60.));
    assert!(
        !drag_shows_box(&mut h, from, to),
        "the press that makes page 2 current starts no box"
    );
    assert_eq!(h.current_page(), 1, "the press made page 2 current");
    assert!(
        drag_shows_box(&mut h, from, to),
        "the next press, on the current page, drags a box"
    );
    // The current page keeps the old behaviour on its own empty space.
    let left = h.page(0);
    let from = point(left.left() + px(40.), left.top() + px(60.));
    let to = point(from.x + px(80.), from.y + px(60.));
    assert!(
        !drag_shows_box(&mut h, from, to),
        "page 1 was not current: its first press only picks it"
    );
    assert_eq!(h.current_page(), 0);
    assert!(drag_shows_box(&mut h, from, to));
}

#[gpui::test]
fn a_press_on_a_markup_of_the_other_page_selects_it_and_makes_the_page_current(
    cx: &mut TestAppContext,
) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    h.cx.simulate_keystrokes("r");
    h.settle();
    let right = h.page(1);
    let from = point(right.left() + px(40.), right.top() + px(60.));
    let to = point(from.x + px(80.), from.y + px(60.));
    h.drag(from, to);
    assert_eq!(h.rectangles(), vec![1]);
    // Page 1 becomes current again from its empty space.
    let left = h.page(0);
    let empty = point(left.left() + px(40.), left.top() + px(60.));
    h.drag(empty, empty);
    assert_eq!(h.current_page(), 0);
    h.cx.simulate_keystrokes("escape");
    h.settle();
    let document = h.document;
    let selected = |h: &mut Harness<'_>| {
        h.workspace
            .read_with(h.cx, |workspace, cx| {
                workspace.annotation_snapshot(document, cx)
            })
            .unwrap()
            .selected_id
    };
    assert!(selected(&mut h).is_none());
    // The rectangle's edge, on page 2, which is not current.
    h.drag(from, from);
    assert!(selected(&mut h).is_some(), "the press selected the markup");
    assert_eq!(h.current_page(), 1, "and made its page current");
}

/// Two Pages (not Two Pages Continuous) shows one spread at a time, as
/// Single Page view shows one page: only that spread is laid out, Page
/// Down, Next, End and Home turn spreads, and a swipe past the spread's
/// edge turns to the next or previous spread.
#[gpui::test]
fn two_pages_shows_one_spread_at_a_time(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(FitPage);
    h.action(TwoPagesView);
    assert_eq!(h.view().mode(), PageViewMode::TwoPages);
    assert_eq!(h.painted(), vec![0, 1], "only the first spread");
    let (first, second) = (h.page(0), h.page(1));
    assert!(near(first.top(), second.top()) && second.left() > first.right());
    assert!(
        h.in_view(first) && h.in_view(second),
        "Fit Page fits the spread"
    );
    // Zoomed far out, still only the spread is laid out.
    let document = h.document;
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.set_view_configuration(document, PageViewMode::TwoPages, 20., cx);
    });
    h.settle();
    assert_eq!(h.painted(), vec![0, 1], "no other spread at 20%");
    h.action(FitPage);

    // Page Down turns to the next spread, Page Up back.
    h.cx.simulate_keystrokes("pagedown");
    h.settle();
    assert_eq!(h.current_page(), 2);
    assert_eq!(h.painted(), vec![2, 3]);
    let (three, four) = (h.page(2), h.page(3));
    assert!(h.in_view(three) && h.in_view(four), "the spread fits");
    h.cx.simulate_keystrokes("pageup");
    h.settle();
    assert_eq!(h.current_page(), 0);
    assert_eq!(h.painted(), vec![0, 1]);
    // The arrow keys turn too when the spread fits.
    h.cx.simulate_keystrokes("down");
    h.settle();
    assert_eq!(h.current_page(), 2, "Down at the spread's bottom edge");
    h.cx.simulate_keystrokes("up");
    h.settle();
    assert_eq!(h.current_page(), 0, "Up at the spread's top edge");

    // End shows the last spread: page 5 alone, centred.
    h.action(NavigateEnd);
    assert_eq!(h.current_page(), 4);
    assert_eq!(h.painted(), vec![4]);
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let last = h.page(4);
    assert!(
        f32::from((last.center().x - viewport.center().x).abs()) < 2.,
        "a lone page is centred: {last:?} in {viewport:?}"
    );
    h.cx.simulate_keystrokes("home");
    h.settle();
    assert_eq!(h.current_page(), 0);
    h.action(NavigateNextPage);
    assert_eq!(h.current_page(), 2);
    h.action(NavigatePreviousPage);
    assert_eq!(h.current_page(), 0);

    // The page field and a thumbnail show the spread holding their page.
    let navigator = h
        .workspace
        .read_with(h.cx, |workspace, _| workspace.page_navigator().clone());
    navigator.update(h.cx, |_, cx| {
        cx.emit(butter_paper::page_navigator::PageNavigatorEvent::GoTo(3))
    });
    h.settle();
    assert_eq!(h.current_page(), 3, "page 4 stays current");
    assert_eq!(h.painted(), vec![2, 3], "its spread, pages 3–4");
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.activate_thumbnail_page(document, 4, cx);
    });
    h.settle();
    assert_eq!(h.current_page(), 4);
    assert_eq!(h.painted(), vec![4], "page 5's spread");
    h.cx.simulate_keystrokes("home");
    h.settle();
    assert_eq!(h.current_page(), 0);

    // A swipe past the spread's bottom edge turns to the next spread, one
    // past its top edge back.
    h.swipe(-300.);
    assert_eq!(h.current_page(), 2, "a swipe down turns a spread");
    assert_eq!(h.painted(), vec![2, 3]);
    h.swipe(300.);
    assert_eq!(h.current_page(), 0, "a swipe up turns back");
    assert_eq!(h.painted(), vec![0, 1]);

    // Zoomed in, the swipe scrolls within the spread before it turns.
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.set_view_configuration(document, PageViewMode::TwoPages, 200., cx);
    });
    h.settle();
    let top = h.view().scroll().1;
    h.swipe(-100.);
    assert_eq!(h.current_page(), 0, "the zoomed spread scrolls");
    assert!(h.view().scroll().1 > top + 50., "it scrolled down");

    // In Two Pages Continuous again, every spread is laid out once more.
    h.action(FitWidth);
    h.action(TwoPagesContinuousView);
    assert_eq!(h.view().mode(), PageViewMode::TwoPagesContinuous);
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.set_view_configuration(document, PageViewMode::TwoPagesContinuous, 20., cx);
    });
    h.settle();
    assert_eq!(h.painted(), vec![0, 1, 2, 3, 4], "every spread at 20%");
}

/// With the cover alone in Two Pages view, the cover shows alone
/// and centred first, then pages 2–3.
#[gpui::test]
fn one_spread_at_a_time_shows_the_cover_alone_first(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesView);
    h.action(FitPage);
    h.action(ToggleCoverPageAlone);
    assert_eq!(h.painted(), vec![0], "the cover alone");
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let cover = h.page(0);
    assert!(
        f32::from((cover.center().x - viewport.center().x).abs()) < 2.,
        "the cover is centred: {cover:?} in {viewport:?}"
    );
    assert!(h.in_view(cover));
    h.cx.simulate_keystrokes("pagedown");
    h.settle();
    assert_eq!(h.current_page(), 1);
    assert_eq!(h.painted(), vec![1, 2], "then pages 2–3");
    h.action(NavigateEnd);
    assert_eq!(h.current_page(), 3);
    assert_eq!(h.painted(), vec![3, 4], "the last spread, pages 4–5");
}

/// Fit Page and Fit Width fit the spread shown, and a turn to a spread of
/// another size fits it again, as Single Page view fits each page.
#[gpui::test]
fn one_spread_at_a_time_fits_each_spread(cx: &mut TestAppContext) {
    let mut h = setup(cx, &MIXED_PAGES);
    h.action(TwoPagesView);
    h.action(FitPage);
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let room = 2. * butter_paper::viewer::PAGE_EDGE_ROOM;
    // The spread fills the view across or down, less the edge room.
    let fills = |left: Bounds<Pixels>, right: Bounds<Pixels>| {
        let width = f32::from(right.right() - left.left());
        let height = f32::from(left.bottom().max(right.bottom()) - left.top());
        (width - (f32::from(viewport.size.width) - room)).abs() <= 2. * TOLERANCE
            || (height - (f32::from(viewport.size.height) - room)).abs() <= 2. * TOLERANCE
    };
    let (letter, tabloid) = (h.page(0), h.page(1));
    assert!(h.in_view(letter) && h.in_view(tabloid));
    assert!(
        fills(letter, tabloid),
        "{letter:?} {tabloid:?} in {viewport:?}"
    );
    let first_zoom = h.view().zoom_percent();
    h.action(NavigateNextPage);
    assert_eq!(h.painted(), vec![2, 3]);
    let (letter, card) = (h.page(2), h.page(3));
    assert!(h.in_view(letter) && h.in_view(card));
    assert!(fills(letter, card), "{letter:?} {card:?} in {viewport:?}");
    assert!(
        (h.view().zoom_percent() - first_zoom).abs() > 1.,
        "the smaller spread is fitted again"
    );
    assert_eq!(h.view().zoom_preset(), ViewerZoomPreset::FitPage);
    h.action(FitWidth);
    let (letter, card) = (h.page(2), h.page(3));
    let row = f32::from(card.right() - letter.left());
    assert!(
        (row - (f32::from(viewport.size.width) - room)).abs()
            <= 0.002 * f32::from(viewport.size.width) + TOLERANCE,
        "Fit Width fits the spread: {row} in {viewport:?}"
    );
}

/// In Split View each pane has its own view: one pane can show Two Pages
/// and the other Two Pages Continuous.
#[gpui::test]
fn each_split_view_pane_keeps_its_own_two_page_view(cx: &mut TestAppContext) {
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(TwoPagesContinuousView);
    h.action(ToggleSplitView);
    h.action(TwoPagesView);
    assert_eq!(h.view().mode(), PageViewMode::TwoPages, "the active pane");
    assert_eq!(
        h.other().0.mode(),
        PageViewMode::TwoPagesContinuous,
        "the other pane"
    );
    let document = h.document;
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.set_view_configuration(document, PageViewMode::TwoPages, 20., cx);
    });
    h.settle();
    assert_eq!(h.painted(), vec![0, 1], "the active pane shows one spread");
    let other_pages = h
        .workspace
        .read_with(h.cx, |workspace, cx| {
            workspace.other_pane_visible_pages(document, cx)
        })
        .unwrap();
    assert!(
        other_pages.iter().any(|page| *page >= 2),
        "the other pane scrolls through every spread: {other_pages:?}"
    );
    // The other pane, made active, turns its own setting.
    let workspace = h.workspace.clone();
    h.cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.activate_other_pane(document, window, cx);
        });
    });
    h.settle();
    assert_eq!(
        h.view().mode(),
        PageViewMode::TwoPagesContinuous,
        "now active, still Two Pages Continuous"
    );
    assert_eq!(
        h.other().0.mode(),
        PageViewMode::TwoPages,
        "the first pane stays Two Pages"
    );
    h.action(TwoPagesView);
    assert_eq!(h.view().mode(), PageViewMode::TwoPages);
    assert_eq!(h.other().0.mode(), PageViewMode::TwoPages);
}

/// Continuous centres its pages after a two-page view with the cover alone,
/// at a set zoom where the page is narrower than the view, and so does
/// Single Page.
#[gpui::test]
fn continuous_centres_its_pages_after_the_cover_alone(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::{ActualSize, SinglePageView};
    let mut h = setup(cx, &UNIFORM_PAGES);
    h.action(ContinuousView);
    h.action(ActualSize);
    h.action(TwoPagesContinuousView);
    h.action(ToggleCoverPageAlone);
    assert!(h.view().cover_alone());
    let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
    let centred = |h: &mut Harness<'_>, page: u32, view: &str| {
        let bounds = h.page(page);
        assert!(
            bounds.size.width < viewport.size.width,
            "{view}: the page is narrower than the view"
        );
        assert!(
            f32::from((bounds.center().x - viewport.center().x).abs()) < 2.,
            "{view}: page {} is off centre: {bounds:?} in {viewport:?}",
            page + 1
        );
    };
    h.action(ContinuousView);
    assert_eq!(h.view().mode(), PageViewMode::Continuous);
    centred(&mut h, 0, "Continuous");
    h.action(SinglePageView);
    centred(&mut h, 0, "Single Page");
    h.action(TwoPagesContinuousView);
    // The pair is wider than the view at 100%: the cover is centred in the
    // row's width, which scrolls across.
    assert!(h.view().cover_alone());
    h.action(ContinuousView);
    centred(&mut h, 0, "Continuous again");
}

/// A click on empty page arms a selection box that follows the pointer. A
/// keyboard Select All (page text, or markups) ends it: the box neither
/// stays drawn nor follows the pointer, and the next click starts a new one.
#[gpui::test]
fn select_all_ends_a_selection_box_that_a_click_armed(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::SelectAllMarkups;
    let mut h = setup_with_text(cx, &UNIFORM_PAGES, true);
    for markups in [false, true] {
        let page = h.page(0);
        let at = point(page.right() - px(60.), page.top() + px(60.));
        h.cx.simulate_mouse_move(at, None, Modifiers::default());
        h.cx.update(|window, cx| window.draw(cx).clear(cx));
        if markups {
            // The page text that Select All selected: a click away first
            // only deselects it.
            h.cx.simulate_click(at, Modifiers::default());
            h.settle();
        }
        h.cx.simulate_click(at, Modifiers::default());
        assert!(box_armed(&mut h), "the click arms a box");
        if markups {
            h.cx.dispatch_action(SelectAllMarkups);
        } else {
            h.cx.dispatch_action(gpui_component::input::SelectAll);
        }
        h.settle();
        assert!(!box_armed(&mut h), "Select All ends the armed box");
        let away = point(at.x + px(120.), at.y + px(90.));
        h.cx.simulate_mouse_move(away, None, Modifiers::default());
        h.settle();
        assert!(!box_armed(&mut h), "no box follows the pointer");
    }
}

/// A two-page view after Single Page shows the current page's pair across
/// the view as it does when the document opens in it: centred when the row
/// is narrower than the view, and with no empty canvas beside a row wider
/// than the view. With Cover Page Alone on and off, in Two Pages
/// Continuous and in Two Pages.
#[gpui::test]
fn a_two_page_view_after_single_page_places_the_pair(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::{ActualSize, SinglePageView};
    const SIX_PAGES: [(f32, f32); 6] = [LETTER; 6];
    for window_width in [1800., 1280.] {
        for cover_alone in [false, true] {
            for two_pages in [false, true] {
                let mut cx = cx.clone();
                let mut h = setup(&mut cx, &SIX_PAGES);
                h.cx.simulate_resize(size(px(window_width), px(800.)));
                h.settle();
                h.action(ActualSize);
                if cover_alone {
                    h.action(TwoPagesContinuousView);
                    h.action(ToggleCoverPageAlone);
                    assert!(h.view().cover_alone());
                }
                h.action(ContinuousView);
                while h.current_page() < 2 {
                    h.action(NavigateNextPage);
                }
                h.action(SinglePageView);
                if two_pages {
                    h.action(TwoPagesView);
                } else {
                    h.action(TwoPagesContinuousView);
                }
                let label =
                    format!("{window_width} px, cover alone {cover_alone}, two pages {two_pages}");
                assert_eq!(h.current_page(), 2, "{label}");
                // Page 3 is the left page of its pair with the cover
                // alone (2–3), else the right (3–4).
                let partner = if cover_alone { 1 } else { 3 };
                let (first, second) = (h.page(2.min(partner)), h.page(2.max(partner)));
                let viewport = h.cx.debug_bounds(DOCUMENT_VIEWPORT_ID).unwrap();
                let row_width = second.right() - first.left();
                if row_width < viewport.size.width {
                    let row_centre = (first.left() + second.right()) / 2.;
                    assert!(
                        f32::from((row_centre - viewport.center().x).abs()) < TOLERANCE,
                        "{label}: the pair is off centre: {first:?} {second:?} in {viewport:?}"
                    );
                } else {
                    assert!(
                        first.left() <= viewport.left() + px(TOLERANCE)
                            && second.right() >= viewport.right() - px(TOLERANCE),
                        "{label}: empty canvas beside the pair: {first:?} {second:?} in {viewport:?}"
                    );
                }
            }
        }
    }
}
