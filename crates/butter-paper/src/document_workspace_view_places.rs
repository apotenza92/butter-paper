//! Going to a place on a page: a followed link's destination, and Back and
//! Forward through the view's history.
//!
//! - A link's destination shows with its top edge near the top of the view
//!   and its left edge in view, in every page view and at the zoom in
//!   force. A destination near the bottom of the last page shows as far
//!   down as the pages scroll, still in view.
//! - The destination's line then flashes: a band over the text line at the
//!   destination (one line high when the page text is not known), which
//!   fades out over about a second. With reduce motion set, the band shows
//!   for a second and then goes, with no fade.
//! - A followed link and a page typed in the page field record the place
//!   the view left ([`crate::view_history`]); Back and Forward go to the
//!   recorded places, with the page point that was at the view's top-left
//!   corner there again, at the zoom it had.

use super::*;
use crate::native_document_view_state::ViewerZoomPreset;
use crate::pdf_links::PagePlace;
use crate::pdf_text_selection::{TextPosition, selection_quads};
use crate::view_history::ViewPlace;

/// How far below the top of the view a destination's top edge shows.
const DESTINATION_TOP_MARGIN: f32 = 24.;
/// How far inside the view's left edge a destination's left edge shows
/// when it was out of view.
const DESTINATION_LEFT_MARGIN: f32 = 24.;
/// How long the destination's band shows at full strength.
pub(super) const LINK_FLASH_HOLD: Duration = Duration::from_millis(200);
/// How long the band then fades out.
pub(super) const LINK_FLASH_FADE: Duration = Duration::from_millis(1_000);
/// With reduce motion set, how long the band shows before it goes at once.
pub(super) const LINK_FLASH_STILL: Duration = Duration::from_millis(1_000);
/// The band's height where the page text is not known, in points.
const FALLBACK_LINE_HEIGHT_PT: f64 = 14.;
/// Frames to wait for a page to be laid out before the place is given up.
const PLACE_FRAMES: u8 = 120;

/// How a place is put in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PlaceAim {
    /// A link's destination: its top edge near the top of the view, its
    /// left edge in view. Either edge can be unset.
    Destination { left: Option<f64>, top: Option<f64> },
    /// A recorded place: this page point at the view's top-left corner.
    Corner { x: f64, y: f64 },
}

/// A place to show once its page is laid out.
#[derive(Clone, Copy, Debug)]
pub(super) struct PendingPlace {
    document_id: DocumentId,
    page_index: u32,
    aim: PlaceAim,
    /// The destination flashes once it is shown.
    flash: bool,
    frames: u8,
}

/// The band flashing at a followed link's destination.
#[derive(Clone, Copy, Debug)]
pub(super) struct LinkFlash {
    document_id: DocumentId,
    page_index: u32,
    /// The band, in the page's user space.
    rect: PdfRect,
    /// The band covers a text line; else it is one line high and the page
    /// text is looked for again while the band shows.
    from_text: bool,
    left: Option<f64>,
    top: f64,
    started: Instant,
    /// With reduce motion set, a timer asks for the frame in which the
    /// band goes.
    end_timer: bool,
}

impl DocumentWorkspace {
    /// The place the active pane's view shows now, for its history.
    pub(super) fn current_view_place(
        &self,
        document_id: DocumentId,
        cx: &App,
    ) -> Option<ViewPlace> {
        let session = self.session(document_id, cx)?.read(cx);
        let page = session.current_page;
        let anchor = self
            .page_interactions
            .get(&(document_id, page))
            .zip(self.viewport_bounds.get(&document_id))
            .and_then(|(interaction, viewport)| {
                let local_x = f32::from(viewport.origin.x - interaction.bounds.origin.x);
                let local_y = f32::from(viewport.origin.y - interaction.bounds.origin.y);
                interaction
                    .transform
                    .point_from_local_pixels(f64::from(local_x), f64::from(local_y))
                    .ok()
                    .map(|point| (point.x, point.y))
            });
        Some(ViewPlace {
            page,
            anchor,
            zoom_percent: session.view_state.zoom_percent(),
            zoom_preset: session.view_state.zoom_preset(),
        })
    }

    /// A jump is about to leave the view's place: Back comes here.
    pub(super) fn record_view_jump(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        let Some(place) = self.current_view_place(document_id, cx) else {
            return;
        };
        if let Some(session) = self.session(document_id, cx).cloned() {
            session.update(cx, |session, _| {
                let arrangement = session.arranged_revision;
                session.view_history.record(place, arrangement);
            });
        }
    }

    /// Whether View ▸ Back has a place to go to in the active pane.
    pub fn can_navigate_back(&self, document_id: DocumentId, cx: &App) -> bool {
        self.session(document_id, cx).is_some_and(|session| {
            let session = session.read(cx);
            session.view_history.can_go_back(session.arranged_revision)
        })
    }

    /// Whether View ▸ Forward has a place to go to in the active pane.
    pub fn can_navigate_forward(&self, document_id: DocumentId, cx: &App) -> bool {
        self.session(document_id, cx).is_some_and(|session| {
            let session = session.read(cx);
            session
                .view_history
                .can_go_forward(session.arranged_revision)
        })
    }

    /// View ▸ Back: the place the last jump left. Returns whether there was
    /// one.
    pub fn navigate_back(&mut self, document_id: DocumentId, cx: &mut Context<Self>) -> bool {
        self.navigate_history(document_id, false, cx)
    }

    /// View ▸ Forward: the place Back left. Returns whether there was one.
    pub fn navigate_forward(&mut self, document_id: DocumentId, cx: &mut Context<Self>) -> bool {
        self.navigate_history(document_id, true, cx)
    }

    fn navigate_history(
        &mut self,
        document_id: DocumentId,
        forward: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.pending_text_box_editor.is_some() || self.pending_close_document_id.is_some() {
            return false;
        }
        let Some(current) = self.current_view_place(document_id, cx) else {
            return false;
        };
        let Some(session) = self.session(document_id, cx).cloned() else {
            return false;
        };
        let place = session.update(cx, |session, _| {
            let arrangement = session.arranged_revision;
            if forward {
                session.view_history.forward(current, arrangement)
            } else {
                session.view_history.back(current, arrangement)
            }
        });
        let Some(place) = place else {
            return false;
        };
        let page_count = session.read(cx).page_sizes.len() as u32;
        if page_count == 0 {
            return false;
        }
        let page = place.page.min(page_count - 1);
        self.restore_place_zoom(document_id, &place, cx);
        let aim = match place.anchor {
            Some((x, y)) => PlaceAim::Corner { x, y },
            None => PlaceAim::Destination {
                left: None,
                top: None,
            },
        };
        self.go_to_place(document_id, page, aim, false, cx);
        self.sync_active_viewer_toolbar(cx);
        cx.notify();
        true
    }

    /// The zoom a recorded place had, when the view's differs.
    fn restore_place_zoom(
        &mut self,
        document_id: DocumentId,
        place: &ViewPlace,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.document_view_state(document_id, cx) else {
            return;
        };
        match place.zoom_preset {
            ViewerZoomPreset::FitWidth if state.zoom_preset() != ViewerZoomPreset::FitWidth => {
                self.set_fit_preset(document_id, ViewerFitPreset::Width, cx);
            }
            ViewerZoomPreset::FitPage if state.zoom_preset() != ViewerZoomPreset::FitPage => {
                self.set_fit_preset(document_id, ViewerFitPreset::Page, cx);
            }
            ViewerZoomPreset::Manual
                if (state.zoom_percent() - place.zoom_percent).abs() >= 0.01 =>
            {
                self.set_view_configuration(document_id, state.mode(), place.zoom_percent, cx);
            }
            _ => {}
        }
    }

    /// Follows a link to a place on page `page_index` (as arranged): records
    /// the place the view leaves, shows the destination and flashes it.
    pub(super) fn follow_link_to_place(
        &mut self,
        document_id: DocumentId,
        page_index: u32,
        place: Option<PagePlace>,
        cx: &mut Context<Self>,
    ) {
        self.record_view_jump(document_id, cx);
        let aim = PlaceAim::Destination {
            left: place.and_then(|place| place.left),
            top: place.and_then(|place| place.top),
        };
        self.go_to_place(document_id, page_index, aim, true, cx);
    }

    /// Shows a place on page `page_index`: at once when the page is laid
    /// out, else after the view goes to the page.
    pub(super) fn go_to_place(
        &mut self,
        document_id: DocumentId,
        page_index: u32,
        aim: PlaceAim,
        flash: bool,
        cx: &mut Context<Self>,
    ) {
        self.link_flash = None;
        let pending = PendingPlace {
            document_id,
            page_index,
            aim,
            flash,
            frames: PLACE_FRAMES,
        };
        if self.place_settled(document_id, cx)
            && self
                .page_interactions
                .contains_key(&(document_id, page_index))
            && self.apply_place(pending, cx)
        {
            self.pending_place = None;
            return;
        }
        if !self.activate_thumbnail_page(document_id, page_index, cx) {
            self.pending_place = None;
            return;
        }
        self.pending_place = Some(pending);
        cx.notify();
    }

    /// Whether the view stays where it is: no page change, layout or
    /// motion on its way.
    fn place_settled(&self, document_id: DocumentId, cx: &App) -> bool {
        self.session(document_id, cx).is_some_and(|session| {
            let session = session.read(cx);
            session.pending_navigation_scroll.is_none()
                && session.pending_page_view_scroll.is_none()
                && session.pending_page_frame.is_none()
                && session.pending_zoom_anchor.is_none()
        }) && !self.navigation_in_flight.contains(&document_id)
            && self.view_motion.is_none()
    }

    /// After the view went to a place's page: once the page is laid out,
    /// shows the place on it. Called as a frame starts, before the frame's
    /// pages record where they are.
    pub(super) fn retry_pending_place(&mut self, cx: &mut Context<Self>) {
        let Some(mut pending) = self.pending_place else {
            return;
        };
        if self.active_document_id != Some(pending.document_id) {
            self.pending_place = None;
            return;
        }
        let shown = self
            .page_interactions
            .contains_key(&(pending.document_id, pending.page_index));
        if self.place_settled(pending.document_id, cx) && shown && self.apply_place(pending, cx) {
            self.pending_place = None;
            return;
        }
        pending.frames = pending.frames.saturating_sub(1);
        self.pending_place = (pending.frames > 0).then_some(pending);
        // Frames come only while something changes: ask for the next.
        if self.pending_place.is_some() {
            cx.notify();
        }
    }

    /// Scrolls the laid-out page so that the place shows as its aim says,
    /// and starts the flash. Returns false when the page or view is not
    /// laid out.
    fn apply_place(&mut self, pending: PendingPlace, cx: &mut Context<Self>) -> bool {
        let Some(interaction) = self
            .page_interactions
            .get(&(pending.document_id, pending.page_index))
            .copied()
        else {
            return false;
        };
        let Some(viewport) = self.viewport_bounds.get(&pending.document_id).copied() else {
            return false;
        };
        let Some(session) = self.session(pending.document_id, cx).cloned() else {
            return false;
        };
        let (scroll_x, scroll_y) = session.read(cx).view_state.scroll();
        let window_point = |x: f64, y: f64| {
            let local = interaction
                .transform
                .point_to_local_pixels(PdfPoint { x, y });
            (
                f32::from(interaction.bounds.origin.x) + local.x as f32,
                f32::from(interaction.bounds.origin.y) + local.y as f32,
            )
        };
        let page_rect = interaction.transform.page_rect();
        let (target_x, target_y, flash) = match pending.aim {
            PlaceAim::Corner { x, y } => {
                let (window_x, window_y) = window_point(x, y);
                (
                    scroll_x + window_x - f32::from(viewport.origin.x),
                    scroll_y + window_y - f32::from(viewport.origin.y),
                    None,
                )
            }
            PlaceAim::Destination { left, top } => {
                let Some(page_rect) = page_rect else {
                    return false;
                };
                let page_top = page_rect.y + page_rect.height;
                // A destination above or below the page shows its edge.
                let top = top.map(|top| top.clamp(page_rect.y, page_top));
                let left = left.map(|left| left.clamp(page_rect.x, page_rect.x + page_rect.width));
                let band = pending.flash.then(|| {
                    self.destination_band(
                        pending.document_id,
                        pending.page_index,
                        page_rect,
                        left,
                        top.unwrap_or(page_top),
                        cx,
                    )
                });
                // The point that must show: the band's top left, else the
                // destination's.
                let point_x = left.or(band.map(|(rect, _)| rect.x)).unwrap_or(page_rect.x);
                let point_y = top.unwrap_or(page_top);
                let (window_x, window_y) = window_point(point_x, point_y);
                let clearance =
                    DESTINATION_TOP_MARGIN.max(self.find_bar_clearance(pending.document_id));
                let mut target_y = scroll_y + window_y - f32::from(viewport.origin.y) - clearance;
                if top.is_none() {
                    // No top edge: the page's own top, with the edge room
                    // for its outline, as going to a page shows it.
                    let (_, page_window_top) = window_point(point_x, page_top);
                    target_y = scroll_y + page_window_top
                        - f32::from(viewport.origin.y)
                        - super::PAGE_EDGE_ROOM;
                }
                let viewport_left = f32::from(viewport.left());
                let viewport_right = f32::from(viewport.right());
                let target_x = if window_x < viewport_left + DESTINATION_LEFT_MARGIN
                    || window_x > viewport_right - DESTINATION_LEFT_MARGIN
                {
                    scroll_x + window_x - viewport_left - DESTINATION_LEFT_MARGIN
                } else {
                    scroll_x
                };
                (target_x, target_y, band)
            }
        };
        // Within the pages' scroll range where it can be: a destination
        // near the end shows with the last page's bottom at the view's.
        let target_y = match session.read(cx).viewer.plan_snapshot() {
            Some(plan) if matches!(pending.aim, PlaceAim::Destination { .. }) => {
                let viewport_height = f32::from(viewport.size.height);
                let high = (plan.total_height - viewport_height).max(0.);
                let low = scroll_y.min(0.).min(high);
                target_y.clamp(low, high)
            }
            _ => target_y,
        };
        if (target_x - scroll_x).abs() > 0.01 || (target_y - scroll_y).abs() > 0.01 {
            self.set_viewport_scroll(pending.document_id, target_x, target_y, cx);
        }
        if let (Some((rect, from_text)), PlaceAim::Destination { left, top }) = (flash, pending.aim)
        {
            let top = top.unwrap_or(page_rect.map_or(0., |page| page.y + page.height));
            self.link_flash = Some(LinkFlash {
                document_id: pending.document_id,
                page_index: pending.page_index,
                rect,
                from_text,
                left,
                top,
                started: cx.background_executor().now(),
                end_timer: false,
            });
        }
        cx.notify();
        true
    }

    /// The band to flash at a destination: the text line at it when the
    /// page text is known, else one line high across the page from the
    /// destination's left edge. Returns whether it is from the text.
    fn destination_band(
        &mut self,
        document_id: DocumentId,
        page_index: u32,
        page_rect: PdfRect,
        left: Option<f64>,
        top: f64,
        cx: &mut Context<Self>,
    ) -> (PdfRect, bool) {
        if let Some(rect) = self.destination_line(document_id, page_index, left, top, cx) {
            return (rect, true);
        }
        let x0 = left.unwrap_or(page_rect.x);
        let x1 = page_rect.x + page_rect.width;
        let y0 = (top - FALLBACK_LINE_HEIGHT_PT).max(page_rect.y);
        let rect = PdfRect {
            x: x0,
            y: y0,
            width: (x1 - x0).max(1.),
            height: (top - y0).max(1.),
        };
        (rect, false)
    }

    /// The text line a destination points at: the first line at or just
    /// below its top edge, right of its left edge, with the lines beside it
    /// in the same row.
    fn destination_line(
        &mut self,
        document_id: DocumentId,
        page_index: u32,
        left: Option<f64>,
        top: f64,
        cx: &mut Context<Self>,
    ) -> Option<PdfRect> {
        let (_, lines) = self.selectable_text(document_id, page_index, cx)?;
        let boxes = (0..lines.len())
            .filter_map(|line| {
                let end = lines[line].chars.len();
                let quads = selection_quads(
                    &lines,
                    TextPosition { line, index: 0 },
                    TextPosition { line, index: end },
                );
                super::find_bar::quads_box(&quads)
            })
            .filter(|bounds| bounds[3] > bounds[1] && bounds[2] > bounds[0])
            .filter(|bounds| left.is_none_or(|left| bounds[2] >= left - 2.))
            .collect::<Vec<_>>();
        destination_row(&boxes, top).map(|[x0, y0, x1, y1]| PdfRect {
            x: x0 - 2.,
            y: y0 - 1.5,
            width: x1 - x0 + 4.,
            height: y1 - y0 + 3.,
        })
    }

    /// The destination band this frame: its page, box and strength.
    pub(super) fn step_link_flash(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(DocumentId, u32, PdfRect, f32)> {
        let flash = self.link_flash?;
        let now = cx.background_executor().now();
        let elapsed = now.saturating_duration_since(flash.started);
        let Some(strength) = link_flash_strength(elapsed, cx.reduce_motion()) else {
            self.link_flash = None;
            return None;
        };
        // The page text can arrive while the band shows: the band moves to
        // the line.
        if !flash.from_text
            && let Some(rect) = self.destination_line(
                flash.document_id,
                flash.page_index,
                flash.left,
                flash.top,
                cx,
            )
            && let Some(shown) = self.link_flash.as_mut()
        {
            shown.rect = rect;
            shown.from_text = true;
        }
        if cx.reduce_motion() {
            // No fade: one frame more, when the band goes.
            if !flash.end_timer {
                if let Some(shown) = self.link_flash.as_mut() {
                    shown.end_timer = true;
                }
                let remaining = LINK_FLASH_STILL.saturating_sub(elapsed);
                cx.spawn(async move |workspace, cx| {
                    cx.background_executor().timer(remaining).await;
                    let _ = workspace.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        } else {
            window.request_animation_frame();
        }
        let flash = self.link_flash?;
        Some((flash.document_id, flash.page_index, flash.rect, strength))
    }

    /// The band flashing at a followed link's destination now: its page,
    /// its box in page space (left, bottom, right, top) and its strength
    /// from 1 to 0. `None` once it has gone.
    pub fn link_flash(&self, cx: &App) -> Option<(DocumentId, u32, [f64; 4], f32)> {
        let flash = self.link_flash?;
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(flash.started);
        let strength = link_flash_strength(elapsed, cx.reduce_motion())?;
        Some((
            flash.document_id,
            flash.page_index,
            [
                flash.rect.x,
                flash.rect.y,
                flash.rect.x + flash.rect.width,
                flash.rect.y + flash.rect.height,
            ],
            strength,
        ))
    }

    /// The active pane's viewport in window pixels, as last painted.
    pub fn viewport_window_bounds(&self, document_id: DocumentId) -> Option<Bounds<Pixels>> {
        self.viewport_bounds.get(&document_id).copied()
    }

    /// Whether a place is on its way to the view.
    pub fn place_pending(&self) -> bool {
        self.pending_place.is_some()
    }

    pub(super) fn navigate_active_history(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(document_id) = self.active_ready_document_id(cx) {
            if forward {
                self.navigate_forward(document_id, cx);
            } else {
                self.navigate_back(document_id, cx);
            }
        }
    }
}

/// How strongly the band shows `elapsed` after it began: full, then fading
/// out; with reduce motion, full until it goes. `None` once it has gone.
fn link_flash_strength(elapsed: Duration, reduce_motion: bool) -> Option<f32> {
    if reduce_motion {
        return (elapsed < LINK_FLASH_STILL).then_some(1.);
    }
    if elapsed < LINK_FLASH_HOLD {
        return Some(1.);
    }
    let progress = (elapsed - LINK_FLASH_HOLD).as_secs_f32() / LINK_FLASH_FADE.as_secs_f32();
    (progress < 1.).then(|| 1. - gpui_component::animation::ease_in_out_cubic(progress))
}

/// Of line boxes (left, bottom, right, top in page space), the row at a
/// destination's top edge: the nearest line whose top is at or below the
/// edge (a little above it too), within a few line heights, joined with the
/// lines beside it.
fn destination_row(boxes: &[[f64; 4]], top: f64) -> Option<[f64; 4]> {
    let first = boxes
        .iter()
        .filter_map(|bounds| {
            let height = bounds[3] - bounds[1];
            let below = top - bounds[3];
            (below >= -0.6 * height && below <= 2.5 * height).then_some((below.abs(), bounds))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let overlaps = |bounds: &[f64; 4]| {
        let overlap = bounds[3].min(first[3]) - bounds[1].max(first[1]);
        overlap > 0.5 * (bounds[3] - bounds[1]).min(first[3] - first[1])
    };
    Some(
        boxes
            .iter()
            .filter(|bounds| overlaps(bounds))
            .fold(*first, |row, bounds| {
                [
                    row[0].min(bounds[0]),
                    row[1].min(bounds[1]),
                    row[2].max(bounds[2]),
                    row[3].max(bounds[3]),
                ]
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_at_a_destination_is_the_line_at_or_below_its_top() {
        let boxes = [
            [72., 700., 300., 712.],
            // A label and its text, side by side.
            [72., 600., 90., 612.],
            [96., 599., 400., 611.],
            [72., 580., 400., 592.],
        ];
        // The top edge a little above the line, as generators write it.
        assert_eq!(destination_row(&boxes, 615.), Some([72., 599., 400., 612.]));
        // The top edge inside the line's box.
        assert_eq!(destination_row(&boxes, 608.), Some([72., 599., 400., 612.]));
        assert_eq!(destination_row(&boxes, 712.), Some([72., 700., 300., 712.]));
        // No line near the edge.
        assert_eq!(destination_row(&boxes, 300.), None);
    }

    #[test]
    fn the_flash_holds_then_fades_or_shows_still_with_reduce_motion() {
        assert_eq!(link_flash_strength(Duration::ZERO, false), Some(1.));
        let fading = link_flash_strength(LINK_FLASH_HOLD + LINK_FLASH_FADE / 2, false).unwrap();
        assert!(fading > 0. && fading < 1., "{fading}");
        assert_eq!(
            link_flash_strength(LINK_FLASH_HOLD + LINK_FLASH_FADE, false),
            None
        );
        assert_eq!(
            link_flash_strength(LINK_FLASH_STILL - Duration::from_millis(1), true),
            Some(1.)
        );
        assert_eq!(link_flash_strength(LINK_FLASH_STILL, true), None);
    }
}
