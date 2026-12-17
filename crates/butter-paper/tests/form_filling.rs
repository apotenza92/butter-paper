//! Filling form fields with the Select tool: a press in a text field opens
//! its editor, Tab moves to the next field and Escape finishes, each value
//! is one undoable change, check boxes and radio buttons toggle on a click,
//! and the worker is told what to render. Fields and links stay on their own
//! page when pages are rearranged, and fields sit above links.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use butter_paper::annotation_adapter::AnnotationTool;
use butter_paper::document_resource::{
    NativeDocumentResource, OpenedNativeDocument, RasterSurface, ThumbnailSurface,
};
use butter_paper::document_workspace::{
    DOCUMENT_FORM_CHOICE_MENU_ID, DOCUMENT_FORM_FIELD_EDITOR_ID, DocumentId, DocumentWorkspace,
    document_annotation_layer_id, init_document_workspace_actions,
};
use butter_paper::page_view_control::PageViewMode;
use butter_paper::pdf_forms::{FormFieldEdit, FormLayer, FormValue, extract_form_layer};
use butter_paper::pdf_links::{LinkLayer, LinkTarget, PdfLink};
use butter_paper::pdf_worker::DocumentEdits;
use gpui::{AppContext as _, Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};
use gpui_component::{Root, WindowExt as _};

const PAGE: (f32, f32) = (595.3, 841.9);

fn raster(width: u32, height: u32) -> RasterSurface {
    RasterSurface::new(
        width,
        height,
        vec![0xff; width as usize * height as usize * 4],
    )
    .unwrap()
}

fn fixture_form() -> FormLayer {
    extract_form_layer(
        &lopdf::Document::load_mem(include_bytes!("fixtures/forms/libreoffice.pdf")).unwrap(),
    )
}

struct FormResource {
    form: Arc<FormLayer>,
    links: Arc<LinkLayer>,
    shown: Arc<Mutex<Vec<Vec<FormFieldEdit>>>>,
    released: AtomicBool,
}

impl NativeDocumentResource for FormResource {
    fn worker_pid(&self) -> Option<u32> {
        Some(4400)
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

    fn form_layer(&self) -> Arc<FormLayer> {
        self.form.clone()
    }

    fn link_layer(&self) -> Arc<LinkLayer> {
        self.links.clone()
    }

    fn set_document_edits(&self, edits: &DocumentEdits) -> Result<(), String> {
        self.shown.lock().unwrap().push(edits.forms.clone());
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

/// Opens the fixture form and returns the workspace, its document and the
/// form edits the worker was asked to show.
fn form_workspace(
    cx: &mut TestAppContext,
) -> (
    gpui::Entity<DocumentWorkspace>,
    DocumentId,
    Arc<Mutex<Vec<Vec<FormFieldEdit>>>>,
    &mut gpui::VisualTestContext,
) {
    form_workspace_with_links(cx, LinkLayer::default())
}

/// The fixture form, its page carrying `links` too.
fn form_workspace_with_links(
    cx: &mut TestAppContext,
    links: LinkLayer,
) -> (
    gpui::Entity<DocumentWorkspace>,
    DocumentId,
    Arc<Mutex<Vec<Vec<FormFieldEdit>>>>,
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
            Root::new(workspace, window, cx)
        }
    });
    let workspace = workspace_slot.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    let shown = Arc::new(Mutex::new(Vec::new()));
    let resource = Arc::new(FormResource {
        form: Arc::new(fixture_form()),
        links: Arc::new(links),
        shown: shown.clone(),
        released: AtomicBool::new(false),
    });
    let request = workspace.update(cx, |workspace, cx| {
        workspace.begin_open(PathBuf::from("form.pdf"), cx)
    });
    let document_id = request.document_id;
    workspace.update(cx, |workspace, cx| {
        let opened = OpenedNativeDocument::new(
            "form.pdf",
            vec![PAGE],
            raster(32, 40),
            vec![ThumbnailSurface::new(0, raster(8, 10))],
            resource,
        )
        .unwrap();
        workspace.apply_open_result(&request, Ok(opened), cx);
        workspace.set_view_configuration(document_id, PageViewMode::SinglePage, 100., cx);
        workspace
            .refresh_viewport_async(document_id, 800., 1000., 1., cx)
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
    (workspace, document_id, shown, cx)
}

/// The window point at the centre of a field's widget.
fn widget_centre(
    cx: &mut gpui::VisualTestContext,
    document_id: DocumentId,
    field: &str,
    widget: usize,
) -> Point<Pixels> {
    widget_centre_on(cx, document_id, field, widget, 0)
}

/// The window point where a field's widget would be on shown page `page`.
fn widget_centre_on(
    cx: &mut gpui::VisualTestContext,
    document_id: DocumentId,
    field: &str,
    widget: usize,
    page: u32,
) -> Point<Pixels> {
    let rect = fixture_form().field(field).unwrap().widgets[widget].rect;
    rect_centre_on(cx, document_id, rect, page)
}

/// The window point at the centre of a page rectangle on shown page `page`.
fn rect_centre_on(
    cx: &mut gpui::VisualTestContext,
    document_id: DocumentId,
    rect: [f64; 4],
    page: u32,
) -> Point<Pixels> {
    let layer_id = Box::leak(document_annotation_layer_id(document_id, page).into_boxed_str());
    let layer = cx.debug_bounds(layer_id).unwrap();
    // The page is centred in its layer at a uniform scale.
    let scale = (f32::from(layer.size.width) / PAGE.0).min(f32::from(layer.size.height) / PAGE.1);
    let origin = point(
        layer.origin.x + (layer.size.width - px(PAGE.0 * scale)) / 2.,
        layer.origin.y + (layer.size.height - px(PAGE.1 * scale)) / 2.,
    );
    let x = (rect[0] + rect[2]) as f32 / 2.;
    let y = (rect[1] + rect[3]) as f32 / 2.;
    point(
        origin.x + px(x * scale),
        origin.y + px((PAGE.1 - y) * scale),
    )
}

fn click(cx: &mut gpui::VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(at, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

fn value_of(
    workspace: &gpui::Entity<DocumentWorkspace>,
    cx: &mut gpui::VisualTestContext,
    document_id: DocumentId,
    name: &str,
) -> FormValue {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .form_field_values(document_id, cx)
            .into_iter()
            .find(|(field, _)| field == name)
            .unwrap()
            .1
    })
}

#[gpui::test]
fn dragging_along_the_first_visible_form_line_keeps_the_text_still(cx: &mut TestAppContext) {
    let (_workspace, document_id, _, cx) = form_workspace(cx);
    let at = widget_centre(cx, document_id, "AccessNotes", 0);
    click(cx, at);
    cx.simulate_input(&"The garden gate and the courtyard need repairs. ".repeat(60));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let input = cx.update(|window, cx| {
        window
            .focused_input(cx)
            .unwrap()
            .as_textarea()
            .unwrap()
            .clone()
    });
    let bounds = cx.debug_bounds(DOCUMENT_FORM_FIELD_EDITOR_ID).unwrap();
    let height = cx.read(|cx| input.read(cx).line_height().unwrap());
    input.update(cx, |input, cx| {
        input.set_scroll_offset(point(px(0.), -height * 8.), cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let offset = |cx: &mut gpui::VisualTestContext| cx.read(|cx| input.read(cx).scroll_offset().y);
    let before = offset(cx);
    assert!(before < -height);
    let start = bounds.origin + point(px(12.), height * 0.75);
    let end = start + point(px(48.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(160));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(offset(cx), before);
    let selection = cx.read(|cx| input.read(cx).selected_range());
    assert!(
        !selection.is_empty() && selection.len() < 48,
        "{selection:?}"
    );

    // Deliberately crossing the edge still extends the selection by scrolling.
    let outside = point(end.x, bounds.top() - px(10.));
    cx.simulate_mouse_move(outside, Some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    cx.run_until_parked();
    assert!(offset(cx) > before);
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn text_fields_fill_in_tab_order_and_commit_one_undoable_change_each(cx: &mut TestAppContext) {
    let (workspace, document_id, shown, cx) = form_workspace(cx);
    let at = widget_centre(cx, document_id, "ApplicantName", 0);
    click(cx, at);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        Some(("ApplicantName".into(), String::new()))
    );
    // Tool shortcut letters type into the field.
    cx.simulate_input("Ada Lovelace");
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        Some(("Email".into(), String::new())),
        "Tab moves to the next field"
    );
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .annotation_tool(document_id, cx)),
        Some(AnnotationTool::Select),
        "typed letters must not switch tools"
    );
    cx.simulate_input("ada@example.com");
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        None,
        "Escape finishes filling"
    );
    assert_eq!(
        value_of(&workspace, cx, document_id, "ApplicantName"),
        FormValue::Text("Ada Lovelace".into())
    );
    assert_eq!(
        value_of(&workspace, cx, document_id, "Email"),
        FormValue::Text("ada@example.com".into())
    );
    let snapshot = workspace.read_with(cx, |workspace, cx| {
        workspace.annotation_snapshot(document_id, cx).unwrap()
    });
    assert!(snapshot.dirty);
    assert_eq!(snapshot.form_field_edits.len(), 2);
    assert_eq!(
        shown.lock().unwrap().last().unwrap(),
        &snapshot.form_field_edits,
        "the worker renders the values"
    );

    // A field's maximum length holds, and Tab leaves a multi-line field
    // rather than indenting it.
    let postcode = widget_centre(cx, document_id, "Postcode", 0);
    click(cx, postcode);
    cx.simulate_input("30519");
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        Some(("AccessNotes".into(), String::new()))
    );
    cx.simulate_input("Gate code 4410");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Dog in the yard");
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        workspace
            .read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx))
            .map(|(name, _)| name),
        Some("InspectionType".into())
    );
    assert_eq!(
        value_of(&workspace, cx, document_id, "Postcode"),
        FormValue::Text("3051".into())
    );
    assert_eq!(
        value_of(&workspace, cx, document_id, "AccessNotes"),
        FormValue::Text("Gate code 4410\nDog in the yard".into())
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    for _ in 0..2 {
        workspace
            .update(cx, |workspace, cx| {
                workspace.undo_annotations(document_id, cx)
            })
            .unwrap();
    }

    // Each field is its own change.    // Each field is its own change.
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        value_of(&workspace, cx, document_id, "Email"),
        FormValue::Text(String::new())
    );
    assert_eq!(
        value_of(&workspace, cx, document_id, "ApplicantName"),
        FormValue::Text("Ada Lovelace".into())
    );
    assert_eq!(shown.lock().unwrap().last().unwrap().len(), 1);
}

#[gpui::test]
fn check_boxes_and_radio_buttons_toggle_on_a_click(cx: &mut TestAppContext) {
    let (workspace, document_id, _, cx) = form_workspace(cx);
    let on = fixture_form().field("SiteReady").unwrap().widgets[0]
        .on_state
        .clone();
    let check = widget_centre(cx, document_id, "SiteReady", 0);
    click(cx, check);
    assert_eq!(
        value_of(&workspace, cx, document_id, "SiteReady"),
        FormValue::Button(on)
    );
    // Space toggles the focused check box back.
    cx.simulate_keystrokes("space");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(
        value_of(&workspace, cx, document_id, "SiteReady"),
        FormValue::Button(None)
    );

    let final_option = widget_centre(cx, document_id, "InspectionType", 2);
    click(cx, final_option);
    assert_eq!(
        value_of(&workspace, cx, document_id, "InspectionType"),
        FormValue::Button(Some("Final".into()))
    );
    // A radio group that cannot be turned off stays on its choice.
    click(cx, final_option);
    assert_eq!(
        value_of(&workspace, cx, document_id, "InspectionType"),
        FormValue::Button(Some("Final".into()))
    );
    workspace
        .update(cx, |workspace, cx| {
            workspace.undo_annotations(document_id, cx)
        })
        .unwrap();
    assert_eq!(
        value_of(&workspace, cx, document_id, "InspectionType"),
        FormValue::Button(Some("Frame".into()))
    );
}

#[gpui::test]
fn a_choice_field_opens_its_menu_and_escape_leaves_it_unchanged(cx: &mut TestAppContext) {
    let (workspace, document_id, _, cx) = form_workspace(cx);
    let combo = widget_centre(cx, document_id, "BuildingClass", 0);
    click(cx, combo);
    assert!(
        cx.debug_bounds(DOCUMENT_FORM_CHOICE_MENU_ID).is_some(),
        "the options open below the field"
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds(DOCUMENT_FORM_CHOICE_MENU_ID).is_none());
    assert_eq!(
        value_of(&workspace, cx, document_id, "BuildingClass"),
        FormValue::Choices(vec!["Class 1a".into()])
    );
}

/// Fields stay on their own page when pages are rearranged: a blank page
/// added before it has none, the moved page fills, and once the page is
/// deleted nothing does.
#[gpui::test]
fn fields_follow_their_page_when_pages_are_rearranged(cx: &mut TestAppContext) {
    let (workspace, document_id, _, cx) = form_workspace(cx);
    let redraw = |cx: &mut gpui::VisualTestContext| settle(cx, &workspace, document_id);
    workspace
        .update(cx, |workspace, cx| {
            workspace.insert_blank_page(document_id, 0, cx)
        })
        .unwrap();
    redraw(cx);
    // The blank page is shown first, where the form page used to be.
    let on_blank = widget_centre_on(cx, document_id, "ApplicantName", 0, 0);
    click(cx, on_blank);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        None,
        "a new blank page has no fields"
    );
    // That click on empty page began a selection box; Escape cancels it.
    cx.simulate_keystrokes("escape");
    redraw(cx);

    workspace.update(cx, |workspace, cx| {
        assert!(workspace.activate_thumbnail_page(document_id, 1, cx));
    });
    redraw(cx);
    let on_form = widget_centre_on(cx, document_id, "ApplicantName", 0, 1);
    click(cx, on_form);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        Some(("ApplicantName".into(), String::new()))
    );
    cx.simulate_input("Ada");
    cx.simulate_keystrokes("tab");
    redraw(cx);
    assert_eq!(
        workspace
            .read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx))
            .map(|(name, _)| name),
        Some("Email".into()),
        "Tab moves through the moved page's fields"
    );
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert_eq!(
        value_of(&workspace, cx, document_id, "ApplicantName"),
        FormValue::Text("Ada".into())
    );

    workspace
        .update(cx, |workspace, cx| {
            workspace.delete_pages(document_id, &[1], cx)
        })
        .unwrap();
    redraw(cx);
    let on_remaining = widget_centre_on(cx, document_id, "ApplicantName", 0, 0);
    click(cx, on_remaining);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        None,
        "a deleted page's fields are not filled elsewhere"
    );
}

const WEB_LINK: [f64; 4] = [300., 100., 500., 120.];
const FILE_LINK: [f64; 4] = [300., 150., 500., 170.];
const PAGE_LINK: [f64; 4] = [300., 200., 500., 220.];

fn page_links() -> LinkLayer {
    let link = |rect, target| PdfLink {
        page_index: 0,
        rect,
        target,
    };
    let applicant = fixture_form().field("ApplicantName").unwrap().widgets[0].rect;
    LinkLayer {
        links: vec![
            link(
                WEB_LINK,
                LinkTarget::Uri("https://example.com/watch".into()),
            ),
            link(FILE_LINK, LinkTarget::Uri("file:///etc/passwd".into())),
            link(PAGE_LINK, LinkTarget::Page(0)),
            // Under a field, which takes the press.
            link(
                applicant,
                LinkTarget::Uri("https://example.com/under".into()),
            ),
        ],
    }
}

/// A click on a web link opens it; a drag from it, a field above it and an
/// address other than a web or mail one do not.
#[gpui::test]
fn a_click_on_a_link_opens_it_beneath_fields(cx: &mut TestAppContext) {
    let (workspace, document_id, _, cx) = form_workspace_with_links(cx, page_links());
    let web = rect_centre_on(cx, document_id, WEB_LINK, 0);
    cx.simulate_mouse_move(web, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_down(web, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        web + point(px(40.), px(0.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        web + point(px(40.), px(0.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(
        cx.opened_url(),
        None,
        "a drag from a link does not follow it"
    );

    click(cx, web);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/watch")
    );

    let field = widget_centre(cx, document_id, "ApplicantName", 0);
    click(cx, field);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        Some(("ApplicantName".into(), String::new())),
        "the field above a link takes the press"
    );
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/watch")
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();

    let file = rect_centre_on(cx, document_id, FILE_LINK, 0);
    click(cx, file);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/watch")
    );
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.annotation_status()),
        Some("Butter Paper only opens web and email links.".into())
    );
}

/// A link to a page shows that page where it is now, and a copy of a page
/// carries its links.
#[gpui::test]
fn a_link_to_a_page_follows_it_when_pages_are_rearranged(cx: &mut TestAppContext) {
    let (workspace, document_id, _, cx) = form_workspace_with_links(cx, page_links());
    let redraw = |cx: &mut gpui::VisualTestContext| settle(cx, &workspace, document_id);
    let current_page = |workspace: &gpui::Entity<DocumentWorkspace>,
                        cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .session(document_id, cx)
                .unwrap()
                .read(cx)
                .current_page()
        })
    };
    // Shown pages: a blank page, the file's page, then a copy of it.
    workspace
        .update(cx, |workspace, cx| {
            workspace.insert_blank_page(document_id, 0, cx)
        })
        .unwrap();
    redraw(cx);
    workspace
        .update(cx, |workspace, cx| {
            workspace.duplicate_pages(document_id, &[1], cx)
        })
        .unwrap();
    redraw(cx);
    workspace.update(cx, |workspace, cx| {
        assert!(workspace.activate_thumbnail_page(document_id, 0, cx));
    });
    redraw(cx);
    // A blank page has no links.
    let on_blank = rect_centre_on(cx, document_id, WEB_LINK, 0);
    click(cx, on_blank);
    assert_eq!(cx.opened_url(), None);
    cx.simulate_keystrokes("escape");
    redraw(cx);

    workspace.update(cx, |workspace, cx| {
        assert!(workspace.activate_thumbnail_page(document_id, 2, cx));
    });
    redraw(cx);
    assert_eq!(current_page(&workspace, cx), 2);
    let on_copy = rect_centre_on(cx, document_id, PAGE_LINK, 2);
    click(cx, on_copy);
    redraw(cx);
    assert_eq!(
        current_page(&workspace, cx),
        1,
        "the copy's link shows the file page where it is now"
    );
}

/// The worker process renders filled fields into the page, as the app's
/// views request it.
#[test]
#[ignore = "requires the pinned real PDFium library through BP_PDFIUM_LIBRARY"]
fn the_worker_process_renders_filled_fields() {
    use butter_paper::document_resource::{
        NativeDocumentOpener, OpenDocumentRequest, PdfiumWorkerBackend,
    };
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
        .join(format!("form-worker-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("form.pdf");
    std::fs::write(&path, include_bytes!("fixtures/forms/libreoffice.pdf")).unwrap();
    let backend = PdfiumWorkerBackend::new(worker, library, root.join("surfaces"));
    let opened = backend
        .open(&OpenDocumentRequest {
            document_id: DocumentId::new(1),
            generation: 1,
            path,
        })
        .unwrap();
    let resource = opened;
    let form = resource.form_layer();
    assert_eq!(form.fields.len(), 9, "the opened document carries its form");
    let width = 595;
    let dark = |raster: &RasterSurface, name: &str| {
        let rect = form.field(name).unwrap().widgets[0].rect;
        let scale = raster.width() as f64 / PAGE.0 as f64;
        let mut count = 0;
        let (x0, x1) = ((rect[0] * scale) as u32, (rect[2] * scale) as u32);
        let (y0, y1) = (
            ((PAGE.1 as f64 - rect[3]) * scale) as u32,
            ((PAGE.1 as f64 - rect[1]) * scale) as u32,
        );
        for y in y0..y1 {
            for x in x0..x1 {
                let pixel = &raster.pixels_bgra()[((y * raster.width() + x) * 4) as usize..][..4];
                if pixel[0] < 100 && pixel[1] < 100 && pixel[2] < 100 {
                    count += 1;
                }
            }
        }
        count
    };
    let before = resource.render_page(0, width).unwrap();
    let check = form.field("SiteReady").unwrap();
    resource
        .set_document_edits(&DocumentEdits {
            text: Vec::new(),
            forms: vec![
                FormFieldEdit {
                    name: "ApplicantName".into(),
                    original: FormValue::Text(String::new()),
                    value: FormValue::Text("Ada Lovelace".into()),
                },
                FormFieldEdit {
                    name: "SiteReady".into(),
                    original: check.value.clone(),
                    value: FormValue::Button(check.widgets[0].on_state.clone()),
                },
            ],
            tables: Vec::new(),
            moves: Vec::new(),
            bases: Vec::new(),
            pages: Vec::new(),
            explodes: Vec::new(),
        })
        .unwrap();
    let after = resource.render_page(0, width).unwrap();
    assert!(
        dark(&after, "ApplicantName") > dark(&before, "ApplicantName") + 30,
        "the filled name renders"
    );
    assert!(
        dark(&after, "SiteReady") > dark(&before, "SiteReady"),
        "the check box renders checked"
    );
    resource.close().unwrap();
    std::fs::remove_dir_all(root).ok();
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

/// Draws until the view settles, as the app's next frames do: each frame
/// lays out the view it observed (a test window gives no next frame to do
/// it), and each render that arrives is drawn.
fn settle(
    cx: &mut gpui::VisualTestContext,
    workspace: &gpui::Entity<DocumentWorkspace>,
    document_id: DocumentId,
) {
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let scale = cx.update(|window, _| window.scale_factor());
        workspace.update(cx, |workspace, cx| {
            if let Some((width, height)) = workspace
                .document_view_state(document_id, cx)
                .and_then(|state| state.viewport_size())
            {
                let _ = workspace.refresh_viewport_async(document_id, width, height, scale, cx);
            }
        });
        cx.run_until_parked();
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// T7: a press on the page after typing in a form field only commits it:
/// no selection box. A press on another field moves to it at once.
#[gpui::test]
fn a_page_press_after_typing_in_a_form_field_only_commits_it(cx: &mut TestAppContext) {
    use butter_paper::document_workspace::CLICK_OUT_TYPING_STATUS;
    let (workspace, document_id, _shown, cx) = form_workspace(cx);
    let name = widget_centre(cx, document_id, "ApplicantName", 0);
    click(cx, name);
    cx.simulate_input("Ada");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace
            .click_out_status(document_id, cx)),
        Some(CLICK_OUT_TYPING_STATUS)
    );
    // A corner of the page, away from every field.
    let empty = rect_centre_on(cx, document_id, [20., 20., 30., 30.], 0);
    click(cx, empty);
    assert_eq!(
        value_of(&workspace, cx, document_id, "ApplicantName"),
        FormValue::Text("Ada".into()),
        "the value committed"
    );
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        None,
        "filling finished"
    );
    assert!(
        workspace.read_with(cx, |workspace, cx| workspace
            .active_selection_marquee(document_id, cx)
            .is_none()),
        "the click-out armed no selection box"
    );

    click(cx, name);
    cx.simulate_keystrokes("end");
    cx.simulate_input(" Lovelace");
    let email = widget_centre(cx, document_id, "Email", 0);
    click(cx, email);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.form_field_focus_summary(cx)),
        Some(("Email".into(), String::new())),
        "a press on another field moves to it at once"
    );
    assert_eq!(
        value_of(&workspace, cx, document_id, "ApplicantName"),
        FormValue::Text("Ada Lovelace".into())
    );
}
