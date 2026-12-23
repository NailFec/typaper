use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{Bounds, Pixels, Point, SharedString, TextRun, Window, WrappedLine, px};
use typaper_core::LineDisplay;

/// A shaped line and where it was painted, kept for hit testing and for
/// placing the IME candidate window.
pub struct LineLayout {
    pub layout: WrappedLine,
    pub bounds: Bounds<Pixels>,
    pub text_origin: Point<Pixels>,
    pub line_height: Pixels,
    pub display: LineDisplay,
}

/// Shaped lines of the last painted frame, by line number.
pub type LayoutCache = Rc<RefCell<HashMap<usize, LineLayout>>>;

/// Shapes one styled line of text at `width`. GPUI's text system caches layouts,
/// so shaping an unchanged line again every frame is cheap.
pub fn shape_styled_line(
    text: &str,
    runs: &[TextRun],
    font_size: Pixels,
    width: Pixels,
    window: &Window,
) -> WrappedLine {
    let text: SharedString = SharedString::from(text.to_owned());
    window
        .text_system()
        .shape_text(text, font_size, runs, Some(width.max(px(1.))), None)
        .expect("shaping a single line")
        .pop()
        .unwrap_or_default()
}

fn boundary_index(layout: &WrappedLine, run_ix: usize, glyph_ix: usize) -> usize {
    layout.runs()[run_ix].glyphs[glyph_ix].index
}

/// Whether `index` is the first character of a visual row other than the first.
pub fn is_row_start_after_first(layout: &WrappedLine, index: usize) -> bool {
    layout
        .wrap_boundaries()
        .iter()
        .any(|boundary| boundary_index(layout, boundary.run_ix, boundary.glyph_ix) == index)
}
