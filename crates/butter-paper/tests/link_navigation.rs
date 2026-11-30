//! Following a PDF's internal links: the destination shows in the view in
//! every page view and at every zoom, its line flashes and the flash ends,
//! and Back and Forward (View menu, keys and mouse buttons) go to the
//! places that jumps left, each Split View pane with its own history.

use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use butter_paper::annotation_model::PdfPoint;
use butter_paper::document_workspace::{
    DOCUMENT_VIEWPORT_ID, DocumentId, DocumentWorkspace, NativeDocumentOpener,
    NativeDocumentResource, NavigateBack, NavigateForward, OpenDocumentRequest,
    OpenedNativeDocument, RasterSurface, SPLIT_OTHER_VIEWPORT_ID, ThumbnailSurface,
    ToggleSplitView, init_document_workspace_actions,
};
use butter_paper::page_view_control::PageViewMode;
use butter_paper::pdf_links::{LinkLayer, LinkTarget, PagePlace, extract_link_layer};
use butter_paper::pdf_text_edit::{PageTextLayer, TextEditLimits, extract_page_text};
use gpui::{
    AppContext as _, Bounds, Modifiers, MouseButton, NavigationDirection, Pixels, TestAppContext,
    VisualTestContext, point, px, size,
};
use gpui_component::Root;

const FIXTURE: &[u8] = include_bytes!("fixtures/links/links.pdf");
const LETTER: (f32, f32) = (612., 792.);
const PAGES: [(f32, f32); 3] = [LETTER; 3];

/// The fixture's links on page 1, in order: `[1]` (XYZ near the bottom of
/// page 3), `[2]` (named, the last line of page 3), `Section 2` (FitH on
/// page 2) and `Page 2` (Fit).
const REFERENCE_ONE: usize = 0;
const REFERENCE_TWO: usize = 1;
const SECTION_TWO: usize = 2;
const PAGE_TWO: usize = 3;

fn raster(width: u32, height: u32) -> RasterSurface {
    RasterSurface::new(
        width.max(1),
        height.max(1),
        vec![0xff; width.max(1) as usize * height.max(1) as usize * 4],
    )
    .unwrap()
}

fn fixture_links() -> LinkLayer {
    extract_link_layer(&lopdf::Document::load_mem(FIXTURE).unwrap())
}

fn fixture_text(page_index: u32) -> PageTextLayer {
    let document = lopdf::Document::load_mem(FIXTURE).unwrap();
    extract_page_text(&document, page_index, &TextEditLimits::default()).unwrap()
}

/// The fixture's links, and its page text when `text` is set.
struct Resource {
    released: AtomicBool,
    links: Arc<LinkLayer>,
    text: bool,
}

impl NativeDocumentResource for Resource {
    fn worker_pid(&self) -> Option<u32> {
        Some(4545)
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

    fn link_layer(&self) -> Arc<LinkLayer> {
        self.links.clone()
    }

    fn page_text(&self, page_index: u32) -> Result<PageTextLayer, String> {
        if self.text {
            Ok(fixture_text(page_index))
        } else {
            Err("page text is unavailable for this document".into())
        }
    }

    fn close(&self) -> Result<(), String> {
        self.released.store(true, Ordering::Release);
        Ok(())
    }

    fn is_released(&self) -> bool {
        self.released.load(Ordering::Acquire)
    }
}

struct Opener(bool);

impl NativeDocumentOpener for Opener {
    fn open(&self, request: &OpenDocumentRequest) -> Result<OpenedNativeDocument, String> {
        OpenedNativeDocument::new(
            request.path.file_name().unwrap().to_string_lossy(),
            PAGES.to_vec(),
            raster(32, 40),
            (0..PAGES.len() as u32)
                .map(|page| ThumbnailSurface::new(page, raster(8, 10)))
                .collect(),
            Arc::new(Resource {
                released: AtomicBool::new(false),
                links: Arc::new(fixture_links()),
                text: self.0,
            }),
        )
    }
}

struct Harness<'a> {
    cx: &'a mut VisualTestContext,
    workspace: gpui::Entity<DocumentWorkspace>,
    document: DocumentId,
}

fn setup(cx: &mut TestAppContext, text: bool) -> Harness<'_> {
    setup_with(cx, Arc::new(Opener(text)), PathBuf::from("links.pdf"))
}

fn setup_with(
    cx: &mut TestAppContext,
    opener: Arc<dyn NativeDocumentOpener>,
    path: PathBuf,
) -> Harness<'_> {
    cx.update(|cx| {
        gpui_component::init(cx);
        // Behaviour tests check end states; the flash's fade has its own.
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let slot = slot.clone();
        move |window, cx| {
            let workspace = cx.new(|cx| DocumentWorkspace::with_opener(opener, cx));
            slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = slot.borrow_mut().take().unwrap();
    // 16 points shorter than before, so the viewport keeps its height now
    // that the toolbar is 48 points high.
    cx.simulate_resize(size(px(1280.), px(784.)));
    let document = workspace.update(cx, |workspace, cx| workspace.open_path(path, cx));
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

    fn set_view(&mut self, mode: PageViewMode, zoom: f32) {
        let document = self.document;
        self.workspace.update(self.cx, |workspace, cx| {
            workspace.set_view_configuration(document, mode, zoom, cx);
        });
        self.settle();
    }

    /// Goes to page 1 from its top, as a thumbnail click does.
    fn go_to_first_page(&mut self) {
        let document = self.document;
        self.workspace.update(self.cx, |workspace, cx| {
            workspace.activate_thumbnail_page(document, 0, cx);
        });
        self.settle();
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

    fn scroll(&mut self) -> (f32, f32) {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace
                .document_view_state(document, cx)
                .unwrap()
                .scroll()
        })
    }

    fn zoom(&mut self) -> f32 {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            workspace
                .document_view_state(document, cx)
                .unwrap()
                .zoom_percent()
        })
    }

    fn viewport(&mut self) -> Bounds<Pixels> {
        let document = self.document;
        self.workspace
            .read_with(self.cx, |workspace, _| {
                workspace.viewport_window_bounds(document)
            })
            .expect("the viewport is painted")
    }

    /// Where a point of a page paints in the window, if the page is laid
    /// out.
    fn window_point(&mut self, page: u32, x: f64, y: f64) -> Option<gpui::Point<Pixels>> {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, _| {
            workspace.page_point_in_window(document, page, PdfPoint { x, y })
        })
    }

    /// Whether a page point paints inside the view.
    fn in_view(&mut self, page: u32, x: f64, y: f64) -> bool {
        let viewport = self.viewport();
        self.window_point(page, x, y).is_some_and(|at| {
            at.x >= viewport.left()
                && at.x <= viewport.right()
                && at.y >= viewport.top()
                && at.y <= viewport.bottom()
        })
    }

    /// Clicks link `index` of page 1, which must be in view.
    fn click_link(&mut self, index: usize) {
        let rect = fixture_links().links[index].rect;
        let (x, y) = (rect[0] + 12., (rect[1] + rect[3]) / 2.);
        // At large zooms the link is below the view: scroll it to the
        // middle of the view first, as a reader does.
        if !self.in_view(0, x, y) {
            let viewport = self.viewport();
            let at = self.window_point(0, x, y).expect("page 1 is laid out");
            let (scroll_x, scroll_y) = self.scroll();
            let document = self.document;
            let dx = f32::from(at.x - viewport.origin.x - viewport.size.width / 2.);
            let dy = f32::from(at.y - viewport.origin.y - viewport.size.height / 2.);
            self.workspace.update(self.cx, |workspace, cx| {
                workspace.set_viewport_scroll(document, scroll_x + dx, scroll_y + dy, cx);
            });
            self.settle();
        }
        // Near the link's left end.
        let at = self.window_point(0, x, y).expect("page 1 is laid out");
        assert!(
            self.in_view(0, x, y),
            "link {index} is in view to be clicked"
        );
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        self.cx.simulate_click(at, Modifiers::default());
        self.settle();
    }

    fn flash(&mut self) -> Option<(DocumentId, u32, [f64; 4], f32)> {
        self.workspace
            .read_with(self.cx, |workspace, cx| workspace.link_flash(cx))
    }

    fn can_go(&mut self) -> (bool, bool) {
        let document = self.document;
        self.workspace.read_with(self.cx, |workspace, cx| {
            let state = workspace.document_command_state(cx);
            assert_eq!(
                (state.can_navigate_back, state.can_navigate_forward),
                (
                    workspace.can_navigate_back(document, cx),
                    workspace.can_navigate_forward(document, cx)
                ),
                "the menus and the workspace agree"
            );
            (state.can_navigate_back, state.can_navigate_forward)
        })
    }
}

/// The fixture's destinations: the page and the point that must show.
fn destination(index: usize) -> (u32, f64, f64) {
    match &fixture_links().links[index].target {
        LinkTarget::Place(PagePlace { page, left, top }) => (
            *page,
            left.unwrap_or(72.),
            top.unwrap_or(f64::from(LETTER.1)),
        ),
        LinkTarget::Page(page) => (*page, 72., f64::from(LETTER.1)),
        target => panic!("not a link into the document: {target:?}"),
    }
}

#[test]
fn the_fixture_links_to_places_on_later_pages() {
    let targets = fixture_links()
        .links
        .into_iter()
        .map(|link| link.target)
        .collect::<Vec<_>>();
    assert_eq!(
        targets,
        vec![
            LinkTarget::Place(PagePlace {
                page: 2,
                left: Some(72.),
                top: Some(98.),
            }),
            LinkTarget::Place(PagePlace {
                page: 2,
                left: Some(72.),
                top: Some(74.),
            }),
            LinkTarget::Place(PagePlace {
                page: 1,
                left: None,
                top: Some(504.),
            }),
            LinkTarget::Page(1),
        ]
    );
}

/// A link's destination shows in the view in Continuous, Single Page and
/// Two Pages view at small and large zooms, including a destination near the
/// bottom of the last page; where the pages can scroll that far, its top
/// edge is near the top of the view. The zoom stays.
#[gpui::test]
fn a_followed_link_shows_its_destination_in_every_view_and_zoom(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    for mode in [
        PageViewMode::Continuous,
        PageViewMode::SinglePage,
        PageViewMode::TwoPagesContinuous,
        PageViewMode::TwoPages,
    ] {
        for zoom in [60., 100., 250., 400.] {
            for link in [REFERENCE_ONE, REFERENCE_TWO, SECTION_TWO, PAGE_TWO] {
                h.set_view(mode, zoom);
                h.go_to_first_page();
                h.click_link(link);
                let (page, x, y) = destination(link);
                // In a two-page view the row's left page can stay current.
                let current = h.current_page();
                assert!(
                    current == page || (mode.pairs() && current == page & !1),
                    "{mode:?} {zoom}% link {link}: page {current} is current"
                );
                assert!(
                    h.in_view(page, x, y),
                    "{mode:?} {zoom}% link {link}: the destination point is in view"
                );
                // The destination's line too, just below its top edge.
                assert!(
                    h.in_view(page, x + 20., y - 8.),
                    "{mode:?} {zoom}% link {link}: the destination line is in view"
                );
                // Single Page view gives a page seen before the zoom it
                // was left at; the link itself changes no zoom.
                if mode != PageViewMode::SinglePage {
                    assert!(
                        (h.zoom() - zoom).abs() < 0.01,
                        "{mode:?} {zoom}% link {link}: the zoom stays"
                    );
                }
                if link == SECTION_TWO {
                    // Mid-page: the view puts it near the top where it can.
                    let viewport = h.viewport();
                    let at = h.window_point(page, x, y).unwrap();
                    // Unless the pages end first: then the page's bottom
                    // is in view.
                    let bottom = h.window_point(page, x, 0.).unwrap();
                    assert!(
                        at.y - viewport.top() <= px(60.) || bottom.y <= viewport.bottom(),
                        "{mode:?} {zoom}%: Section 2 shows near the top of the view, {:?} below it",
                        at.y - viewport.top()
                    );
                }
            }
        }
    }
}

/// In Split View the link's destination shows in the pane it was followed
/// in, and each pane keeps its own Back history.
#[gpui::test]
fn split_view_panes_show_destinations_and_keep_their_own_history(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    h.set_view(PageViewMode::Continuous, 150.);
    h.action(ToggleSplitView);
    h.go_to_first_page();
    h.click_link(REFERENCE_ONE);
    let (page, x, y) = destination(REFERENCE_ONE);
    assert_eq!(h.current_page(), page);
    assert!(
        h.in_view(page, x, y),
        "the destination shows in the active pane"
    );
    assert_eq!(h.can_go(), (true, false));
    // The other pane opened before the jump: it has no place to go back to.
    let document = h.document;
    h.workspace.update_in(h.cx, |workspace, window, cx| {
        assert!(workspace.activate_other_pane(document, window, cx));
    });
    h.settle();
    assert_eq!(
        h.can_go(),
        (false, false),
        "the other pane has its own history"
    );
    h.workspace.update_in(h.cx, |workspace, window, cx| {
        assert!(workspace.activate_other_pane(document, window, cx));
    });
    h.settle();
    assert_eq!(h.can_go(), (true, false), "the first pane kept its history");
    h.action(NavigateBack);
    assert_eq!(h.current_page(), 0);
    assert!(h.in_view(0, 72., 640.));
}

/// The destination's line flashes and the flash fades out and ends; with
/// reduce motion it shows still for a second and then goes.
#[gpui::test]
fn the_destination_flashes_then_the_flash_ends(cx: &mut TestAppContext) {
    let mut h = setup(cx, true);
    h.set_view(PageViewMode::Continuous, 100.);
    h.go_to_first_page();
    // The page text of page 3 is read before the band is needed.
    h.click_link(REFERENCE_ONE);
    let (document, page, rect, strength) = h.flash().expect("the destination flashes");
    assert_eq!((document, page), (h.document, 2));
    assert_eq!(strength, 1.);
    // The band covers the reference line (baseline 86, 11pt) and not the
    // next one (baseline 62).
    assert!(
        rect[1] <= 84. && rect[3] >= 93. && rect[3] < 100. && rect[1] > 70.,
        "the band is on the [1] line: {rect:?}"
    );
    // From the page text: the line's own width, not the page's.
    assert!(
        rect[0] <= 72. && rect[2] > 300. && rect[2] < 500.,
        "{rect:?}"
    );
    h.cx.executor().advance_clock(Duration::from_millis(900));
    h.settle();
    assert_eq!(h.flash().map(|flash| flash.3), Some(1.), "still shown");
    h.cx.executor().advance_clock(Duration::from_millis(200));
    h.settle();
    assert_eq!(h.flash(), None, "the band goes after a second");

    // With motion, the band fades out.
    h.cx.update(|_, cx| cx.set_reduce_motion(false));
    h.go_to_first_page();
    h.click_link(REFERENCE_TWO);
    let (_, page, rect, strength) = h.flash().expect("the destination flashes");
    assert_eq!((page, strength), (2, 1.));
    assert!(
        rect[1] <= 60. && rect[3] >= 69. && rect[3] < 76.,
        "the band is on the [2] line: {rect:?}"
    );
    h.cx.executor().advance_clock(Duration::from_millis(700));
    h.cx.update(|window, cx| window.draw(cx).clear(cx));
    let fading = h.flash().expect("still fading").3;
    assert!(fading > 0. && fading < 1., "fading: {fading}");
    h.cx.executor().advance_clock(Duration::from_millis(600));
    h.cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(h.flash(), None, "the fade ends");
    h.cx.update(|_, cx| cx.set_reduce_motion(true));
}

/// Without the page text, the band is one line high below the destination's
/// top edge, from its left edge across the page.
#[gpui::test]
fn without_page_text_the_band_is_one_line_high(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    h.go_to_first_page();
    h.click_link(SECTION_TWO);
    let (_, page, rect, _) = h.flash().expect("the destination flashes");
    assert_eq!(page, 1);
    assert_eq!(rect, [0., 490., 612., 504.]);
}

/// Back returns to the place a link left, at its zoom; Forward goes to the
/// link's destination again; a new jump after Back clears Forward. The View
/// menu's items are enabled only with a place to go to.
#[gpui::test]
fn back_and_forward_return_to_the_places_jumps_left(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    h.set_view(PageViewMode::Continuous, 125.);
    h.go_to_first_page();
    assert_eq!(h.can_go(), (false, false));
    let before = h.scroll();
    h.click_link(REFERENCE_ONE);
    let after = h.scroll();
    assert_ne!(before, after);
    assert_eq!(h.can_go(), (true, false));
    // Zooming after the jump: Back restores the zoom too.
    h.set_view(PageViewMode::Continuous, 200.);
    h.action(NavigateBack);
    assert_eq!(h.current_page(), 0);
    assert!((h.zoom() - 125.).abs() < 0.01, "Back restores the zoom");
    let back = h.scroll();
    assert!(
        (back.0 - before.0).abs() <= 1. && (back.1 - before.1).abs() <= 1.,
        "Back shows the place left: {back:?} against {before:?}"
    );
    assert_eq!(h.can_go(), (false, true));
    h.action(NavigateForward);
    let (page, x, y) = destination(REFERENCE_ONE);
    assert_eq!(h.current_page(), page);
    assert!(h.in_view(page, x, y), "Forward shows the destination again");
    assert!((h.zoom() - 200.).abs() < 0.01, "Forward restores its zoom");
    assert_eq!(h.can_go(), (true, false));
    h.action(NavigateBack);
    assert_eq!(h.can_go(), (false, true));
    // A new jump from here clears Forward.
    h.click_link(SECTION_TWO);
    assert_eq!(h.can_go(), (true, false));
    // Scrolling and turning pages record nothing.
    h.go_to_first_page();
    h.action(NavigateBack);
    assert_eq!(
        h.current_page(),
        0,
        "Back goes to where the Section 2 jump left"
    );
    assert_eq!(h.can_go(), (false, true));
}

/// A page typed in the page field is a jump Back returns from.
#[gpui::test]
fn a_page_typed_in_the_page_field_records_the_place_left(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    h.go_to_first_page();
    let navigator = h
        .workspace
        .read_with(h.cx, |workspace, _| workspace.page_navigator().clone());
    navigator.update(h.cx, |_, cx| {
        cx.emit(butter_paper::page_navigator::PageNavigatorEvent::GoTo(2))
    });
    h.settle();
    assert_eq!(h.current_page(), 2);
    assert_eq!(h.can_go(), (true, false));
    navigator.update(h.cx, |_, cx| {
        cx.emit(butter_paper::page_navigator::PageNavigatorEvent::Next)
    });
    h.settle();
    assert_eq!(h.can_go(), (true, false), "Next Page records nothing");
    h.action(NavigateBack);
    assert_eq!(h.current_page(), 0);
}

/// The mouse's Back and Forward buttons and the platform keys go Back and
/// Forward.
#[gpui::test]
fn mouse_buttons_and_keys_go_back_and_forward(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    h.go_to_first_page();
    h.click_link(SECTION_TWO);
    assert_eq!(h.current_page(), 1);
    let viewport = h.viewport();
    let centre = point(
        viewport.origin.x + viewport.size.width / 2.,
        viewport.origin.y + viewport.size.height / 2.,
    );
    h.cx.simulate_mouse_down(
        centre,
        MouseButton::Navigate(NavigationDirection::Back),
        Modifiers::default(),
    );
    h.cx.simulate_mouse_up(
        centre,
        MouseButton::Navigate(NavigationDirection::Back),
        Modifiers::default(),
    );
    h.settle();
    assert_eq!(h.current_page(), 0, "the Back button");
    h.cx.simulate_mouse_down(
        centre,
        MouseButton::Navigate(NavigationDirection::Forward),
        Modifiers::default(),
    );
    h.cx.simulate_mouse_up(
        centre,
        MouseButton::Navigate(NavigationDirection::Forward),
        Modifiers::default(),
    );
    h.settle();
    assert_eq!(h.current_page(), 1, "the Forward button");
    let (back, forward) = if cfg!(target_os = "macos") {
        ("cmd-[", "cmd-]")
    } else {
        ("alt-left", "alt-right")
    };
    h.cx.simulate_keystrokes(back);
    h.settle();
    assert_eq!(h.current_page(), 0, "{back}");
    h.cx.simulate_keystrokes(forward);
    h.settle();
    assert_eq!(h.current_page(), 1, "{forward}");
}

/// Inserting or deleting a page clears Back and Forward: their page numbers
/// can show other pages then.
#[gpui::test]
fn a_new_page_arrangement_clears_back_and_forward(cx: &mut TestAppContext) {
    let mut h = setup(cx, false);
    h.go_to_first_page();
    h.click_link(SECTION_TWO);
    assert_eq!(h.can_go(), (true, false));
    let document = h.document;
    h.workspace
        .update(h.cx, |workspace, cx| {
            workspace.insert_blank_page(document, 0, cx)
        })
        .unwrap();
    h.settle();
    assert_eq!(h.can_go(), (false, false));
}

/// The real worker reads the fixture's links and its text: the link to
/// `[1]` shows that reference line, and the band covers it.
#[gpui::test]
#[ignore = "requires the pinned real PDFium library through BP_PDFIUM_LIBRARY"]
fn the_worker_process_follows_a_link_to_the_reference_line(cx: &mut TestAppContext) {
    use butter_paper::document_resource::PdfiumWorkerBackend;
    let worker = std::env::current_exe()
        .unwrap()
        .parent()
        .and_then(|deps| deps.parent())
        .unwrap()
        .join(if cfg!(windows) {
            "butter-paper-pdf-worker.exe"
        } else {
            "butter-paper-pdf-worker"
        });
    let library = PathBuf::from(std::env::var_os("BP_PDFIUM_LIBRARY").expect("BP_PDFIUM_LIBRARY"));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-scratch")
        .join(format!("link-worker-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("links.pdf");
    std::fs::write(&path, FIXTURE).unwrap();
    let backend = PdfiumWorkerBackend::new(worker, library, root.join("surfaces"));
    let mut h = setup_with(cx, Arc::new(backend), path);
    let document = h.document;
    for (mode, zoom) in [
        (PageViewMode::Continuous, 100.),
        (PageViewMode::SinglePage, 300.),
        (PageViewMode::TwoPagesContinuous, 150.),
    ] {
        h.set_view(mode, zoom);
        h.go_to_first_page();
        h.click_link(REFERENCE_ONE);
        // The page text arrives from the worker while the band shows.
        h.settle();
        let (page, x, y) = destination(REFERENCE_ONE);
        assert_eq!(h.current_page(), page, "{mode:?}");
        assert!(
            h.in_view(page, x, y),
            "{mode:?}: the destination is in view"
        );
        let (_, flash_page, rect, _) = h.flash().expect("the destination flashes");
        assert_eq!(flash_page, 2);
        assert!(
            rect[1] <= 84. && rect[3] >= 93. && rect[3] < 100. && rect[1] > 70.,
            "{mode:?}: the band is on the [1] line as PDFium reads it: {rect:?}"
        );
        assert!(
            rect[0] <= 72. && rect[2] > 300. && rect[2] < 500.,
            "{mode:?}: the band is the line's width, from the page text: {rect:?}"
        );
        assert!(
            h.in_view(page, rect[0] + 1., rect[1] + 1.),
            "{mode:?}: the band is in view"
        );
        h.action(NavigateBack);
        assert_eq!(h.current_page(), 0, "{mode:?}: Back");
        h.cx.executor().advance_clock(Duration::from_secs(2));
        h.settle();
    }
    h.workspace.update(h.cx, |workspace, cx| {
        workspace.request_close_document(document, cx);
    });
    h.settle();
    std::fs::remove_dir_all(root).ok();
}
