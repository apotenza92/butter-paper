use gpui::{
    Hsla, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, Styled as _,
    Window, canvas, div, point, px,
};

pub const FIT_WIDTH_ICON_ID: &str = "viewer-fit-width-icon";
pub const FIT_PAGE_ICON_ID: &str = "viewer-fit-page-icon";
pub const CONTINUOUS_ICON_ID: &str = "viewer-continuous-icon";
pub const SINGLE_PAGE_ICON_ID: &str = "viewer-single-page-icon";
pub const TWO_PAGES_ICON_ID: &str = "viewer-two-pages-icon";
pub const TWO_PAGES_CONTINUOUS_ICON_ID: &str = "viewer-two-pages-continuous-icon";
pub const SPLIT_VIEW_ICON_ID: &str = "viewer-split-view-icon";
pub const ZOOM_OUT_ICON_ID: &str = "viewer-zoom-out-icon";
pub const ZOOM_IN_ICON_ID: &str = "viewer-zoom-in-icon";
pub const FIRST_PAGE_ICON_ID: &str = "viewer-first-page-icon";
pub const PREVIOUS_PAGE_ICON_ID: &str = "viewer-previous-page-icon";
pub const NEXT_PAGE_ICON_ID: &str = "viewer-next-page-icon";
pub const LAST_PAGE_ICON_ID: &str = "viewer-last-page-icon";

type Segment = ((f32, f32), (f32, f32));

const FIT_WIDTH_SEGMENTS: [Segment; 5] = [
    ((18., 8.), (22., 12.)),
    ((22., 12.), (18., 16.)),
    ((2., 12.), (22., 12.)),
    ((6., 8.), (2., 12.)),
    ((2., 12.), (6., 16.)),
];
const FIT_PAGE_SEGMENTS: [Segment; 12] = [
    ((15., 15.), (21., 21.)),
    ((15., 9.), (21., 3.)),
    ((21., 16.), (21., 21.)),
    ((21., 21.), (16., 21.)),
    ((21., 8.), (21., 3.)),
    ((21., 3.), (16., 3.)),
    ((3., 16.), (3., 21.)),
    ((3., 21.), (8., 21.)),
    ((3., 21.), (9., 15.)),
    ((3., 8.), (3., 3.)),
    ((3., 3.), (8., 3.)),
    ((9., 9.), (3., 3.)),
];
/// Lucide's chevron-left, chevron-first and their mirrors, on the same 24 px
/// grid and stroke as the zoom and fit icons beside them.
const CHEVRON_LEFT: [(f32, f32); 3] = [(15., 18.), (9., 12.), (15., 6.)];
const CHEVRON_FIRST: [(f32, f32); 3] = [(17., 18.), (11., 12.), (17., 6.)];
const FIRST_BAR: Segment = ((7., 6.), (7., 18.));
const RECTANGLE_VERTICAL: (f32, f32, f32, f32, f32) = (6., 2., 12., 20., 2.);
const ZOOM_LENS: (f32, f32, f32) = (11., 11., 8.);
/// Two pages side by side: the single page's rounded rectangle, narrowed
/// and drawn twice about the centre.
const TWO_PAGES_RECTANGLES: [(f32, f32, f32, f32, f32); 2] =
    [(2., 4., 9., 16., 2.), (13., 4., 9., 16., 2.)];
/// Two pages side by side that continue below: the two pages, shorter, and
/// under them the top half of the next row's pair, cut off by the icon's
/// bottom edge. The icon uses one more unit at the top and the bottom than
/// the paged icons, so that half of the next page shows.
const TWO_PAGES_CONTINUOUS_RECTANGLES: [(f32, f32, f32, f32, f32); 2] =
    [(2., 1., 9., 12., 2.), (13., 1., 9., 12., 2.)];
/// One page that continues below: Single Page's column, as tall as Two
/// Pages Continuous's pages, with the next page's top under it.
const CONTINUOUS_RECTANGLE: (f32, f32, f32, f32, f32) = (6., 1., 12., 12., 2.);
/// The top of the next row's pages: where it starts, and its lowest
/// point, the icon's bottom edge. Half of a page shows.
const TWO_PAGES_NEXT_ROW_TOP: f32 = 17.;
const TWO_PAGES_NEXT_ROW_BOTTOM: f32 = 23.;
/// Lucide's columns-2: a rounded square split down its middle.
const SPLIT_VIEW_RECTANGLE: (f32, f32, f32, f32, f32) = (3., 3., 18., 18., 2.);
const SPLIT_VIEW_DIVIDER: Segment = ((12., 3.), (12., 21.));

#[derive(Clone, Copy)]
enum ViewerIconKind {
    FitWidth,
    FitPage,
    Continuous,
    SinglePage,
    TwoPages,
    TwoPagesContinuous,
    SplitView,
    ZoomOut,
    ZoomIn,
    FirstPage,
    PreviousPage,
    NextPage,
    LastPage,
}

pub fn fit_width_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(FIT_WIDTH_ICON_ID, ViewerIconKind::FitWidth, color)
}

pub fn fit_page_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(FIT_PAGE_ICON_ID, ViewerIconKind::FitPage, color)
}

pub fn continuous_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(CONTINUOUS_ICON_ID, ViewerIconKind::Continuous, color)
}

pub fn single_page_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(SINGLE_PAGE_ICON_ID, ViewerIconKind::SinglePage, color)
}

pub fn two_pages_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(TWO_PAGES_ICON_ID, ViewerIconKind::TwoPages, color)
}

pub fn two_pages_continuous_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(
        TWO_PAGES_CONTINUOUS_ICON_ID,
        ViewerIconKind::TwoPagesContinuous,
        color,
    )
}

/// The icon of `mode`'s button.
pub fn page_view_icon(
    mode: crate::page_view_control::PageViewMode,
    color: Hsla,
) -> gpui::AnyElement {
    use crate::page_view_control::PageViewMode;
    match mode {
        PageViewMode::Continuous => continuous_icon(color).into_any_element(),
        PageViewMode::SinglePage => single_page_icon(color).into_any_element(),
        PageViewMode::TwoPagesContinuous => two_pages_continuous_icon(color).into_any_element(),
        PageViewMode::TwoPages => two_pages_icon(color).into_any_element(),
    }
}

pub fn split_view_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(SPLIT_VIEW_ICON_ID, ViewerIconKind::SplitView, color)
}

pub fn zoom_out_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(ZOOM_OUT_ICON_ID, ViewerIconKind::ZoomOut, color)
}

pub fn zoom_in_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(ZOOM_IN_ICON_ID, ViewerIconKind::ZoomIn, color)
}

pub fn first_page_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(FIRST_PAGE_ICON_ID, ViewerIconKind::FirstPage, color)
}

pub fn previous_page_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(PREVIOUS_PAGE_ICON_ID, ViewerIconKind::PreviousPage, color)
}

pub fn next_page_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(NEXT_PAGE_ICON_ID, ViewerIconKind::NextPage, color)
}

pub fn last_page_icon(color: Hsla) -> impl IntoElement {
    viewer_icon(LAST_PAGE_ICON_ID, ViewerIconKind::LastPage, color)
}

fn viewer_icon(id: &'static str, kind: ViewerIconKind, color: Hsla) -> impl IntoElement {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .relative()
        // 16 points at the default interface size, growing with it as the
        // controls around it do.
        .size(crate::layout_metrics::scaled(16.))
        .flex_none()
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| paint_icon(kind, bounds, color, window),
            )
            .absolute()
            .size_full(),
        )
}

fn paint_icon(
    kind: ViewerIconKind,
    bounds: gpui::Bounds<gpui::Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let scale = f32::from(bounds.size.width.min(bounds.size.height)) / 24.;
    let origin = bounds.origin;
    let at = |x: f32, y: f32| point(origin.x + px(x * scale), origin.y + px(y * scale));
    let mut path = PathBuilder::stroke(px((2. * scale).max(1.)));
    let rounded_rect =
        |path: &mut PathBuilder, (x, y, width, height, radius): (f32, f32, f32, f32, f32)| {
            let radii = point(px(radius * scale), px(radius * scale));
            path.move_to(at(x + radius, y));
            path.line_to(at(x + width - radius, y));
            path.arc_to(radii, px(0.), false, true, at(x + width, y + radius));
            path.line_to(at(x + width, y + height - radius));
            path.arc_to(
                radii,
                px(0.),
                false,
                true,
                at(x + width - radius, y + height),
            );
            path.line_to(at(x + radius, y + height));
            path.arc_to(radii, px(0.), false, true, at(x, y + height - radius));
            path.line_to(at(x, y + radius));
            path.arc_to(radii, px(0.), false, true, at(x + radius, y));
            path.close();
        };
    match kind {
        ViewerIconKind::TwoPages => {
            for rectangle in TWO_PAGES_RECTANGLES {
                rounded_rect(&mut path, rectangle);
            }
        }
        ViewerIconKind::Continuous | ViewerIconKind::TwoPagesContinuous => {
            let pages: &[(f32, f32, f32, f32, f32)] = if matches!(kind, ViewerIconKind::Continuous)
            {
                &[CONTINUOUS_RECTANGLE]
            } else {
                &TWO_PAGES_CONTINUOUS_RECTANGLES
            };
            for rectangle in pages {
                rounded_rect(&mut path, *rectangle);
            }
            // The next row's tops: each page's rounded top corners and
            // sides, open at the bottom.
            for &(x, _, width, _, radius) in pages {
                let radii = point(px(radius * scale), px(radius * scale));
                let top = TWO_PAGES_NEXT_ROW_TOP;
                let bottom = TWO_PAGES_NEXT_ROW_BOTTOM;
                path.move_to(at(x, bottom));
                path.line_to(at(x, top + radius));
                path.arc_to(radii, px(0.), false, true, at(x + radius, top));
                path.line_to(at(x + width - radius, top));
                path.arc_to(radii, px(0.), false, true, at(x + width, top + radius));
                path.line_to(at(x + width, bottom));
            }
        }
        ViewerIconKind::SplitView => {
            rounded_rect(&mut path, SPLIT_VIEW_RECTANGLE);
            let (from, to) = SPLIT_VIEW_DIVIDER;
            path.move_to(at(from.0, from.1));
            path.line_to(at(to.0, to.1));
        }
        ViewerIconKind::FitWidth => {
            for (from, to) in FIT_WIDTH_SEGMENTS {
                path.move_to(at(from.0, from.1));
                path.line_to(at(to.0, to.1));
            }
        }
        ViewerIconKind::FitPage => {
            for (from, to) in FIT_PAGE_SEGMENTS {
                path.move_to(at(from.0, from.1));
                path.line_to(at(to.0, to.1));
            }
        }
        ViewerIconKind::SinglePage => {
            let (x, y, width, height, radius) = RECTANGLE_VERTICAL;
            let radii = point(px(radius * scale), px(radius * scale));
            path.move_to(at(x + radius, y));
            path.line_to(at(x + width - radius, y));
            path.arc_to(radii, px(0.), false, true, at(18., 4.));
            path.line_to(at(x + width, y + height - radius));
            path.arc_to(radii, px(0.), false, true, at(16., 22.));
            path.line_to(at(x + radius, y + height));
            path.arc_to(radii, px(0.), false, true, at(6., 20.));
            path.line_to(at(x, y + radius));
            path.arc_to(radii, px(0.), false, true, at(8., 2.));
            path.close();
        }
        ViewerIconKind::ZoomOut | ViewerIconKind::ZoomIn => {
            // Exact Lucide ZoomIn/ZoomOut 24 px geometry used by the Electron
            // shell. The separate lucide-react 1.8.0 product-icon provenance
            // is checksum-bound in the experiment policy and notice file.
            let (_, _, radius) = ZOOM_LENS;
            let radii = point(px(radius * scale), px(radius * scale));
            path.move_to(at(19., 11.));
            path.arc_to(radii, px(0.), false, true, at(3., 11.));
            path.arc_to(radii, px(0.), false, true, at(19., 11.));
            path.move_to(at(16.65, 16.65));
            path.line_to(at(21., 21.));
            path.move_to(at(8., 11.));
            path.line_to(at(14., 11.));
            if matches!(kind, ViewerIconKind::ZoomIn) {
                path.move_to(at(11., 8.));
                path.line_to(at(11., 14.));
            }
        }
        ViewerIconKind::FirstPage
        | ViewerIconKind::PreviousPage
        | ViewerIconKind::NextPage
        | ViewerIconKind::LastPage => {
            // The left-pointing pair, mirrored about the centre for the
            // right-pointing pair.
            let mirrored = matches!(kind, ViewerIconKind::NextPage | ViewerIconKind::LastPage);
            let x = |x: f32| if mirrored { 24. - x } else { x };
            let first_or_last =
                matches!(kind, ViewerIconKind::FirstPage | ViewerIconKind::LastPage);
            let chevron = if first_or_last {
                CHEVRON_FIRST
            } else {
                CHEVRON_LEFT
            };
            path.move_to(at(x(chevron[0].0), chevron[0].1));
            for (px_, py_) in &chevron[1..] {
                path.line_to(at(x(*px_), *py_));
            }
            if first_or_last {
                let (from, to) = FIRST_BAR;
                path.move_to(at(x(from.0), from.1));
                path.line_to(at(x(to.0), to.1));
            }
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_quality_icon_geometry_matches_the_electron_lucide_contract() {
        assert_eq!(FIT_WIDTH_SEGMENTS.len(), 5);
        assert_eq!(FIT_WIDTH_SEGMENTS[2], ((2., 12.), (22., 12.)));
        assert_eq!(FIT_PAGE_SEGMENTS.len(), 12);
        assert_eq!(FIT_PAGE_SEGMENTS[0], ((15., 15.), (21., 21.)));
        assert_eq!(FIT_PAGE_SEGMENTS[11], ((9., 9.), (3., 3.)));
        assert_eq!(RECTANGLE_VERTICAL, (6., 2., 12., 20., 2.));
        assert_eq!(ZOOM_LENS, (11., 11., 8.));
    }

    #[test]
    fn two_pages_continuous_icon_keeps_the_two_pages_columns_and_grid() {
        // The same columns as Two Pages, inside the 24-unit grid, with the
        // next row's tops below the pair.
        for (continuous, paged) in TWO_PAGES_CONTINUOUS_RECTANGLES
            .iter()
            .zip(TWO_PAGES_RECTANGLES.iter())
        {
            assert_eq!(
                (continuous.0, continuous.2, continuous.4),
                (paged.0, paged.2, paged.4)
            );
            assert!(continuous.1 >= 1. && continuous.1 + continuous.3 < TWO_PAGES_NEXT_ROW_TOP);
            // At least half of the next row's pages shows, so that the
            // icon reads as pages that continue.
            assert!(TWO_PAGES_NEXT_ROW_BOTTOM - TWO_PAGES_NEXT_ROW_TOP >= continuous.3 / 2.);
        }
        const { assert!(TWO_PAGES_NEXT_ROW_BOTTOM <= 23.) };
    }

    #[test]
    fn continuous_icon_is_one_column_of_two_pages_continuous() {
        // Single Page's column, with Two Pages Continuous's rows: the two
        // continuous icons read as a pair, as the two paged icons do.
        let (x, y, width, height, radius) = CONTINUOUS_RECTANGLE;
        let single = RECTANGLE_VERTICAL;
        assert_eq!((x, width, radius), (single.0, single.2, single.4));
        let pair = TWO_PAGES_CONTINUOUS_RECTANGLES[0];
        assert_eq!((y, height), (pair.1, pair.3));
        assert!(y + height < TWO_PAGES_NEXT_ROW_TOP);
    }
}
