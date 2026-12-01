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

/// The lines a box shows of `content` when its text area is `max_width_pt`
/// wide, as `measure` gives the width of a line in points. A line wider than
/// the area wraps after its last whole word that fits, and a word wider than
/// the area wraps between its characters. The in-place editor breaks its
/// lines at the same places ([`line_breaks`]). A box fitted to its text is
/// never narrower than its lines, so its lines do not wrap. Lines below the
/// box are not removed here: the box clips them.
pub fn wrapped_lines(
    content: &str,
    max_width_pt: f64,
    measure: impl Fn(&str) -> f64,
) -> Vec<String> {
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    wrapped_line_ranges(&content, max_width_pt, measure)
        .into_iter()
        .map(|range| content[range].to_owned())
        .collect()
}

/// Where the in-place editor breaks `paragraph`, one line of text with no
/// line break, in a text area `max_width_pt` wide: the byte offset at which
/// each of its lines after the first starts. These are the lines of
/// [`wrapped_lines`], so the editor and the committed markup break the
/// same text at the same places, whatever font the editor shows.
pub fn line_breaks(
    paragraph: &str,
    max_width_pt: f64,
    measure: impl Fn(&str) -> f64,
) -> Vec<usize> {
    let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
    wrapped_line_ranges(paragraph, max_width_pt, measure)
        .into_iter()
        .skip(1)
        .map(|range| range.start)
        .collect()
}

/// The byte range in `content` (lines ended by `\n`) of each line of
/// [`wrapped_lines`]. A wrapped line's range leaves out the spaces at its
/// end; the next line starts at the next word.
fn wrapped_line_ranges(
    content: &str,
    max_width_pt: f64,
    measure: impl Fn(&str) -> f64,
) -> Vec<std::ops::Range<usize>> {
    let limit = max_width_pt + TEXT_FIT_TOLERANCE_PT;
    let fits = |line: &str| measure(line.trim_end()) <= limit;
    let trimmed =
        |text: &str, start: usize, end: usize| start..start + text[start..end].trim_end().len();
    let mut ranges = Vec::new();
    let mut base = 0;
    for paragraph in content.split('\n') {
        let offset = base;
        base += paragraph.len() + 1;
        let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
        if !max_width_pt.is_finite() || fits(paragraph) {
            ranges.push(offset..offset + paragraph.len());
            continue;
        }
        let mut push = |range: std::ops::Range<usize>| {
            ranges.push(offset + range.start..offset + range.end);
        };
        // The line being filled is `paragraph[start..end]`; it always ends
        // where the next word starts.
        let (mut start, mut end) = (0, 0);
        for (word_start, word) in words_with_spaces(paragraph) {
            let word_end = word_start + word.len();
            if fits(&paragraph[start..word_end]) {
                end = word_end;
                continue;
            }
            if !paragraph[start..end].trim_end().is_empty() {
                push(trimmed(paragraph, start, end));
                (start, end) = (word_start, word_start);
            }
            let letters = word_end - word.trim_start().len();
            if fits(word) {
                if start == end {
                    start = letters;
                }
                end = word_end;
                continue;
            }
            // A word wider than the box wraps between its characters, with
            // at least one character on each line.
            for (index, character) in paragraph[letters..word_end].char_indices() {
                let next = letters + index + character.len_utf8();
                if start == end || fits(&paragraph[start..next]) {
                    end = next;
                } else {
                    push(trimmed(paragraph, start, end));
                    (start, end) = (letters + index, next);
                }
            }
        }
        push(trimmed(paragraph, start, end));
    }
    ranges
}

/// `paragraph` cut after each run of spaces: every part is a word and the
/// spaces after it, with its byte offset in `paragraph`.
fn words_with_spaces(paragraph: &str) -> Vec<(usize, &str)> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_space = false;
    for (index, character) in paragraph.char_indices() {
        let space = character.is_whitespace();
        if in_space && !space {
            parts.push((start, &paragraph[start..index]));
            start = index;
        }
        in_space = space;
    }
    if start < paragraph.len() {
        parts.push((start, &paragraph[start..]));
    }
    parts
}

/// Which markup's text a box holds: each kind measures its lines as its
/// saved appearance draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextLayoutKind {
    /// A Text Box's plain text, bold when its weight is 600 or more.
    TextBox,
    /// A Callout's or Cloud+'s caption, never bold.
    Caption,
}

impl TextLayoutKind {
    /// The width in points of one line of text at `style`.
    pub fn line_width_pt(self, line: &str, style: &TextBoxStyle) -> f64 {
        let bold = self == Self::TextBox && style.weight() >= 600;
        crate::pdf_engine::appearance_line_width_pt(line, style, bold)
    }

    /// The lines of `content` in a box `box_width_pt` wide (see
    /// [`wrapped_lines`]).
    pub fn lines(self, content: &str, style: &TextBoxStyle, box_width_pt: f64) -> Vec<String> {
        // `caption_box_width` adds 2 pt of slack that the text does not use.
        wrapped_lines(content, box_width_pt - style.inset_pt() * 2., |line| {
            self.line_width_pt(line, style)
        })
    }

    /// The byte range in `content` of each line it shows in `text_box`,
    /// and how far below the box's top the first starts: its lines wrapped
    /// at the box width ([`Self::lines`]), only those that fit whole, from
    /// one inset down in a Text Box and centred (or one inset down when
    /// they do not fit) in a caption box.
    pub fn shown_line_ranges(
        self,
        content: &str,
        style: &TextBoxStyle,
        text_box: PdfRect,
    ) -> (Vec<std::ops::Range<usize>>, f64) {
        let mut ranges =
            wrapped_line_ranges(content, text_box.width - style.inset_pt() * 2., |line| {
                self.line_width_pt(line, style)
            });
        let first_top = match self {
            Self::TextBox => style.inset_pt(),
            Self::Caption => caption_first_line_top(ranges.len(), style, text_box.height),
        };
        ranges.truncate(whole_even_lines_shown(
            ranges.len(),
            line_height_pt(style),
            first_top,
            text_box.height,
            style.inset_pt(),
        ));
        (ranges, first_top)
    }

    /// Where the in-place editor breaks `paragraph` in a box `box_width_pt`
    /// wide: the same places as [`Self::lines`] (see [`line_breaks`]).
    pub fn line_breaks(
        self,
        paragraph: &str,
        style: &TextBoxStyle,
        box_width_pt: f64,
    ) -> Vec<usize> {
        line_breaks(paragraph, box_width_pt - style.inset_pt() * 2., |line| {
            self.line_width_pt(line, style)
        })
    }
}

/// The height in points of one line of a Text Box, Callout or Cloud+, on the
/// canvas, in its saved appearance and in its in-place editor.
pub fn line_height_pt(style: &TextBoxStyle) -> f64 {
    style.font_size_pt() * 1.15
}

/// The lines of a Text Box's plain text in its box (see [`wrapped_lines`]),
/// measured as its saved appearance draws them.
pub fn text_box_lines(content: &str, style: &TextBoxStyle, box_width_pt: f64) -> Vec<String> {
    TextLayoutKind::TextBox.lines(content, style, box_width_pt)
}

/// The lines of a Callout or Cloud+ caption in its box (see
/// [`wrapped_lines`]), measured as its saved appearance draws them.
pub fn caption_lines(content: &str, style: &TextBoxStyle, box_width_pt: f64) -> Vec<String> {
    TextLayoutKind::Caption.lines(content, style, box_width_pt)
}

/// How many lines a box shows whole, of lines `heights` tall laid one
/// under the other from `first_top` below the box's top, in a box
/// `box_height` tall: the lines that end at or above its inner bottom edge,
/// `inset` above its bottom. The box shows no part of a line that does not
/// fit whole, so no sliver of the next line shows below the last. It shows
/// its first line in any case, cut at its edge when the box is lower than
/// that line. The canvas and the saved appearance stream show the same
/// lines.
pub fn whole_lines_shown(
    heights: impl IntoIterator<Item = f64>,
    first_top: f64,
    box_height: f64,
    inset: f64,
) -> usize {
    let bottom = box_height - inset + TEXT_FIT_TOLERANCE_PT;
    let mut line_bottom = first_top;
    let mut shown = 0;
    for height in heights {
        line_bottom += height;
        if shown > 0 && line_bottom > bottom {
            break;
        }
        shown += 1;
    }
    shown
}

/// [`whole_lines_shown`] for `line_count` lines `line_height` tall.
pub fn whole_even_lines_shown(
    line_count: usize,
    line_height: f64,
    first_top: f64,
    box_height: f64,
    inset: f64,
) -> usize {
    whole_lines_shown(
        std::iter::repeat_n(line_height, line_count),
        first_top,
        box_height,
        inset,
    )
}

/// How far below a Callout's or Cloud+'s caption box top its first line
/// starts, for `line_count` lines at `style` in a box `box_height` tall: the
/// lines are centred in the box, and lines that do not fit start one inset
/// below its top.
pub fn caption_first_line_top(line_count: usize, style: &TextBoxStyle, box_height: f64) -> f64 {
    let text_height = style.font_size_pt() * 1.15 * line_count.max(1) as f64;
    ((box_height - text_height) * 0.5).max(style.inset_pt())
}

/// The lines a Callout's or Cloud+'s caption box shows of `content`: its
/// lines wrapped at the box width ([`caption_lines`]), and only those that
/// fit whole ([`whole_lines_shown`]).
pub fn caption_shown_lines(content: &str, style: &TextBoxStyle, text_box: PdfRect) -> Vec<String> {
    let mut lines = caption_lines(content, style, text_box.width);
    let shown = whole_even_lines_shown(
        lines.len(),
        style.font_size_pt() * 1.15,
        caption_first_line_top(lines.len(), style, text_box.height),
        text_box.height,
        style.inset_pt(),
    );
    lines.truncate(shown);
    lines
}

/// The lines a Text Box shows of its plain `content`: its lines wrapped at
/// the box width ([`text_box_lines`]), and only those that fit whole
/// ([`whole_lines_shown`]).
pub fn text_box_shown_lines(content: &str, style: &TextBoxStyle, layout: PdfRect) -> Vec<String> {
    let mut lines = text_box_lines(content, style, layout.width);
    let shown = whole_even_lines_shown(
        lines.len(),
        style.font_size_pt() * 1.15,
        style.inset_pt(),
        layout.height,
        style.inset_pt(),
    );
    lines.truncate(shown);
    lines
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
    fn a_box_shows_only_the_lines_that_fit_whole() {
        // Lines 10 pt tall from 2 pt down, in a box 35 pt tall with a 2 pt
        // inset: three lines end by 32 pt; the fourth would show a sliver.
        assert_eq!(whole_even_lines_shown(5, 10., 2., 35., 2.), 3);
        // A fitted box (lines and both insets) shows every line.
        assert_eq!(whole_even_lines_shown(3, 10., 2., 34., 2.), 3);
        assert_eq!(whole_even_lines_shown(3, 10., 2., 33.7, 2.), 3);
        // A box lower than its first line still shows that line.
        assert_eq!(whole_even_lines_shown(4, 10., 2., 6., 2.), 1);
        assert_eq!(whole_even_lines_shown(0, 10., 2., 6., 2.), 0);
        // Lines of their own heights.
        assert_eq!(whole_lines_shown([10., 20., 5.], 0., 31., 0.), 2);
    }

    #[test]
    fn a_caption_shows_whole_lines_centred_or_from_one_inset_down() {
        let style = TextBoxStyle::new("Helvetica", 10., "#000000", 1.).unwrap();
        // Two lines centred in a 44 pt box: both show.
        assert!((caption_first_line_top(2, &style, 44.) - (44. - 23.) / 2.).abs() < 1e-9);
        let style = style.with_layout_metrics(11.5, 4.).unwrap();
        let content = "one\ntwo\nthree\nfour\nfive";
        let lines = caption_shown_lines(content, &style, rect(0., 0., 200., 44.));
        // Too many to centre: from one inset down, as many as end above the
        // inner bottom edge: 4 + 3 × 11.5 = 38.5; a fourth would end at 50.
        assert_eq!(caption_first_line_top(5, &style, 44.), 4.);
        assert_eq!(lines, ["one", "two", "three"]);
    }

    fn by_characters(line: &str) -> f64 {
        line.chars().count() as f64 * 10.
    }

    #[test]
    fn a_line_wider_than_its_box_wraps_by_words_then_by_characters() {
        assert_eq!(
            wrapped_lines("ab cd ef", 50., by_characters),
            vec!["ab cd".to_owned(), "ef".to_owned()]
        );
        assert_eq!(
            wrapped_lines("ab\nabcdefgh ij", 40., by_characters),
            vec!["ab", "abcd", "efgh", "ij"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        );
        // A line that fits keeps its spaces; a blank line stays.
        assert_eq!(
            wrapped_lines("a  b\n\nc", 100., by_characters),
            vec!["a  b".to_owned(), String::new(), "c".to_owned()]
        );
        // Within the tolerance a line does not wrap.
        assert_eq!(
            wrapped_lines("abcde", 49.6, by_characters),
            vec!["abcde".to_owned()]
        );
    }

    #[test]
    fn the_editor_breaks_a_paragraph_where_its_lines_wrap() {
        // Each break is where the next wrapped line starts: after the
        // spaces that end a line, or between a long word's characters.
        assert_eq!(line_breaks("ab cd ef", 50., by_characters), vec![6]);
        assert_eq!(line_breaks("abcdefgh ij", 40., by_characters), vec![4, 9]);
        assert_eq!(line_breaks("ab   cd", 20., by_characters), vec![5]);
        assert!(line_breaks("ab cd", 50., by_characters).is_empty());
        for (content, width) in [
            (
                "Check before the pour and record the bar sizes in the site diary",
                70.,
            ),
            (
                "Short note more text that is much longer than its box",
                150.,
            ),
            ("thickness at   the north edge", 60.),
            ("  leading spaces then words", 80.),
            ("façade über straße", 40.),
        ] {
            let lines = wrapped_lines(content, width, by_characters);
            let mut starts = vec![0];
            starts.extend(line_breaks(content, width, by_characters));
            let ends = starts.iter().skip(1).copied().chain([content.len()]);
            let from_breaks: Vec<String> = starts
                .iter()
                .zip(ends)
                .map(|(&start, end)| content[start..end].trim_end().to_owned())
                .collect();
            assert_eq!(from_breaks, lines, "{content:?} at {width}");
        }
    }

    #[test]
    fn a_box_fitted_to_its_text_shows_its_lines_unwrapped() {
        let style = TextBoxStyle::new("Helvetica", 12., "#ff0000", 1.).unwrap();
        let content = "Shorttext that keeps growing longer and more words here";
        let (width, _) = caption_natural_size(content, &style);
        assert_eq!(
            caption_lines(content, &style, width),
            vec![content.to_owned()]
        );
        let wrapped = caption_lines(content, &style, width / 2.);
        assert!(wrapped.len() > 1, "{wrapped:?}");
        assert_eq!(wrapped.join(" "), content);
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
