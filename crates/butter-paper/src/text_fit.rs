//! Auto fit to text, for every markup with a typed text box: the Text Box
//! and the caption box of a Callout and a Cloud+.
//!
//! Each kind gives its box, its text's natural size and the point of the box
//! that stays put (`FitsText`). The setting, its rules for a resize and for
//! an opened box, and the fitted box are the same for every kind.

use crate::annotation_model::{PdfPoint, PdfRect, TextBoxStyle};

/// How far a stored box can be from its fitted size and still count as
/// fitted when it is opened.
pub const TEXT_FIT_TOLERANCE_PT: f64 = 0.5;
/// The narrowest a Callout or Cloud+ caption box gets.
pub const CAPTION_MIN_WIDTH_PT: f64 = 24.0;
/// The lowest a Callout or Cloud+ caption box gets.
pub const CAPTION_MIN_HEIGHT_PT: f64 = 44.0;

/// The Auto fit to text setting of one box. No PDF key stores it: an opened
/// box has it on when it already fits its text (`TextFit::inferred`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextFit {
    on: bool,
    /// The narrowest the box gets while it fits its text: the width it was
    /// drawn with or set to by a side handle. 0 fits the text alone.
    min_width_pt: f64,
}

impl TextFit {
    /// Auto fit to text off: the box keeps the size it is given.
    pub const OFF: Self = Self {
        on: false,
        min_width_pt: 0.,
    };
    /// Auto fit to text on, with no narrowest width.
    pub const ON: Self = Self {
        on: true,
        min_width_pt: 0.,
    };

    pub fn new(on: bool, min_width_pt: f64) -> Self {
        let min_width_pt = if on && min_width_pt.is_finite() {
            round(min_width_pt.max(0.))
        } else {
            0.
        };
        Self { on, min_width_pt }
    }

    pub fn on(self) -> bool {
        self.on
    }

    pub fn min_width_pt(self) -> f64 {
        self.min_width_pt
    }

    /// The size of a box fitted to text whose natural size is `natural`.
    pub fn fitted_size(self, natural: (f64, f64)) -> (f64, f64) {
        (round(natural.0.max(self.min_width_pt)), round(natural.1))
    }

    /// The setting after the user gives the box `new` in place of `old`. A
    /// move keeps it. A new width alone keeps it on, as the narrowest the
    /// box gets. A new height is the user's own and turns it off.
    pub fn after_resize(self, old: PdfRect, new: PdfRect) -> Self {
        if !self.on {
            return self;
        }
        if (new.height - old.height).abs() > 1e-6 {
            Self::OFF
        } else if (new.width - old.width).abs() > 1e-6 {
            Self::new(true, new.width)
        } else {
            self
        }
    }

    /// The setting of a box opened from a PDF: on when the box is as tall as
    /// its text (`natural`) and wide enough for it, so opening never
    /// resizes it. A box wider than its text keeps that width as its
    /// narrowest.
    pub fn inferred(rect: PdfRect, natural: (f64, f64)) -> Self {
        let (width, height) = Self::ON.fitted_size(natural);
        let fits_height = (rect.height - height).abs() <= TEXT_FIT_TOLERANCE_PT;
        let fits_width = rect.width >= width - TEXT_FIT_TOLERANCE_PT;
        if !(fits_height && fits_width) {
            return Self::OFF;
        }
        let min_width = if rect.width - width > TEXT_FIT_TOLERANCE_PT {
            rect.width
        } else {
            0.
        };
        Self::new(true, min_width)
    }
}

/// The point of a box that stays put when it is fitted to its text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FitAnchor {
    /// A Text Box keeps its top-left corner.
    TopLeft,
    /// A caption keeps the side its leader meets and its vertical middle
    /// at `centre_y`, so the leader still meets it.
    LeaderSide { right: bool, centre_y: f64 },
}

impl FitAnchor {
    /// `current` resized to `size` about this anchor.
    pub fn place(self, current: PdfRect, (width, height): (f64, f64)) -> PdfRect {
        match self {
            Self::TopLeft => {
                let top = current.y + current.height;
                PdfRect {
                    x: current.x,
                    y: round(top - height),
                    width,
                    height,
                }
            }
            Self::LeaderSide { right, centre_y } => PdfRect {
                x: if right {
                    current.x + current.width - width
                } else {
                    current.x
                },
                y: centre_y - height * 0.5,
                width,
                height,
            },
        }
    }

    /// A caption's anchor: the side of `text_box` that `connection` (the
    /// end of its leader) lies nearer, and `centre_y` as its middle.
    pub fn leader_side(text_box: PdfRect, connection: Option<PdfPoint>, centre_y: f64) -> Self {
        let right_edge = text_box.x + text_box.width;
        let right = connection.is_some_and(|connection| {
            (connection.x - right_edge).abs() < (connection.x - text_box.x).abs()
        });
        Self::LeaderSide { right, centre_y }
    }
}

/// A markup with a typed text box that can fit itself to its text.
pub trait FitsText {
    /// Its Auto fit to text setting.
    fn text_fit(&self) -> TextFit;
    /// Sets its Auto fit to text setting; its box keeps its size.
    fn set_text_fit(&mut self, fit: TextFit);
    /// Its text box.
    fn fit_box(&self) -> PdfRect;
    /// Its text.
    fn fit_content(&self) -> &str;
    /// The size its box needs for `content` in place of its text, with no
    /// narrowest width.
    fn natural_fit_size(&self, content: &str) -> (f64, f64);
    /// The point of its box that stays put.
    fn fit_anchor(&self) -> FitAnchor;

    /// Its box fitted to `content` with `fit`, whether the setting is on or
    /// not.
    fn box_fitted_with(&self, fit: TextFit, content: &str) -> PdfRect {
        self.fit_anchor().place(
            self.fit_box(),
            fit.fitted_size(self.natural_fit_size(content)),
        )
    }

    /// Its box as it will be with `content`: fitted when Auto fit to text is
    /// on, else as it is.
    fn fitted_box_for(&self, content: &str) -> PdfRect {
        let fit = self.text_fit();
        if fit.on() {
            self.box_fitted_with(fit, content)
        } else {
            self.fit_box()
        }
    }

    /// This markup with `fit`; its box keeps its size.
    fn with_text_fit(mut self, fit: TextFit) -> Self
    where
        Self: Sized,
    {
        self.set_text_fit(fit);
        self
    }

    /// This markup as opened from a PDF, which stores no Auto fit to text
    /// (see [`TextFit::inferred`]).
    fn with_inferred_text_fit(self) -> Self
    where
        Self: Sized,
    {
        let fit = TextFit::inferred(self.fit_box(), self.natural_fit_size(self.fit_content()));
        self.with_text_fit(fit)
    }
}

/// The natural size of a Callout or Cloud+ caption box that holds `content`,
/// whose lines never wrap, at `style`: its text with the style's inset
/// around it, and at least `CAPTION_MIN_WIDTH_PT` by `CAPTION_MIN_HEIGHT_PT`.
pub fn caption_natural_size(content: &str, style: &TextBoxStyle) -> (f64, f64) {
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    (
        caption_box_width(&content, style),
        caption_box_height(&content, style),
    )
}

/// The width of a caption box that holds `content` at `style`.
pub fn caption_box_width(content: &str, style: &TextBoxStyle) -> f64 {
    let text_width = crate::pdf_engine::appearance_text_block_width_pt(
        content,
        style.font_size_pt(),
        style.font_family(),
    )
    .unwrap_or_else(|| {
        content
            .split('\n')
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0) as f64
            * style.font_size_pt()
            * 0.6
    });
    // A little slack keeps the last glyph clear of the border when the
    // canvas font measures slightly wider than the saved appearance.
    (text_width + style.inset_pt() * 2. + 2.).max(CAPTION_MIN_WIDTH_PT)
}

/// The height of a caption box that holds `content` without clipping it.
pub fn caption_box_height(content: &str, style: &TextBoxStyle) -> f64 {
    let line_count = content.split('\n').count().max(1) as f64;
    (line_count * style.font_size_pt() * 1.15 + 12.).max(CAPTION_MIN_HEIGHT_PT)
}

fn round(value: f64) -> f64 {
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> PdfRect {
        PdfRect::new(x, y, width, height).unwrap()
    }

    #[test]
    fn a_resize_keeps_or_ends_the_setting_by_what_it_changes() {
        let old = rect(10., 10., 100., 20.);
        assert_eq!(
            TextFit::ON.after_resize(old, rect(30., 40., 100., 20.)),
            TextFit::ON
        );
        assert_eq!(
            TextFit::ON.after_resize(old, rect(10., 10., 150., 20.)),
            TextFit::new(true, 150.)
        );
        assert_eq!(
            TextFit::ON.after_resize(old, rect(10., 10., 150., 30.)),
            TextFit::OFF
        );
        assert_eq!(
            TextFit::OFF.after_resize(old, rect(10., 10., 150., 20.)),
            TextFit::OFF
        );
    }

    #[test]
    fn an_opened_box_has_the_setting_only_when_it_fits_its_text() {
        let natural = (80., 20.);
        assert_eq!(
            TextFit::inferred(rect(0., 0., 80., 20.), natural),
            TextFit::ON
        );
        assert_eq!(
            TextFit::inferred(rect(0., 0., 120., 20.3), natural),
            TextFit::new(true, 120.)
        );
        assert_eq!(
            TextFit::inferred(rect(0., 0., 80., 40.), natural),
            TextFit::OFF
        );
        assert_eq!(
            TextFit::inferred(rect(0., 0., 60., 20.), natural),
            TextFit::OFF
        );
    }

    #[test]
    fn the_anchor_keeps_the_top_left_corner_or_the_leader_side() {
        let current = rect(100., 100., 50., 40.);
        assert_eq!(
            FitAnchor::TopLeft.place(current, (80., 20.)),
            rect(100., 120., 80., 20.)
        );
        assert_eq!(
            FitAnchor::LeaderSide {
                right: true,
                centre_y: 120.
            }
            .place(current, (80., 20.)),
            rect(70., 110., 80., 20.)
        );
        assert_eq!(
            FitAnchor::leader_side(current, Some(PdfPoint { x: 151., y: 120. }), 120.),
            FitAnchor::LeaderSide {
                right: true,
                centre_y: 120.
            }
        );
    }

    #[test]
    fn the_off_setting_keeps_no_narrowest_width() {
        assert_eq!(TextFit::new(false, 90.), TextFit::OFF);
        assert_eq!(TextFit::new(true, 90.).fitted_size((40., 12.)), (90., 12.));
        assert_eq!(
            TextFit::new(true, 90.).fitted_size((140., 12.)),
            (140., 12.)
        );
    }
}
