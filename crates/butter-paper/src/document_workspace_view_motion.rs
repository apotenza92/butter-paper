//! Zoom, Fit Width and Fit Page move the view to its new zoom over a short
//! motion instead of in one frame.
//!
//! Each frame sets an in-between zoom and the page point at the view centre,
//! through the same anchored-zoom path that pinch zoom uses. That path keeps
//! the pages drawn from the tiles they have while new ones render. When the
//! motion ends, the command itself runs, so the final view is exactly the one
//! the command gives without motion. With reduce motion set, the command runs
//! at once.
//!
//! The motion heads for where the command puts the view: a fit frames the
//! page (in Two Pages its row) as the fit does. It zooms about the one view
//! point that stays still from the start to the end, so the pages move in a
//! straight line and the last frame is the command's own.
//!
//! A command during the motion goes on from where the view is: it starts
//! again only when it changes where the motion ends. A view switch or a
//! window resize changes the layout under the motion, which then heads for
//! its end in the new layout. Input that moves the view itself (the wheel,
//! a pinch) stops the motion where it is; a page turn, a scroll key or a
//! Split View pane change first carries out the command at once.
//!
//! A discrete mouse wheel's zoom moves the same way, about the pointer: each
//! frame keeps the page point under the pointer in place. A notch during the
//! motion goes on from the zoom the motion heads for.

use super::*;
use crate::zoom_anchor::ZoomAnchor;

/// The view's motion: the stock Sidebar's length, with the dropdowns'
/// ease-out curve, so the view settles into place.
pub(super) const VIEW_MOTION_DURATION: Duration = Duration::from_millis(200);

/// The command a view motion carries out when it ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ViewMotionEnd {
    Zoom {
        mode: PageViewMode,
        zoom_percent: f32,
    },
    Fit(ViewerFitPreset),
    /// The fit in force again, after a view switch: Fit Width keeps the
    /// page point at the top of the view in place, as a refit after a
    /// resize does, and Fit Page the one at the view centre.
    Refit(ViewerFitPreset),
    /// A pan across at the same zoom, after a switch into a two-page view
    /// laid the pages out again: the view comes back within the pages'
    /// left and right edges, so a row narrower than the view shows centred.
    WithinPagesAcross,
    /// A mouse wheel zoom, about the page point at `anchor`.
    WheelZoom {
        zoom_percent: f32,
        anchor: ZoomAnchor,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ViewMotion {
    pub(super) document_id: DocumentId,
    page: usize,
    from_zoom: f32,
    to_zoom: f32,
    /// The page point at the view centre at the start and at the end.
    from_fraction: (f32, f32),
    to_fraction: (f32, f32),
    started: Instant,
    end: ViewMotionEnd,
    /// The page point that stays at one view point while the zoom moves,
    /// and that view point: the pointer for a wheel zoom, or the still
    /// point between the start and the end view. Without it (a motion with
    /// almost no zoom), the page point at the view centre moves in a line.
    pivot: Option<((f32, f32), (f32, f32))>,
    /// The view size the motion was planned for.
    viewport_size: (f32, f32),
}

impl ViewMotion {
    /// The zoom and the page point at a view point, `progress` of the way:
    /// at the pivot, or else at the view centre (`None`).
    fn sample(&self, progress: f32) -> (f32, (f32, f32), Option<(f32, f32)>) {
        let eased = gpui_component::animation::ease_out_cubic(progress.clamp(0., 1.));
        // Zoom moves by equal ratios, so zooming in and out feel alike.
        let zoom = self.from_zoom * (self.to_zoom / self.from_zoom).powf(eased);
        if let Some((fraction, viewport_point)) = self.pivot {
            return (zoom, fraction, Some(viewport_point));
        }
        let fraction = (
            self.from_fraction.0 + (self.to_fraction.0 - self.from_fraction.0) * eased,
            self.from_fraction.1 + (self.to_fraction.1 - self.from_fraction.1) * eased,
        );
        (zoom, fraction, None)
    }

    /// Whether `other`, a command given while this motion runs, ends where
    /// this motion ends. In the same layout, the fit this motion carries
    /// out chosen again does: a refit then keeps the page point it holds.
    /// After the layout changed (`layout_changed`), the ends must match.
    fn same_end(&self, other: &ViewMotion, layout_changed: bool) -> bool {
        // A refit ends in the fit chosen again, by the same command.
        let command = |end: ViewMotionEnd| match end {
            ViewMotionEnd::Refit(preset) => ViewMotionEnd::Fit(preset),
            end => end,
        };
        if self.document_id != other.document_id || command(self.end) != command(other.end) {
            return false;
        }
        if !layout_changed && matches!(other.end, ViewMotionEnd::Fit(_)) {
            return true;
        }
        self.page == other.page
            && (self.to_zoom - other.to_zoom).abs() < 0.01
            && (self.to_fraction.0 - other.to_fraction.0).abs() < 0.001
            && (self.to_fraction.1 - other.to_fraction.1).abs() < 0.001
    }
}

/// The still point of a zoom from `from_zoom` to `to_zoom` that moves the
/// page point at the view centre `centre` from `from_fraction` to
/// `to_fraction`: the page point, and the view point where it stays. The
/// page is `page_size` on screen at `from_zoom`. `None` when the zoom
/// hardly changes, as the point is then far outside the view.
fn zoom_pivot(
    page_size: (f32, f32),
    centre: (f32, f32),
    from_zoom: f32,
    to_zoom: f32,
    from_fraction: (f32, f32),
    to_fraction: (f32, f32),
) -> Option<((f32, f32), (f32, f32))> {
    let ratio = to_zoom / from_zoom;
    if !ratio.is_finite() || ratio.ln().abs() < 0.01 {
        return None;
    }
    // A page point f at view point p at both zooms: with the page's left
    // edge at centre - from * size, p = left + f * size, and the same at
    // the end with size * ratio.
    let axis = |size: f32, centre: f32, from: f32, to: f32| {
        (
            (from - to * ratio) / (1. - ratio),
            centre + size * ratio * (from - to) / (1. - ratio),
        )
    };
    let (fx, px) = axis(page_size.0, centre.0, from_fraction.0, to_fraction.0);
    let (fy, py) = axis(page_size.1, centre.1, from_fraction.1, to_fraction.1);
    Some(((fx, fy), (px, py)))
}

impl DocumentWorkspace {
    /// Starts moving the view of `document_id` toward `end`, from where it
    /// is now, as a command during a motion does. A motion already heading
    /// for the same end goes on as it is. Returns false when the command
    /// must run at once instead: reduce motion is set, the view has no
    /// layout yet, the page mode changes, or nothing would move. A motion
    /// of the document still running then stops, as the command replaces it.
    pub(super) fn begin_view_motion(
        &mut self,
        document_id: DocumentId,
        end: ViewMotionEnd,
        cx: &mut Context<Self>,
    ) -> bool {
        self.start_view_motion(document_id, end, false, cx)
    }

    /// `begin_view_motion`, after the layout changed under any motion
    /// running when `layout_changed`.
    fn start_view_motion(
        &mut self,
        document_id: DocumentId,
        end: ViewMotionEnd,
        layout_changed: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.finishing_view_motion || cx.reduce_motion() {
            return false;
        }
        let Some(motion) = self.plan_view_motion(document_id, end, cx) else {
            if self
                .view_motion
                .is_some_and(|running| running.document_id == document_id)
            {
                self.view_motion = None;
            }
            return false;
        };
        if self
            .view_motion
            .is_some_and(|running| running.same_end(&motion, layout_changed))
        {
            return true;
        }
        self.view_motion = Some(motion);
        self.view_motions_started = self.view_motions_started.saturating_add(1);
        cx.notify();
        true
    }

    /// The motion from the view of `document_id` now to `end`, or `None`
    /// when there is none to make.
    fn plan_view_motion(
        &self,
        document_id: DocumentId,
        end: ViewMotionEnd,
        cx: &mut Context<Self>,
    ) -> Option<ViewMotion> {
        let session = self.session(document_id, cx)?.read(cx);
        if !matches!(session.status, NativeDocumentStatus::Ready) {
            return None;
        }
        let plan = session.viewer.plan_snapshot()?;
        let (width, height) = session.view_state.viewport_size()?;
        let from_zoom = session.view_state.zoom_percent();
        let scroll = session.viewer.logical_scroll();
        let centre = (scroll.0 + width / 2., scroll.1 + height / 2.);
        let rect_of = |page: usize| {
            let rect = plan
                .page_layouts
                .iter()
                .find(|layout| layout.page == page)?
                .logical_rect;
            (rect.width > 0. && rect.height > 0.).then_some(rect)
        };
        let fraction_on = |rect: crate::viewer::Rect| {
            (
                (centre.0 - rect.x) / rect.width,
                (centre.1 - rect.y) / rect.height,
            )
        };
        let (page, from_fraction, to_fraction, to_zoom) = match end {
            ViewMotionEnd::Zoom { mode, zoom_percent } => {
                if mode != session.view_state.mode() {
                    return None;
                }
                // A zoom command keeps the page point at the view centre.
                let anchor = session.viewport_centre_anchor()?;
                (
                    anchor.page,
                    anchor.page_fraction,
                    anchor.page_fraction,
                    crate::native_document_view_state::clamp_zoom_percent(zoom_percent),
                )
            }
            // Started by begin_wheel_zoom_motion only.
            ViewMotionEnd::WheelZoom { .. } => return None,
            ViewMotionEnd::WithinPagesAcross => {
                let page = session.current_page as usize;
                let rect = rect_of(page)?;
                let from_fraction = fraction_on(rect);
                // As `anchored_scroll` clamps a view held within the pages.
                let across = scroll.0.clamp(0., (plan.total_width - width).max(0.));
                (
                    page,
                    from_fraction,
                    ((across + width / 2. - rect.x) / rect.width, from_fraction.1),
                    from_zoom,
                )
            }
            ViewMotionEnd::Fit(preset) | ViewMotionEnd::Refit(preset) => {
                let page = session.current_page as usize;
                // In Two Pages a fit fits the row.
                let page_size = session.fit_size(page as u32)?;
                let rect = rect_of(page)?;
                let from_fraction = fraction_on(rect);
                let mut fitted = session.view_state.clone();
                fitted.set_fit_preset(preset);
                fitted.update_viewport(width, height, page_size);
                let to_zoom = fitted.zoom_percent();
                // The page point that stays at a height of the view, and
                // that height.
                let held = match (end, preset) {
                    (ViewMotionEnd::Refit(_), ViewerFitPreset::Width) => {
                        ((scroll.1 - rect.y) / rect.height, 0.)
                    }
                    _ => (from_fraction.1, height / 2.),
                };
                (
                    page,
                    from_fraction,
                    fit_end_fraction(
                        preset,
                        rect,
                        crate::document_viewer::frame_rect(
                            &plan.page_layouts,
                            page,
                            session.view_state.mode(),
                            plan.total_width,
                        )?,
                        plan.total_height,
                        height,
                        to_zoom / from_zoom,
                        held,
                    ),
                    to_zoom,
                )
            }
        };
        let still = (to_zoom - from_zoom).abs() < 0.01
            && (to_fraction.0 - from_fraction.0).abs() < 0.0001
            && (to_fraction.1 - from_fraction.1).abs() < 0.0001;
        if still || from_zoom <= 0. || to_zoom <= 0. {
            return None;
        }
        let rect = rect_of(page)?;
        Some(ViewMotion {
            document_id,
            page,
            from_zoom,
            to_zoom,
            from_fraction,
            to_fraction,
            started: cx.background_executor().now(),
            end,
            pivot: zoom_pivot(
                (rect.width, rect.height),
                (width / 2., height / 2.),
                from_zoom,
                to_zoom,
                from_fraction,
                to_fraction,
            ),
            viewport_size: (width, height),
        })
    }

    /// The zoom a wheel zoom of `document_id` still moving heads for.
    pub(super) fn wheel_zoom_target(&self, document_id: DocumentId) -> Option<f32> {
        let motion = self.view_motion?;
        match motion.end {
            ViewMotionEnd::WheelZoom { zoom_percent, .. } if motion.document_id == document_id => {
                Some(zoom_percent)
            }
            _ => None,
        }
    }

    /// Where a motion of `document_id` still running ends: its zoom, and
    /// the fit it ends in. The toolbar shows it, and Zoom In and Zoom Out
    /// step from it, so quick presses each add a step.
    pub fn view_motion_target(
        &self,
        document_id: DocumentId,
    ) -> Option<(f32, Option<ViewerFitPreset>)> {
        let motion = self
            .view_motion
            .filter(|motion| motion.document_id == document_id)?;
        Some(match motion.end {
            ViewMotionEnd::Fit(preset) | ViewMotionEnd::Refit(preset) => {
                (motion.to_zoom, Some(preset))
            }
            ViewMotionEnd::WithinPagesAcross => (motion.to_zoom, None),
            ViewMotionEnd::Zoom { zoom_percent, .. }
            | ViewMotionEnd::WheelZoom { zoom_percent, .. } => (
                crate::native_document_view_state::clamp_zoom_percent(zoom_percent),
                None,
            ),
        })
    }

    /// How many view motions have started, for tests: a command that goes
    /// on with the motion already running starts none.
    pub fn view_motions_started(&self) -> usize {
        self.view_motions_started
    }

    /// Starts moving the view of `document_id` from `from_zoom` to
    /// `to_zoom`, keeping the page point under `position` (the pointer) in
    /// place. Returns false when the zoom must apply at once instead: reduce
    /// motion is set, the view has no layout yet, or no page is under the
    /// pointer.
    pub(super) fn begin_wheel_zoom_motion(
        &mut self,
        document_id: DocumentId,
        position: gpui::Point<Pixels>,
        from_zoom: f32,
        to_zoom: f32,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.finishing_view_motion || cx.reduce_motion() {
            return false;
        }
        let Some(bounds) = self.viewport_bounds.get(&document_id).copied() else {
            return false;
        };
        let Some(painted_scroll) = self.viewport_painted_scroll.get(&document_id).copied() else {
            return false;
        };
        let Some(viewport_size) = self
            .session(document_id, cx)
            .and_then(|session| session.read(cx).view_state.viewport_size())
        else {
            return false;
        };
        let local = (
            f32::from(position.x - bounds.origin.x),
            f32::from(position.y - bounds.origin.y),
        );
        let Some(anchor) = self
            .viewport_painted_layouts
            .get(&document_id)
            .and_then(|layouts| crate::zoom_anchor::zoom_anchor_at(layouts, painted_scroll, local))
        else {
            return false;
        };
        let to_zoom = crate::native_document_view_state::clamp_zoom_percent(to_zoom);
        if from_zoom <= 0. || (to_zoom - from_zoom).abs() < 0.01 {
            return false;
        }
        self.view_motion = Some(ViewMotion {
            document_id,
            page: anchor.page,
            from_zoom,
            to_zoom,
            from_fraction: anchor.page_fraction,
            to_fraction: anchor.page_fraction,
            started: cx.background_executor().now(),
            end: ViewMotionEnd::WheelZoom {
                zoom_percent: to_zoom,
                anchor,
            },
            pivot: Some((anchor.page_fraction, anchor.viewport_point)),
            viewport_size,
        });
        self.view_motions_started = self.view_motions_started.saturating_add(1);
        // The first frame of the motion is drawn at the zoom shown now.
        if let Some(session) = self.session(document_id, cx).cloned() {
            session.update(cx, |session, _| {
                session.view_state.set_manual_zoom(from_zoom);
            });
        }
        cx.notify();
        true
    }

    /// Stops a view motion where it is, for input that moves the view itself.
    pub(super) fn cancel_view_motion(&mut self) {
        self.view_motion = None;
    }

    /// Carries out the command of a motion of `document_id` still running
    /// at once, before a change that the motion would undo or fight: a page
    /// turn, a scroll key, a Split View pane change.
    pub(super) fn finish_view_motion(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        let Some(motion) = self
            .view_motion
            .filter(|motion| motion.document_id == document_id)
        else {
            return;
        };
        self.view_motion = None;
        let device_scale = self
            .session(document_id, cx)
            .map_or(1., |session| session.read(cx).viewer.device_scale());
        self.complete_view_motion(motion, device_scale, cx);
    }

    /// After the layout of `document_id` changed under a motion still
    /// running (a view switch, a new view size), the motion heads for its
    /// end in the new layout, from where the view is now.
    pub(super) fn retarget_view_motion(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        let Some(motion) = self
            .view_motion
            .filter(|motion| motion.document_id == document_id)
        else {
            return;
        };
        let Some(mode) = self
            .document_view_state(document_id, cx)
            .map(|state| state.mode())
        else {
            return;
        };
        match motion.end {
            // Zoom commands keep the page point at the view centre, and a
            // wheel zoom the one under the pointer, in any layout: the
            // zoom ends in the view now shown.
            ViewMotionEnd::Zoom { zoom_percent, .. } => {
                if let Some(motion) = &mut self.view_motion {
                    motion.end = ViewMotionEnd::Zoom { mode, zoom_percent };
                }
            }
            ViewMotionEnd::WheelZoom { .. } => {}
            // The pan was planned for the layout replaced; the new view
            // places itself.
            ViewMotionEnd::WithinPagesAcross => self.view_motion = None,
            // A fit fits the new layout.
            ViewMotionEnd::Fit(preset) | ViewMotionEnd::Refit(preset) => {
                if !self.start_view_motion(document_id, ViewMotionEnd::Fit(preset), true, cx) {
                    self.set_fit_preset(document_id, preset, cx);
                }
            }
        }
    }

    /// Carries out a motion's command, the view's exact end.
    fn complete_view_motion(
        &mut self,
        motion: ViewMotion,
        device_scale: f32,
        cx: &mut Context<Self>,
    ) {
        self.finishing_view_motion = true;
        match motion.end {
            ViewMotionEnd::Zoom { mode, zoom_percent } => {
                self.set_view_configuration(motion.document_id, mode, zoom_percent, cx);
            }
            ViewMotionEnd::Fit(preset) | ViewMotionEnd::Refit(preset) => {
                self.set_fit_preset(motion.document_id, preset, cx);
            }
            ViewMotionEnd::WithinPagesAcross => {
                let anchor = ZoomAnchor {
                    page: motion.page,
                    page_fraction: motion.to_fraction,
                    viewport_point: (motion.viewport_size.0 / 2., motion.viewport_size.1 / 2.),
                    within_content_across: true,
                };
                self.place_view_at_once(
                    motion.document_id,
                    motion.to_zoom,
                    anchor,
                    device_scale,
                    cx,
                );
            }
            ViewMotionEnd::WheelZoom {
                zoom_percent,
                anchor,
            } => {
                self.place_view_at_once(motion.document_id, zoom_percent, anchor, device_scale, cx);
            }
        }
        self.finishing_view_motion = false;
    }

    /// Shows `document_id` at `zoom_percent` with the page point of
    /// `anchor` at its view point, at once.
    fn place_view_at_once(
        &mut self,
        document_id: DocumentId,
        zoom_percent: f32,
        anchor: ZoomAnchor,
        device_scale: f32,
        cx: &mut Context<Self>,
    ) {
        if let Some(session) = self.session(document_id, cx).cloned() {
            session.update(cx, |session, cx| {
                session.view_state.set_manual_zoom(zoom_percent);
                session.pending_page_frame = None;
                session.pending_zoom_anchor = Some(anchor);
                session
                    .viewer
                    .configure(session.view_state.mode(), zoom_percent);
                cx.notify();
            });
            if let Some((width, height)) = session.read(cx).view_state.viewport_size() {
                let _ = self.refresh_viewport_async(document_id, width, height, device_scale, cx);
            }
        }
    }

    /// Moves the view one frame on. Called while rendering; asks for the next
    /// frame until the motion ends, then carries out its command.
    pub(super) fn step_view_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut motion) = self.view_motion else {
            return;
        };
        let now = cx.background_executor().now();
        let progress = now.saturating_duration_since(motion.started).as_secs_f32()
            / VIEW_MOTION_DURATION.as_secs_f32();
        let active = self.active_document_id == Some(motion.document_id);
        if progress >= 1. || !active || cx.reduce_motion() {
            self.view_motion = None;
            self.complete_view_motion(motion, window.scale_factor(), cx);
            return;
        }
        let Some(session) = self.session(motion.document_id, cx).cloned() else {
            self.view_motion = None;
            return;
        };
        let Some((width, height)) = session.read(cx).view_state.viewport_size() else {
            self.view_motion = None;
            return;
        };
        // The view changed size: a fit heads for its fit at the new size,
        // from where the view is now.
        if (width, height) != motion.viewport_size {
            if let ViewMotionEnd::Fit(preset) | ViewMotionEnd::Refit(preset) = motion.end {
                self.view_motion = None;
                self.set_fit_preset(motion.document_id, preset, cx);
            } else if let Some(running) = &mut self.view_motion {
                running.viewport_size = (width, height);
            }
            match self.view_motion {
                Some(running) => motion = running,
                None => return,
            }
        }
        let progress = now.saturating_duration_since(motion.started).as_secs_f32()
            / VIEW_MOTION_DURATION.as_secs_f32();
        let (zoom, fraction, viewport_point) = motion.sample(progress);
        session.update(cx, |session, cx| {
            session.view_state.set_manual_zoom(zoom);
            session.pending_zoom_anchor = Some(ZoomAnchor {
                page: motion.page,
                page_fraction: fraction,
                viewport_point: viewport_point.unwrap_or((width / 2., height / 2.)),
                within_content_across: false,
            });
            session
                .viewer
                .configure(session.view_state.mode(), session.view_state.zoom_percent());
            cx.notify();
        });
        let _ = self.refresh_viewport_async(
            motion.document_id,
            width,
            height,
            window.scale_factor(),
            cx,
        );
        window.request_animation_frame();
    }
}

/// The page point at the view centre when a fit ends, on the page `rect`
/// laid out now, `ratio` being the fit's zoom over the zoom now. As the fit
/// does, it centres `frame` (the page, or its row in Two Pages) across,
/// and Fit Page also down; Fit Width keeps the page's height `held.0` at
/// the view's height `held.1`. Down, the view then stays on the pages and
/// their edge room, or centres them when they fit. The layout grows with
/// the zoom, all but its edge room, so the page points stay where they are
/// on the pages.
fn fit_end_fraction(
    preset: ViewerFitPreset,
    rect: crate::viewer::Rect,
    frame: crate::viewer::Rect,
    total_height: f32,
    viewport_height: f32,
    ratio: f32,
    held: (f32, f32),
) -> (f32, f32) {
    let room = crate::viewer::PAGE_EDGE_ROOM;
    let across = (frame.x + frame.width / 2. - rect.x) / rect.width;
    let grown = |y: f32| room + (y - room) * ratio;
    let page_top = grown(rect.y);
    let page_height = rect.height * ratio;
    let centre = match preset {
        ViewerFitPreset::Page => grown(frame.y) + frame.height * ratio / 2.,
        ViewerFitPreset::Width => page_top + held.0 * page_height + viewport_height / 2. - held.1,
    };
    let total = 2. * room + (total_height - 2. * room) * ratio;
    let scroll = centre - viewport_height / 2.;
    let scroll = if total > viewport_height {
        scroll.clamp(0., total - viewport_height)
    } else {
        (total - viewport_height) / 2.
    };
    (
        across,
        (scroll + viewport_height / 2. - page_top) / page_height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_motion_moves_zoom_by_ratio_and_the_centre_point_in_a_line() {
        let motion = ViewMotion {
            document_id: DocumentId::new(1),
            page: 0,
            from_zoom: 50.,
            to_zoom: 200.,
            from_fraction: (0.2, 0.4),
            to_fraction: (0.5, 0.4),
            started: Instant::now(),
            end: ViewMotionEnd::Fit(ViewerFitPreset::Width),
            pivot: None,
            viewport_size: (800., 600.),
        };
        assert_eq!(motion.sample(0.), (50., (0.2, 0.4), None));
        let (zoom, (x, y), _) = motion.sample(1.);
        assert!((zoom - 200.).abs() < 0.001 && (x - 0.5).abs() < 0.0001 && y == 0.4);
        // Half-way along the eased curve, the zoom is the geometric mean of
        // the ends at the same point as the centre is along its line.
        let eased = gpui_component::animation::ease_out_cubic(0.5);
        let (zoom, (x, _), _) = motion.sample(0.5);
        assert!((zoom - 50. * 4f32.powf(eased)).abs() < 0.01);
        assert!((x - (0.2 + 0.3 * eased)).abs() < 0.0001);
    }

    #[test]
    fn a_zoom_pivot_is_where_the_page_point_stays_at_both_ends() {
        let (size, centre) = ((600., 800.), (500., 400.));
        let (from, to) = ((0.3, 0.6), (0.5, 0.5));
        let ((fx, fy), (px, py)) = zoom_pivot(size, centre, 100., 50., from, to).unwrap();
        // The page's top-left on screen with `fraction` at the view centre.
        let corner = |fraction: (f32, f32), scale: f32| {
            (
                centre.0 - fraction.0 * size.0 * scale,
                centre.1 - fraction.1 * size.1 * scale,
            )
        };
        for (fraction, scale) in [(from, 1.), (to, 0.5)] {
            let (left, top) = corner(fraction, scale);
            assert!((left + fx * size.0 * scale - px).abs() < 0.01);
            assert!((top + fy * size.1 * scale - py).abs() < 0.01);
        }
        // With hardly any zoom, the centre point moves in a line instead.
        assert!(zoom_pivot(size, centre, 100., 100.5, from, to).is_none());
    }

    #[test]
    fn a_fit_ends_with_its_frame_centred() {
        use crate::viewer::{PAGE_EDGE_ROOM as R, Rect};
        // The left page of a row, the row twice as wide, at half the fit.
        let rect = Rect::new(R + 100., R + 900., 300., 400.);
        let row = Rect::new(R + 100., R + 900., 620., 400.);
        let (x, y) = fit_end_fraction(
            ViewerFitPreset::Page,
            rect,
            row,
            2. * R + 4_000.,
            800.,
            2.,
            (0.5, 400.),
        );
        // The row's middle across, and the page's middle down, at the
        // view centre.
        assert!((x - (310. / 300.)).abs() < 0.0001, "{x}");
        assert!((y - 0.5).abs() < 0.0001, "{y}");
        // Fit Width keeps the page point at the top of the view, unless
        // that leaves the view above the first page.
        let (_, y) = fit_end_fraction(
            ViewerFitPreset::Width,
            rect,
            row,
            2. * R + 4_000.,
            800.,
            2.,
            (0.25, 0.),
        );
        assert!((y - (0.25 + 400. / 800.)).abs() < 0.0001, "{y}");
        // The first page's top edge held 300 px down the view: zoomed out,
        // the view stays on the pages, at their top edge room.
        let first = Rect::new(R + 100., R, 300., 400.);
        let (_, y) = fit_end_fraction(
            ViewerFitPreset::Width,
            first,
            first,
            2. * R + 4_000.,
            800.,
            0.5,
            (0., 300.),
        );
        assert!((y - (400. - R) / 200.).abs() < 0.0001, "{y}");
    }
}
