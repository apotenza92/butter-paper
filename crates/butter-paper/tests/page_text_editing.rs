//! The Edit PDF Content tool in the workspace: a press in page text starts the
//! inline editor, typing (including tool shortcut letters) edits the line,
//! the worker is told what to render, and Enter records one undoable edit.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use butter_paper::annotation_adapter::{AnnotationAdapter, AnnotationTool};
use butter_paper::annotation_model::PageRotation;
use butter_paper::document_recovery_store::{
    DocumentRecoveryStore, RecoveryPublication, RecoverySourceKind,
};
use butter_paper::document_resource::{
    NativeDocumentResource, OpenedNativeDocument, RasterSurface, ThumbnailSurface,
};
use butter_paper::document_workspace::{
    DOCUMENT_RESTRICTED_EDIT_CONFIRM_ID, DOCUMENT_SIGNED_TEXT_EDIT_CANCEL_ID,
    DOCUMENT_SIGNED_TEXT_EDIT_CONFIRM_ID, DeferredStartupOpen, DocumentWorkspace,
    NativeDocumentOpener, OpenDocumentRequest, SavedNativeDocument, StartupRecoveryAvailability,
    StartupRecoveryItem, document_annotation_layer_id, init_document_workspace_actions,
};
use butter_paper::page_geometry::{PageCoordinateSpace, PdfRect, Rotation};
use butter_paper::page_view_control::PageViewMode;
use butter_paper::pdf_text_edit::{
    PageTextEdit, PageTextLayer, TextEditLimits, TextEditRun, extract_page_text,
};
use butter_paper::pdf_worker::DocumentEdits;
use gpui::{AppContext as _, Modifiers, TestAppContext, point, px};
use gpui_component::Root;
use lopdf::{Document, Object, Stream, dictionary};
use sha2::{Digest as _, Sha256};

fn raster(width: u32, height: u32) -> RasterSurface {
    RasterSurface::new(
        width,
        height,
        vec![0xff; width as usize * height as usize * 4],
    )
    .unwrap()
}

/// One page with "Hello world" in 40pt Helvetica, baseline at y = 400.
fn page_text_layer() -> PageTextLayer {
    text_page(
        b"BT /F1 40 Tf 50 400 Td (Hello world) Tj ET",
        lopdf::Dictionary::new(),
    )
}

#[path = "support/tagging.rs"]
mod tagging;

/// One page drawn by `content`, with Helvetica as `/F1` and `page` entries
/// added to the page dictionary; its marked content tagged as paragraphs.
fn text_page(content: &[u8], page: lopdf::Dictionary) -> PageTextLayer {
    extract_page_text(&text_document(content, page), 0, &TextEditLimits::default()).unwrap()
}

/// The document [`text_page`] reads.
fn text_document(content: &[u8], page: lopdf::Dictionary) -> Document {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let content_id = document.add_object(Stream::new(dictionary! {}, content.to_vec()));
    let mut page_dictionary = dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
    };
    for (key, value) in page.into_iter() {
        page_dictionary.set(key, value);
    }
    let page_id = document.add_object(page_dictionary);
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
    tagging::tag_paragraphs(&mut document, page_id);
    document
}

struct PageTextResource {
    layer: PageTextLayer,
    shown: Arc<Mutex<Vec<Vec<PageTextEdit>>>>,
    thumbnail_renders: Arc<AtomicUsize>,
    signed: bool,
    released: AtomicBool,
}

impl NativeDocumentResource for PageTextResource {
    fn worker_pid(&self) -> Option<u32> {
        Some(4300)
    }

    fn render_page(&self, page_index: u32, width: u32) -> Result<RasterSurface, String> {
        Ok(raster(width, page_index + 2))
    }

    fn render_thumbnail(
        &self,
        page_index: u32,
        width: u32,
        _paper: butter_paper::paper_appearance::PaperAppearance,
    ) -> Result<RasterSurface, String> {
        self.thumbnail_renders.fetch_add(1, Ordering::AcqRel);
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

    fn digitally_signed(&self) -> bool {
        self.signed
    }

    fn page_text(&self, page_index: u32) -> Result<PageTextLayer, String> {
        assert_eq!(page_index, 0);
        Ok(self.layer.clone())
    }

    fn set_document_edits(&self, edits: &DocumentEdits) -> Result<(), String> {
        self.shown.lock().unwrap().push(edits.text.clone());
        Ok(())
    }

    fn close(&self) -> Result<(), String> {
        self.released.store(true, Ordering::Release);
        Ok(())
    }

    fn is_released(&self) -> bool {
        self.released.load(Ordering::Acquire)
    }
}

#[gpui::test]
fn edit_pdf_content_types_shortcut_letters_into_the_line_and_commits_one_undoable_edit(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_component::init(cx);
        // Behaviour tests check end states; motion has its own tests.
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let workspace_slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let workspace_slot = workspace_slot.clone();
        move |window, cx| {
            let workspace = cx.new(DocumentWorkspace::new);
            workspace_slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    let shown = Arc::new(Mutex::new(Vec::new()));
    let thumbnail_renders = Arc::new(AtomicUsize::new(0));
    let signed = false;
    let resource = Arc::new(PageTextResource {
        layer: page_text_layer(),
        shown: shown.clone(),
        thumbnail_renders: thumbnail_renders.clone(),
        signed,
        released: AtomicBool::new(false),
    });
    let request = workspace.update(cx, |workspace, cx| {
        workspace.begin_open(PathBuf::from("text.pdf"), cx)
    });
    let document_id = request.document_id;
    workspace.update(cx, |workspace, cx| {
        let opened = OpenedNativeDocument::new(
            "text.pdf",
            vec![(612., 792.)],
            raster(32, 40),
            vec![ThumbnailSurface::new(0, raster(8, 10))],
            resource,
        )
        .unwrap();
        workspace.apply_open_result(&request, Ok(opened), cx);
        workspace.set_view_configuration(document_id, PageViewMode::SinglePage, 100., cx);
        workspace
            .refresh_viewport_async(document_id, 800., 600., 1., cx)
            .unwrap();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    fit_page_to_window(cx, &workspace, document_id);
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, true, cx);
    });
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_tool(document_id, cx)),
        Some(AnnotationTool::Select)
    );
    assert!(workspace.read_with(cx, |workspace, _| workspace.content_edit_mode(document_id)));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    // Just after "Hello" (five 40pt Helvetica glyphs from x = 50), on the
    // baseline's upper half.
    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let layer = cx.debug_bounds(layer_id).unwrap();
    // The page is centred in its layer at a uniform scale.
    let scale = (f32::from(layer.size.width) / 612.).min(f32::from(layer.size.height) / 792.);
    let origin = point(
        layer.origin.x + (layer.size.width - px(612. * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(792. * scale)) / 2.,
    );
    let hello_width = 0.556 * 3. + 0.222 * 2.;
    let at = point(
        origin.x + px((50. + 40. * hello_width as f32 + 1.) * scale),
        origin.y + px((792. - 410.) * scale),
    );
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // A double click edits a paragraph (a single click selects it); a
    // click in it then places the caret.
    double_click(cx, at);
    cx.simulate_click(at, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let renders_before = thumbnail_renders.load(Ordering::Acquire);
    // Every letter here is also a tool shortcut.
    cx.simulate_keystrokes("space g a l v a n i s e d backspace");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_tool(document_id, cx)),
        Some(AnnotationTool::Select),
        "typed letters must not switch tools"
    );
    assert!(workspace.read_with(cx, |workspace, _| workspace.content_edit_mode(document_id)));
    let live = shown.lock().unwrap().last().cloned().unwrap();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].text(), "Hello galvanise world");
    // The thumbnail is drawn again once typing pauses, after the page.
    assert_eq!(
        thumbnail_renders.load(Ordering::Acquire),
        renders_before,
        "typing draws the page, not its thumbnail"
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
    let renders_after_typing = thumbnail_renders.load(Ordering::Acquire);
    assert!(
        renders_after_typing > renders_before,
        "the page thumbnail shows the edited text"
    );
    assert!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_text_edits
            .is_empty()),
        "the line is recorded once editing finishes"
    );

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let snapshot = workspace.read_with(cx, |workspace, cx| {
        workspace.annotation_snapshot(document_id, cx).unwrap()
    });
    assert_eq!(snapshot.page_text_edits, live);
    assert!(snapshot.dirty);

    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_text_edits
            .is_empty()
    }));
    assert_eq!(
        shown.lock().unwrap().last().unwrap(),
        &Vec::<PageTextEdit>::new(),
        "undo restores the rendered page"
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
    assert!(
        thumbnail_renders.load(Ordering::Acquire) > renders_after_typing,
        "undo restores the thumbnail"
    );
}

/// Opens one page of page text in Edit PDF Content, with the page's coordinate
/// space, and returns the workspace, the document and the edits the worker
/// was asked to show.
fn edit_pdf_content_workspace(
    cx: &mut TestAppContext,
    layer: PageTextLayer,
    space: PageCoordinateSpace,
    rotation: PageRotation,
    signed: bool,
) -> (
    gpui::Entity<DocumentWorkspace>,
    butter_paper::document_workspace::DocumentId,
    Arc<Mutex<Vec<Vec<PageTextEdit>>>>,
    &mut gpui::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_component::init(cx);
        // Behaviour tests check end states; motion has its own tests.
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let workspace_slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let workspace_slot = workspace_slot.clone();
        move |window, cx| {
            let workspace = cx.new(DocumentWorkspace::new);
            workspace_slot.replace(Some(workspace.clone()));
            let shell = cx.new(|_| DialogShell(workspace));
            Root::new(shell, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    let shown = Arc::new(Mutex::new(Vec::new()));
    let thumbnail_renders = Arc::new(AtomicUsize::new(0));
    let resource = Arc::new(PageTextResource {
        layer,
        shown: shown.clone(),
        thumbnail_renders: thumbnail_renders.clone(),
        signed,
        released: AtomicBool::new(false),
    });
    let request = workspace.update(cx, |workspace, cx| {
        workspace.begin_open(PathBuf::from("text.pdf"), cx)
    });
    let document_id = request.document_id;
    let size = space.display_size_points();
    workspace.update(cx, |workspace, cx| {
        let opened = OpenedNativeDocument::new(
            "text.pdf",
            vec![(size.0 as f32, size.1 as f32)],
            raster(32, 40),
            vec![ThumbnailSurface::new(0, raster(8, 10))],
            resource,
        )
        .unwrap()
        .with_page_rotations(vec![rotation])
        .with_page_coordinate_spaces(vec![space]);
        workspace.apply_open_result(&request, Ok(opened), cx);
        workspace.set_view_configuration(document_id, PageViewMode::SinglePage, 100., cx);
        workspace
            .refresh_viewport_async(document_id, 800., 600., 1., cx)
            .unwrap();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    fit_page_to_window(cx, &workspace, document_id);
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, true, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (workspace, document_id, shown, cx)
}

/// Clicks page point (`x`, `y`) on a page shown with `space`, computing the
/// window position from the page's rotation, view box and user unit.
fn double_click(cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
        });
    }
}

/// A Select lasso traced round the rectangle from `from` to `to`, as a
/// person drags round content.
fn lasso(
    cx: &mut gpui::VisualTestContext,
    from: gpui::Point<gpui::Pixels>,
    to: gpui::Point<gpui::Pixels>,
) {
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: from,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    for corner in [point(to.x, from.y), to, point(from.x, to.y), from] {
        cx.simulate_mouse_move(corner, Some(gpui::MouseButton::Left), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: from,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

fn click_page_point(
    cx: &mut gpui::VisualTestContext,
    document_id: butter_paper::document_workspace::DocumentId,
    space: PageCoordinateSpace,
    rotation: Rotation,
    (x, y): (f64, f64),
) {
    let view = space.view_box();
    let (left, bottom) = (view.x, view.y);
    let (right, top) = (view.x + view.width, view.y + view.height);
    // Page points to display points, before scaling: the page is turned
    // clockwise by its rotation.
    let (local_x, local_y) = match rotation {
        Rotation::Degrees0 => (x - left, top - y),
        Rotation::Degrees90 => (y - bottom, x - left),
        Rotation::Degrees180 => (right - x, y - bottom),
        Rotation::Degrees270 => (top - y, right - x),
    };
    let unit = space.user_unit();
    let (display_width, display_height) = space.display_size_points();
    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let layer = cx.debug_bounds(layer_id).unwrap();
    let scale = (f32::from(layer.size.width) / display_width as f32)
        .min(f32::from(layer.size.height) / display_height as f32);
    let origin = point(
        layer.origin.x + (layer.size.width - px(display_width as f32 * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(display_height as f32 * scale)) / 2.,
    );
    let at = point(
        origin.x + px((local_x * unit) as f32 * scale),
        origin.y + px((local_y * unit) as f32 * scale),
    );
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // A double click edits a paragraph (a single click selects it); a
    // click in it then places the caret.
    double_click(cx, at);
    cx.simulate_click(at, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// The window position of page point (`x`, `y`) on an unrotated page with
/// no crop, and the page's scale.
fn plain_page_point(
    cx: &mut gpui::VisualTestContext,
    document_id: butter_paper::document_workspace::DocumentId,
    (x, y): (f64, f64),
) -> (gpui::Point<gpui::Pixels>, f32) {
    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let layer = cx.debug_bounds(layer_id).unwrap();
    let scale = (f32::from(layer.size.width) / 612.).min(f32::from(layer.size.height) / 792.);
    let origin = point(
        layer.origin.x + (layer.size.width - px(612. * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(792. * scale)) / 2.,
    );
    (
        point(
            origin.x + px(x as f32 * scale),
            origin.y + px((792. - y) as f32 * scale),
        ),
        scale,
    )
}

/// Edit PDF mode, from the toolbar switch: text shows a text cursor, a
/// press on the band round a paragraph selects it and a drag from there
/// moves it (shown by the worker while dragging, then one undoable change);
/// a double click edits it.
#[gpui::test]
fn a_save_ends_the_edit_pdf_content_selection(cx: &mut TestAppContext) {
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, page_text_layer(), space, PageRotation::Degrees0, false);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace.selected_content_count(document_id)
        })
    };
    // A press just left of "Hello" selects its paragraph.
    let (_, scale) = plain_page_point(cx, document_id, (70., 410.));
    let (at, _) = plain_page_point(cx, document_id, (50. - 6.5 / f64::from(scale), 410.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(at, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx), 1, "the paragraph is selected");
    // The save writes the page again and its text is read again: the
    // selection, found by where the content was, ends with it.
    let directory =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-scratch/edit-pdf-save");
    std::fs::create_dir_all(&directory).unwrap();
    let request = workspace
        .update(cx, |workspace, cx| {
            workspace.begin_save_as(document_id, directory.join("saved.pdf"), cx)
        })
        .unwrap();
    let resource = Arc::new(PageTextResource {
        layer: page_text_layer(),
        shown: Arc::new(Mutex::new(Vec::new())),
        thumbnail_renders: Arc::new(AtomicUsize::new(0)),
        signed: false,
        released: AtomicBool::new(false),
    });
    let opened = OpenedNativeDocument::new(
        "saved.pdf",
        vec![(612., 792.)],
        raster(32, 40),
        vec![ThumbnailSurface::new(0, raster(8, 10))],
        resource,
    )
    .unwrap()
    .with_page_rotations(vec![PageRotation::Degrees0])
    .with_page_coordinate_spaces(vec![space]);
    workspace.update(cx, |workspace, cx| {
        workspace.apply_save_result(
            &request,
            Ok(SavedNativeDocument::new(
                opened,
                request.annotation_revision,
            )),
            cx,
        )
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx), 0, "the save ended the selection");
}

#[gpui::test]
fn edit_pdf_mode_selects_drags_and_double_click_edits_a_paragraph(cx: &mut TestAppContext) {
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, page_text_layer(), space, PageRotation::Degrees0, false);
    // The switch turns the mode off and on again.
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, false, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    click_selector(cx, "viewer-edit-pdf");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |workspace, _| workspace.content_edit_mode(document_id)));
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_tool(document_id, cx)),
        Some(AnnotationTool::Select)
    );

    // Inside "Hello" a press would edit its text.
    let (inside, scale) = plain_page_point(cx, document_id, (70., 410.));
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
        gpui::CursorStyle::IBeam
    );
    // Just outside its left end, a press moves it; away from content,
    // nothing.
    let (at, _) = plain_page_point(cx, document_id, (50. - 6.5 / f64::from(scale), 410.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
        butter_paper::canvas_cursors::move_cursor(false)
    );
    let (empty, _) = plain_page_point(cx, document_id, (400., 150.));
    cx.simulate_mouse_move(empty, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
        gpui::CursorStyle::Arrow
    );
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1,
        "a press on a paragraph's band selects it"
    );
    let to = point(at.x + px(30. * scale), at.y + px(20. * scale));
    for step in 1..=3 {
        let fraction = step as f32 / 3.;
        let position = point(
            at.x + (to.x - at.x) * fraction,
            at.y + (to.y - at.y) * fraction,
        );
        cx.simulate_mouse_move(
            position,
            Some(gpui::MouseButton::Left),
            Modifiers::default(),
        );
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // The paragraph's picture follows the pointer while the page is shown
    // without it.
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .content_drag_picture_pieces(document_id)),
        Some(1)
    );
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: to,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let moves = workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_content_moves
    });
    assert_eq!(moves.len(), 1, "{moves:?}");
    assert!(
        (moves[0].offset[0] - 30.).abs() < 0.5 && (moves[0].offset[1] + 20.).abs() < 0.5,
        "{moves:?}"
    );
    assert!(
        shown.lock().unwrap().iter().all(Vec::is_empty),
        "nothing typed"
    );
    drop(shown);

    // Double click the moved paragraph where it is shown: its text edits.
    let (moved_at, _) = plain_page_point(cx, document_id, (100., 390.));
    cx.simulate_mouse_move(moved_at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    double_click(cx, moved_at);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
            .is_some(),
        "a double click edits the paragraph"
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // Escape leaves it selected; a second Escape ends the selection.
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        0
    );

    // One undo puts it back.
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        0,
        "undo ends the selection: its content may be elsewhere"
    );
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace
                .annotation_snapshot(document_id, cx)
                .unwrap()
                .page_content_moves)
            .is_empty()
    );

    // A lasso dragged from empty page round the paragraph selects it, as
    // it selects markups.
    let (from, _) = plain_page_point(cx, document_id, (30., 470.));
    let (to, _) = plain_page_point(cx, document_id, (360., 370.));
    lasso(cx, from, to);
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1
    );

    // A single click in the text edits it at once, ending the selection.
    let (inside, _) = plain_page_point(cx, document_id, (70., 410.));
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(inside, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
            .is_some(),
        "a click in text edits it"
    );
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        0
    );
    // A click off it only ends the edit: no selection lasso starts, and
    // the next press on empty page is free to draw one.
    let (empty, _) = plain_page_point(cx, document_id, (400., 150.));
    cx.simulate_mouse_move(empty, None, Modifiers::default());
    cx.simulate_mouse_down(empty, gpui::MouseButton::Left, Modifiers::default());
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
            .is_none(),
        "a click away ends the edit"
    );
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace
                .active_selection_marquee(document_id, cx))
            .is_none(),
        "the press that ends the edit draws no lasso"
    );
    cx.simulate_mouse_up(empty, gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
        gpui::CursorStyle::Arrow
    );
    // With nothing in hand, a click arms a selection box, and a second
    // click finishes it, selecting the paragraph it crosses.
    cx.simulate_click(empty, Modifiers::default());
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace
                .active_selection_marquee(document_id, cx))
            .is_some_and(|(_, marquee)| marquee.shape
                == butter_paper::selection_geometry::SelectionShape::Box)
    );
    let (corner, _) = plain_page_point(cx, document_id, (30., 470.));
    cx.simulate_mouse_move(corner, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(corner, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1,
        "the box's second click selects the content it crosses"
    );
}

/// Ctrl (Cmd on macOS) draws a selection box from a press on content, which
/// is neither picked nor moved; Shift adds to what is held, Alt takes away.
#[gpui::test]
fn the_box_modifier_draws_a_selection_box_from_over_a_drawing(cx: &mut TestAppContext) {
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    // A large image under two small drawings, as a site plan's lines lie on
    // its photo.
    let layer = text_page(
        b"0.9 g 100 100 400 400 re f 1 0 0 rg 200 200 20 20 re f 0 0 1 rg 300 200 20 20 re f",
        lopdf::Dictionary::new(),
    );
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace.selected_content_count(document_id)
        })
    };
    let moves = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .annotation_snapshot(document_id, cx)
                .unwrap()
                .page_content_moves
                .len()
        })
    };
    let boxed = |cx: &mut gpui::VisualTestContext, from, to, modifiers: Modifiers| {
        let (from, _) = plain_page_point(cx, document_id, from);
        let (to, _) = plain_page_point(cx, document_id, to);
        cx.simulate_mouse_move(from, None, modifiers);
        cx.simulate_mouse_down(from, gpui::MouseButton::Left, modifiers);
        cx.run_until_parked();
        cx.simulate_mouse_move(to, Some(gpui::MouseButton::Left), modifiers);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let marquee = workspace.read_with(cx, |workspace, cx| {
            workspace.active_selection_marquee(document_id, cx)
        });
        assert!(
            marquee.is_some_and(|(_, marquee)| marquee.active
                && marquee.shape == butter_paper::selection_geometry::SelectionShape::Box),
            "the press draws a box"
        );
        cx.simulate_mouse_up(to, gpui::MouseButton::Left, modifiers);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    };
    let secondary = Modifiers::secondary_key();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // Begun on the large drawing, round the red square only.
    boxed(cx, (190., 240.), (230., 190.), secondary);
    assert_eq!(selected(cx), 1, "only what is fully inside");
    assert_eq!(moves(cx), 0, "the drawing under the press did not move");
    // Shift adds the blue square, and Alt takes the red one away again.
    let add = Modifiers {
        shift: true,
        ..secondary
    };
    boxed(cx, (290., 240.), (330., 190.), add);
    assert_eq!(selected(cx), 2);
    let remove = Modifiers {
        alt: true,
        ..secondary
    };
    boxed(cx, (190., 240.), (230., 190.), remove);
    assert_eq!(selected(cx), 1);
    // A plain press there still picks the drawing, as ever.
    let (on_it, _) = plain_page_point(cx, document_id, (150., 150.));
    cx.simulate_mouse_move(on_it, None, Modifiers::default());
    cx.simulate_click(on_it, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx), 1);
    assert!(
        workspace
            .read_with(cx, |workspace, cx| workspace
                .active_selection_marquee(document_id, cx))
            .is_none()
    );
}

/// Edit PDF mode on a drawing: its handles resize it, Copy and Paste add a
/// copy beside it (selected), and Delete removes that copy, each one
/// undoable change.
#[gpui::test]
fn edit_pdf_mode_resizes_copies_and_deletes_a_drawing(cx: &mut TestAppContext) {
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let layer = text_page(
        b"BT /F1 40 Tf 50 400 Td (Hello world) Tj ET 0.9 g 300 200 60 40 re f",
        lopdf::Dictionary::new(),
    );
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let moves = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .annotation_snapshot(document_id, cx)
                .unwrap()
                .page_content_moves
        })
    };
    let press = |cx: &mut gpui::VisualTestContext, at, to: Option<gpui::Point<gpui::Pixels>>| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        });
        let end = to.unwrap_or(at);
        if let Some(to) = to {
            for step in 1..=3 {
                let fraction = step as f32 / 3.;
                cx.simulate_mouse_move(
                    point(
                        at.x + (to.x - at.x) * fraction,
                        at.y + (to.y - at.y) * fraction,
                    ),
                    Some(gpui::MouseButton::Left),
                    Modifiers::default(),
                );
            }
        }
        cx.simulate_event(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: end,
            modifiers: Modifiers::default(),
            click_count: 1,
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    };
    let (inside, _) = plain_page_point(cx, document_id, (330., 220.));
    press(cx, inside, None);
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1
    );
    // Drag the north-east handle out: twice as wide, 1.75 times as tall.
    let (corner, _) = plain_page_point(cx, document_id, (360., 240.));
    let (out, _) = plain_page_point(cx, document_id, (420., 270.));
    press(cx, corner, Some(out));
    let resized = moves(cx);
    assert_eq!(resized.len(), 1, "{resized:?}");
    assert!(
        (resized[0].scale[0] - 2.).abs() < 0.02 && (resized[0].scale[1] - 1.75).abs() < 0.02,
        "{resized:?}"
    );
    // Copy and paste: a copy, selected.
    let (copy, paste) = if cfg!(target_os = "macos") {
        ("cmd-c", "cmd-v")
    } else {
        ("ctrl-c", "ctrl-v")
    };
    cx.simulate_keystrokes(copy);
    cx.simulate_keystrokes(paste);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let pasted = moves(cx);
    assert_eq!(pasted.len(), 2, "{pasted:?}");
    let copy_move = pasted.iter().find(|item| item.copy.is_some()).unwrap();
    assert_eq!(copy_move.scale, resized[0].scale);
    assert!((copy_move.offset[0] - resized[0].offset[0] - 10.).abs() < 0.01);
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1
    );
    // Delete removes the copy only.
    cx.simulate_keystrokes("backspace");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let after = moves(cx);
    assert_eq!(after.len(), 1);
    assert!(after[0].copy.is_none() && !after[0].removed);
    // Undo brings the copy back.
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    assert_eq!(moves(cx).len(), 2);
}

/// In Edit PDF mode a lasso dragged from empty page, below text and after
/// drawing a markup, selects the content and markups in it.
#[gpui::test]
fn edit_pdf_mode_box_selects_content_and_markups(cx: &mut TestAppContext) {
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let layer = text_page(
        b"BT /F1 20 Tf 50 600 Td (Site works) Tj ET 0.9 g 60 500 60 40 re f",
        lopdf::Dictionary::new(),
    );
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let drag = |cx: &mut gpui::VisualTestContext,
                from: gpui::Point<gpui::Pixels>,
                to: gpui::Point<gpui::Pixels>| {
        cx.simulate_mouse_move(from, None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: from,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        });
        for step in 1..=4 {
            let fraction = step as f32 / 4.;
            cx.simulate_mouse_move(
                point(
                    from.x + (to.x - from.x) * fraction,
                    from.y + (to.y - from.y) * fraction,
                ),
                Some(gpui::MouseButton::Left),
                Modifiers::default(),
            );
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        cx.simulate_event(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: to,
            modifiers: Modifiers::default(),
            click_count: 1,
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    };
    // An ellipse markup beside the drawing, drawn with the Ellipse tool.
    workspace
        .update(cx, |workspace, cx| {
            workspace.set_annotation_tool(document_id, AnnotationTool::Ellipse, cx)
        })
        .unwrap();
    let (a, _) = plain_page_point(cx, document_id, (200., 500.));
    let (b, _) = plain_page_point(cx, document_id, (260., 540.));
    drag(cx, a, b);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .ellipses
            .len()),
        1,
        "the ellipse is drawn"
    );
    workspace
        .update(cx, |workspace, cx| {
            workspace.set_annotation_tool(document_id, AnnotationTool::Select, cx)
        })
        .unwrap();
    // A press on empty page ends the markup's selection, as with Select
    // everywhere; then a lasso from below the text, clear of the band that
    // moves it, round the drawing and markup.
    let (from, _) = plain_page_point(cx, document_id, (45., 580.));
    cx.simulate_click(from, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (to, _) = plain_page_point(cx, document_id, (300., 480.));
    lasso(cx, from, to);
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .selected_content_count(document_id)),
        1,
        "the drawing is selected"
    );
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .selected_annotation_ids(document_id, cx)
            .len()),
        1,
        "the markup is selected"
    );
    // Dragging the drawing moves the markup with it, as one change.
    let ellipse_before = workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .ellipses[0]
            .rect
    });
    let (on, scale) = plain_page_point(cx, document_id, (90., 520.));
    let to = point(on.x + px(50. * scale), on.y);
    cx.simulate_mouse_move(on, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: on,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    for step in 1..=3 {
        let fraction = step as f32 / 3.;
        cx.simulate_mouse_move(
            point(on.x + (to.x - on.x) * fraction, on.y),
            Some(gpui::MouseButton::Left),
            Modifiers::default(),
        );
    }
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: to,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (moves, ellipse_after) = workspace.read_with(cx, |workspace, cx| {
        let snapshot = workspace.annotation_snapshot(document_id, cx).unwrap();
        (snapshot.page_content_moves, snapshot.ellipses[0].rect)
    });
    assert_eq!(moves.len(), 1, "{moves:?}");
    let dx = moves[0].offset[0];
    assert!(dx > 30., "{moves:?}");
    assert!((ellipse_after.x - ellipse_before.x - dx).abs() < 0.01);
}

/// Edit PDF Content on a page with `rotation`, a crop box and a user unit: a click
/// just after "Hello" puts the caret there.
fn caret_lands_on_the_clicked_glyph(cx: &mut TestAppContext, rotation: Rotation, user_unit: f64) {
    let crop = PdfRect::new(100., 120., 400., 560.).unwrap();
    let mut page = lopdf::Dictionary::new();
    page.set(
        "CropBox",
        vec![100.into(), 120.into(), 500.into(), 680.into()],
    );
    let degrees = match rotation {
        Rotation::Degrees0 => 0,
        Rotation::Degrees90 => 90,
        Rotation::Degrees180 => 180,
        Rotation::Degrees270 => 270,
    };
    page.set("Rotate", degrees);
    page.set("UserUnit", user_unit);
    let layer = text_page(b"BT /F1 30 Tf 150 400 Td (Hello world) Tj ET", page);
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        crop,
        rotation,
        user_unit,
    )
    .unwrap();
    let page_rotation = match rotation {
        Rotation::Degrees0 => PageRotation::Degrees0,
        Rotation::Degrees90 => PageRotation::Degrees90,
        Rotation::Degrees180 => PageRotation::Degrees180,
        Rotation::Degrees270 => PageRotation::Degrees270,
    };
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, page_rotation, false);
    let hello_width = 0.556 * 3. + 0.222 * 2.;
    click_page_point(
        cx,
        document_id,
        space,
        rotation,
        (150. + 30. * hello_width + 0.5, 410.),
    );
    cx.simulate_keystrokes("X");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let live = shown.lock().unwrap().last().cloned();
    assert_eq!(
        live.map(|edits| edits.iter().map(PageTextEdit::text).collect::<Vec<_>>()),
        Some(vec!["HelloX world".to_owned()]),
        "{rotation:?}, user unit {user_unit}"
    );
    drop(workspace);
}

#[gpui::test]
fn caret_lands_on_the_clicked_glyph_on_a_cropped_page_with_a_user_unit(cx: &mut TestAppContext) {
    caret_lands_on_the_clicked_glyph(cx, Rotation::Degrees0, 2.);
}

#[gpui::test]
fn caret_lands_on_the_clicked_glyph_on_a_page_rotated_90(cx: &mut TestAppContext) {
    caret_lands_on_the_clicked_glyph(cx, Rotation::Degrees90, 1.);
}

#[gpui::test]
fn caret_lands_on_the_clicked_glyph_on_a_page_rotated_180(cx: &mut TestAppContext) {
    caret_lands_on_the_clicked_glyph(cx, Rotation::Degrees180, 1.);
}

#[gpui::test]
fn caret_lands_on_the_clicked_glyph_on_a_page_rotated_270(cx: &mut TestAppContext) {
    caret_lands_on_the_clicked_glyph(cx, Rotation::Degrees270, 1.);
}

/// A worker that records, in order, the edits it is asked to show and the
/// tiles it renders.
struct RecordingTextResource {
    layer: PageTextLayer,
    events: Arc<Mutex<Vec<String>>>,
}

impl NativeDocumentResource for RecordingTextResource {
    fn worker_pid(&self) -> Option<u32> {
        Some(4301)
    }

    fn render_page(&self, page_index: u32, width: u32) -> Result<RasterSurface, String> {
        Ok(raster(width, page_index + 2))
    }

    fn render_tile(
        &self,
        request: butter_paper::viewer::TileRequest,
    ) -> Result<RasterSurface, String> {
        self.events.lock().unwrap().push("tile".into());
        Ok(raster(
            request.crop.width as u32,
            request.crop.height as u32,
        ))
    }

    fn page_text(&self, _: u32) -> Result<PageTextLayer, String> {
        Ok(self.layer.clone())
    }

    fn set_document_edits(&self, edits: &DocumentEdits) -> Result<(), String> {
        self.events.lock().unwrap().push(format!(
            "edits {:?}",
            edits
                .text
                .iter()
                .map(PageTextEdit::text)
                .collect::<Vec<_>>()
        ));
        Ok(())
    }

    fn close(&self) -> Result<(), String> {
        Ok(())
    }

    fn is_released(&self) -> bool {
        false
    }
}

struct RecordingTextOpener {
    sha256: [u8; 32],
    layer: PageTextLayer,
    events: Arc<Mutex<Vec<String>>>,
}

impl NativeDocumentOpener for RecordingTextOpener {
    fn open(&self, _: &OpenDocumentRequest) -> Result<OpenedNativeDocument, String> {
        Ok(OpenedNativeDocument::new(
            "recovered.pdf",
            vec![(612., 792.)],
            raster(32, 40),
            vec![ThumbnailSurface::new(0, raster(8, 10))],
            Arc::new(RecordingTextResource {
                layer: self.layer.clone(),
                events: self.events.clone(),
            }),
        )?
        .with_source_sha256(self.sha256))
    }
}

#[gpui::test]
fn recovered_text_edits_are_shown_and_stay_undoable(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        // Behaviour tests check end states; motion has its own tests.
        cx.set_reduce_motion(true);
    });
    let root = std::env::temp_dir().join(format!(
        "bp-text-edit-recovery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    std::fs::create_dir(&root).unwrap();
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _scratch = Scratch(root.clone());
    let source = root.join("edited.pdf");
    let base_pdf = b"%PDF-1.7\ntext edit recovery base\n%%EOF\n";
    let source_sha256: [u8; 32] = Sha256::digest(base_pdf).into();

    // An unsaved session that changed "Hello world".
    let layer = page_text_layer();
    let line = &layer.lines[0];
    let edit = PageTextEdit {
        page_index: 0,
        anchor: line.anchor,
        original: line.original_runs(),
        runs: vec![TextEditRun {
            style: line.styles[0].clone(),
            text: "Hello recovered world".into(),
        }],
        layout: Default::default(),
    };
    let mut adapter = AnnotationAdapter::default();
    adapter
        .load_imported_annotations_with_document_state(
            1,
            Vec::new(),
            Vec::new(),
            vec![(0, PageRotation::Degrees0)],
        )
        .unwrap();
    assert!(
        adapter
            .set_document_page_text_edit(1, edit.clone())
            .unwrap()
    );
    let timeline = adapter.encode_document_recovery_timeline(1).unwrap();
    let store = Arc::new(DocumentRecoveryStore::open(&root).unwrap());
    let id = store
        .publish_new(&RecoveryPublication {
            source_path: &source,
            source_kind: RecoverySourceKind::Opened,
            source_sha256,
            base_pdf,
            timeline: &timeline,
            current_revision: 1,
            saved_revision: 0,
            requires_save_as: false,
        })
        .unwrap();
    let recovered = store.load(id).unwrap().unwrap();

    let events = Arc::new(Mutex::new(Vec::new()));
    let opener = Arc::new(RecordingTextOpener {
        sha256: source_sha256,
        layer,
        events: events.clone(),
    });
    let workspace_slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let workspace_slot = workspace_slot.clone();
        move |window, cx| {
            let workspace = cx.new(|cx| DocumentWorkspace::with_opener(opener, cx));
            workspace_slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    workspace.update(cx, |workspace, cx| {
        workspace.bind_document_recovery_store(store.clone());
        workspace.defer_startup_open(DeferredStartupOpen::None);
        workspace.finish_startup_recovery_inspection(
            vec![StartupRecoveryItem {
                id,
                authority: Some(recovered.authority),
                source_path: Some(source),
                current_revision: Some(1),
                saved_revision: Some(0),
                availability: StartupRecoveryAvailability::OpenedSourceNeedsVerification,
            }],
            cx,
        );
        workspace.recover_startup_opened_source(id, cx);
    });
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    let document_id =
        workspace.read_with(cx, |workspace, _| workspace.active_document_id().unwrap());
    let snapshot = workspace.read_with(cx, |workspace, cx| {
        workspace.annotation_snapshot(document_id, cx).unwrap()
    });
    assert!(snapshot.dirty);
    assert_eq!(snapshot.page_text_edits, vec![edit]);
    let shown = events
        .lock()
        .unwrap()
        .iter()
        .filter(|event| event.starts_with("edits"))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        shown.last().map(String::as_str),
        Some("edits [\"Hello recovered world\"]"),
        "the recovered edit is shown"
    );
    // The document opens with the edit applied, before anything is drawn.
    assert_eq!(
        events.lock().unwrap().first().map(String::as_str),
        Some("edits [\"Hello recovered world\"]")
    );

    // Undo reaches the unedited text.
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(
        events
            .lock()
            .unwrap()
            .iter()
            .rfind(|event| event.starts_with("edits"))
            .map(String::as_str),
        Some("edits []")
    );
}

/// A click on text that cannot be edited says why in the status bar, for a
/// few seconds, in place of its guidance.
#[gpui::test]
fn a_click_on_read_only_text_says_why_in_the_status_bar(cx: &mut TestAppContext) {
    let mut layer = page_text_layer();
    for line in &mut layer.lines {
        line.read_only = Some("the text has characters without a Unicode mapping".into());
    }
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, _shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let toasts = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| gpui_component::WindowExt::notifications(window, cx).len())
    };
    assert_eq!(toasts(cx), 0);
    let hello_width = 0.556 * 3. + 0.222 * 2.;
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (50. + 40. * hello_width + 1., 410.),
    );
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(toasts(cx), 1, "the reason shows as a toast");
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.annotation_status()),
        Some(
            "This text cannot be edited: the text has characters without a Unicode mapping".into()
        )
    );
}

/// A file whose permissions protect its content (an owner restriction, as
/// banks set on statements): the first press on its text asks whether to
/// edit it anyway and edits nothing; once agreed, a click edits the text.
#[gpui::test]
fn editing_a_protected_pdf_asks_first(cx: &mut TestAppContext) {
    let mut layer = page_text_layer();
    layer.content_restricted = true;
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (_workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let hello_width = 0.556 * 3. + 0.222 * 2.;
    let at = (50. + 40. * hello_width + 1., 410.);
    click_page_point(cx, document_id, space, Rotation::Degrees0, at);
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let confirm = cx
        .debug_bounds(DOCUMENT_RESTRICTED_EDIT_CONFIRM_ID)
        .expect("a protected PDF asks before its text is edited");
    cx.simulate_keystrokes("X");
    cx.run_until_parked();
    assert!(shown.lock().unwrap().is_empty(), "nothing is edited");

    cx.simulate_click(confirm.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds(DOCUMENT_RESTRICTED_EDIT_CONFIRM_ID)
            .is_none()
    );
    click_page_point(cx, document_id, space, Rotation::Degrees0, at);
    cx.simulate_keystrokes("X");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        shown
            .lock()
            .unwrap()
            .last()
            .is_some_and(|edits| edits[0].text().contains('X')),
        "{:?}",
        shown.lock().unwrap().last()
    );
}

#[gpui::test]
fn editing_a_signed_pdf_asks_first(cx: &mut TestAppContext) {
    let layer = page_text_layer();
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (_workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, true);
    let hello_width = 0.556 * 3. + 0.222 * 2.;
    let at = (50. + 40. * hello_width + 1., 410.);
    click_page_point(cx, document_id, space, Rotation::Degrees0, at);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds(DOCUMENT_SIGNED_TEXT_EDIT_CONFIRM_ID)
            .is_some(),
        "a signed PDF asks before its text is edited"
    );

    // Cancelling leaves the text alone, and the next press asks again.
    let cancel = cx
        .debug_bounds(DOCUMENT_SIGNED_TEXT_EDIT_CANCEL_ID)
        .unwrap();
    cx.simulate_click(cancel.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds(DOCUMENT_SIGNED_TEXT_EDIT_CONFIRM_ID)
            .is_none()
    );
    assert!(shown.lock().unwrap().is_empty());
    click_page_point(cx, document_id, space, Rotation::Degrees0, at);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let confirm = cx
        .debug_bounds(DOCUMENT_SIGNED_TEXT_EDIT_CONFIRM_ID)
        .expect("asked again");

    // After confirming, a click edits the text.
    cx.simulate_click(confirm.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds(DOCUMENT_SIGNED_TEXT_EDIT_CONFIRM_ID)
            .is_none()
    );
    click_page_point(cx, document_id, space, Rotation::Degrees0, at);
    cx.simulate_keystrokes("X");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        shown.lock().unwrap().last().map(|edits| edits[0].text()),
        Some("HelloX world".to_owned())
    );
}

/// Renders the workspace with the dialog layer, as the application shell does.
struct DialogShell(gpui::Entity<DocumentWorkspace>);

impl gpui::Render for DialogShell {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        let dialogs = Root::render_dialog_layer(window, cx);
        gpui::div()
            .size_full()
            .child(self.0.clone())
            .children(dialogs)
    }
}

#[gpui::test]
fn input_methods_compose_then_commit_into_the_line(cx: &mut TestAppContext) {
    let layer = page_text_layer();
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let hello_width = 0.556 * 3. + 0.222 * 2.;
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (50. + 40. * hello_width + 1., 410.),
    );
    let input_method = |text: &str, compose: bool, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                assert!(workspace.page_text_input_method(text, compose, window, cx));
            })
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        (
            workspace.read_with(cx, |workspace, cx| workspace.page_text_composing(cx)),
            shown.lock().unwrap().last().map(|edits| edits[0].text()),
        )
    };
    // A pinyin input method composes Latin letters, then commits the
    // character.
    assert_eq!(
        input_method("zh", true, cx),
        (Some("zh".into()), Some("Hellozh world".into()))
    );
    assert_eq!(
        input_method("zhong", true, cx),
        (Some("zhong".into()), Some("Hellozhong world".into()))
    );
    assert_eq!(
        input_method("中", false, cx),
        (None, Some("Hello中 world".into()))
    );
    // A dead key composes the accent, then the letter replaces it.
    assert_eq!(
        input_method("´", true, cx),
        (Some("´".into()), Some("Hello中´ world".into()))
    );
    assert_eq!(
        input_method("é", false, cx),
        (None, Some("Hello中é world".into()))
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let snapshot = workspace.read_with(cx, |workspace, cx| {
        workspace.annotation_snapshot(document_id, cx).unwrap()
    });
    assert_eq!(snapshot.page_text_edits[0].text(), "Hello中é world");
}

#[gpui::test]
fn typing_in_a_paragraph_rewraps_its_lines_as_one_undo_step(cx: &mut TestAppContext) {
    // Three left-aligned lines, 14 points apart.
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj 0 -14 Td (jumps over the lazy) Tj 0 -14 Td (dog today.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    // Just after "The", on the first line.
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 1.723 + 0.3, 704.),
    );
    cx.simulate_keystrokes("space v e r y space v e r y");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let live = shown.lock().unwrap().last().cloned().unwrap();
    assert!(live.len() >= 2, "words move onto later lines: {live:#?}");
    // Top to bottom.
    let mut lines = live.clone();
    lines.sort_by_key(|edit| std::cmp::Reverse(edit.anchor.y_centipoints));
    assert_eq!(lines[0].text(), "The very very quick");
    let read = lines
        .iter()
        .flat_map(|edit| {
            std::iter::once(edit.text()).chain(edit.layout.extra_lines.iter().map(|extra| {
                extra
                    .runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<String>()
            }))
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(read.ends_with("lazy dog today."), "{read}");

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let snapshot = workspace.read_with(cx, |workspace, cx| {
        workspace.annotation_snapshot(document_id, cx).unwrap()
    });
    assert_eq!(snapshot.page_text_edits, live);
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_text_edits
            .is_empty()
    }));
}

/// Clicks the centre of the element with debug selector `id`.
fn click_selector(cx: &mut gpui::VisualTestContext, id: &'static str) {
    let bounds = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn text_properties_restyle_the_selection_and_align_the_paragraph(cx: &mut TestAppContext) {
    use butter_paper::edit_pdf_content_property_inspector::{
        EDIT_PDF_CONTENT_INSPECTOR_ALIGN_RIGHT_ID, EDIT_PDF_CONTENT_INSPECTOR_BOLD_ID,
        EDIT_PDF_CONTENT_INSPECTOR_SIZE_ID, EDIT_PDF_CONTENT_PROPERTY_INSPECTOR_ID,
    };
    use butter_paper::pdf_text_blocks::TextBlockAlignment;
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj 0 -14 Td (jumps over the lazy) Tj 0 -14 Td (dog today.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    assert!(
        cx.debug_bounds(EDIT_PDF_CONTENT_PROPERTY_INSPECTOR_ID)
            .is_none()
    );
    // Just before "quick", then select it.
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 2.001 + 0.3, 704.),
    );
    cx.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // Editing text does not open the properties; the properties button does,
    // as for other tools.
    assert!(
        cx.debug_bounds(EDIT_PDF_CONTENT_PROPERTY_INSPECTOR_ID)
            .is_none()
    );
    click_selector(cx, "document-workspace-rail-actions");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let snapshot = workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_content_property_inspector()
            .and_then(|inspector| inspector.read(cx).snapshot().cloned())
    });
    let snapshot = snapshot.expect("the opened inspector shows the edited text");
    assert_eq!(snapshot.family, None);
    assert_eq!(snapshot.size, 12.);
    assert!(!snapshot.bold && snapshot.selection);
    assert_eq!(snapshot.alignment, TextBlockAlignment::Left);

    // Bold applies to the selected word only, in the bundled Helvetica match.
    click_selector(cx, EDIT_PDF_CONTENT_INSPECTOR_BOLD_ID);
    let live = shown.lock().unwrap().last().cloned().unwrap();
    let first = live
        .iter()
        .find(|edit| edit.text().starts_with("The"))
        .unwrap();
    let bold = first
        .runs
        .iter()
        .find(|run| run.text == "quick")
        .unwrap_or_else(|| panic!("{:#?}", first.runs));
    let face = bold.style.face.as_ref().unwrap();
    assert!(face.fallback.bold && face.postscript_name.is_none());
    assert!(
        first
            .runs
            .iter()
            .all(|run| run.text == "quick" || run.style.face.is_none())
    );

    // A size typed into the inspector applies on Enter.
    let size = cx.debug_bounds(EDIT_PDF_CONTENT_INSPECTOR_SIZE_ID).unwrap();
    cx.simulate_click(size.center(), Modifiers::default());
    cx.simulate_keystrokes("secondary-a 1 8 enter");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let live = shown.lock().unwrap().last().cloned().unwrap();
    let sizes = live
        .iter()
        .flat_map(|edit| &edit.runs)
        .filter(|run| run.text.contains("quick"))
        .map(|run| run.style.font_size)
        .collect::<Vec<_>>();
    assert_eq!(sizes, vec![18.], "{live:#?}");

    // Alignment applies to the whole paragraph and is kept with it.
    click_selector(cx, EDIT_PDF_CONTENT_INSPECTOR_ALIGN_RIGHT_ID);
    let live = shown.lock().unwrap().last().cloned().unwrap();
    let first = live
        .iter()
        .max_by_key(|edit| edit.anchor.y_centipoints)
        .unwrap();
    assert_eq!(
        first.layout.paragraph.alignment,
        Some(TextBlockAlignment::Right)
    );
    assert!(
        live.iter()
            .filter(|edit| !edit.text().is_empty())
            .all(|edit| edit.layout.fit.shift > 0.),
        "{live:#?}"
    );

    // One undoable change when editing ends.
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // The properties stay open, asking for text to edit.
    assert!(
        cx.debug_bounds(EDIT_PDF_CONTENT_PROPERTY_INSPECTOR_ID)
            .is_some()
    );
    assert!(workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_content_property_inspector()
            .is_some_and(|inspector| inspector.read(cx).snapshot().is_none())
    }));
    let saved = workspace.read_with(cx, |workspace, cx| {
        workspace.annotation_snapshot(document_id, cx).unwrap()
    });
    assert_eq!(saved.page_text_edits, live);
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_text_edits
            .is_empty()
    }));
}

/// Types `keys` and lets the page and the inspector redraw.
fn press_keys(cx: &mut gpui::VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

/// How many of the live edits' text runs are drawn bold (`bold`) or italic,
/// and how many runs hold text.
fn live_runs_style(edits: &[PageTextEdit], bold: bool) -> (usize, usize) {
    let runs = edits
        .iter()
        .flat_map(|edit| &edit.runs)
        .filter(|run| !run.text.trim().is_empty());
    let (mut styled, mut total) = (0, 0);
    for run in runs {
        total += 1;
        let face = run.style.face.as_ref();
        let on = face.is_some_and(|face| {
            if bold {
                face.fallback.bold
            } else {
                face.fallback.italic
            }
        });
        styled += usize::from(on);
    }
    (styled, total)
}

/// Ctrl+B and Ctrl+I (Cmd on macOS) in an active text edit flip Bold and
/// Italic as a click on the Properties checkbox does: the selection, or with
/// none the whole paragraph, in one undo step for each press. The checkbox
/// state follows. Outside text editing the keys do nothing here.
#[gpui::test]
fn bold_and_italic_shortcuts_flip_the_text_style_as_the_checkboxes_do(cx: &mut TestAppContext) {
    use butter_paper::edit_pdf_content_property_inspector::EDIT_PDF_CONTENT_INSPECTOR_BOLD_ID;
    let (bold_key, italic_key, undo_key) = if cfg!(target_os = "macos") {
        ("cmd-b", "cmd-i", "cmd-z")
    } else {
        ("ctrl-b", "ctrl-i", "ctrl-z")
    };
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj 0 -14 Td (jumps over the lazy) Tj 0 -14 Td (dog today.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let snapshot = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .edit_pdf_content_property_inspector()
                .and_then(|inspector| inspector.read(cx).snapshot().cloned())
                .expect("the inspector shows the edited text")
        })
    };
    let live =
        |shown: &Arc<Mutex<Vec<Vec<PageTextEdit>>>>| shown.lock().unwrap().last().cloned().unwrap();

    // No text is being edited: the shortcuts change nothing.
    press_keys(cx, bold_key);
    assert!(shown.lock().unwrap().iter().all(Vec::is_empty));

    click_selector(cx, "document-workspace-rail-actions");
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 2.001 + 0.3, 704.),
    );
    press_keys(cx, "left");
    assert!(
        cx.debug_bounds(EDIT_PDF_CONTENT_INSPECTOR_BOLD_ID)
            .is_some()
    );
    assert!(!snapshot(cx).bold);

    // With no selection a press bolds the whole paragraph, and the checkbox
    // state follows.
    press_keys(cx, bold_key);
    let (styled, total) = live_runs_style(&live(&shown), true);
    assert!(total > 0 && styled == total, "{:#?}", live(&shown));
    assert!(snapshot(cx).bold && !snapshot(cx).italic);

    // A second press removes it.
    press_keys(cx, bold_key);
    assert_eq!(live_runs_style(&live(&shown), true).0, 0);
    assert!(!snapshot(cx).bold);

    // One Undo reverts one press: bold, plain, bold again, then Undo.
    press_keys(cx, bold_key);
    assert!(snapshot(cx).bold);
    press_keys(cx, undo_key);
    assert!(!snapshot(cx).bold);
    assert_eq!(live_runs_style(&live(&shown), true).0, 0);
    press_keys(cx, undo_key);
    assert!(snapshot(cx).bold, "the second Undo reverts the first press");
    press_keys(cx, undo_key);
    assert!(!snapshot(cx).bold);

    // Italic works the same way, apart from Bold.
    press_keys(cx, italic_key);
    let (styled, total) = live_runs_style(&live(&shown), false);
    assert!(total > 0 && styled == total);
    assert!(snapshot(cx).italic && !snapshot(cx).bold);
    press_keys(cx, italic_key);
    assert_eq!(live_runs_style(&live(&shown), false).0, 0);
    assert!(!snapshot(cx).italic);
    press_keys(cx, italic_key);
    press_keys(cx, undo_key);
    assert!(!snapshot(cx).italic);
    press_keys(cx, undo_key);
    assert!(snapshot(cx).italic);
    press_keys(cx, undo_key);
    assert!(!snapshot(cx).italic);

    // Both styles together, then Bold off keeps Italic.
    press_keys(cx, bold_key);
    press_keys(cx, italic_key);
    assert!(snapshot(cx).bold && snapshot(cx).italic);
    press_keys(cx, bold_key);
    assert!(!snapshot(cx).bold && snapshot(cx).italic);

    // With a selection a press applies to the selected text only.
    press_keys(cx, italic_key);
    press_keys(cx, "home shift-right shift-right shift-right");
    assert!(snapshot(cx).selection);
    press_keys(cx, bold_key);
    let edits = live(&shown);
    let first = edits
        .iter()
        .find(|edit| edit.text().starts_with("The"))
        .unwrap();
    let (styled, total) = live_runs_style(std::slice::from_ref(first), true);
    assert!(styled > 0 && styled < total, "{:#?}", first.runs);
    let bold_text: String = first
        .runs
        .iter()
        .filter(|run| {
            run.style
                .face
                .as_ref()
                .is_some_and(|face| face.fallback.bold)
        })
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(bold_text, "The");
    press_keys(cx, "escape");
}

/// A click-out only dismisses (interactions.md, "Click-out"): a press that
/// clears highlighted page text or selected markups does nothing else. It
/// starts no selection box, lasso or text selection, its drag moves nothing,
/// and a double click that begins with it is a single click. The next click
/// on empty page starts a box as usual. The cursor and the status bar say so.
#[gpui::test]
fn a_click_out_of_highlighted_text_or_selected_markups_only_dismisses(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::{CLICK_OUT_MARKUP_STATUS, CLICK_OUT_TEXT_STATUS};
    use gpui::{CursorStyle, MouseButton};
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let workspace_slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let workspace_slot = workspace_slot.clone();
        move |window, cx| {
            let workspace = cx.new(DocumentWorkspace::new);
            workspace_slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    let resource = Arc::new(PageTextResource {
        layer: page_text_layer(),
        shown: Arc::new(Mutex::new(Vec::new())),
        thumbnail_renders: Arc::new(AtomicUsize::new(0)),
        signed: false,
        released: AtomicBool::new(false),
    });
    let request = workspace.update(cx, |workspace, cx| {
        workspace.begin_open(PathBuf::from("text.pdf"), cx)
    });
    let document_id = request.document_id;
    workspace.update(cx, |workspace, cx| {
        let opened = OpenedNativeDocument::new(
            "text.pdf",
            vec![(612., 792.)],
            raster(32, 40),
            vec![ThumbnailSurface::new(0, raster(8, 10))],
            resource,
        )
        .unwrap();
        workspace.apply_open_result(&request, Ok(opened), cx);
        workspace.set_view_configuration(document_id, PageViewMode::SinglePage, 100., cx);
        workspace
            .refresh_viewport_async(document_id, 800., 600., 1., cx)
            .unwrap();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    fit_page_to_window(cx, &workspace, document_id);

    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let layer = cx.debug_bounds(layer_id).unwrap();
    let scale = (f32::from(layer.size.width) / 612.).min(f32::from(layer.size.height) / 792.);
    let origin = point(
        layer.origin.x + (layer.size.width - px(612. * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(792. * scale)) / 2.,
    );
    // Page points to window points.
    let page = |x: f32, y: f32| point(origin.x + px(x * scale), origin.y + px((792. - y) * scale));
    // "Hello world" in 40pt Helvetica from x = 50, on the line at y = 410.
    let at = |x: f32| page(x, 410.);
    let empty = page(300., 410.);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    let status = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.click_out_status(document_id, cx)
        })
    };
    let box_armed = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .active_selection_marquee(document_id, cx)
                .is_some()
        })
    };
    let markups = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .annotation_snapshot(document_id, cx)
                .unwrap()
                .rectangles
                .len()
        })
    };
    let press = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>, count: usize| {
        cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: count,
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    let highlight = |cx: &mut gpui::VisualTestContext| {
        cx.simulate_mouse_move(at(51.), None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_down(at(51.), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(300.), Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(at(300.), MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(selected(cx).as_deref(), Some("Hello world"));
    };

    // Highlighted text: the bar and the cursor say a click only deselects.
    highlight(cx);
    assert_eq!(status(cx), Some(CLICK_OUT_TEXT_STATUS));
    cx.simulate_mouse_move(empty, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
        CursorStyle::Arrow,
        "no crosshair promises a box"
    );
    // The click-out clears the highlight and starts no box.
    press(cx, empty, 1);
    assert_eq!(selected(cx), None);
    assert!(!box_armed(cx), "the click-out starts no box");
    assert_eq!(status(cx), None);
    // The next click on empty page starts a box as usual.
    press(cx, empty, 1);
    assert!(box_armed(cx), "the next click starts a box");
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!box_armed(cx));

    // A drag that starts by clicking out draws no lasso and moves nothing.
    highlight(cx);
    cx.simulate_mouse_down(empty, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        page(500., 300.),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    assert!(!box_armed(cx), "no lasso while held");
    cx.simulate_mouse_up(page(500., 300.), MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx), None);
    assert!(!box_armed(cx));

    // A double click that begins with the click-out is a single click: on
    // text, it places the caret without selecting a word.
    let world = at(50. + 40. * 2.556 + 30.);
    highlight(cx);
    press(cx, empty, 1);
    press(cx, world, 2);
    assert_eq!(selected(cx), None, "the second click is a first click");
    // A real double click selects the word.
    press(cx, world, 1);
    press(cx, world, 2);
    assert_eq!(selected(cx).as_deref(), Some("world"));
    // A press in other page text is a new text selection, not a click-out.
    press(cx, at(51.), 1);
    assert_eq!(selected(cx), None);
    assert_eq!(markups(cx), 0);

    // Two rectangles; the second is selected when drawn.
    for (left, right) in [(100., 200.), (300., 400.)] {
        workspace.update(cx, |workspace, cx| {
            workspace
                .set_annotation_tool(document_id, AnnotationTool::Rectangle, cx)
                .unwrap();
        });
        cx.simulate_mouse_move(page(left, 200.), None, Modifiers::default());
        cx.simulate_mouse_down(page(left, 200.), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            page(right, 100.),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(page(right, 100.), MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(markups(cx), 2);
    workspace.update(cx, |workspace, cx| {
        workspace
            .set_annotation_tool(document_id, AnnotationTool::Select, cx)
            .unwrap();
    });
    let selected_markups = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            usize::from(
                workspace
                    .annotation_snapshot(document_id, cx)
                    .unwrap()
                    .selected_id
                    .is_some(),
            )
        })
    };
    // A click on another markup changes the selection.
    press(cx, page(150., 100.), 1);
    assert_eq!(selected_markups(cx), 1);
    assert_eq!(status(cx), Some(CLICK_OUT_MARKUP_STATUS));
    // Over page text the pointer offers no text selection while markups are
    // selected: a press there only deselects them.
    cx.simulate_mouse_move(at(51.), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
        CursorStyle::Arrow
    );
    cx.simulate_mouse_down(at(51.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(300.), Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(at(300.), MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected_markups(cx), 0);
    assert_eq!(selected(cx), None, "the click-out selects no text");
    // A click on empty page deselects and starts no box; the next one does.
    press(cx, page(150., 100.), 1);
    assert_eq!(selected_markups(cx), 1);
    press(cx, empty, 1);
    assert_eq!(selected_markups(cx), 0);
    assert!(!box_armed(cx));
    press(cx, empty, 1);
    assert!(box_armed(cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(markups(cx), 2, "no click-out made or removed a markup");
}

#[gpui::test]
fn select_tool_selects_page_text_by_dragging_and_double_click_and_copies_it(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_component::init(cx);
        // Behaviour tests check end states; motion has its own tests.
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let workspace_slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let workspace_slot = workspace_slot.clone();
        move |window, cx| {
            let workspace = cx.new(DocumentWorkspace::new);
            workspace_slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    let resource = Arc::new(PageTextResource {
        layer: page_text_layer(),
        shown: Arc::new(Mutex::new(Vec::new())),
        thumbnail_renders: Arc::new(AtomicUsize::new(0)),
        signed: false,
        released: AtomicBool::new(false),
    });
    let request = workspace.update(cx, |workspace, cx| {
        workspace.begin_open(PathBuf::from("text.pdf"), cx)
    });
    let document_id = request.document_id;
    workspace.update(cx, |workspace, cx| {
        let opened = OpenedNativeDocument::new(
            "text.pdf",
            vec![(612., 792.)],
            raster(32, 40),
            vec![ThumbnailSurface::new(0, raster(8, 10))],
            resource,
        )
        .unwrap();
        workspace.apply_open_result(&request, Ok(opened), cx);
        workspace.set_view_configuration(document_id, PageViewMode::SinglePage, 100., cx);
        workspace
            .refresh_viewport_async(document_id, 800., 600., 1., cx)
            .unwrap();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    fit_page_to_window(cx, &workspace, document_id);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_tool(document_id, cx)),
        Some(AnnotationTool::Select)
    );

    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let layer = cx.debug_bounds(layer_id).unwrap();
    let scale = (f32::from(layer.size.width) / 612.).min(f32::from(layer.size.height) / 792.);
    let origin = point(
        layer.origin.x + (layer.size.width - px(612. * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(792. * scale)) / 2.,
    );
    // "Hello world" in 40pt Helvetica from x = 50; page points to window.
    let at = |x: f32| {
        point(
            origin.x + px(x * scale),
            origin.y + px((792. - 410.) * scale),
        )
    };
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    // The page's text is read when the pointer first reaches it.
    cx.simulate_mouse_move(at(51.), None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(at(51.), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    // Drag from the start of "Hello" past the end of the line.
    cx.simulate_mouse_down(at(51.), gpui::MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        at(300.),
        Some(gpui::MouseButton::Left),
        Modifiers::default(),
    );
    cx.simulate_mouse_up(at(300.), gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx).as_deref(), Some("Hello world"));
    assert!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_text_edits
            .is_empty()),
        "selecting text never edits it"
    );

    // Double-click inside "world" selects the word; Copy copies it.
    let world = at(50. + 40. * 2.556 + 30.);
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: world,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: world,
            modifiers: Modifiers::default(),
            click_count,
        });
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx).as_deref(), Some("world"));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("world".to_owned())
    );

    // A press away from text clears the selection; Escape would too.
    cx.simulate_click(at(300.), Modifiers::default());
    assert_eq!(selected(cx), None);
}

/// Edit PDF's boxes round paragraphs and objects are snapped to: a drawing
/// dragged beside a paragraph's box meets its edge.
#[gpui::test]
fn content_snaps_to_the_box_round_a_paragraph(cx: &mut TestAppContext) {
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let layer = text_page(
        b"BT /F1 40 Tf 50 400 Td (Hello world) Tj ET 0.9 g 300 200 60 40 re f",
        lopdf::Dictionary::new(),
    );
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    // A planned view reads the page's content for snapping.
    workspace.update(cx, |workspace, cx| {
        workspace.set_view_configuration(document_id, PageViewMode::Continuous, 100., cx);
        workspace
            .refresh_viewport_async(document_id, 800., 600., 1., cx)
            .unwrap();
    });
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    fit_page_to_window(cx, &workspace, document_id);
    let (inside, scale) = plain_page_point(cx, document_id, (330., 220.));
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // Once the view settles, the page is read again with its boxes.
    std::thread::sleep(std::time::Duration::from_millis(400));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: inside,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    // Beside the paragraph, its left edge 3 points right of the box's
    // right edge (at 247.8, from 392 to 432).
    let (dx, dy) = (250.8 - 300., 400. - 200.);
    let to = point(inside.x + px(dx * scale), inside.y - px(dy * scale));
    for step in 1..=4 {
        let fraction = step as f32 / 4.;
        cx.simulate_mouse_move(
            point(
                inside.x + (to.x - inside.x) * fraction,
                inside.y + (to.y - inside.y) * fraction,
            ),
            Some(gpui::MouseButton::Left),
            Modifiers::default(),
        );
    }
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: to,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let moves = workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_content_moves
    });
    assert_eq!(moves.len(), 1, "{moves:?}");
    let left = 300. + moves[0].offset[0];
    assert!((left - 247.8).abs() < 0.01, "{moves:?}");
}

/// Fits the page to the test window and lets the view settle, as the app's
/// next frames do once the window is measured. A test window gives no next
/// frame: without this, the view keeps the layout it was given for a
/// viewport of another size, which the app replaces at once.
fn fit_page_to_window(
    cx: &mut gpui::VisualTestContext,
    workspace: &gpui::Entity<DocumentWorkspace>,
    document_id: butter_paper::document_workspace::DocumentId,
) {
    workspace.update(cx, |workspace, cx| {
        workspace.set_fit_preset(
            document_id,
            butter_paper::document_workspace::ViewerFitPreset::Page,
            cx,
        );
    });
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

/// Every control of the Edit PDF format bar, by debug selector.
const FORMAT_BAR_CONTROLS: [&str; 12] = {
    use butter_paper::edit_pdf_format_bar::*;
    [
        EDIT_PDF_FORMAT_FONT_ID,
        EDIT_PDF_FORMAT_SIZE_ID,
        EDIT_PDF_FORMAT_BOLD_ID,
        EDIT_PDF_FORMAT_ITALIC_ID,
        EDIT_PDF_FORMAT_COLOR_ID,
        EDIT_PDF_FORMAT_ALIGN_LEFT_ID,
        EDIT_PDF_FORMAT_ALIGN_CENTER_ID,
        EDIT_PDF_FORMAT_ALIGN_RIGHT_ID,
        EDIT_PDF_FORMAT_ALIGN_JUSTIFY_ID,
        EDIT_PDF_FORMAT_BULLETED_LIST_ID,
        EDIT_PDF_FORMAT_NUMBERED_LIST_ID,
        EDIT_PDF_FORMAT_BAR_CONTENT_ID,
    ]
};

/// The bounds of each format-bar control drawn now, or `None` for one that
/// is not drawn.
fn format_bar_layout(cx: &mut gpui::VisualTestContext) -> Vec<Option<gpui::Bounds<gpui::Pixels>>> {
    FORMAT_BAR_CONTROLS
        .iter()
        .map(|id| {
            let bounds = cx.debug_bounds(id)?;
            // The colour's hex value ("None" with no edited text) sets the
            // width of its swatch and value; its slot, and so every control
            // after it, keeps its place.
            Some(
                if *id == butter_paper::edit_pdf_format_bar::EDIT_PDF_FORMAT_COLOR_ID {
                    gpui::Bounds::new(bounds.origin, gpui::size(px(0.), bounds.size.height))
                } else {
                    bounds
                },
            )
        })
        .collect()
}

/// What the format bar shows: the edited text's properties, or `None`.
fn format_bar_snapshot(
    cx: &mut gpui::VisualTestContext,
    workspace: &gpui::Entity<DocumentWorkspace>,
) -> Option<butter_paper::edit_pdf_content_property_inspector::EditPdfContentPropertySnapshot> {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_format_bar()
            .and_then(|bar| bar.read(cx).snapshot(cx))
    })
}

/// The format bar's typeface, size and colour values.
fn format_bar_values(
    cx: &mut gpui::VisualTestContext,
    workspace: &gpui::Entity<DocumentWorkspace>,
) -> (Option<gpui::SharedString>, String, Option<gpui::Hsla>) {
    workspace.read_with(cx, |workspace, cx| {
        let controls = workspace.edit_pdf_format_bar().unwrap().read(cx).controls();
        let controls = controls.read(cx);
        (
            controls.font_select().read(cx).selected_value().cloned(),
            controls.size_input().read(cx).value().to_string(),
            controls.color_picker().read(cx).value(),
        )
    })
}

fn three_line_paragraph() -> (PageTextLayer, PageCoordinateSpace) {
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj 0 -14 Td (jumps over the lazy) Tj 0 -14 Td (dog today.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    (layer, space)
}

/// The format bar shows below the viewer toolbar, across its full width,
/// while Edit PDF is on, and goes when it turns off. With no text being
/// edited every control shows, disabled; editing text enables them with no
/// control added, removed or moved, and the bar keeps its height.
#[gpui::test]
fn the_format_bar_shows_with_edit_pdf_and_keeps_its_controls_in_every_state(
    cx: &mut TestAppContext,
) {
    use butter_paper::edit_pdf_format_bar::{
        EDIT_PDF_FORMAT_ALIGNMENT_MENU_ID, EDIT_PDF_FORMAT_BAR_ID, EDIT_PDF_FORMAT_BOLD_ID,
    };
    use butter_paper::viewer_toolbar_strip::VIEWER_TOOLBAR_ID;
    let (layer, space) = three_line_paragraph();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let toolbar = cx.debug_bounds(VIEWER_TOOLBAR_ID).unwrap();
    let bar = cx
        .debug_bounds(EDIT_PDF_FORMAT_BAR_ID)
        .expect("Edit PDF shows the format bar");
    assert_eq!(bar.top(), toolbar.bottom(), "directly below the toolbar");
    assert_eq!(
        (bar.left(), bar.size.width),
        (toolbar.left(), toolbar.size.width)
    );
    // A bar: the toolbar's height without its label line.
    assert_eq!(bar.size.height, gpui::px(butter_paper::layout_metrics::BAR));
    // The controls are centred in the bar: as much room before the
    // typeface as after the last group.
    {
        use butter_paper::edit_pdf_format_bar::{
            EDIT_PDF_FORMAT_FONT_ID, EDIT_PDF_FORMAT_NUMBERED_LIST_ID,
        };
        let first = cx.debug_bounds(EDIT_PDF_FORMAT_FONT_ID).unwrap();
        let last = cx
            .debug_bounds(EDIT_PDF_FORMAT_NUMBERED_LIST_ID)
            .or_else(|| cx.debug_bounds(EDIT_PDF_FORMAT_ALIGNMENT_MENU_ID))
            .unwrap();
        let before = first.left() - bar.left();
        let after = bar.right() - last.right();
        assert!(
            (before - after).abs() <= gpui::px(1.),
            "centred: {before:?} before, {after:?} after"
        );
    }

    // Nothing is being edited: every control shows, and none acts. It
    // shows neutral values: no typeface (its placeholder), no size, no
    // colour.
    let idle = format_bar_layout(cx);
    assert_eq!(
        format_bar_values(cx, &workspace),
        (None, String::new(), None)
    );
    assert!(
        idle.iter().all(Option::is_some),
        "{FORMAT_BAR_CONTROLS:?} {idle:?}"
    );
    assert!(cx.debug_bounds(EDIT_PDF_FORMAT_ALIGNMENT_MENU_ID).is_none());
    assert!(format_bar_snapshot(cx, &workspace).is_none());
    click_selector(cx, EDIT_PDF_FORMAT_BOLD_ID);
    assert!(shown.lock().unwrap().iter().all(Vec::is_empty));

    // A selected paragraph is not being edited either.
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 2.001 + 0.3, 704.),
    );
    press_keys(cx, "left");
    let editing = format_bar_snapshot(cx, &workspace).expect("the bar shows the edited text");
    assert_eq!(editing.size, 12.);
    assert_eq!(format_bar_layout(cx), idle, "no control moves or changes");
    assert_eq!(
        cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).unwrap(),
        bar,
        "the bar keeps its place and height"
    );

    // Edit PDF off: the bar goes, with the edit ended.
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, false, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).is_none());
    assert!(format_bar_layout(cx).iter().all(Option::is_none));
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, true, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(format_bar_layout(cx), idle);
    assert!(format_bar_snapshot(cx, &workspace).is_none());
    // The last edited text's values go with the edit.
    assert_eq!(
        format_bar_values(cx, &workspace),
        (None, String::new(), None)
    );
}

/// A bar control acts as its Properties control does: Bold, Italic, the
/// size step, an alignment and a typeface each apply the same patch to the
/// paragraph (or the selection) as one undo step. The text stays edited,
/// typing continues after a click, and the bar and the panel agree.
#[gpui::test]
fn format_bar_controls_apply_the_properties_patches_one_undo_step_each(cx: &mut TestAppContext) {
    use butter_paper::edit_pdf_content_property_inspector::{
        EDIT_PDF_CONTENT_INSPECTOR_ITALIC_ID, EDIT_PDF_CONTENT_PROPERTY_INSPECTOR_ID,
    };
    use butter_paper::edit_pdf_format_bar::{
        EDIT_PDF_FORMAT_ALIGN_RIGHT_ID, EDIT_PDF_FORMAT_BOLD_ID, EDIT_PDF_FORMAT_FONT_ID,
        EDIT_PDF_FORMAT_ITALIC_ID, EDIT_PDF_FORMAT_SIZE_ID,
    };
    use butter_paper::pdf_text_blocks::TextBlockAlignment;
    let undo_key = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    let (layer, space) = three_line_paragraph();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let live =
        |shown: &Arc<Mutex<Vec<Vec<PageTextEdit>>>>| shown.lock().unwrap().last().cloned().unwrap();
    let snapshot = |cx: &mut gpui::VisualTestContext| {
        format_bar_snapshot(cx, &workspace).expect("the bar shows the edited text")
    };
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 2.001 + 0.3, 704.),
    );
    press_keys(cx, "left");
    let original = snapshot(cx);
    assert!(!original.bold && !original.italic && !original.selection);

    // Bold: the whole paragraph, as the shortcut and the checkbox do.
    click_selector(cx, EDIT_PDF_FORMAT_BOLD_ID);
    let (styled, total) = live_runs_style(&live(&shown), true);
    assert!(total > 0 && styled == total, "{:#?}", live(&shown));
    assert!(snapshot(cx).bold);
    // Typing goes on in the edit after the click.
    let before = workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx));
    press_keys(cx, "x");
    let after = workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx));
    assert_eq!(
        after.as_deref().map(|text| text.matches('x').count()),
        before.as_deref().map(|text| text.matches('x').count() + 1),
        "the click must leave the keyboard in the edit"
    );
    press_keys(cx, "backspace");

    // The panel and the bar agree, both ways.
    click_selector(cx, "document-workspace-rail-actions");
    assert!(
        cx.debug_bounds(EDIT_PDF_CONTENT_PROPERTY_INSPECTOR_ID)
            .is_some()
    );
    let panel = workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_content_property_inspector()
            .and_then(|inspector| inspector.read(cx).snapshot().cloned())
    });
    assert_eq!(panel, Some(snapshot(cx)));
    click_selector(cx, EDIT_PDF_CONTENT_INSPECTOR_ITALIC_ID);
    assert!(snapshot(cx).italic && snapshot(cx).bold);
    click_selector(cx, EDIT_PDF_FORMAT_ITALIC_ID);
    assert!(!snapshot(cx).italic);
    let panel = workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_content_property_inspector()
            .and_then(|inspector| inspector.read(cx).snapshot().cloned())
    });
    assert_eq!(panel, Some(snapshot(cx)));

    // The size steps by 1 pt: Up in the field, as its + button does.
    click_selector(cx, EDIT_PDF_FORMAT_SIZE_ID);
    press_keys(cx, "up");
    assert_eq!(snapshot(cx).size, 13.);
    let sizes = live(&shown)
        .iter()
        .flat_map(|edit| &edit.runs)
        .filter(|run| !run.text.trim().is_empty())
        .map(|run| run.style.font_size)
        .collect::<Vec<_>>();
    assert!(sizes.iter().all(|size| *size == 13.), "{sizes:?}");

    // An alignment applies to the paragraph.
    click_selector(cx, EDIT_PDF_FORMAT_ALIGN_RIGHT_ID);
    assert_eq!(snapshot(cx).alignment, TextBlockAlignment::Right);

    // A typeface picked from the searchable list. Bold text is already set
    // in Arimo, the bundled match for Helvetica.
    let bold_family = snapshot(cx).family;
    assert_eq!(bold_family.as_deref(), Some("Arimo"));
    click_selector(cx, EDIT_PDF_FORMAT_FONT_ID);
    cx.simulate_input("Tinos");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    press_keys(cx, "enter");
    assert_eq!(snapshot(cx).family.as_deref(), Some("Tinos"));
    let focused = workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx));
    press_keys(cx, "x");
    let typed = workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx));
    assert_ne!(
        focused, typed,
        "typing goes on in the edit after a typeface pick"
    );
    press_keys(cx, "backspace");

    // One Undo reverts one change, in turn: the typed and deleted letter,
    // typeface, alignment, size, Italic off, Italic on, Bold.
    press_keys(cx, undo_key);
    press_keys(cx, undo_key);
    assert_eq!(snapshot(cx).family.as_deref(), Some("Tinos"));
    press_keys(cx, undo_key);
    assert_eq!(snapshot(cx).family, bold_family);
    assert_eq!(snapshot(cx).alignment, TextBlockAlignment::Right);
    press_keys(cx, undo_key);
    assert_eq!(snapshot(cx).alignment, TextBlockAlignment::Left);
    assert_eq!(snapshot(cx).size, 13.);
    press_keys(cx, undo_key);
    assert_eq!(snapshot(cx).size, 12.);
    assert!(!snapshot(cx).italic);
    press_keys(cx, undo_key);
    assert!(snapshot(cx).italic);
    press_keys(cx, undo_key);
    assert!(!snapshot(cx).italic && snapshot(cx).bold);
    // The typed and deleted letter, then Bold.
    press_keys(cx, undo_key);
    press_keys(cx, undo_key);
    press_keys(cx, undo_key);
    assert_eq!(snapshot(cx), original);

    // With a selection a bar click applies to it alone and keeps it.
    press_keys(cx, "home shift-right shift-right shift-right");
    assert!(snapshot(cx).selection);
    click_selector(cx, EDIT_PDF_FORMAT_BOLD_ID);
    assert!(
        snapshot(cx).selection,
        "the selection stays after the click"
    );
    let edits = live(&shown);
    let first = edits
        .iter()
        .find(|edit| edit.text().starts_with("The"))
        .unwrap();
    let bold_text: String = first
        .runs
        .iter()
        .filter(|run| {
            run.style
                .face
                .as_ref()
                .is_some_and(|face| face.fallback.bold)
        })
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(bold_text, "The");
    press_keys(cx, "escape");
}

/// Escape in the bar returns the keyboard to the edited text; a number
/// typed but not committed is dropped.
#[gpui::test]
fn escape_in_the_format_bar_returns_to_the_edited_text(cx: &mut TestAppContext) {
    use butter_paper::edit_pdf_format_bar::EDIT_PDF_FORMAT_SIZE_ID;
    let (layer, space) = three_line_paragraph();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 2.001 + 0.3, 704.),
    );
    press_keys(cx, "left");
    click_selector(cx, EDIT_PDF_FORMAT_SIZE_ID);
    press_keys(cx, "secondary-a 3 0");
    press_keys(cx, "escape");
    let snapshot = format_bar_snapshot(cx, &workspace).expect("still editing");
    assert_eq!(snapshot.size, 12., "Escape drops the typed size");
    let before = workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx));
    press_keys(cx, "x");
    let after = workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx));
    assert_ne!(before, after, "typing goes to the edited text");
    assert!(after.unwrap().contains('x'));
}

/// A narrow window: the bar merges the alignment buttons into one menu
/// button and every control stays inside the window, down to the narrowest
/// viewer column (side panels give way before the toolbar gets narrower).
#[gpui::test]
fn the_format_bar_stays_inside_a_narrow_window(cx: &mut TestAppContext) {
    use butter_paper::edit_pdf_format_bar::{
        EDIT_PDF_FORMAT_ALIGN_LEFT_ID, EDIT_PDF_FORMAT_ALIGNMENT_MENU_ID, EDIT_PDF_FORMAT_BAR_ID,
        EDIT_PDF_FORMAT_BOLD_ID, EDIT_PDF_FORMAT_BULLETED_LIST_ID, EDIT_PDF_FORMAT_COLOR_ID,
        EDIT_PDF_FORMAT_FONT_ID, EDIT_PDF_FORMAT_ITALIC_ID, EDIT_PDF_FORMAT_NUMBERED_LIST_ID,
        EDIT_PDF_FORMAT_SIZE_ID,
    };
    let (layer, space) = three_line_paragraph();
    let (_workspace, _, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    // The left rail and the two-column tool rail beside the toolbar.
    let narrowest =
        (48. + 88. + butter_paper::viewer_toolbar_strip::VIEWER_TOOLBAR_NARROWEST_REMS * 16.)
            .ceil();
    for width in [1400., 900., 640., narrowest] {
        cx.simulate_resize(gpui::size(px(width), px(700.)));
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
        let bar = cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).unwrap();
        assert!(bar.right() <= px(width), "{width}: {bar:?}");
        let menu = cx.debug_bounds(EDIT_PDF_FORMAT_ALIGNMENT_MENU_ID);
        let buttons = cx.debug_bounds(EDIT_PDF_FORMAT_ALIGN_LEFT_ID);
        assert!(
            menu.is_some() != buttons.is_some(),
            "{width}: one alignment form"
        );
        // The list buttons show, or (narrowest) join the alignment menu.
        let lists = cx.debug_bounds(EDIT_PDF_FORMAT_BULLETED_LIST_ID);
        assert!(
            lists.is_some() || menu.is_some(),
            "{width}: no list control"
        );
        for id in [
            EDIT_PDF_FORMAT_FONT_ID,
            EDIT_PDF_FORMAT_SIZE_ID,
            EDIT_PDF_FORMAT_BOLD_ID,
            EDIT_PDF_FORMAT_ITALIC_ID,
            EDIT_PDF_FORMAT_COLOR_ID,
        ]
        .into_iter()
        .chain(menu.map(|_| EDIT_PDF_FORMAT_ALIGNMENT_MENU_ID))
        .chain(buttons.map(|_| EDIT_PDF_FORMAT_ALIGN_LEFT_ID))
        .chain(lists.map(|_| EDIT_PDF_FORMAT_BULLETED_LIST_ID))
        .chain(lists.map(|_| EDIT_PDF_FORMAT_NUMBERED_LIST_ID))
        {
            let control = cx
                .debug_bounds(id)
                .unwrap_or_else(|| panic!("{width}: {id} is not drawn"));
            assert!(
                control.left() >= bar.left() && control.right() <= bar.right(),
                "{width}: {id} {control:?} outside {bar:?}"
            );
        }
        if width >= 1400. {
            assert!(buttons.is_some(), "a wide bar shows the four alignments");
        }
    }
}

/// The format bar showing or going moves the viewport's top edge, but not
/// the page content on screen: the page point under the pointer stays
/// under it, at a manual zoom and at Fit Width.
#[gpui::test]
fn the_format_bar_does_not_move_the_page_content(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::ViewerFitPreset;
    use butter_paper::edit_pdf_format_bar::EDIT_PDF_FORMAT_BAR_ID;
    let (layer, space) = three_line_paragraph();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let settle = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
    };
    let set_edit_pdf = |cx: &mut gpui::VisualTestContext, on: bool| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_content_edit_mode(document_id, on, cx);
        });
    };
    for fit_width in [false, true] {
        if fit_width {
            workspace.update(cx, |workspace, cx| {
                workspace.set_fit_preset(document_id, ViewerFitPreset::Width, cx);
            });
        } else {
            workspace.update(cx, |workspace, cx| {
                workspace.set_view_configuration(document_id, PageViewMode::Continuous, 200., cx);
            });
        }
        settle(cx);
        // Scrolled into the page, so there is content above the view.
        workspace.update(cx, |workspace, cx| {
            workspace.set_viewport_scroll(document_id, 0., 300., cx);
        });
        settle(cx);
        assert!(cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).is_some());
        let shown = cx.debug_bounds(layer_id).unwrap();
        set_edit_pdf(cx, false);
        settle(cx);
        assert!(cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).is_none());
        let hidden = cx.debug_bounds(layer_id).unwrap();
        assert!(
            (hidden.top() - shown.top()).abs() < px(0.5)
                && (hidden.left() - shown.left()).abs() < px(0.5),
            "fit width {fit_width}: the bar going moved the page from {shown:?} to {hidden:?}"
        );
        set_edit_pdf(cx, true);
        settle(cx);
        let again = cx.debug_bounds(layer_id).unwrap();
        assert!(
            (again.top() - shown.top()).abs() < px(0.5),
            "fit width {fit_width}: the bar showing moved the page from {shown:?} to {again:?}"
        );
    }
}

/// In Split View one format bar spans both panes, and its showing or going
/// leaves the page content of each pane where it is on screen.
#[gpui::test]
fn the_format_bar_spans_split_view_and_moves_neither_pane(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::{
        DOCUMENT_VIEWPORT_ID, SPLIT_OTHER_VIEWPORT_ID, SPLIT_PANE_LEFT_ID, SPLIT_PANE_RIGHT_ID,
        document_viewer_page_id,
    };
    use butter_paper::edit_pdf_format_bar::EDIT_PDF_FORMAT_BAR_ID;
    let (layer, space) = three_line_paragraph();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    // Each pane lays out at its painted size, as the app's frames do.
    let settle = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..4 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            for (id, other) in [
                (DOCUMENT_VIEWPORT_ID, false),
                (SPLIT_OTHER_VIEWPORT_ID, true),
            ] {
                let Some(viewport) = cx.debug_bounds(id) else {
                    continue;
                };
                let (width, height) = (
                    f32::from(viewport.size.width),
                    f32::from(viewport.size.height),
                );
                workspace.update(cx, |workspace, cx| {
                    let _ = if other {
                        workspace.refresh_other_pane(document_id, width, height, 1., cx)
                    } else {
                        workspace.refresh_viewport_async(document_id, width, height, 1., cx)
                    };
                });
            }
            cx.run_until_parked();
        }
    };
    let set_edit_pdf = |cx: &mut gpui::VisualTestContext, on: bool| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_content_edit_mode(document_id, on, cx);
        });
        settle(cx);
    };
    // Zoomed in, so each pane has page content above and below its view.
    workspace.update(cx, |workspace, cx| {
        workspace.set_view_configuration(document_id, PageViewMode::Continuous, 200., cx);
    });
    settle(cx);
    workspace.update(cx, |workspace, cx| {
        workspace.set_viewport_scroll(document_id, 0., 300., cx);
        assert!(workspace.toggle_split_view(document_id, cx));
    });
    settle(cx);
    let left = cx
        .debug_bounds(SPLIT_PANE_LEFT_ID)
        .expect("Split View is on");
    let right = cx.debug_bounds(SPLIT_PANE_RIGHT_ID).unwrap();
    let bar = cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).unwrap();
    assert!(
        bar.left() <= left.left() && bar.right() >= right.right() && bar.bottom() <= left.top(),
        "one bar above both panes: {bar:?} {left:?} {right:?}"
    );
    let active_id: &'static str =
        Box::leak(document_viewer_page_id(document_id, 0).into_boxed_str());
    let other_id: &'static str =
        Box::leak(format!("other-{}", document_viewer_page_id(document_id, 0)).into_boxed_str());
    let pages = |cx: &mut gpui::VisualTestContext| {
        (
            cx.debug_bounds(active_id).expect("the active pane paints"),
            cx.debug_bounds(other_id).expect("the other pane paints"),
        )
    };
    let shown = pages(cx);
    set_edit_pdf(cx, false);
    assert!(cx.debug_bounds(EDIT_PDF_FORMAT_BAR_ID).is_none());
    let hidden = pages(cx);
    set_edit_pdf(cx, true);
    let again = pages(cx);
    for (name, shown, hidden, again) in [
        ("active", shown.0, hidden.0, again.0),
        ("other", shown.1, hidden.1, again.1),
    ] {
        assert!(
            (hidden.top() - shown.top()).abs() < px(0.5)
                && (hidden.left() - shown.left()).abs() < px(0.5),
            "{name} pane: the bar going moved the page from {shown:?} to {hidden:?}"
        );
        assert!(
            (again.top() - shown.top()).abs() < px(0.5),
            "{name} pane: the bar showing moved the page from {shown:?} to {again:?}"
        );
    }
}

/// The bar's Text colour commits as the Properties colour does: the same
/// fill patch to the paragraph, one undo step, and the panel agrees.
#[gpui::test]
fn the_format_bar_text_colour_applies_the_properties_fill(cx: &mut TestAppContext) {
    let undo_key = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    let (layer, space) = three_line_paragraph();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 2.001 + 0.3, 704.),
    );
    press_keys(cx, "left");
    let snapshot = |cx: &mut gpui::VisualTestContext| {
        format_bar_snapshot(cx, &workspace).expect("the bar shows the edited text")
    };
    let original = snapshot(cx);
    // A colour committed in the bar's picker, as a pick in its palette does.
    let picker = workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_format_bar()
            .unwrap()
            .read(cx)
            .controls()
            .read(cx)
            .color_picker()
    });
    let red = gpui::Hsla::from(gpui::Rgba {
        r: 1.,
        g: 0.,
        b: 0.,
        a: 1.,
    });
    cx.update(|window, cx| {
        picker.update(cx, |picker, cx| {
            picker.set_value(red, window, cx);
            cx.emit(gpui_component::color_picker::ColorPickerEvent::Change(
                Some(red),
            ));
        });
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let fill = snapshot(cx).fill;
    assert!(
        (fill[0] - 1.).abs() < 1e-3 && fill[1].abs() < 1e-3 && fill[2].abs() < 1e-3,
        "{fill:?}"
    );
    let edits = shown.lock().unwrap().last().cloned().unwrap();
    let runs = edits
        .iter()
        .flat_map(|edit| &edit.runs)
        .filter(|run| !run.text.trim().is_empty())
        .collect::<Vec<_>>();
    assert!(!runs.is_empty());
    assert!(
        runs.iter().all(|run| run
            .style
            .fill
            .is_some_and(|fill| (fill[0] - 1.).abs() < 1e-3 && fill[1].abs() < 1e-3)),
        "the whole paragraph turns red: {runs:#?}"
    );
    // The panel shows the same colour.
    click_selector(cx, "document-workspace-rail-actions");
    let panel = workspace.read_with(cx, |workspace, cx| {
        workspace
            .edit_pdf_content_property_inspector()
            .and_then(|inspector| inspector.read(cx).snapshot().cloned())
    });
    assert_eq!(panel, Some(snapshot(cx)));
    // One undo step.
    press_keys(cx, undo_key);
    assert_eq!(snapshot(cx), original);
}

/// A numbered list with a lettered item nested under its first item, in
/// 12 pt Helvetica: numbers at 72, letters at 90, each text a tab on.
const NESTED_LIST: &[u8] = b"BT /F1 12 Tf 72 700 Td (1.) Tj 18 0 Td (First item) Tj ET \
    BT /F1 12 Tf 90 684 Td (a.) Tj 18 0 Td (Sub item) Tj ET \
    BT /F1 12 Tf 72 668 Td (2.) Tj 18 0 Td (Second item) Tj ET \
    BT /F1 12 Tf 72 652 Td (3.) Tj 18 0 Td (Third item) Tj ET \
    BT /F1 12 Tf 72 600 Td (1. The other samples passed.) Tj ET";

fn list_page() -> (PageTextLayer, PageCoordinateSpace) {
    let (_, space) = three_line_paragraph();
    (text_page(NESTED_LIST, lopdf::Dictionary::new()), space)
}

/// In a list item Enter starts the next item and an empty item's Enter
/// ends the list; Tab and Shift+Tab move an item between the levels the
/// list shows; Backspace at an item's text removes its marker, then joins;
/// the bar's list buttons show the caret's list and turn or remove its
/// markers. Numbers follow each change, and each is one undo step.
#[gpui::test]
fn list_items_edit_as_in_a_word_processor(cx: &mut TestAppContext) {
    use butter_paper::edit_pdf_format_bar::{
        EDIT_PDF_FORMAT_BULLETED_LIST_ID, EDIT_PDF_FORMAT_NUMBERED_LIST_ID,
    };
    use butter_paper::page_text_editor::ListKind;
    let undo_key = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    let (layer, space) = list_page();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let text = |cx: &mut gpui::VisualTestContext| {
        workspace
            .read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
            .expect("text is being edited")
    };
    let list = |cx: &mut gpui::VisualTestContext| {
        format_bar_snapshot(cx, &workspace)
            .expect("the bar shows the edited text")
            .list
    };
    click_page_point(cx, document_id, space, Rotation::Degrees0, (100., 672.));
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n3. Third item"
    );
    assert_eq!(list(cx), Some(ListKind::Numbered));

    // Enter at the end of an item: the next number, later ones count on.
    press_keys(cx, "end enter");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n3. \n4. Third item"
    );
    let live = shown.lock().unwrap().last().cloned().unwrap();
    assert!(
        live.iter().any(|edit| edit.layout.hard_break),
        "the items stay apart when saved"
    );
    // Enter in the empty item ends the list there.
    press_keys(cx, "enter");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n\n3. Third item"
    );
    assert_eq!(list(cx), None);
    press_keys(cx, undo_key);
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n3. \n4. Third item"
    );

    // Tab: the empty item joins the letters, as its own sub-list under 2.
    press_keys(cx, "tab");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\na. \n3. Third item"
    );
    // No deeper level: Tab does nothing.
    press_keys(cx, "tab");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\na. \n3. Third item"
    );
    press_keys(cx, "shift-tab");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n3. \n4. Third item"
    );

    // The bar: Bulleted list turns the level's numbers into bullets.
    click_selector(cx, EDIT_PDF_FORMAT_BULLETED_LIST_ID);
    assert_eq!(
        text(cx),
        "\u{2022} First item\na. Sub item\n\u{2022} Second item\n\u{2022} \n\u{2022} Third item"
    );
    assert_eq!(list(cx), Some(ListKind::Bulleted));
    // Pressed again, it removes the caret's bullet.
    click_selector(cx, EDIT_PDF_FORMAT_BULLETED_LIST_ID);
    assert_eq!(list(cx), None);
    // Numbered list makes the line an item again, numbered in turn.
    click_selector(cx, EDIT_PDF_FORMAT_NUMBERED_LIST_ID);
    assert_eq!(list(cx), Some(ListKind::Numbered));
    // One undo step each.
    press_keys(cx, undo_key);
    assert_eq!(list(cx), None);
    press_keys(cx, undo_key);
    press_keys(cx, undo_key);
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n3. \n4. Third item"
    );

    // Backspace after the empty item's marker removes it; numbers follow.
    press_keys(cx, "backspace");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n\n3. Third item"
    );
    // A second Backspace joins the line to the item before.
    press_keys(cx, "backspace");
    assert_eq!(
        text(cx),
        "1. First item\na. Sub item\n2. Second item\n3. Third item"
    );
    press_keys(cx, "escape");
}

/// A "1." that starts a sentence is not a list: Enter in it starts a plain
/// line, and the list buttons show nothing pressed.
#[gpui::test]
fn a_sentence_starting_with_a_number_is_not_a_list(cx: &mut TestAppContext) {
    let (layer, space) = list_page();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    click_page_point(cx, document_id, space, Rotation::Degrees0, (150., 604.));
    let snapshot = format_bar_snapshot(cx, &workspace).expect("the bar shows the edited text");
    assert_eq!(snapshot.list, None);
    press_keys(cx, "end enter");
    let text = workspace
        .read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
        .unwrap();
    assert_eq!(text, "1. The other samples passed.\n");
    press_keys(cx, "escape");
}

/// The text of each line of `block` in `layer`.
fn block_texts(
    layer: &PageTextLayer,
    block: &butter_paper::pdf_text_blocks::PageTextBlock,
) -> Vec<String> {
    block
        .lines
        .iter()
        .map(|anchor| layer.line(anchor).unwrap().text.trim().to_owned())
        .collect()
}

/// `document` with `edits` saved, read again.
fn saved(document: &Document, edits: &[PageTextEdit]) -> PageTextLayer {
    let mut edited = document.clone();
    butter_paper::pdf_text_edit::apply_text_edits(&mut edited, edits, &TextEditLimits::default())
        .unwrap();
    let mut bytes = Vec::new();
    edited.save_to(&mut bytes).unwrap();
    let reopened = Document::load_mem(&bytes).unwrap();
    extract_page_text(&reopened, 0, &TextEditLimits::default()).unwrap()
}

/// Lists edited and made with the bar are found again as the same lists
/// once saved: their markers are text, their indents where it starts.
#[test]
fn edited_and_new_lists_are_lists_again_when_saved_and_reopened() {
    use butter_paper::page_text_editor::{ListKind, PageTextEditState};
    use butter_paper::pdf_text_blocks::{ListMarker, paragraph_blocks};
    use butter_paper::pdf_text_reflow::Paragraph;
    let document = text_document(NESTED_LIST, lopdf::Dictionary::new());
    let layer = Arc::new(extract_page_text(&document, 0, &TextEditLimits::default()).unwrap());
    let blocks = paragraph_blocks(&layer);
    let list = blocks.iter().find(|block| block.list.is_some()).unwrap();
    // The sentence below stays plain.
    assert_eq!(
        blocks.iter().filter(|block| block.list.is_some()).count(),
        1
    );

    // A new item after item 2, and the sub-item moved to the top level.
    let paragraph = Paragraph::new(layer.clone(), list).unwrap();
    let mut state = PageTextEditState::new(paragraph, &[], &[], &[], 0).unwrap();
    let end = state.text().find("\n3.").unwrap();
    state.move_to(end, false);
    assert!(state.insert_newline());
    assert!(state.insert("New item"));
    let sub = state.text().find("Sub").unwrap();
    state.move_to(sub, false);
    assert!(state.change_level(false));
    assert_eq!(
        state.text(),
        "1. First item\n2. Sub item\n3. Second item\n4. New item\n5. Third item"
    );
    let reopened = saved(&document, &state.edits());
    let blocks = paragraph_blocks(&reopened);
    let found = blocks
        .iter()
        .find(|block| block.list.is_some())
        .expect("still a list");
    assert_eq!(found.list.unwrap().marker, ListMarker::decimal('.'));
    assert_eq!(
        block_texts(&reopened, found),
        [
            "1. First item",
            "2. Sub item",
            "3. Second item",
            "4. New item",
            "5. Third item"
        ]
    );

    // A plain paragraph made a bulleted list with the bar: one bullet set
    // off by a tab, found again.
    let plain = blocks_of_text(&layer, "1. The other");
    let paragraph = Paragraph::new(layer.clone(), &plain).unwrap();
    let mut state = PageTextEditState::new(paragraph, &[], &[], &[], 0).unwrap();
    assert!(state.toggle_list(ListKind::Bulleted, None));
    assert_eq!(state.text(), "\u{2022} 1. The other samples passed.");
    let reopened = saved(&document, &state.edits());
    let bullet = blocks_of_text(&reopened, "\u{2022}");
    assert_eq!(
        bullet.list.map(|list| list.marker),
        Some(ListMarker::Bullet('\u{2022}'))
    );
}

/// A numbered list in 12 pt Helvetica with items 18 pt apart and item 3
/// wrapped 14 pt below its first line: numbers at 72, text at 90.
const SPACED_LIST: &[u8] = b"BT /F1 12 Tf 72 700 Td (1.) Tj 18 0 Td (First item) Tj ET \
    BT /F1 12 Tf 72 682 Td (2.) Tj 18 0 Td (Second item) Tj ET \
    BT /F1 12 Tf 72 664 Td (3.) Tj 18 0 Td (Test the circuit with an approved voltage indicator) Tj ET \
    BT /F1 12 Tf 90 650 Td (then prove it on a live source.) Tj ET \
    BT /F1 12 Tf 72 632 Td (4.) Tj 18 0 Td (Fourth item) Tj ET \
    BT /F1 12 Tf 72 614 Td (5.) Tj 18 0 Td (Fifth item) Tj ET";

/// Each wrapped line's text and its baseline's height on the page.
fn list_lines(state: &butter_paper::page_text_editor::PageTextEditState) -> Vec<(String, f64)> {
    let text = state.text().chars().collect::<Vec<_>>();
    state
        .wrapped()
        .iter()
        .map(|line| {
            (
                text[line.range.clone()].iter().collect::<String>(),
                line.line.origin().1,
            )
        })
        .collect()
}

/// The gaps between `lines`' baselines, each with whether the lower line
/// starts an item (its text starts with a number).
fn list_gaps(lines: &[(String, f64)]) -> Vec<(bool, f64)> {
    lines
        .windows(2)
        .map(|pair| {
            (
                pair[1].0.starts_with(|c: char| c.is_ascii_digit()),
                pair[0].1 - pair[1].1,
            )
        })
        .collect()
}

/// `state`'s paragraph opened again from its edits, as the workspace
/// opens a paragraph that was edited before.
fn reopened_state(
    layer: &Arc<PageTextLayer>,
    block: &butter_paper::pdf_text_blocks::PageTextBlock,
    state: &butter_paper::page_text_editor::PageTextEditState,
) -> butter_paper::page_text_editor::PageTextEditState {
    use butter_paper::page_text_editor::PageTextEditState;
    use butter_paper::pdf_text_reflow::Paragraph;
    let edits = state.edits();
    let paragraph = Paragraph::new(layer.clone(), block).unwrap();
    let edit_of = |anchor| edits.iter().find(|edit| edit.anchor == anchor);
    let current = paragraph
        .lines()
        .iter()
        .map(|line| {
            edit_of(line.anchor).map_or_else(|| line.original_runs(), |edit| edit.runs.clone())
        })
        .collect::<Vec<_>>();
    let breaks = paragraph
        .lines()
        .iter()
        .map(|line| edit_of(line.anchor).map(|edit| edit.layout.hard_break))
        .collect::<Vec<_>>();
    let added = edit_of(paragraph.lines().last().unwrap().anchor)
        .map(|edit| edit.layout.extra_lines.clone())
        .unwrap_or_default();
    PageTextEditState::new(paragraph, &current, &breaks, &added, 0).unwrap()
}

/// Enter and Backspace in a list lay out every line below the edit at the
/// list's own pitches, as a word processor does: the same gap between
/// items, and the original gap between an item's wrapped lines. Opened
/// again, the edited list reads in the same order.
#[test]
fn list_edits_keep_the_lists_item_and_wrap_spacing() {
    use butter_paper::page_text_editor::PageTextEditState;
    use butter_paper::pdf_text_reflow::Paragraph;
    let layer = Arc::new(text_page(SPACED_LIST, lopdf::Dictionary::new()));
    let block = blocks_of_text(&layer, "1.");
    assert!(block.list.is_some(), "the lines are a list");
    assert_eq!(block.lines.len(), 6, "{:?}", block_texts(&layer, &block));
    let open = || {
        PageTextEditState::new(
            Paragraph::new(layer.clone(), &block).unwrap(),
            &[],
            &[],
            &[],
            0,
        )
        .unwrap()
    };
    let even = |lines: &[(String, f64)]| {
        for (item, gap) in list_gaps(lines) {
            let expected = if item { 18. } else { 14. };
            assert!(
                (gap - expected).abs() < 0.01,
                "a gap of {gap} where {expected} was expected: {lines:#?}"
            );
        }
    };
    even(&list_lines(&open()));

    // Enter after item 2: a new item 3; item 4 keeps its wrapped line.
    let mut state = open();
    let end = state.text().find("\n3.").unwrap();
    state.move_to(end, false);
    assert!(state.insert_newline());
    assert!(state.insert("Check the earth bond"));
    let lines = list_lines(&state);
    assert_eq!(
        lines
            .iter()
            .map(|(text, _)| text.trim())
            .collect::<Vec<_>>(),
        [
            "1. First item",
            "2. Second item",
            "3. Check the earth bond",
            "4. Test the circuit with an approved voltage indicator",
            "then prove it on a live source.",
            "5. Fourth item",
            "6. Fifth item"
        ]
    );
    even(&lines);
    assert!((lines[0].1 - 700.).abs() < 0.01, "{lines:#?}");
    let reopened = reopened_state(&layer, &block, &state);
    assert_eq!(reopened.text(), state.text());
    even(&list_lines(&reopened));

    // An empty item's caret waits at the items' text edge.
    let mut state = open();
    let end = state.text().find("\n3.").unwrap();
    state.move_to(end, false);
    assert!(state.insert_newline());
    let caret = state.caret_segment().unwrap();
    assert!((caret[0].0 - 90.).abs() < 0.5, "{caret:?}");

    // Backspace at item 2's text removes its number, then joins it to
    // item 1; the items below move up at the list's pitches.
    let mut state = open();
    let start = state.text().find("Second").unwrap();
    state.move_to(start, false);
    assert!(state.backspace());
    assert!(state.backspace());
    let lines = list_lines(&state);
    assert_eq!(
        lines
            .iter()
            .map(|(text, _)| text.trim())
            .collect::<Vec<_>>(),
        [
            "1. First itemSecond item",
            "2. Test the circuit with an approved voltage indicator",
            "then prove it on a live source.",
            "3. Fourth item",
            "4. Fifth item"
        ]
    );
    even(&lines);
    let reopened = reopened_state(&layer, &block, &state);
    assert_eq!(reopened.text(), state.text());
    even(&list_lines(&reopened));
}

/// The block whose first line starts with `start`.
fn blocks_of_text(
    layer: &PageTextLayer,
    start: &str,
) -> butter_paper::pdf_text_blocks::PageTextBlock {
    butter_paper::pdf_text_blocks::paragraph_blocks(layer)
        .into_iter()
        .find(|block| {
            layer
                .line(&block.lines[0])
                .is_some_and(|line| line.text.trim_start().starts_with(start))
        })
        .unwrap_or_else(|| panic!("no block starts with {start}"))
}

/// The toolbar's Undo and Redo act on the open paragraph's typing, as
/// Ctrl+Z does there: the edit stays open, and no document step is needed
/// first.
#[gpui::test]
fn toolbar_undo_and_redo_act_on_typing_in_the_open_paragraph(cx: &mut TestAppContext) {
    use butter_paper::viewer_toolbar_strip::{VIEWER_REDO_ID, VIEWER_UNDO_ID};
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, _shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let history = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        workspace.read_with(cx, |workspace, cx| {
            workspace.viewer_toolbar().read(cx).history()
        })
    };
    let text = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
    };
    // Just after "The".
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 1.723 + 0.3, 704.),
    );
    assert!(!history(cx).can_undo, "nothing typed yet");
    cx.simulate_keystrokes("space v e r y");
    let typed = text(cx).expect("the paragraph is open");
    assert!(typed.starts_with("The very"), "{typed}");
    assert!(history(cx).can_undo, "the typing enables Undo");

    let undo = cx.debug_bounds(VIEWER_UNDO_ID).unwrap();
    while history(cx).can_undo {
        cx.simulate_click(undo.center(), Modifiers::default());
    }
    assert_eq!(
        text(cx).as_deref(),
        Some("The quick brown fox"),
        "Undo reverts the typing and the paragraph stays open"
    );
    assert!(history(cx).can_redo);

    cx.update(|window, cx| window.draw(cx).clear(cx));
    let redo = cx.debug_bounds(VIEWER_REDO_ID).unwrap();
    while history(cx).can_redo {
        cx.simulate_click(redo.center(), Modifiers::default());
    }
    assert_eq!(text(cx), Some(typed), "Redo puts the typing back");
    // Nothing was committed: the document has no edit yet.
    assert!(workspace.read_with(cx, |workspace, cx| {
        workspace
            .annotation_snapshot(document_id, cx)
            .unwrap()
            .page_text_edits
            .is_empty()
    }));
}

/// Typing in the open paragraph undoes a word at a time, with the space
/// after it, as a word processor does; an arrow key starts a new step, and
/// a run of Backspace presses is one step. Toolbar Undo and Redo use them.
#[gpui::test]
fn undo_in_the_open_paragraph_takes_back_a_word_or_a_run_at_a_time(cx: &mut TestAppContext) {
    use butter_paper::viewer_toolbar_strip::{VIEWER_REDO_ID, VIEWER_UNDO_ID};
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, _shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let text = |cx: &mut gpui::VisualTestContext| {
        workspace
            .read_with(cx, |workspace, cx| workspace.page_text_editing_text(cx))
            .expect("the paragraph is open")
    };
    let click = |cx: &mut gpui::VisualTestContext, id: &'static str| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds(id).unwrap();
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.run_until_parked();
    };
    // Just after "The".
    click_page_point(
        cx,
        document_id,
        space,
        Rotation::Degrees0,
        (72. + 12. * 1.723 + 0.3, 704.),
    );
    cx.simulate_keystrokes("space o n e space t w o");
    assert_eq!(text(cx), "The one two quick brown fox");
    // The steps are " " (after the word "The"), "one " and "two".
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(
        text(cx),
        "The one  quick brown fox",
        "Undo takes back \"two\""
    );
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(text(cx), "The  quick brown fox", "then \"one \"");
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(text(cx), "The quick brown fox");
    for _ in 0..3 {
        click(cx, VIEWER_REDO_ID);
    }
    assert_eq!(text(cx), "The one two quick brown fox");

    // An arrow key between two runs of typing makes two steps.
    cx.simulate_keystrokes("a b left right c d");
    assert_eq!(text(cx), "The one twoabcd quick brown fox");
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(text(cx), "The one twoab quick brown fox");
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(text(cx), "The one two quick brown fox");

    // A run of Backspace presses is one step for each word.
    cx.simulate_keystrokes("backspace backspace backspace backspace backspace");
    assert_eq!(text(cx), "The on quick brown fox");
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(
        text(cx),
        "The one  quick brown fox",
        "the space starts a step"
    );
    click(cx, VIEWER_UNDO_ID);
    assert_eq!(text(cx), "The one two quick brown fox");
}

/// Edit PDF: blank space inside a paragraph's box (right of a short line)
/// shows the I-beam and edits at that line's end, open or not; only the
/// band just outside the box shows the move cursor.
#[gpui::test]
fn blank_space_in_a_paragraphs_box_edits_at_the_nearest_lines_end(cx: &mut TestAppContext) {
    // A long first line, then two short ones, 14 points apart.
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox jumps over) Tj 0 -14 Td (the lazy) Tj 0 -14 Td (dog today.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    let cursor_at = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor())
    };
    let lines = |shown: &Arc<Mutex<Vec<Vec<PageTextEdit>>>>| {
        shown
            .lock()
            .unwrap()
            .last()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(PageTextEdit::text)
            .collect::<Vec<_>>()
    };
    // Right of the middle line ("the lazy" ends near x = 113) and of the
    // last ("dog today." ends near x = 128); the first line ends near 240.
    let (middle_blank, scale) = plain_page_point(cx, document_id, (180., 689.));
    let (last_blank, _) = plain_page_point(cx, document_id, (180., 675.));
    // The band just outside the box's left edge.
    let (band, _) = plain_page_point(cx, document_id, (72. - 6.5 / f64::from(scale), 689.));
    let ibeam = gpui::CursorStyle::IBeam;
    let move_cursor = butter_paper::canvas_cursors::move_cursor(false);

    // Not yet open.
    assert_eq!(cursor_at(cx, middle_blank), ibeam, "right of a middle line");
    assert_eq!(cursor_at(cx, last_blank), ibeam, "right of the last line");
    assert_eq!(
        cursor_at(cx, band),
        move_cursor,
        "the edge band still moves"
    );

    // A click right of the last line opens the paragraph with the caret at
    // its end.
    cursor_at(cx, last_blank);
    cx.simulate_click(last_blank, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("X");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        lines(&shown).contains(&"dog today.X".to_owned()),
        "{:?}",
        lines(&shown)
    );

    // Open now: the blank space and the band keep their cursors.
    assert_eq!(cursor_at(cx, middle_blank), ibeam, "open, right of a line");
    assert_eq!(cursor_at(cx, band), move_cursor, "open, the edge band");

    // A click right of the middle line puts the caret at that line's end.
    cx.simulate_click(middle_blank, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("Y");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        lines(&shown).contains(&"the lazyY".to_owned()),
        "{:?}",
        lines(&shown)
    );

    // A double-click there selects the word before the line's end.
    cursor_at(cx, middle_blank);
    double_click(cx, middle_blank);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("Z");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        lines(&shown).contains(&"the Z".to_owned()),
        "{:?}",
        lines(&shown)
    );

    // A drag from the blank space selects text, as from the text: from
    // the middle line's end back into "the".
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let (into_the, _) = plain_page_point(cx, document_id, (72. + 12. * 0.834 + 0.5, 689.));
    cursor_at(cx, middle_blank);
    cx.simulate_mouse_down(middle_blank, gpui::MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        into_the,
        Some(gpui::MouseButton::Left),
        Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_up(into_the, gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("W");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        lines(&shown).contains(&"thW".to_owned()),
        "{:?}",
        lines(&shown)
    );
    drop(workspace);
}

/// With the Select tool (Edit PDF off), blank space inside a paragraph's
/// frame, as right of a short line, shows the I-beam and a drag from there
/// selects text from that line's end; empty page outside every frame still
/// starts a selection box.
#[gpui::test]
fn select_tool_selects_text_from_blank_space_beside_a_short_line(cx: &mut TestAppContext) {
    // A long first line, then two short ones, 14 points apart.
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox jumps over) Tj 0 -14 Td (the lazy) Tj 0 -14 Td (dog today.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, false, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_tool(document_id, cx)),
        Some(AnnotationTool::Select)
    );
    let cursor_at = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        workspace.read_with(cx, |workspace, _| workspace.viewport_cursor())
    };
    // Right of "the lazy" (ends near x = 113) and of "dog today." (near
    // 128), under the first line (ends near 240); and empty page.
    let (middle_blank, _) = plain_page_point(cx, document_id, (180., 689.));
    let (last_blank, _) = plain_page_point(cx, document_id, (180., 675.));
    let (past_frame, _) = plain_page_point(cx, document_id, (300., 689.));
    let (empty, _) = plain_page_point(cx, document_id, (400., 400.));
    assert_eq!(cursor_at(cx, middle_blank), gpui::CursorStyle::IBeam);
    assert_eq!(cursor_at(cx, last_blank), gpui::CursorStyle::IBeam);
    assert_ne!(
        cursor_at(cx, past_frame),
        gpui::CursorStyle::IBeam,
        "outside the paragraph's frame is not text"
    );
    assert_ne!(cursor_at(cx, empty), gpui::CursorStyle::IBeam);

    // Empty page outside every frame starts a selection box.
    let box_armed = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .active_selection_marquee(document_id, cx)
                .is_some()
        })
    };
    cx.simulate_mouse_down(empty, gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(box_armed(cx), "a press on empty page starts a box");
    cx.simulate_mouse_up(empty, gpui::MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!box_armed(cx));

    // A drag from right of "the lazy" back into "the" selects from the
    // line's end.
    let (into_the, _) = plain_page_point(cx, document_id, (72. + 12. * 0.834 + 0.5, 689.));
    cursor_at(cx, middle_blank);
    cx.simulate_mouse_down(middle_blank, gpui::MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        into_the,
        Some(gpui::MouseButton::Left),
        Modifiers::default(),
    );
    cx.simulate_mouse_up(into_the, gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace
            .read_with(cx, |workspace, cx| workspace
                .selected_page_text(document_id, cx))
            .as_deref(),
        Some("e lazy")
    );
    assert!(!box_armed(cx), "the drag selects text, not a box");
}

/// A PDF whose pages each have their own text, as [`text_page`] reads it.
struct PagesTextResource {
    layers: Vec<PageTextLayer>,
    released: AtomicBool,
}

impl NativeDocumentResource for PagesTextResource {
    fn worker_pid(&self) -> Option<u32> {
        Some(4301)
    }

    fn render_page(&self, page_index: u32, width: u32) -> Result<RasterSurface, String> {
        Ok(raster(width, page_index + 2))
    }

    fn render_thumbnail(
        &self,
        page_index: u32,
        width: u32,
        _paper: butter_paper::paper_appearance::PaperAppearance,
    ) -> Result<RasterSurface, String> {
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
        self.layers
            .get(page_index as usize)
            .cloned()
            .ok_or_else(|| "no such page".to_owned())
    }

    fn close(&self) -> Result<(), String> {
        self.released.store(true, Ordering::Release);
        Ok(())
    }

    fn is_released(&self) -> bool {
        self.released.load(Ordering::Acquire)
    }
}

/// Opens a PDF of `pages` (each page's content stream) in `mode` at
/// `zoom` percent, with the Select tool and Edit PDF off.
fn text_pages_workspace<'a>(
    cx: &'a mut TestAppContext,
    pages: &[&[u8]],
    mode: PageViewMode,
    zoom: f32,
) -> (
    gpui::Entity<DocumentWorkspace>,
    butter_paper::document_workspace::DocumentId,
    &'a mut gpui::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        init_document_workspace_actions(cx);
    });
    let workspace_slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let workspace_slot = workspace_slot.clone();
        move |window, cx| {
            let workspace = cx.new(DocumentWorkspace::new);
            workspace_slot.replace(Some(workspace.clone()));
            Root::new(workspace, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    let layers = pages
        .iter()
        .enumerate()
        .map(|(index, content)| {
            let mut layer = text_page(content, lopdf::Dictionary::new());
            layer.page_index = index as u32;
            layer
        })
        .collect::<Vec<_>>();
    let count = layers.len();
    let resource = Arc::new(PagesTextResource {
        layers,
        released: AtomicBool::new(false),
    });
    let request = workspace.update(cx, |workspace, cx| {
        workspace.begin_open(PathBuf::from("pages.pdf"), cx)
    });
    let document_id = request.document_id;
    workspace.update(cx, |workspace, cx| {
        let opened = OpenedNativeDocument::new(
            "pages.pdf",
            vec![(612., 792.); count],
            raster(32, 40),
            (0..count)
                .map(|page| ThumbnailSurface::new(page as u32, raster(8, 10)))
                .collect(),
            resource,
        )
        .unwrap();
        workspace.apply_open_result(&request, Ok(opened), cx);
        workspace.set_view_configuration(document_id, mode, zoom, cx);
        workspace
            .refresh_viewport_async(document_id, 800., 600., 1., cx)
            .unwrap();
    });
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    (workspace, document_id, cx)
}

/// The window position of point (`x`, `y`) on unrotated page `page`.
fn page_point(
    cx: &mut gpui::VisualTestContext,
    document_id: butter_paper::document_workspace::DocumentId,
    page: u32,
    (x, y): (f64, f64),
) -> gpui::Point<gpui::Pixels> {
    let layer_id = Box::leak(document_annotation_layer_id(document_id, page).into_boxed_str());
    let layer = cx
        .debug_bounds(layer_id)
        .unwrap_or_else(|| panic!("page {page} is not in view"));
    let scale = (f32::from(layer.size.width) / 612.).min(f32::from(layer.size.height) / 792.);
    let origin = point(
        layer.origin.x + (layer.size.width - px(612. * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(792. * scale)) / 2.,
    );
    point(
        origin.x + px(x as f32 * scale),
        origin.y + px((792. - y) as f32 * scale),
    )
}

/// Two lines per page in 12pt Helvetica: "Alpha <page>" near the top and
/// "Bravo <page>" near the bottom.
const THREE_TEXT_PAGES: [&[u8]; 3] = [
    b"BT /F1 12 Tf 72 700 Td (Alpha one) Tj 0 -600 Td (Bravo one) Tj ET",
    b"BT /F1 12 Tf 72 700 Td (Alpha two) Tj 0 -600 Td (Bravo two) Tj ET",
    b"BT /F1 12 Tf 72 700 Td (Alpha three) Tj 0 -600 Td (Bravo three) Tj ET",
];

/// Just after "Alpha " (2.835 em of 12pt Helvetica from x = 72), on the
/// line's upper half.
const AFTER_ALPHA: (f64, f64) = (72. + 34. + 1., 703.);

#[cfg(target_os = "macos")]
const SELECT_ALL_KEYS: &str = "cmd-a";
#[cfg(not(target_os = "macos"))]
const SELECT_ALL_KEYS: &str = "ctrl-a";
#[cfg(target_os = "macos")]
const SELECT_ALL_MARKUPS_KEYS: &str = "cmd-shift-a";
#[cfg(not(target_os = "macos"))]
const SELECT_ALL_MARKUPS_KEYS: &str = "ctrl-shift-a";
#[cfg(target_os = "macos")]
const COPY_KEYS: &str = "cmd-c";
#[cfg(not(target_os = "macos"))]
const COPY_KEYS: &str = "ctrl-c";

fn drag_text(
    cx: &mut gpui::VisualTestContext,
    from: gpui::Point<gpui::Pixels>,
    path: &[gpui::Point<gpui::Pixels>],
) {
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, Modifiers::default());
    for at in path {
        cx.simulate_mouse_move(*at, Some(gpui::MouseButton::Left), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

/// Select All with the Select tool selects the current page's text; again,
/// the whole PDF's, which Copy copies page by page in reading order once
/// the worker has read every page. Select All Markups clears it.
#[gpui::test]
fn select_all_selects_the_pages_text_then_the_whole_pdfs(cx: &mut TestAppContext) {
    let (workspace, document_id, cx) =
        text_pages_workspace(cx, &THREE_TEXT_PAGES, PageViewMode::SinglePage, 100.);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    let focus = workspace.read_with(cx, |workspace, _| workspace.focus_handle());
    cx.update(|window, cx| focus.focus(window, cx));

    // The first page's text may not be read yet: Select All waits for it.
    cx.simulate_keystrokes(SELECT_ALL_KEYS);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx).as_deref(), Some("Alpha one\nBravo one"));
    assert!(
        workspace.read_with(cx, |workspace, cx| workspace
            .document_edit_capabilities(cx)
            .can_select_all),
        "the page's text can be selected"
    );

    // Again: the whole PDF. Only the page in view is read so far.
    cx.simulate_keystrokes(SELECT_ALL_KEYS);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx).as_deref(), Some("Alpha one\nBravo one"));
    cx.simulate_keystrokes(COPY_KEYS);
    cx.run_until_parked();
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("Alpha one\nBravo one\nAlpha two\nBravo two\nAlpha three\nBravo three".to_owned())
    );
    // A third Select All keeps the whole PDF.
    cx.simulate_keystrokes(SELECT_ALL_KEYS);
    assert_eq!(
        selected(cx).as_deref(),
        Some("Alpha one\nBravo one\nAlpha two\nBravo two\nAlpha three\nBravo three")
    );

    // Select All Markups selects markups only: the text is cleared.
    cx.simulate_keystrokes(SELECT_ALL_MARKUPS_KEYS);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(selected(cx), None);

    // A drag selection, then Select All: the page's text again, not the
    // whole PDF's.
    let from = page_point(cx, document_id, 0, AFTER_ALPHA);
    let to = page_point(cx, document_id, 0, (72. + 70., 703.));
    drag_text(cx, from, &[to]);
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, Modifiers::default());
    assert_eq!(selected(cx).as_deref(), Some("one"));
    cx.simulate_keystrokes(SELECT_ALL_KEYS);
    assert_eq!(selected(cx).as_deref(), Some("Alpha one\nBravo one"));
}

/// A text drag continues across pages in continuous view: through the
/// whole pages between, to the place on the page under the pointer; in
/// the gap between pages, to the nearer page's end or start. Dragging back
/// shrinks it. Copy copies it in reading order.
#[gpui::test]
fn a_text_drag_selects_across_pages_in_continuous_view(cx: &mut TestAppContext) {
    let (workspace, document_id, cx) =
        text_pages_workspace(cx, &THREE_TEXT_PAGES, PageViewMode::Continuous, 30.);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    let from = page_point(cx, document_id, 0, AFTER_ALPHA);
    let on_second = page_point(cx, document_id, 1, AFTER_ALPHA);
    // Halfway between the first page's bottom and the second's top.
    let first_bottom = page_point(cx, document_id, 0, (300., 0.));
    let second_top = page_point(cx, document_id, 1, (300., 792.));
    assert!(second_top.y > first_bottom.y, "a gap between the pages");
    let gap_upper = point(
        first_bottom.x,
        first_bottom.y + (second_top.y - first_bottom.y) / 4.,
    );
    let gap_lower = point(
        first_bottom.x,
        first_bottom.y + (second_top.y - first_bottom.y) * 3. / 4.,
    );
    drag_text(cx, from, &[on_second]);
    assert_eq!(selected(cx).as_deref(), Some("one\nBravo one\nAlpha "));
    // The gap: nearer the first page, its end; nearer the second, its
    // start.
    drag_text_move(cx, gap_upper);
    assert_eq!(selected(cx).as_deref(), Some("one\nBravo one"));
    drag_text_move(cx, gap_lower);
    assert_eq!(selected(cx).as_deref(), Some("one\nBravo one"));
    // Back onto the first page: the selection shrinks.
    let on_bravo = page_point(cx, document_id, 0, (72. + 34. + 1., 103.));
    drag_text_move(cx, on_bravo);
    assert_eq!(selected(cx).as_deref(), Some("one\nBravo "));
    // And on to the third page, through the whole second one.
    let on_third = page_point(cx, document_id, 2, AFTER_ALPHA);
    drag_text_move(cx, on_third);
    cx.simulate_mouse_up(on_third, gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let expected = "one\nBravo one\nAlpha two\nBravo two\nAlpha ";
    assert_eq!(selected(cx).as_deref(), Some(expected));
    cx.simulate_keystrokes(COPY_KEYS);
    cx.run_until_parked();
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(expected.to_owned())
    );
}

fn drag_text_move(cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(at, Some(gpui::MouseButton::Left), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

/// In Two Pages a text drag runs from the left page to the right one.
#[gpui::test]
fn a_text_drag_selects_across_pages_in_two_pages_view(cx: &mut TestAppContext) {
    let (workspace, document_id, cx) =
        text_pages_workspace(cx, &THREE_TEXT_PAGES, PageViewMode::TwoPagesContinuous, 50.);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    let from = page_point(cx, document_id, 0, AFTER_ALPHA);
    let on_right = page_point(cx, document_id, 1, AFTER_ALPHA);
    assert!(on_right.x > from.x, "the second page is right of the first");
    drag_text(cx, from, &[on_right]);
    cx.simulate_mouse_up(on_right, gpui::MouseButton::Left, Modifiers::default());
    assert_eq!(selected(cx).as_deref(), Some("one\nBravo one\nAlpha "));
}

/// A text drag held near the view's lower edge scrolls the view and
/// extends the selection onto the pages it brings into view.
#[gpui::test]
fn a_text_drag_at_the_views_edge_scrolls_it(cx: &mut TestAppContext) {
    let (workspace, document_id, cx) =
        text_pages_workspace(cx, &THREE_TEXT_PAGES, PageViewMode::Continuous, 100.);
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    let viewport = cx
        .debug_bounds(butter_paper::document_workspace::DOCUMENT_VIEWPORT_ID)
        .unwrap();
    let from = page_point(cx, document_id, 0, AFTER_ALPHA);
    let edge = point(from.x, viewport.bottom() - px(4.));
    drag_text(cx, from, &[edge]);
    let before = page_point(cx, document_id, 0, (0., 792.)).y;
    // Held there, the view scrolls on until the selection reaches the
    // second page.
    let mut steps = 0;
    while !selected(cx)
        .unwrap_or_default()
        .starts_with("one\nBravo one\n")
    {
        steps += 1;
        assert!(steps < 1000, "{:?}", selected(cx));
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(16));
        // The app plans the scrolled view on its next frame; a test window
        // is given none.
        workspace.update(cx, |workspace, cx| {
            let size = viewport.size;
            workspace
                .refresh_viewport_async(
                    document_id,
                    f32::from(size.width),
                    f32::from(size.height),
                    1.,
                    cx,
                )
                .unwrap();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    let layer_id = Box::leak(document_annotation_layer_id(document_id, 0).into_boxed_str());
    let after = cx
        .debug_bounds(layer_id)
        .map_or(f32::NEG_INFINITY, |bounds| f32::from(bounds.origin.y));
    assert!(after < f32::from(before), "the view scrolled down");
    cx.simulate_mouse_up(edge, gpui::MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // The release stops the scrolling.
    let stopped = page_point(cx, document_id, 1, (0., 792.)).y;
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(page_point(cx, document_id, 1, (0., 792.)).y, stopped);
}

/// A press in blank space right of a short line, between two longer
/// lines, places the start at the end of the line in the pointer's row,
/// even near the line above: it selects nothing by itself, also when the
/// pointer moves a little, and only a drag selects other lines.
#[gpui::test]
fn a_press_beside_a_short_line_selects_nothing_and_starts_at_its_end(cx: &mut TestAppContext) {
    // A long first line, a short one and a long one, 14 points apart.
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox jumps over) Tj 0 -14 Td (the lazy) Tj 0 -14 Td (dog and the quick brown cat.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (workspace, document_id, _, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    workspace.update(cx, |workspace, cx| {
        workspace.set_content_edit_mode(document_id, false, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let selected = |cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.selected_page_text(document_id, cx)
        })
    };
    // Right of "the lazy" (baseline 686), high in its row, near the line
    // above; and low in its row, near the line below.
    for y in [694., 685.] {
        let (press, _) = plain_page_point(cx, document_id, (180., y));
        let (jitter, _) = plain_page_point(cx, document_id, (181., y + 0.6));
        cx.simulate_mouse_move(press, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(press, None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            workspace.read_with(cx, |workspace, _| workspace.viewport_cursor()),
            gpui::CursorStyle::IBeam
        );
        cx.simulate_mouse_down(press, gpui::MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(selected(cx), None, "a press at {y} selects nothing");
        cx.simulate_mouse_move(jitter, Some(gpui::MouseButton::Left), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(selected(cx), None, "a small move at {y} selects nothing");
        // A drag back into "the" selects from the end of "the lazy" only.
        let (into_the, _) = plain_page_point(cx, document_id, (72. + 12. * 0.834 + 0.5, 689.));
        cx.simulate_mouse_move(
            into_the,
            Some(gpui::MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(into_the, gpui::MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(selected(cx).as_deref(), Some("e lazy"), "from {y}");
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

/// Edit PDF: a click right of a short line, high in its row where the
/// box of the line above overlaps it, edits at that line's end, not in the
/// line above.
#[gpui::test]
fn edit_pdf_blank_space_high_beside_a_short_line_edits_that_line(cx: &mut TestAppContext) {
    let layer = text_page(
        b"/P <</MCID 0>> BDC BT /F1 12 Tf 72 700 Td (The quick brown fox jumps over) Tj 0 -10 Td (the lazy) Tj 0 -10 Td (dog and the quick brown cat.) Tj ET EMC",
        lopdf::Dictionary::new(),
    );
    let space = PageCoordinateSpace::new(
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        PdfRect::new(0., 0., 612., 792.).unwrap(),
        Rotation::Degrees0,
        1.,
    )
    .unwrap();
    let (_workspace, document_id, shown, cx) =
        edit_pdf_content_workspace(cx, layer, space, PageRotation::Degrees0, false);
    // Lines 10 points apart: the boxes of "the lazy" (baseline 690) and
    // of the line above overlap across. High in the row of "the lazy",
    // inside both boxes but nearer its middle.
    let (high, _) = plain_page_point(cx, document_id, (180., 697.8));
    cx.simulate_mouse_move(high, None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(high, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(high, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("X");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // The typing goes at the end of "the lazy" (which then wraps), not
    // into the line above.
    let shown = format!("{:?}", shown.lock().unwrap().last());
    assert!(
        shown.contains("y_centipoints: 69000") && shown.contains("lazyX\""),
        "{shown}"
    );
    assert!(!shown.contains("overX"), "{shown}");
}
