use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use crate::document_recovery_store::{RecoveryAuthority, RecoverySourceKind};
use crate::{
    adaptive_performance::AdaptiveViewerPerformance,
    document_resource::{
        DEFAULT_PAGE_RENDER_WIDTH, DocumentId, NativeDocumentResource, OpenedNativeDocument,
        RasterSurface, coordinate_rotation,
    },
    document_viewer::{DocumentViewerState, ShownPage},
    native_document_view_state::NativeDocumentViewState,
    paper_appearance::PaperAppearance,
};
use crate::{
    annotation_adapter::{AnnotationAdapter, IMAGE_PLACEMENT_PREVIEW_OPACITY},
    annotation_model::{AnnotationSnapshot, PageRotation},
    generated_document::{GeneratedDocumentStore, OwnedGeneratedDocument},
    page_geometry::{PageCoordinateSpace, PdfRect as CoordinateRect},
    pdf_engine::InPlacePublicationCapability,
    pdf_file_authority::SaveAsTargetAuthority,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentSaveRoute {
    OpenedSource,
    NewTargetRequired,
}

pub const fn resolve_document_save_route(
    save_as_required: bool,
    capability: InPlacePublicationCapability,
) -> DocumentSaveRoute {
    if save_as_required || matches!(capability, InPlacePublicationCapability::NewTargetRequired) {
        DocumentSaveRoute::NewTargetRequired
    } else {
        DocumentSaveRoute::OpenedSource
    }
}
use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba};
use smallvec::smallvec;

/// GPUI RenderImage stores BGRA even though its Frame container is named Rgba.
/// Keep decoded/model/export bytes in RGBA and convert only this upload copy.
pub(crate) fn decoded_asset_render_image(
    asset: &crate::annotation_model::DecodedRgbaAsset,
    opacity: f64,
) -> Option<Arc<RenderImage>> {
    let mut bgra = asset.rgba().to_vec();
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        if opacity != 1. {
            pixel[3] = (f64::from(pixel[3]) * opacity).round() as u8;
        }
    }
    let pixels =
        ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(asset.width_px(), asset.height_px(), bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(pixels)])))
}

pub(crate) fn annotation_image_cache_key(asset_id: &str, opacity: f64) -> String {
    if opacity == 1. {
        asset_id.to_owned()
    } else {
        format!("{asset_id}@{opacity:.6}")
    }
}

#[derive(Debug)]
pub struct SaveDocumentRequest {
    pub document_id: DocumentId,
    pub generation: u64,
    pub source_path: PathBuf,
    pub destination: SaveDestination,
    pub current_page: u32,
    pub annotation_revision: u64,
    pub annotations: AnnotationSnapshot,
    pub expected_source_sha256: Option<[u8; 32]>,
}

#[derive(Debug)]
pub enum SaveDestination {
    OpenedSource,
    NewTarget(SaveAsTargetAuthority),
}

impl SaveDocumentRequest {
    pub fn is_in_place(&self) -> bool {
        matches!(self.destination, SaveDestination::OpenedSource)
    }

    pub fn target_path(&self) -> &Path {
        match &self.destination {
            SaveDestination::OpenedSource => &self.source_path,
            SaveDestination::NewTarget(authority) => authority.path(),
        }
    }
}

pub struct SavedNativeDocument {
    pub(crate) opened: OpenedNativeDocument,
    pub(crate) validated_revision: u64,
    pub(crate) publication_warning: Option<String>,
    /// Pages as the file had them before the save, which undo reaches back
    /// to ([`crate::annotation_model::AnnotationDocument::mark_saved_keeping`]).
    pub(crate) kept_pages: Vec<crate::pdf_page_base::PageBase>,
}

impl SavedNativeDocument {
    pub fn new(opened: OpenedNativeDocument, validated_revision: u64) -> Self {
        Self {
            opened,
            validated_revision,
            publication_warning: None,
            kept_pages: Vec::new(),
        }
    }

    pub fn with_kept_pages(mut self, pages: Vec<crate::pdf_page_base::PageBase>) -> Self {
        self.kept_pages = pages;
        self
    }

    pub fn with_publication_warning(mut self, warning: impl Into<String>) -> Self {
        self.publication_warning = Some(warning.into());
        self
    }

    pub fn publication_warning(&self) -> Option<&str> {
        self.publication_warning.as_deref()
    }

    pub fn kept_pages(&self) -> &[crate::pdf_page_base::PageBase] {
        &self.kept_pages
    }

    pub fn opened(&self) -> &OpenedNativeDocument {
        &self.opened
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NativeDocumentStatus {
    Opening,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NativeDocumentSaveStatus {
    Idle,
    Saving,
    Failed(DocumentSaveFailure),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentSaveFailureOperation {
    InPlace,
    SaveAs,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentSaveFailureKind {
    Retriable,
    ExternalSourceChanged,
    /// The system did not let Butter Paper save in the PDF's folder (macOS
    /// protects Downloads, Documents and the Desktop; Windows' Controlled
    /// folder access; a folder without write permission). Save saves only
    /// by replacing the PDF with a complete copy written beside it, so it
    /// needs the folder; once it is allowed, a retry saves.
    FolderRefused,
}

/// Whether a save failed because the system refused a new file in the
/// folder, from the error it reported.
fn refused_by_folder(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    if cfg!(windows) {
        message.contains("access is denied")
    } else {
        // EACCES and, for macOS privacy protection, EPERM.
        message.contains("permission denied (os error 13)")
            || message.contains("operation not permitted (os error 1)")
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentSaveFailure {
    pub generation: u64,
    pub operation: DocumentSaveFailureOperation,
    pub kind: DocumentSaveFailureKind,
    pub message: String,
}

impl DocumentSaveFailure {
    pub fn new(
        generation: u64,
        operation: DocumentSaveFailureOperation,
        message: impl Into<String>,
    ) -> Self {
        let message = message.into();
        let kind = if message.contains("source PDF changed")
            || message.contains("source PDF identity changed")
            || message.contains("source PDF directory changed")
        {
            DocumentSaveFailureKind::ExternalSourceChanged
        } else if refused_by_folder(&message) {
            DocumentSaveFailureKind::FolderRefused
        } else {
            DocumentSaveFailureKind::Retriable
        };
        Self {
            generation,
            operation,
            kind,
            message,
        }
    }

    pub fn can_retry(&self) -> bool {
        matches!(
            self.kind,
            DocumentSaveFailureKind::Retriable | DocumentSaveFailureKind::FolderRefused
        )
    }

    pub fn presentation_message(&self) -> &str {
        match self.kind {
            DocumentSaveFailureKind::Retriable => &self.message,
            DocumentSaveFailureKind::ExternalSourceChanged => {
                "The source PDF changed outside Butter Paper. Use Save As to preserve this document's edits without replacing the newer source."
            }
            DocumentSaveFailureKind::FolderRefused => {
                if !self.refused_by_privacy() {
                    "Your account doesn't have permission to save in this folder. Save it somewhere else."
                } else if cfg!(target_os = "macos") {
                    "macOS didn't let Butter Paper save in this folder. Save it somewhere else."
                } else if cfg!(windows) {
                    "Windows didn't let Butter Paper save in this folder; Controlled folder access may protect it. Save it somewhere else."
                } else {
                    "This folder doesn't let Butter Paper save in it. Save it somewhere else."
                }
            }
        }
    }

    /// Whether the system refused the save's folder.
    /// Whether the system's privacy protection refused the folder, which a
    /// setting can allow, rather than the folder's own permissions.
    pub fn refused_by_privacy(&self) -> bool {
        self.folder_refused() && crate::save_places::refused_by_privacy(&self.message)
    }

    pub fn folder_refused(&self) -> bool {
        self.kind == DocumentSaveFailureKind::FolderRefused
    }
}

/// A whole-page image of a page beside the current one in Single Page,
/// drawn as the page's own render is, so turning to it shows it sharp at
/// once rather than from its coarse thumbnail.
pub(crate) struct AdjacentPageImage {
    pub(crate) page_index: u32,
    pub(crate) key: AdjacentPageKey,
    pub(crate) base_raster: RasterSurface,
    pub(crate) image: Arc<RenderImage>,
    /// Drawn ahead for this page, rather than kept from when it was shown:
    /// a turn to it takes it as the page's render.
    pub(crate) rendered_ahead: bool,
}

/// What an adjacent page image was drawn from; it stands in for the page
/// only while all of it still holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AdjacentPageKey {
    pub(crate) resource_epoch: u64,
    pub(crate) rotation: PageRotation,
    pub(crate) content_revision: u64,
    /// A Dark image never stands in for a Real page, or the reverse.
    pub(crate) paper: PaperAppearance,
}

pub(crate) struct ThumbnailPresentation {
    pub(crate) page_index: u32,
    pub(crate) base_raster: RasterSurface,
    pub(crate) image: Arc<RenderImage>,
    // Read where highlights are precomposed (always on Windows and Linux;
    // on macOS for Dark pages).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) highlight_pixels: usize,
    /// The page rotation the thumbnail shows.
    pub(crate) rotation: PageRotation,
    /// The paper the thumbnail was drawn with: one drawn with another
    /// paper is drawn again.
    pub(crate) paper: PaperAppearance,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HighlightCompositeEvidence {
    pub annotation_revision: u64,
    pub current_page_pixels: usize,
    pub thumbnail_pixels: usize,
    pub viewer_tile_pixels: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PenAnnotationDefaults {
    pub color: String,
    pub width_pt: f64,
    pub opacity: f64,
}

pub(crate) struct ThumbnailRequestState {
    pub epoch: u64,
    pub rotation: PageRotation,
    pub paper: PaperAppearance,
    /// The page's content revision the render shows.
    pub content: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum PageContentGeometryRequestState {
    Pending { epoch: u64 },
    Ready { epoch: u64 },
    Failed { epoch: u64, message: String },
}

impl PageContentGeometryRequestState {
    pub(crate) fn epoch(&self) -> u64 {
        match self {
            Self::Pending { epoch } | Self::Ready { epoch } | Self::Failed { epoch, .. } => *epoch,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub enum DocumentRecoveryPreparation {
    #[default]
    Unbound,
    Pending {
        generation: u64,
        source_kind: RecoverySourceKind,
    },
    Ready {
        generation: u64,
        authority: RecoveryAuthority,
        source_kind: RecoverySourceKind,
    },
    Failed {
        generation: u64,
        source_kind: RecoverySourceKind,
        message: String,
    },
    Ambiguous {
        generation: u64,
        authority: RecoveryAuthority,
        source_kind: RecoverySourceKind,
        message: String,
    },
    RebaseFailed {
        generation: u64,
        authority: RecoveryAuthority,
        source_kind: RecoverySourceKind,
        target_path: PathBuf,
        target_sha256: [u8; 32],
        saved_revision: u64,
        message: String,
    },
}

impl DocumentRecoveryPreparation {
    pub fn edit_guard(&self) -> Result<(), String> {
        match self {
            Self::Unbound | Self::Ready { .. } => Ok(()),
            Self::Pending { .. } => {
                Err("Crash recovery is still preparing for this document".into())
            }
            Self::Failed { message, .. }
            | Self::Ambiguous { message, .. }
            | Self::RebaseFailed { message, .. } => Err(format!(
                "Crash recovery is unavailable for this document: {message}"
            )),
        }
    }
}

pub struct NativeDocumentSession {
    pub(crate) id: DocumentId,
    pub(crate) path: PathBuf,
    pub(crate) title: String,
    pub(crate) status: NativeDocumentStatus,
    pub(crate) page_sizes: Vec<(f32, f32)>,
    pub(crate) source_page_sizes: Vec<(f32, f32)>,
    pub(crate) source_page_rotations: Vec<PageRotation>,
    pub(crate) source_page_coordinate_spaces: Vec<PageCoordinateSpace>,
    /// Each page's clockwise quarter turns when the viewer last laid the
    /// pages out, to tell which of the pages it shows turned since.
    shown_quarter_turns: Vec<u8>,
    /// The file's own pages, which the `source_page_*` lists show as
    /// arranged ([`Self::sync_page_arrangement`]).
    pub(crate) file_page_sizes: Vec<(f32, f32)>,
    pub(crate) file_page_rotations: Vec<PageRotation>,
    pub(crate) file_page_coordinate_spaces: Vec<PageCoordinateSpace>,
    /// The arrangement the `source_page_*` lists show, one slot a page.
    pub(crate) arranged_slots: Vec<crate::pdf_page_structure::PageSlot>,
    /// Counts each change of `arranged_slots`: equal counts mean equal
    /// slots, so a check each frame need not compare them.
    pub(crate) arranged_revision: u64,
    pub(crate) presentation_error: Option<String>,
    pub(crate) recovery_generation: Option<u64>,
    pub(crate) recovery_preparation_generation: u64,
    pub(crate) recovery_preparation: DocumentRecoveryPreparation,
    pub(crate) resource_epoch: u64,
    /// Every annotation as the file had it when it opened, for search.
    pub(crate) markup_metadata: Arc<Vec<crate::search_markups::MarkupMetadata>>,
    pub(crate) pending_rotation_generation: Option<u64>,
    pub(crate) current_page: u32,
    pub(crate) requested_page: u32,
    /// Continuous view: the scroll at which a click made `current_page` the
    /// page clicked. The page stays current until the view scrolls away
    /// from it; then the page in view is current again.
    pub(crate) picked_page_scroll: Option<(f32, f32)>,
    pub(crate) pending_navigation_scroll: Option<u32>,
    /// A page gone back to from the top of the next: it shows from its
    /// bottom, as scrolling up would reach it.
    pub(crate) navigation_from_below: Option<u32>,
    /// Single Page view: a page returned to and the scroll it was left at,
    /// restored once the page is laid out.
    pub(crate) pending_page_view_scroll: Option<(u32, (f32, f32))>,
    pub(crate) pending_zoom_anchor: Option<crate::zoom_anchor::ZoomAnchor>,
    /// A page to frame once the new layout is planned: centred for Fit
    /// Page, centred across for Fit Width.
    pub(crate) pending_page_frame: Option<(u32, crate::document_viewer::ViewerFitPreset)>,
    /// Back and Forward for the active pane's view.
    pub(crate) view_history: crate::view_history::ViewHistory,
    pub(crate) generation: u64,
    pub(crate) save_generation: u64,
    pub(crate) image_prepare_generation: u64,
    pub(crate) save_status: NativeDocumentSaveStatus,
    pub(crate) publication_durability_warning: Option<PublicationDurabilityWarning>,
    pub(crate) current_base_raster: Option<RasterSurface>,
    /// The paper `current_base_raster` was drawn with. It differs from
    /// [`Self::paper`] only until the page is drawn again after a switch.
    pub(crate) current_base_paper: PaperAppearance,
    pub(crate) current_image: Option<Arc<RenderImage>>,
    /// The page `current_image` and `current_base_raster` show: in
    /// Continuous view the current page follows scrolling and can differ.
    pub(crate) current_image_page: Option<u32>,
    /// The page shown from its thumbnail, or from its adjacent page image,
    /// while its render is on the way; `current_base_raster` is empty when
    /// it shows the thumbnail.
    pub(crate) placeholder_page: Option<u32>,
    /// Whole-page images of the pages either side of the current one.
    pub(crate) adjacent_page_images: Vec<AdjacentPageImage>,
    pub(crate) thumbnails: Vec<ThumbnailPresentation>,
    pub(crate) thumbnail_requests: HashMap<u32, ThumbnailRequestState>,
    /// Bumped when a page's drawn content changes without a new resource
    /// (page-text edits), so its thumbnail is rendered again.
    pub(crate) thumbnail_content_revisions: HashMap<u32, u64>,
    /// The thumbnail rows the sidebar showed in its last frame.
    pub(crate) thumbnail_rows_shown: std::ops::Range<u32>,
    /// Images no longer shown, whose GPU textures are released once
    /// nothing else holds them.
    pub(crate) retired_images: Vec<Arc<RenderImage>>,
    pub(crate) page_content_geometry_requests: HashMap<u32, PageContentGeometryRequestState>,
    pub(crate) page_content_geometry_lru: VecDeque<u32>,
    pub(crate) image_assets: HashMap<String, Arc<RenderImage>>,
    pub(crate) resource: Option<Arc<dyn NativeDocumentResource>>,
    pub(crate) annotations: AnnotationAdapter,
    pub(crate) viewer: DocumentViewerState,
    pub(crate) adaptive_performance: AdaptiveViewerPerformance,
    pub(crate) adaptive_last_evaluated_at: Option<Instant>,
    pub(crate) view_state: NativeDocumentViewState,
    pub(crate) highlight_composite: HighlightCompositeEvidence,
    /// The highlights the page images and viewer tiles were composed with,
    /// where highlights are precomposed ([`cpu_highlights`]).
    composed_highlights: Option<Vec<crate::annotation_model::PenAnnotation>>,
    /// Real colours or Dark pages: the paper this document's view draws
    /// its tiles, page images and thumbnails with. Set through
    /// [`Self::set_paper`].
    pub(crate) paper: PaperAppearance,
    pub(crate) source_sha256: Option<[u8; 32]>,
    pub(crate) viewport_size: Option<(f32, f32)>,
    pub(crate) temporary_source: Option<(GeneratedDocumentStore, OwnedGeneratedDocument)>,
    pub(crate) save_as_required: bool,
    /// Why changes can't go back to the opened PDF, which makes Save choose
    /// a new file.
    pub(crate) source_place: Option<crate::save_places::SourcePlace>,
    /// The prompt for a place to save it has been shown.
    pub(crate) source_place_asked: bool,
    /// Split View: the document shows in two panes. The fields above hold
    /// the active pane's view; this holds the other pane's.
    pub(crate) split: Option<SplitView>,
    /// Split View went off with the active pane this wide: once the view is
    /// laid out wider, its page (in Two Pages its row) is centred across,
    /// as a fit centres it, and the height in view stays.
    pub(crate) pending_center_x: Option<f32>,
    /// Split View went on or off with this page current and the active
    /// pane this wide: once laid out at its new width, the pane brings the
    /// page's row to the top, as a go-to-page does, and keeps it current.
    pub(crate) pending_keep_page: Option<(u32, f32)>,
}

/// Which side of the canvas a Split View pane is on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaneSide {
    Left,
    Right,
}

impl PaneSide {
    pub const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// The least width of a Split View pane, in pixels.
pub const MIN_PANE_WIDTH: f32 = 240.;

/// What one view of a document holds: its viewer (layout, tiles and
/// scroll), view settings, page and the navigation waiting for its next
/// layout. In Split View the session holds the active pane's in its own
/// fields and the other pane's here; making the other pane active swaps
/// them.
pub(crate) struct PaneView {
    pub(crate) viewer: DocumentViewerState,
    pub(crate) view_state: NativeDocumentViewState,
    pub(crate) current_page: u32,
    pub(crate) requested_page: u32,
    pub(crate) picked_page_scroll: Option<(f32, f32)>,
    pub(crate) pending_navigation_scroll: Option<u32>,
    pub(crate) navigation_from_below: Option<u32>,
    pub(crate) pending_page_view_scroll: Option<(u32, (f32, f32))>,
    pub(crate) pending_zoom_anchor: Option<crate::zoom_anchor::ZoomAnchor>,
    pub(crate) pending_page_frame: Option<(u32, crate::document_viewer::ViewerFitPreset)>,
    pub(crate) view_history: crate::view_history::ViewHistory,
    pub(crate) viewport_size: Option<(f32, f32)>,
    pub(crate) adaptive_performance: AdaptiveViewerPerformance,
    pub(crate) adaptive_last_evaluated_at: Option<Instant>,
}

/// Split View's state: the other pane's view, which side is active and
/// how the canvas divides.
pub(crate) struct SplitView {
    pub(crate) other: PaneView,
    pub(crate) active: PaneSide,
    /// The left pane's share of the canvas width, from 0 to 1.
    pub(crate) ratio: f32,
    /// Where the other pane left the Page Thumbnails list, if it was
    /// ever active: it goes back there when that pane is active again.
    pub(crate) other_thumbnail_scroll: Option<gpui::Point<gpui::Pixels>>,
    /// The thumbnails selected in the other pane, and where a Shift-click
    /// range starts: they are selected again when that pane is active.
    pub(crate) other_page_selection: Option<(std::collections::BTreeSet<u32>, u32)>,
}

/// The left pane's width for a `ratio` of a canvas `width` wide with a
/// `divider` between the panes, each pane at least [`MIN_PANE_WIDTH`]
/// while there is room.
pub fn split_left_width(ratio: f32, width: f32, divider: f32) -> f32 {
    let room = (width - divider).max(0.);
    let ratio = if ratio.is_finite() {
        ratio.clamp(0., 1.)
    } else {
        0.5
    };
    let least = MIN_PANE_WIDTH.min(room / 2.);
    (room * ratio).clamp(least, room - least)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PublicationDurabilityWarning {
    pub(crate) save_generation: u64,
    pub(crate) message: String,
}

/// The widest a page is drawn ahead of being turned to: wider views show
/// tiles over it anyway.
const MAX_ADJACENT_RENDER_WIDTH: u32 = 2_400;

/// The width to draw a page ahead at, for a page `device_width` pixels wide
/// on screen.
fn adjacent_render_width(device_width: f32) -> u32 {
    (device_width.ceil() as u32).clamp(DEFAULT_PAGE_RENDER_WIDTH, MAX_ADJACENT_RENDER_WIDTH)
}

/// Whether a turn to `current` with no picture of its own keeps showing the
/// picture of `image_page`: only while the turn waits for one, and only if
/// the pages are the same shape (2%), as it fills the page's box.
fn holds_previous_page(
    placeholder: Option<u32>,
    current: u32,
    image_page: Option<u32>,
    page_sizes: &[(f32, f32)],
) -> bool {
    let Some(image_page) = image_page.filter(|page| *page != current) else {
        return false;
    };
    if placeholder != Some(current) {
        return false;
    }
    let shape = |page: u32| {
        page_sizes
            .get(page as usize)
            .map(|(width, height)| width / height)
    };
    shape(image_page)
        .zip(shape(current))
        .is_some_and(|(held, turned_to)| (held / turned_to - 1.).abs() <= 0.02)
}

impl NativeDocumentSession {
    /// Every annotation as the file had it when it opened, for search.
    pub fn markup_metadata(&self) -> &Arc<Vec<crate::search_markups::MarkupMetadata>> {
        &self.markup_metadata
    }

    pub(crate) fn opening(id: DocumentId, path: PathBuf, generation: u64) -> Self {
        let title = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled PDF")
            .to_owned();
        Self {
            id,
            path,
            title,
            status: NativeDocumentStatus::Opening,
            page_sizes: Vec::new(),
            source_page_sizes: Vec::new(),
            source_page_rotations: Vec::new(),
            source_page_coordinate_spaces: Vec::new(),
            shown_quarter_turns: Vec::new(),
            file_page_sizes: Vec::new(),
            file_page_rotations: Vec::new(),
            file_page_coordinate_spaces: Vec::new(),
            arranged_slots: Vec::new(),
            arranged_revision: 0,
            presentation_error: None,
            recovery_generation: None,
            recovery_preparation_generation: 0,
            recovery_preparation: DocumentRecoveryPreparation::Unbound,
            resource_epoch: 0,
            markup_metadata: Arc::default(),
            pending_rotation_generation: None,
            current_page: 0,
            requested_page: 0,
            picked_page_scroll: None,
            pending_navigation_scroll: None,
            navigation_from_below: None,
            pending_page_view_scroll: None,
            pending_zoom_anchor: None,
            pending_page_frame: None,
            view_history: Default::default(),
            generation,
            save_generation: 0,
            image_prepare_generation: 0,
            save_status: NativeDocumentSaveStatus::Idle,
            publication_durability_warning: None,
            current_base_raster: None,
            current_base_paper: PaperAppearance::Real,
            current_image: None,
            current_image_page: None,
            placeholder_page: None,
            adjacent_page_images: Vec::new(),
            thumbnails: Vec::new(),
            thumbnail_requests: HashMap::new(),
            thumbnail_content_revisions: HashMap::new(),
            thumbnail_rows_shown: 0..0,
            retired_images: Vec::new(),
            page_content_geometry_requests: HashMap::new(),
            page_content_geometry_lru: VecDeque::new(),
            image_assets: HashMap::new(),
            resource: None,
            annotations: AnnotationAdapter::default(),
            viewer: DocumentViewerState::default(),
            adaptive_performance: AdaptiveViewerPerformance::default(),
            adaptive_last_evaluated_at: None,
            view_state: NativeDocumentViewState::default(),
            highlight_composite: HighlightCompositeEvidence::default(),
            composed_highlights: None,
            paper: PaperAppearance::Real,
            source_sha256: None,
            viewport_size: None,
            temporary_source: None,
            save_as_required: false,
            source_place: None,
            source_place_asked: false,
            split: None,
            pending_center_x: None,
            pending_keep_page: None,
        }
    }

    pub(crate) fn opening_generated(
        id: DocumentId,
        source: OwnedGeneratedDocument,
        store: GeneratedDocumentStore,
        generation: u64,
    ) -> Self {
        let path = source.path().to_owned();
        let mut session = Self::opening(id, path, generation);
        session.temporary_source = Some((store, source));
        session.save_as_required = true;
        session
    }

    pub const fn id(&self) -> DocumentId {
        self.id
    }

    pub const fn current_page(&self) -> u32 {
        self.current_page
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub const fn requested_page(&self) -> u32 {
        self.requested_page
    }

    pub fn status(&self) -> &NativeDocumentStatus {
        &self.status
    }

    pub fn save_status(&self) -> &NativeDocumentSaveStatus {
        &self.save_status
    }

    pub fn publication_durability_warning(&self) -> Option<&str> {
        self.publication_durability_warning
            .as_ref()
            .map(|warning| warning.message.as_str())
    }

    pub(crate) fn publication_durability_warning_generation(&self) -> Option<u64> {
        self.publication_durability_warning
            .as_ref()
            .map(|warning| warning.save_generation)
    }

    pub fn recovery_preparation(&self) -> &DocumentRecoveryPreparation {
        &self.recovery_preparation
    }

    pub fn worker_pid(&self) -> Option<u32> {
        self.resource
            .as_ref()
            .and_then(|resource| resource.worker_pid())
    }

    /// The page point at the viewport centre, to hold there across a zoom or
    /// mode change.
    pub(crate) fn viewport_centre_anchor(&self) -> Option<crate::zoom_anchor::ZoomAnchor> {
        let (_, height) = self.viewport_size?;
        self.viewport_anchor_at_height(height / 2.)
    }

    /// The page point at the middle of the viewport's top edge. A Fit Width
    /// refit holds it there, so the part of the page at the top of the view
    /// stays in view when the zoom grows.
    pub(crate) fn viewport_top_anchor(&self) -> Option<crate::zoom_anchor::ZoomAnchor> {
        self.viewport_anchor_at_height(0.)
    }

    fn viewport_anchor_at_height(&self, y: f32) -> Option<crate::zoom_anchor::ZoomAnchor> {
        let plan = self.viewer.plan_snapshot()?;
        let (width, _) = self.viewport_size?;
        crate::zoom_anchor::zoom_anchor_at(
            &plan.page_layouts,
            self.viewer.logical_scroll(),
            (width / 2., y),
        )
    }

    /// Before a page-mode change: keep the view centre if it is on the
    /// current page, otherwise show the current page from its top. Before
    /// the first layout there is no view to keep.
    pub(crate) fn hold_current_page_across_mode_change(&mut self) {
        // Leaving Single Page view: the page shown keeps its view for the
        // next time Single Page view shows it.
        self.remember_shown_page_view();
        if self.viewer.plan_snapshot().is_none() {
            return;
        }
        // The current page, also when the centre is in the middle of the
        // gap between it and its neighbour in a Two Pages row.
        let current = self.current_page as usize;
        let anchor = self.viewer.plan_snapshot().and_then(|plan| {
            let (width, height) = self.viewport_size?;
            crate::zoom_anchor::zoom_anchor_preferring(
                &plan.page_layouts,
                self.viewer.logical_scroll(),
                (width / 2., height / 2.),
                Some(current),
            )
        });
        match anchor.filter(|anchor| anchor.page == current) {
            Some(anchor) => self.pending_zoom_anchor = Some(anchor),
            None => self.pending_navigation_scroll = Some(self.current_page),
        }
    }

    /// Single Page view leaves the page shown: remembers its zoom and
    /// scroll. A page passed before it was laid out was never seen, and is
    /// not remembered.
    pub(crate) fn remember_shown_page_view(&mut self) {
        if self.pending_navigation_scroll.is_some() || self.viewer.plan_snapshot().is_none() {
            return;
        }
        let (scroll_x, scroll_y) = self.viewer.logical_scroll();
        self.view_state.set_scroll(scroll_x, scroll_y);
        self.view_state.remember_page_view(self.current_page);
    }

    /// Whether tiles can be rendered now: a worker and every page's
    /// coordinate space.
    pub(crate) fn can_render_viewer_jobs(&self, _document_id: DocumentId) -> bool {
        self.resource.is_some()
            && (0..self.page_sizes.len()).all(|page_index| {
                self.annotation_page_coordinate_space(page_index as u32)
                    .is_some()
            })
    }

    /// Split View on: the other pane starts as a copy of this view, with a
    /// viewer of its own, holding the point at the view centre.
    pub(crate) fn open_split(&mut self) {
        if self.split.is_some() {
            return;
        }
        let mut viewer = DocumentViewerState::default();
        viewer.set_paper(self.paper);
        viewer.configure(self.view_state.mode(), self.view_state.zoom_percent());
        viewer.configure_cover_alone(self.view_state.cover_alone());
        viewer.configure_two_pages_continuous(self.view_state.two_pages_continuous());
        let (scroll_x, scroll_y) = self.viewer.logical_scroll();
        let mut view_state = self.view_state.clone();
        view_state.set_scroll(scroll_x, scroll_y);
        let other = PaneView {
            viewer,
            view_state,
            current_page: self.current_page,
            requested_page: self.current_page,
            picked_page_scroll: None,
            // The new pane shows the current page's row from its top, as a
            // go-to-page does, and keeps that page current.
            pending_navigation_scroll: Some(self.current_page),
            navigation_from_below: None,
            pending_page_view_scroll: None,
            pending_zoom_anchor: None,
            // A fit in force frames the page (in Two Pages its row) in the
            // pane's own width.
            pending_page_frame: match self.view_state.zoom_preset() {
                crate::native_document_view_state::ViewerZoomPreset::FitWidth => Some((
                    self.current_page,
                    crate::document_viewer::ViewerFitPreset::Width,
                )),
                crate::native_document_view_state::ViewerZoomPreset::FitPage => Some((
                    self.current_page,
                    crate::document_viewer::ViewerFitPreset::Page,
                )),
                crate::native_document_view_state::ViewerZoomPreset::Manual => None,
            },
            // The new pane starts with the history of the view it copies.
            view_history: self.view_history.clone(),
            viewport_size: None,
            adaptive_performance: AdaptiveViewerPerformance::default(),
            adaptive_last_evaluated_at: None,
        };
        self.split = Some(SplitView {
            other,
            active: PaneSide::Left,
            ratio: 0.5,
            other_thumbnail_scroll: None,
            other_page_selection: None,
        });
    }

    /// Split View off: the active pane's view stays; the other pane's
    /// images are released.
    pub(crate) fn close_split(&mut self) {
        if let Some(mut split) = self.split.take() {
            self.pending_center_x = self.viewport_size.map(|(width, _)| width);
            split.other.viewer.close();
            self.retired_images
                .extend(split.other.viewer.take_retired_images());
        }
    }

    /// Makes the other pane active: its view and this one change places.
    pub(crate) fn swap_panes(&mut self) {
        let Some(mut split) = self.split.take() else {
            return;
        };
        let other = &mut split.other;
        std::mem::swap(&mut self.viewer, &mut other.viewer);
        std::mem::swap(&mut self.view_state, &mut other.view_state);
        std::mem::swap(&mut self.current_page, &mut other.current_page);
        std::mem::swap(&mut self.requested_page, &mut other.requested_page);
        std::mem::swap(&mut self.picked_page_scroll, &mut other.picked_page_scroll);
        std::mem::swap(
            &mut self.pending_navigation_scroll,
            &mut other.pending_navigation_scroll,
        );
        std::mem::swap(
            &mut self.navigation_from_below,
            &mut other.navigation_from_below,
        );
        std::mem::swap(
            &mut self.pending_page_view_scroll,
            &mut other.pending_page_view_scroll,
        );
        std::mem::swap(
            &mut self.pending_zoom_anchor,
            &mut other.pending_zoom_anchor,
        );
        std::mem::swap(&mut self.pending_page_frame, &mut other.pending_page_frame);
        std::mem::swap(&mut self.view_history, &mut other.view_history);
        std::mem::swap(&mut self.viewport_size, &mut other.viewport_size);
        std::mem::swap(
            &mut self.adaptive_performance,
            &mut other.adaptive_performance,
        );
        std::mem::swap(
            &mut self.adaptive_last_evaluated_at,
            &mut other.adaptive_last_evaluated_at,
        );
        split.active = split.active.other();
        self.split = Some(split);
    }

    /// Runs `f` on every viewer of this document: the active pane's and,
    /// in Split View, the other pane's.
    pub(crate) fn for_each_viewer(&mut self, mut f: impl FnMut(&mut DocumentViewerState)) {
        f(&mut self.viewer);
        if let Some(split) = &mut self.split {
            f(&mut split.other.viewer);
        }
    }

    /// The size a fit of `page` fits, in points at 100%: the page, or in
    /// Two Pages view the row holding it (both pages and the gap between).
    pub(crate) fn fit_size(&self, page: u32) -> Option<(f32, f32)> {
        if self.view_state.mode() == crate::page_view_control::PageViewMode::TwoPages {
            crate::viewer::two_page_row_size(
                &self.page_sizes,
                page as usize,
                self.view_state.cover_alone(),
                crate::document_viewer::PAGE_GAP,
            )
        } else {
            self.page_sizes.get(page as usize).copied()
        }
    }

    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    pub fn page_rotation(&self, page_index: u32) -> Option<PageRotation> {
        self.annotations
            .document_page_rotation(self.id.value(), page_index)
    }

    pub fn page_size(&self, page_index: u32) -> Option<(f32, f32)> {
        self.page_sizes.get(page_index as usize).copied()
    }

    pub(crate) fn source_page_coordinate_space(
        &self,
        page_index: u32,
    ) -> Option<PageCoordinateSpace> {
        let page_index_usize = page_index as usize;
        self.source_page_coordinate_spaces
            .get(page_index_usize)
            .copied()
            .or_else(|| {
                // Legacy/mock openers only supplied display sizes. Preserve a
                // deterministic zero-origin/unit-one fallback until they are
                // migrated to the canonical metadata seam.
                let source_size = *self.source_page_sizes.get(page_index_usize)?;
                let source_rotation = *self.source_page_rotations.get(page_index_usize)?;
                let (raw_width, raw_height) = if source_rotation.swaps_axes() {
                    (source_size.1, source_size.0)
                } else {
                    source_size
                };
                PageCoordinateSpace::new(
                    CoordinateRect::new(0., 0., f64::from(raw_width), f64::from(raw_height))
                        .ok()?,
                    CoordinateRect::new(0., 0., f64::from(raw_width), f64::from(raw_height))
                        .ok()?,
                    coordinate_rotation(source_rotation),
                    1.,
                )
                .ok()
            })
    }

    pub(crate) fn annotation_page_coordinate_space(
        &self,
        page_index: u32,
    ) -> Option<PageCoordinateSpace> {
        let source = self.source_page_coordinate_space(page_index)?;
        Some(source.with_rotation(coordinate_rotation(self.page_rotation(page_index)?)))
    }

    pub(crate) fn annotation_page_geometry(
        &self,
        page_index: u32,
    ) -> Option<((f32, f32), PageRotation)> {
        let source = self.source_page_coordinate_space(page_index)?;
        let view_box = source.view_box();
        let pdf_size = if source.rotation().swaps_axes() {
            (view_box.height, view_box.width)
        } else {
            (view_box.width, view_box.height)
        };
        Some((
            (pdf_size.0 as f32, pdf_size.1 as f32),
            self.page_rotation(page_index)?,
        ))
    }

    pub fn current_base_raster(&self) -> Option<&RasterSurface> {
        self.current_base_raster.as_ref()
    }

    /// The page raster of `page_index`, if it is the one held.
    pub fn base_raster_of(&self, page_index: u32) -> Option<&RasterSurface> {
        self.current_base_raster
            .as_ref()
            .filter(|_| self.current_image_page == Some(page_index))
    }

    pub fn thumbnail_base_raster(&self, page_index: u32) -> Option<&RasterSurface> {
        self.thumbnails
            .iter()
            .find(|thumbnail| thumbnail.page_index == page_index)
            .map(|thumbnail| &thumbnail.base_raster)
    }

    pub fn presentation_error(&self) -> Option<&str> {
        self.presentation_error.as_deref()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.save_as_required || self.annotations.is_dirty(self.id.value())
    }

    pub(crate) fn dirty_revision(&self) -> Option<u64> {
        self.is_dirty().then(|| {
            self.annotations
                .snapshot(self.id.value())
                .map_or(0, |snapshot| snapshot.revision)
        })
    }

    pub(crate) fn release_temporary_source(&mut self) -> Result<(), String> {
        let Some((store, source)) = self.temporary_source.as_ref() else {
            return Ok(());
        };
        store.release(source).map_err(|error| error.to_string())?;
        self.temporary_source.take();
        Ok(())
    }

    /// The file's pages, as a file just opened or saved has them: shown as
    /// the file has them until [`Self::sync_page_arrangement`].
    pub(crate) fn set_file_pages(
        &mut self,
        sizes: Vec<(f32, f32)>,
        rotations: Vec<PageRotation>,
        coordinate_spaces: Vec<PageCoordinateSpace>,
    ) {
        self.arranged_slots = (0..sizes.len() as u32)
            .map(|index| crate::pdf_page_structure::PageSlot::Source { index })
            .collect();
        self.arranged_revision += 1;
        self.source_page_sizes = sizes.clone();
        self.source_page_rotations = rotations.clone();
        self.source_page_coordinate_spaces = coordinate_spaces.clone();
        self.file_page_sizes = sizes;
        self.file_page_rotations = rotations;
        self.file_page_coordinate_spaces = coordinate_spaces;
    }

    /// Shows the pages as the document arranges them, when the page images
    /// and thumbnails shown were already drawn so (a recovered document
    /// opens with its arrangement).
    pub(crate) fn adopt_page_arrangement(&mut self) {
        if self
            .annotations
            .document_page_slots(self.id.value())
            .is_empty()
        {
            return;
        }
        let thumbnails = std::mem::take(&mut self.thumbnails);
        let current = (
            self.current_image.take(),
            self.current_base_raster.take(),
            self.current_image_page,
            self.current_page,
        );
        self.sync_page_arrangement();
        let count = self.source_page_sizes.len() as u32;
        self.thumbnails = thumbnails
            .into_iter()
            .filter(|thumbnail| thumbnail.page_index < count)
            .collect();
        let (image, raster, image_page, page) = current;
        self.current_image = image;
        self.current_base_raster = raster;
        self.current_image_page = image_page;
        self.current_page = page.min(count.saturating_sub(1));
        self.requested_page = self.current_page;
    }

    /// Shows the pages as the document arranges them now: each page's size,
    /// rotation and thumbnail follow it, a new blank page shows white, and
    /// the current page stays the page it was. Returns whether the
    /// arrangement changed.
    pub(crate) fn sync_page_arrangement(&mut self) -> bool {
        use crate::pdf_page_structure::PageSlot;
        let file_count = self.file_page_sizes.len();
        if file_count == 0 {
            return false;
        }
        let mut slots = self
            .annotations
            .document_page_slots(self.id.value())
            .to_vec();
        if slots.is_empty() {
            slots = (0..file_count as u32)
                .map(|index| PageSlot::Source { index })
                .collect();
        }
        if slots == self.arranged_slots
            || crate::pdf_page_structure::validate(&slots, file_count).is_err()
        {
            return false;
        }
        let previous = std::mem::replace(&mut self.arranged_slots, slots.clone());
        self.arranged_revision += 1;
        // Where each page was shown before: the same slot, else another
        // copy of the same file page, whose thumbnail stands in until the
        // page is drawn again.
        let was_at = |slot: PageSlot| {
            previous
                .iter()
                .position(|old| *old == slot)
                .or_else(|| {
                    slot.file_page().and_then(|page| {
                        previous
                            .iter()
                            .position(|old| old.file_page() == Some(page))
                    })
                })
                .map(|index| index as u32)
        };
        let blank_size = |slot: PageSlot| match slot {
            PageSlot::Blank { width, height } => (width as f32, height as f32),
            _ => (612., 792.),
        };
        self.source_page_sizes = slots
            .iter()
            .map(|slot| {
                slot.file_page()
                    .and_then(|page| self.file_page_sizes.get(page as usize).copied())
                    .unwrap_or_else(|| blank_size(*slot))
            })
            .collect();
        self.source_page_rotations = slots
            .iter()
            .map(|slot| {
                slot.file_page()
                    .and_then(|page| self.file_page_rotations.get(page as usize).copied())
                    .unwrap_or(PageRotation::Degrees0)
            })
            .collect();
        self.source_page_coordinate_spaces = if self.file_page_coordinate_spaces.len() == file_count
        {
            slots
                .iter()
                .filter_map(|slot| match slot.file_page() {
                    Some(page) => self.file_page_coordinate_spaces.get(page as usize).copied(),
                    None => {
                        let (width, height) = blank_size(*slot);
                        let rect = CoordinateRect::new(0., 0., f64::from(width), f64::from(height))
                            .ok()?;
                        PageCoordinateSpace::new(
                            rect,
                            rect,
                            crate::page_geometry::Rotation::Degrees0,
                            1.,
                        )
                        .ok()
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut thumbnails = Vec::new();
        for (index, slot) in slots.iter().enumerate() {
            let index = index as u32;
            let shown = was_at(*slot).and_then(|old| self.thumbnail(old));
            if let Some(old) = shown {
                thumbnails.push(ThumbnailPresentation {
                    page_index: index,
                    base_raster: old.base_raster.clone(),
                    image: old.image.clone(),
                    highlight_pixels: old.highlight_pixels,
                    rotation: old.rotation,
                    paper: old.paper,
                });
            } else if let PageSlot::Blank { .. } = slot {
                let size = blank_size(*slot);
                let width = crate::document_resource::thumbnail_width(size);
                let height = ((width as f32 * size.1 / size.0).round() as u32).max(1);
                // A blank page is plain paper, as the view draws it.
                let [r, g, b] = match self.paper {
                    PaperAppearance::Real => [0xff; 3],
                    PaperAppearance::Dark => crate::paper_appearance::DarkPaper::DEFAULT.paper,
                };
                let raster = RasterSurface::new(
                    width,
                    height,
                    [b, g, r, 0xff].repeat(width as usize * height as usize),
                );
                if let Ok(raster) = raster
                    && let Ok(image) = raster.clone().into_render_image()
                {
                    thumbnails.push(ThumbnailPresentation {
                        page_index: index,
                        base_raster: raster,
                        image,
                        highlight_pixels: 0,
                        rotation: PageRotation::Degrees0,
                        paper: self.paper,
                    });
                }
            }
        }
        let retired = std::mem::replace(&mut self.thumbnails, thumbnails);
        self.retired_images
            .extend(retired.into_iter().map(|thumbnail| thumbnail.image));
        self.thumbnail_requests.clear();
        self.thumbnail_content_revisions.clear();
        // Pages moved: an image may no longer be of the page at its index.
        self.retire_adjacent_page_images(|_| false);
        self.page_content_geometry_requests.clear();
        self.page_content_geometry_lru.clear();
        // The current page stays the page it was, or the nearest left.
        let follow = |page: u32| {
            previous.get(page as usize).and_then(|slot| {
                slots
                    .iter()
                    .position(|candidate| candidate == slot)
                    .map(|index| index as u32)
            })
        };
        let last = slots.len().saturating_sub(1) as u32;
        let current = follow(self.current_page).unwrap_or(self.current_page.min(last));
        self.current_image_page = self
            .current_image_page
            .and_then(follow)
            .filter(|page| *page == current);
        if self.current_image_page.is_none()
            && let Some(image) = self.current_image.take()
        {
            self.retired_images.push(image);
            self.current_base_raster = None;
        }
        self.current_page = current;
        self.requested_page = current;
        self.placeholder_page = None;
        self.pending_navigation_scroll = None;
        self.navigation_from_below = None;
        self.pending_page_view_scroll = None;
        for (index, size) in self.source_page_sizes.iter().enumerate() {
            self.annotations.set_semantic_snap_page_size(
                self.id.value(),
                index as u32,
                f64::from(size.0),
                f64::from(size.1),
            );
        }
        self.sync_moved_page_geometry(|page| follow(page as u32).map(|page| page as usize));
        true
    }

    /// Takes the pages' sizes from their rotations, after a page turned.
    pub(crate) fn sync_rotation_geometry(&mut self) {
        self.sync_moved_page_geometry(Some);
    }

    /// Takes the pages' sizes from their rotations, after the pages moved:
    /// `moved` gives where each page went, or `None` for one removed. The
    /// viewer keeps each page's tiles on screen, moved and turned with the
    /// page, until its new ones arrive.
    fn sync_moved_page_geometry(&mut self, moved: impl Fn(usize) -> Option<usize>) {
        self.page_sizes = self
            .source_page_sizes
            .iter()
            .enumerate()
            .map(|(page_index, _)| {
                let source_rotation = self.source_page_rotations[page_index];
                let effective = self
                    .annotations
                    .document_page_rotation(self.id.value(), page_index as u32)
                    .unwrap_or(source_rotation);
                self.source_page_coordinate_space(page_index as u32)
                    .map(|space| {
                        let display = space
                            .with_rotation(coordinate_rotation(effective))
                            .display_size_points();
                        (display.0 as f32, display.1 as f32)
                    })
                    .unwrap_or_else(|| {
                        if effective.delta_from(source_rotation).swaps_axes() {
                            let (width, height) = self.source_page_sizes[page_index];
                            (height, width)
                        } else {
                            self.source_page_sizes[page_index]
                        }
                    })
            })
            .collect();
        let before = std::mem::take(&mut self.shown_quarter_turns);
        let after = self.page_rotation_quarter_turns();
        // A remembered page view goes with its page, and is forgotten when
        // the page turns or goes. Before the first sync nothing is shown.
        if !before.is_empty() {
            self.view_state.remap_page_views(|page| {
                let to = moved(page as usize)?;
                (before.get(page as usize)? == after.get(to)?).then_some(to as u32)
            });
        }
        if !before.is_empty()
            && let Some(split) = &mut self.split
        {
            split.other.view_state.remap_page_views(|page| {
                let to = moved(page as usize)?;
                (before.get(page as usize)? == after.get(to)?).then_some(to as u32)
            });
        }
        self.for_each_viewer(|viewer| {
            viewer.invalidate_raster(|page| {
                let to = moved(page)?;
                Some(ShownPage {
                    page: to,
                    quarter_turns: (after.get(to)? + 4 - before.get(page)?) % 4,
                })
            });
        });
        self.shown_quarter_turns = after;
    }

    /// Turns the pixels already shown for `page_index`, its page image and
    /// thumbnail, from `previous` to the page's rotation now, so a rotated
    /// page never shows its old image stretched to its new shape while the
    /// fresh render is on the way.
    pub(crate) fn turn_shown_page(
        &mut self,
        page_index: u32,
        previous: PageRotation,
    ) -> Result<(), String> {
        let target = self
            .page_rotation(page_index)
            .ok_or_else(|| "page rotation is unavailable".to_owned())?;
        if self.current_image_page == Some(page_index)
            && let Some(raster) = self.current_base_raster.as_ref()
        {
            let raster = raster.rotated(target.delta_from(previous))?;
            let image = raster.clone().into_render_image()?;
            self.current_base_raster = Some(raster);
            if let Some(previous) = self.current_image.replace(image) {
                self.retired_images.push(previous);
            }
        }
        if let Ok(index) = self
            .thumbnails
            .binary_search_by_key(&page_index, |thumbnail| thumbnail.page_index)
        {
            let thumbnail = &mut self.thumbnails[index];
            if thumbnail.rotation != target {
                let raster = thumbnail
                    .base_raster
                    .rotated(target.delta_from(thumbnail.rotation))?;
                let image = raster.clone().into_render_image()?;
                thumbnail.base_raster = raster;
                thumbnail.rotation = target;
                let previous = std::mem::replace(&mut thumbnail.image, image);
                self.retired_images.push(previous);
            }
        }
        self.rebuild_stable_highlight_presentations()
    }

    pub(crate) fn page_rotation_quarter_turns(&self) -> Vec<u8> {
        self.source_page_rotations
            .iter()
            .copied()
            .enumerate()
            .map(|(page_index, source)| {
                self.page_rotation(page_index as u32)
                    .unwrap_or(source)
                    .quarter_turns()
            })
            .collect()
    }

    pub(crate) fn refresh_rotation_presentations(&mut self) -> Result<(), String> {
        let resource = self
            .resource
            .as_ref()
            .ok_or_else(|| "document resource is unavailable".to_owned())?;
        let current_page = self.current_page;
        let current_delta = self
            .page_rotation(current_page)
            .ok_or_else(|| "current page rotation is unavailable".to_owned())?
            .delta_from(self.source_page_rotations[current_page as usize]);
        let current_raster = resource
            .render_view_page(current_page, DEFAULT_PAGE_RENDER_WIDTH, self.paper)?
            .rotated(current_delta)?;
        let current_image = current_raster.clone().into_render_image()?;
        self.current_base_raster = Some(current_raster);
        self.current_base_paper = self.paper;
        self.current_image_page = Some(current_page);
        if let Some(previous) = self.current_image.replace(current_image) {
            self.retired_images.push(previous);
        }
        // A rotation turns a thumbnail's pixels; the worker need not draw it
        // again, which for every thumbnail would hold up the window.
        for index in 0..self.thumbnails.len() {
            let page_index = self.thumbnails[index].page_index;
            let target = self
                .page_rotation(page_index)
                .ok_or_else(|| "thumbnail page rotation is unavailable".to_owned())?;
            let thumbnail = &mut self.thumbnails[index];
            if thumbnail.rotation == target {
                continue;
            }
            let raster = thumbnail
                .base_raster
                .rotated(target.delta_from(thumbnail.rotation))?;
            let image = raster.clone().into_render_image()?;
            thumbnail.base_raster = raster;
            thumbnail.rotation = target;
            let previous = std::mem::replace(&mut thumbnail.image, image);
            self.retired_images.push(previous);
        }
        self.rebuild_stable_highlight_presentations()
    }

    /// The loaded thumbnail of `page_index`.
    pub(crate) fn thumbnail(&self, page_index: u32) -> Option<&ThumbnailPresentation> {
        self.thumbnails
            .binary_search_by_key(&page_index, |thumbnail| thumbnail.page_index)
            .ok()
            .map(|index| &self.thumbnails[index])
    }

    /// Shows a newly drawn thumbnail, replacing any older one, with the
    /// document's highlights where they are precomposed, without redrawing
    /// other thumbnails or the canvas.
    pub(crate) fn present_thumbnail(
        &mut self,
        page_index: u32,
        rotation: PageRotation,
        paper: PaperAppearance,
        base_raster: RasterSurface,
        image: Arc<RenderImage>,
    ) -> Result<(), String> {
        let presentation = ThumbnailPresentation {
            page_index,
            base_raster,
            image,
            highlight_pixels: 0,
            rotation,
            paper,
        };
        let index = match self
            .thumbnails
            .binary_search_by_key(&page_index, |thumbnail| thumbnail.page_index)
        {
            Ok(index) => {
                let previous = std::mem::replace(&mut self.thumbnails[index], presentation);
                self.retired_images.push(previous.image);
                index
            }
            Err(index) => {
                self.thumbnails.insert(index, presentation);
                index
            }
        };
        if !cpu_highlights(paper) {
            return Ok(());
        }
        {
            let Some(snapshot) = self.annotations.snapshot(self.id.value()) else {
                return Ok(());
            };
            if snapshot.revision != self.highlight_composite.annotation_revision {
                self.sync_stable_highlight_presentations()?;
            }
            let coordinate_space = self
                .annotation_page_coordinate_space(page_index)
                .ok_or_else(|| "thumbnail coordinate space is unavailable".to_owned())?;
            let thumbnail = &mut self.thumbnails[index];
            let mut composited = thumbnail.base_raster.clone();
            let pixels = composited.precompose_highlights(
                page_index,
                coordinate_space,
                0.,
                0.,
                (
                    f64::from(thumbnail.base_raster.width()),
                    f64::from(thumbnail.base_raster.height()),
                ),
                &snapshot.pens,
                thumbnail.paper,
            )?;
            thumbnail.highlight_pixels = pixels;
            let plain = std::mem::replace(&mut thumbnail.image, composited.into_render_image()?);
            self.retired_images.push(plain);
            self.highlight_composite.thumbnail_pixels = self
                .thumbnails
                .iter()
                .map(|thumbnail| thumbnail.highlight_pixels)
                .sum();
        }
        Ok(())
    }

    /// Draws this document's view with `paper` from now on: tiles, the
    /// page image, adjacent page images and thumbnails. What is on screen
    /// stays until its replacement arrives; the workspace asks for the new
    /// page image. Returns whether the paper changed.
    pub(crate) fn set_paper(&mut self, paper: PaperAppearance) -> bool {
        if self.paper == paper {
            return false;
        }
        self.paper = paper;
        self.for_each_viewer(|viewer| {
            viewer.set_paper(paper);
        });
        // The page image stays on screen with its own paper
        // (`current_base_paper`) until the workspace draws it again.
        self.prune_adjacent_page_images();
        // Renders on the way are for the other paper: their results are
        // dropped, and the pages are asked for again.
        self.thumbnail_requests.clear();
        self.composed_highlights = None;
        true
    }

    /// The page image of `page_index` in the document's real colours, to
    /// cut a copy from: none while the view shows Dark pages.
    pub(crate) fn real_base_raster_of(&self, page_index: u32) -> Option<&RasterSurface> {
        self.base_raster_of(page_index)
            .filter(|_| self.current_base_paper == PaperAppearance::Real)
    }

    /// What a whole-page image of `page_index` drawn now would show.
    pub(crate) fn adjacent_page_key(&self, page_index: u32) -> Option<AdjacentPageKey> {
        let rotation = self
            .page_rotation(page_index)
            .or_else(|| self.source_page_rotations.get(page_index as usize).copied())?;
        Some(AdjacentPageKey {
            resource_epoch: self.resource_epoch,
            rotation,
            content_revision: self
                .thumbnail_content_revisions
                .get(&page_index)
                .copied()
                .unwrap_or(0),
            paper: self.paper,
        })
    }

    /// Whether the view keeps showing the picture of the page it left:
    /// the page turned to has no picture of its own yet, and the old one is
    /// the same shape, so it stays rather than the view going white.
    pub(crate) fn holding_previous_page(&self) -> bool {
        holds_previous_page(
            self.placeholder_page,
            self.current_page,
            self.current_image
                .is_some()
                .then_some(self.current_image_page)
                .flatten(),
            &self.page_sizes,
        )
    }

    /// How wide to draw a page ahead: as wide as the page shown now is on
    /// screen, so that it needs no sharpening when it is turned to.
    pub(crate) fn adjacent_page_render_width(&self) -> u32 {
        let Some(plan) = self.viewer.plan_snapshot() else {
            return DEFAULT_PAGE_RENDER_WIDTH;
        };
        let scale = plan
            .tiles
            .first()
            .map_or(1., |tile| tile.device_scale_millis as f32 / 1_000.);
        // A plan made while turning may hold the page before: at one zoom
        // pages of a set are about the same width.
        plan.page_layouts
            .iter()
            .find(|layout| layout.page == self.current_page as usize)
            .or_else(|| plan.page_layouts.first())
            .map_or(DEFAULT_PAGE_RENDER_WIDTH, |layout| {
                adjacent_render_width(layout.logical_rect.width * scale)
            })
    }

    /// Whether the picture under page `page`'s tiles is as fine as its
    /// `device_width` on screen, so draft tiles would only make it worse.
    pub(crate) fn base_image_outdoes_drafts(&self, page: u32, device_width: f32) -> bool {
        self.current_image_page == Some(page)
            && self
                .current_base_raster
                .as_ref()
                .is_some_and(|raster| raster.width() as f32 >= device_width * 0.9)
    }

    /// The adjacent page image of `page_index`, if it still shows the page.
    pub(crate) fn adjacent_page_image(&self, page_index: u32) -> Option<&AdjacentPageImage> {
        let key = self.adjacent_page_key(page_index)?;
        self.adjacent_page_images
            .iter()
            .find(|image| image.page_index == page_index && image.key == key)
    }

    /// Keeps `base_raster` of `page_index` as an adjacent page image, if
    /// the page still sits beside the current one and `key` still holds.
    pub(crate) fn keep_adjacent_page_image(
        &mut self,
        page_index: u32,
        key: AdjacentPageKey,
        base_raster: RasterSurface,
        image: Arc<RenderImage>,
        rendered_ahead: bool,
    ) -> bool {
        if page_index.abs_diff(self.current_page) != 1
            || self.adjacent_page_key(page_index) != Some(key)
        {
            self.retired_images.push(image);
            return false;
        }
        self.retire_adjacent_page_images(|kept| kept.page_index != page_index);
        self.adjacent_page_images.push(AdjacentPageImage {
            page_index,
            key,
            base_raster,
            image,
            rendered_ahead,
        });
        self.prune_adjacent_page_images();
        true
    }

    /// Drops the adjacent page images no longer beside the current page or
    /// no longer showing their page.
    pub(crate) fn prune_adjacent_page_images(&mut self) {
        let current = self.current_page;
        let keys = self
            .adjacent_page_images
            .iter()
            .map(|image| self.adjacent_page_key(image.page_index))
            .collect::<Vec<_>>();
        let mut index = 0;
        self.retire_adjacent_page_images(|image| {
            let keep = image.page_index.abs_diff(current) == 1 && keys[index] == Some(image.key);
            index += 1;
            keep
        });
    }

    fn retire_adjacent_page_images(&mut self, mut keep: impl FnMut(&AdjacentPageImage) -> bool) {
        let (kept, removed) = std::mem::take(&mut self.adjacent_page_images)
            .into_iter()
            .partition::<Vec<_>, _>(|image| keep(image));
        self.adjacent_page_images = kept;
        self.retired_images
            .extend(removed.into_iter().map(|image| image.image));
    }

    /// Unloads the thumbnails furthest from the rows shown until those
    /// left take at most `budget` bytes.
    pub(crate) fn evict_thumbnails(&mut self, budget: usize) {
        let mut bytes = self
            .thumbnails
            .iter()
            .map(|thumbnail| thumbnail.base_raster.pixels_bgra().len())
            .sum::<usize>();
        if bytes <= budget {
            return;
        }
        let shown = self.thumbnail_rows_shown.clone();
        let distance = |page: u32| {
            if page < shown.start {
                shown.start - page
            } else {
                page.saturating_sub(shown.end.saturating_sub(1))
            }
        };
        let mut furthest = self
            .thumbnails
            .iter()
            .map(|thumbnail| thumbnail.page_index)
            .filter(|page| !shown.contains(page) && *page != self.current_page)
            .collect::<Vec<_>>();
        furthest.sort_by_key(|page| std::cmp::Reverse(distance(*page)));
        let mut evicted = std::collections::HashSet::new();
        for page in furthest {
            if bytes <= budget {
                break;
            }
            if let Some(thumbnail) = self.thumbnail(page) {
                bytes -= thumbnail.base_raster.pixels_bgra().len();
                evicted.insert(page);
            }
        }
        let (kept, removed) = std::mem::take(&mut self.thumbnails)
            .into_iter()
            .partition::<Vec<_>, _>(|thumbnail| !evicted.contains(&thumbnail.page_index));
        self.thumbnails = kept;
        self.retired_images
            .extend(removed.into_iter().map(|thumbnail| thumbnail.image));
    }

    /// Retired images (the viewer's included) that nothing else holds now,
    /// so their GPU textures can be released.
    pub(crate) fn take_releasable_images(&mut self) -> Vec<Arc<RenderImage>> {
        self.retired_images
            .extend(self.viewer.take_retired_images());
        if let Some(split) = &mut self.split {
            self.retired_images
                .extend(split.other.viewer.take_retired_images());
        }
        if self.retired_images.is_empty() {
            return Vec::new();
        }
        let mut retired = std::mem::take(&mut self.retired_images);
        retired.sort_by_key(|image| Arc::as_ptr(image) as usize);
        retired.dedup_by(|a, b| Arc::ptr_eq(a, b));
        let (releasable, held) = retired
            .into_iter()
            .partition(|image| Arc::strong_count(image) == 1);
        self.retired_images = held;
        releasable
    }

    /// Brings precomposed highlights up to date after an annotation edit.
    /// Edits that leave the highlights as they were (most edits) keep the
    /// page images and tiles on screen untouched.
    pub(crate) fn sync_stable_highlight_presentations(&mut self) -> Result<(), String> {
        if cpu_highlights(self.paper)
            && let Some(snapshot) = self.annotations.snapshot(self.id.value())
            && self.composed_highlights.as_ref() == Some(&composed_highlights(&snapshot.pens))
        {
            self.highlight_composite.annotation_revision = snapshot.revision;
            return Ok(());
        }
        self.rebuild_stable_highlight_presentations()
    }

    /// Composes the highlights into a newly shown current page. Thumbnails
    /// and tiles are recomposed only when the highlights changed too.
    pub(crate) fn present_current_page_highlights(&mut self) -> Result<(), String> {
        if cpu_highlights(self.paper)
            && let Some(snapshot) = self.annotations.snapshot(self.id.value())
            && self.composed_highlights.as_ref() == Some(&composed_highlights(&snapshot.pens))
        {
            self.compose_current_page_highlights(&snapshot.pens)?;
            self.highlight_composite.annotation_revision = snapshot.revision;
            return Ok(());
        }
        self.rebuild_stable_highlight_presentations()
    }

    pub(crate) fn rebuild_stable_highlight_presentations(&mut self) -> Result<(), String> {
        let Some(snapshot) = self.annotations.snapshot(self.id.value()) else {
            return Ok(());
        };
        if !cpu_highlights(self.paper) {
            // Ordered native paths blend against the live opaque page scene.
            // Annotation edits therefore leave PDF raster/cache identities intact.
            self.highlight_composite = HighlightCompositeEvidence {
                annotation_revision: snapshot.revision,
                ..HighlightCompositeEvidence::default()
            };
            return Ok(());
        }
        {
            let coordinate_spaces = (0..self.page_sizes.len())
                .map(|page_index| {
                    self.annotation_page_coordinate_space(page_index as u32)
                        .ok_or_else(|| "thumbnail coordinate space is unavailable".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.compose_current_page_highlights(&snapshot.pens)?;
            let mut thumbnail_pixels = 0usize;
            for thumbnail in &mut self.thumbnails {
                // A thumbnail of the other paper, until it is drawn again.
                if !cpu_highlights(thumbnail.paper) {
                    continue;
                }
                let mut composited = thumbnail.base_raster.clone();
                thumbnail.highlight_pixels = composited.precompose_highlights(
                    thumbnail.page_index,
                    coordinate_spaces[thumbnail.page_index as usize],
                    0.,
                    0.,
                    (
                        f64::from(thumbnail.base_raster.width()),
                        f64::from(thumbnail.base_raster.height()),
                    ),
                    &snapshot.pens,
                    thumbnail.paper,
                )?;
                thumbnail_pixels = thumbnail_pixels.saturating_add(thumbnail.highlight_pixels);
                let previous =
                    std::mem::replace(&mut thumbnail.image, composited.into_render_image()?);
                self.retired_images.push(previous);
            }
            self.highlight_composite.annotation_revision = snapshot.revision;
            self.highlight_composite.thumbnail_pixels = thumbnail_pixels;
            let highlights = composed_highlights(&snapshot.pens);
            if self.composed_highlights.as_ref() != Some(&highlights) {
                // Tiles carry the highlights too. Their identities include the
                // raster revision, so in-flight results from the prior
                // highlights are rejected; the tiles on screen stay until
                // their replacements arrive rather than blanking the page.
                self.highlight_composite.viewer_tile_pixels = 0;
                self.for_each_viewer(DocumentViewerState::refresh_highlights);
                self.composed_highlights = Some(highlights);
            }
            Ok(())
        }
    }

    fn compose_current_page_highlights(
        &mut self,
        pens: &[crate::annotation_model::PenAnnotation],
    ) -> Result<(), String> {
        let current_page = self.current_image_page.unwrap_or(self.current_page);
        let current_coordinate_space = self
            .annotation_page_coordinate_space(current_page)
            .ok_or_else(|| "current page coordinate space is unavailable".to_owned())?;
        let mut current_pixels = 0;
        if let Some(base) = self.current_base_raster.clone() {
            let mut composited = base.clone();
            current_pixels = composited.precompose_highlights(
                current_page,
                current_coordinate_space,
                0.,
                0.,
                (f64::from(base.width()), f64::from(base.height())),
                pens,
                self.current_base_paper,
            )?;
            if let Some(previous) = self.current_image.replace(composited.into_render_image()?) {
                self.retired_images.push(previous);
            }
        }
        self.highlight_composite.current_page_pixels = current_pixels;
        Ok(())
    }

    pub(crate) fn sync_image_assets(&mut self) -> Result<Vec<Arc<RenderImage>>, String> {
        let mut assets =
            self.annotations
                .snapshot(self.id.value())
                .map(|snapshot| {
                    snapshot
                        .images
                        .iter()
                        .map(|image| (image.asset().clone(), image.opacity()))
                        .chain(
                            snapshot.snapshots.iter().map(|annotation| {
                                (annotation.asset().clone(), annotation.opacity())
                            }),
                        )
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
        if let Some(asset) = self.annotations.image_asset() {
            assets.push((asset.clone(), IMAGE_PLACEMENT_PREVIEW_OPACITY));
        }
        let retained_ids = assets
            .iter()
            .map(|(asset, opacity)| annotation_image_cache_key(asset.id().as_str(), *opacity))
            .collect::<std::collections::HashSet<_>>();
        let removed_ids = self
            .image_assets
            .keys()
            .filter(|asset_id| !retained_ids.contains(*asset_id))
            .cloned()
            .collect::<Vec<_>>();
        let removed = removed_ids
            .into_iter()
            .filter_map(|asset_id| self.image_assets.remove(&asset_id))
            .collect::<Vec<_>>();
        for (asset, opacity) in assets {
            let cache_key = annotation_image_cache_key(asset.id().as_str(), opacity);
            if self.image_assets.contains_key(&cache_key) {
                continue;
            }
            let image = decoded_asset_render_image(&asset, opacity)
                .ok_or_else(|| "GPUI rejected the decoded annotation image".to_owned())?;
            self.image_assets.insert(cache_key, image);
        }
        Ok(removed)
    }

    pub(crate) fn release(&mut self) -> Result<Vec<Arc<RenderImage>>, String> {
        if let Some(resource) = self.resource.as_ref() {
            resource.close()?;
        }
        self.resource.take();
        self.release_temporary_source()?;
        self.generation = self.generation.saturating_add(1);
        self.close_split();
        self.viewer.close();
        Ok(self.image_assets.drain().map(|(_, image)| image).collect())
    }
}

impl Drop for NativeDocumentSession {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

/// Whether highlights are composed into the page rasters on the CPU (with
/// [`RasterSurface::precompose_highlights`]) rather than drawn by the GPU.
/// Windows and Linux always compose them. macOS draws Real highlights
/// with the Metal renderer's Multiply, and composes Dark highlights
/// (Screen) on the CPU, which needs no GPUI change.
pub(crate) fn cpu_highlights(paper: PaperAppearance) -> bool {
    !cfg!(target_os = "macos") || paper == PaperAppearance::Dark
}

/// The pens composed into page images: highlights.
fn composed_highlights(
    pens: &[crate::annotation_model::PenAnnotation],
) -> Vec<crate::annotation_model::PenAnnotation> {
    pens.iter()
        .filter(|pen| pen.tool() == crate::annotation_model::InkTool::Highlight)
        .cloned()
        .collect()
}

#[cfg(test)]
mod decoded_asset_upload_tests {
    use super::*;

    #[test]
    fn decoded_asset_upload_uses_bgra_without_changing_model_rgba_or_alpha_semantics() {
        let rgba = vec![240, 31, 9, 255, 7, 43, 211, 128, 83, 17, 149, 0];
        let asset = crate::annotation_model::DecodedRgbaAsset::new(3, 1, rgba.clone()).unwrap();
        let image = decoded_asset_render_image(&asset, 1.).unwrap();
        assert_eq!(
            image.as_bytes(0).unwrap(),
            &[9, 31, 240, 255, 211, 43, 7, 128, 149, 17, 83, 0]
        );
        let translucent = decoded_asset_render_image(&asset, 0.5).unwrap();
        assert_eq!(
            translucent.as_bytes(0).unwrap(),
            &[9, 31, 240, 128, 211, 43, 7, 64, 149, 17, 83, 0]
        );
        assert_eq!(
            asset.rgba(),
            rgba.as_slice(),
            "upload must not mutate saved/exported RGBA"
        );
    }

    #[test]
    fn recovery_preparation_allows_unbound_but_blocks_pending_and_failed() {
        assert_eq!(DocumentRecoveryPreparation::Unbound.edit_guard(), Ok(()));

        let state = DocumentRecoveryPreparation::Pending {
            generation: 4,
            source_kind: RecoverySourceKind::Opened,
        };
        assert!(state.edit_guard().unwrap_err().contains("still preparing"));

        let state = DocumentRecoveryPreparation::Failed {
            generation: 4,
            source_kind: RecoverySourceKind::Opened,
            message: "disk unavailable".into(),
        };
        let error = state.edit_guard().unwrap_err();
        assert!(error.contains("unavailable"));
        assert!(error.contains("disk unavailable"));
    }
}

#[cfg(test)]
mod page_turn_tests {
    use super::*;

    #[test]
    fn a_turn_with_no_picture_keeps_the_page_before_only_if_the_same_shape() {
        let sizes = [(100., 200.), (100., 201.), (200., 100.)];
        // Waiting on page 1, still holding page 0's picture.
        assert!(holds_previous_page(Some(1), 1, Some(0), &sizes));
        // Landscape after portrait would be stretched: not held.
        assert!(!holds_previous_page(Some(2), 2, Some(0), &sizes));
        // The page has its own picture, or no turn is waiting.
        assert!(!holds_previous_page(Some(1), 1, Some(1), &sizes));
        assert!(!holds_previous_page(None, 1, Some(0), &sizes));
        assert!(!holds_previous_page(Some(1), 1, None, &sizes));
    }

    #[test]
    fn pages_are_drawn_ahead_at_their_size_on_screen_within_bounds() {
        assert_eq!(adjacent_render_width(1_203.2), 1_204);
        assert_eq!(adjacent_render_width(300.), DEFAULT_PAGE_RENDER_WIDTH);
        assert_eq!(adjacent_render_width(9_000.), MAX_ADJACENT_RENDER_WIDTH);
    }
}

#[cfg(test)]
mod dark_pages_tests {
    use super::*;

    fn raster() -> RasterSurface {
        RasterSurface::new(4, 4, vec![0xff; 64]).unwrap()
    }

    fn shown_session() -> NativeDocumentSession {
        let mut session =
            NativeDocumentSession::opening(DocumentId::new(7), PathBuf::from("dark.pdf"), 1);
        session.source_page_rotations = vec![PageRotation::Degrees0; 2];
        session.current_page = 0;
        session.current_image_page = Some(0);
        session.current_base_raster = Some(raster());
        session
    }

    /// Dark pages: an adjacent page image drawn for one paper never stands
    /// in for the other, and the switch reaches the viewer.
    #[test]
    fn a_paper_switch_separates_adjacent_page_images() {
        let mut session = shown_session();
        let real = session.adjacent_page_key(1).unwrap();
        assert_eq!(real.paper, PaperAppearance::Real);
        assert!(session.set_paper(PaperAppearance::Dark));
        assert!(!session.set_paper(PaperAppearance::Dark), "no change");
        let dark = session.adjacent_page_key(1).unwrap();
        assert_eq!(dark.paper, PaperAppearance::Dark);
        assert_ne!(real, dark);
        // An image drawn for the Real key is not kept beside a Dark page.
        let image = raster().into_render_image().unwrap();
        assert!(!session.keep_adjacent_page_image(1, real, raster(), image, true));
        let image = raster().into_render_image().unwrap();
        assert!(session.keep_adjacent_page_image(1, dark, raster(), image, true));
        assert!(session.adjacent_page_image(1).is_some());
        assert!(session.set_paper(PaperAppearance::Real));
        assert!(session.adjacent_page_image(1).is_none());
    }

    /// Copies cut from the page on screen (Snapshot fallback, Signature
    /// "From the page") take real colours only: never a Dark page image.
    #[test]
    fn only_a_real_page_image_can_be_cut_for_a_copy() {
        let mut session = shown_session();
        assert!(session.real_base_raster_of(0).is_some());
        session.set_paper(PaperAppearance::Dark);
        // Until the page is drawn again, the image on screen is still real.
        assert!(session.real_base_raster_of(0).is_some());
        session.current_base_paper = PaperAppearance::Dark;
        assert!(session.real_base_raster_of(0).is_none());
        assert!(session.base_raster_of(0).is_some(), "it still shows");
    }

    /// macOS draws Real highlights on the GPU and composes Dark highlights
    /// on the CPU, as Windows and Linux always do.
    #[test]
    fn dark_highlights_are_composed_on_the_cpu_on_every_platform() {
        assert!(cpu_highlights(PaperAppearance::Dark));
        assert_eq!(
            cpu_highlights(PaperAppearance::Real),
            !cfg!(target_os = "macos")
        );
    }

    /// A blank page added while Dark pages is on shows dark paper in its
    /// thumbnail.
    #[test]
    fn paper_thumbnails_record_their_paper() {
        let mut session = shown_session();
        session.set_paper(PaperAppearance::Dark);
        let image = raster().into_render_image().unwrap();
        session
            .present_thumbnail(
                0,
                PageRotation::Degrees0,
                PaperAppearance::Dark,
                raster(),
                image,
            )
            .unwrap();
        assert_eq!(session.thumbnail(0).unwrap().paper, PaperAppearance::Dark);
    }
}
