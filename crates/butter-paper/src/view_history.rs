//! Back and Forward through a view's big jumps, as in a web browser.
//!
//! A jump (a followed link, a page typed in the page field) records the
//! place the view left. Back goes to the last place left and keeps the
//! place it leaves for Forward; a new jump clears the Forward places.
//! Scrolling, zooming and page turns record nothing. Each Split View pane
//! keeps its own history. A change to the page arrangement (an inserted,
//! deleted, moved or duplicated page) clears the history, because its page
//! numbers can then show other pages.

use crate::native_document_view_state::ViewerZoomPreset;

/// The most places each direction keeps.
pub const VIEW_HISTORY_LIMIT: usize = 100;

/// Where a view was: its page, the page point at the view's top-left
/// corner, and its zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewPlace {
    /// The page as arranged when the place was recorded.
    pub page: u32,
    /// The point of the page's user space at the view's top-left corner;
    /// `None` when the page was not laid out, and the page shows from its
    /// top.
    pub anchor: Option<(f64, f64)>,
    pub zoom_percent: f32,
    pub zoom_preset: ViewerZoomPreset,
}

impl ViewPlace {
    /// Whether two places show the same view, to within a pixel or so.
    fn same_view(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1.;
        self.page == other.page
            && (self.zoom_percent - other.zoom_percent).abs() < 0.01
            && match (self.anchor, other.anchor) {
                (Some(a), Some(b)) => near(a.0, b.0) && near(a.1, b.1),
                (None, None) => true,
                _ => false,
            }
    }
}

/// A view's Back and Forward places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewHistory {
    /// The page arrangement the places belong to.
    arrangement: u64,
    back: Vec<ViewPlace>,
    forward: Vec<ViewPlace>,
}

impl ViewHistory {
    /// Clears the places when the page arrangement changed since they were
    /// recorded.
    fn follow_arrangement(&mut self, arrangement: u64) {
        if self.arrangement != arrangement {
            self.arrangement = arrangement;
            self.back.clear();
            self.forward.clear();
        }
    }

    /// A jump leaves `from`: Back goes there, and Forward has nothing.
    pub fn record(&mut self, from: ViewPlace, arrangement: u64) {
        self.follow_arrangement(arrangement);
        self.forward.clear();
        if self.back.last().is_some_and(|last| last.same_view(&from)) {
            return;
        }
        self.back.push(from);
        if self.back.len() > VIEW_HISTORY_LIMIT {
            self.back.remove(0);
        }
    }

    /// Back from `current`: the place to show, with `current` kept for
    /// Forward.
    pub fn back(&mut self, current: ViewPlace, arrangement: u64) -> Option<ViewPlace> {
        self.follow_arrangement(arrangement);
        let place = self.back.pop()?;
        self.forward.push(current);
        if self.forward.len() > VIEW_HISTORY_LIMIT {
            self.forward.remove(0);
        }
        Some(place)
    }

    /// Forward from `current`: the place to show, with `current` kept for
    /// Back.
    pub fn forward(&mut self, current: ViewPlace, arrangement: u64) -> Option<ViewPlace> {
        self.follow_arrangement(arrangement);
        let place = self.forward.pop()?;
        self.back.push(current);
        if self.back.len() > VIEW_HISTORY_LIMIT {
            self.back.remove(0);
        }
        Some(place)
    }

    pub fn can_go_back(&self, arrangement: u64) -> bool {
        self.arrangement == arrangement && !self.back.is_empty()
    }

    pub fn can_go_forward(&self, arrangement: u64) -> bool {
        self.arrangement == arrangement && !self.forward.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(page: u32, y: f64) -> ViewPlace {
        ViewPlace {
            page,
            anchor: Some((0., y)),
            zoom_percent: 100.,
            zoom_preset: ViewerZoomPreset::Manual,
        }
    }

    #[test]
    fn back_and_forward_walk_the_jumps_and_a_new_jump_clears_forward() {
        let mut history = ViewHistory::default();
        assert!(!history.can_go_back(0));
        history.record(place(0, 700.), 0);
        history.record(place(3, 200.), 0);
        assert_eq!(history.back(place(5, 100.), 0), Some(place(3, 200.)));
        assert_eq!(history.back(place(3, 200.), 0), Some(place(0, 700.)));
        assert_eq!(history.back(place(0, 700.), 0), None);
        assert!(history.can_go_forward(0));
        assert_eq!(history.forward(place(0, 700.), 0), Some(place(3, 200.)));
        // A new jump from here clears what Forward had.
        history.record(place(3, 200.), 0);
        assert!(!history.can_go_forward(0));
        assert_eq!(history.back(place(1, 50.), 0), Some(place(3, 200.)));
    }

    #[test]
    fn the_same_place_twice_is_kept_once_and_the_list_is_bounded() {
        let mut history = ViewHistory::default();
        history.record(place(2, 10.), 0);
        history.record(place(2, 10.4), 0);
        assert_eq!(history.back.len(), 1);
        for index in 0..(VIEW_HISTORY_LIMIT as u32 + 10) {
            history.record(place(index, 0.), 0);
        }
        assert_eq!(history.back.len(), VIEW_HISTORY_LIMIT);
    }

    #[test]
    fn a_new_page_arrangement_clears_the_places() {
        let mut history = ViewHistory::default();
        history.record(place(2, 10.), 4);
        assert!(history.can_go_back(4));
        assert!(!history.can_go_back(5));
        assert_eq!(history.back(place(0, 0.), 5), None);
        assert!(!history.can_go_forward(5));
    }
}
