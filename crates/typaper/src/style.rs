use gpui::{Font, FontStyle, FontWeight, Pixels, TextRun, px};
use typaper_core::{DisplayLine, Document, build_line_display};

use crate::{
    highlight::{HighlightSpan, highlight_document, spans_for_line},
    theme::{LineMetrics, Theme},
};

/// Visual representation of one source line.
#[derive(Clone, Debug)]
pub struct StyledLine {
    pub display: DisplayLine,
    pub runs: Vec<TextRun>,
    pub metrics: LineMetrics,
    pub content_x: Pixels,
}

/// Computes the horizontal width reserved for the line-number gutter.
pub fn line_number_gutter_width(show: bool, line_count: usize) -> Pixels {
    if !show {
        return px(0.);
    }
    let digits = line_count.max(1).ilog10() as usize + 1;
    px(digits.max(2) as f32 * 8.5 + 22.)
}

/// Very long single lines skip per-span styling to keep frames fast.
pub const MAX_STYLED_LINE_BYTES: usize = 16 * 1024;

/// Builds a [`StyledLine`] for `line` with Typst syntax highlighting.
pub fn style_line(document: &Document, line: usize, show_line_numbers: bool, theme: &Theme) -> StyledLine {
    let buffer = document.buffer();
    let line_text = buffer.line_text(line);
    let line_number_gutter = line_number_gutter_width(show_line_numbers, buffer.line_count());
    let display = build_line_display(&line_text);
    let metrics = theme.line_metrics();
    let content_x = line_number_gutter + px(8.);

    let runs = if line_text.len() > MAX_STYLED_LINE_BYTES {
        single_run(&display.display.text, theme, metrics)
    } else {
        let source = buffer.slice(0..buffer.len());
        let spans = highlight_document(&source, theme);
        let line_range = buffer.line_range(line);
        let line_spans = spans_for_line(&spans, line_range.start, line_range.end);
        highlighted_runs(&display.display.text, &line_spans, metrics, theme)
    };

    StyledLine { display, runs, metrics, content_x }
}

fn single_run(text: &str, theme: &Theme, metrics: LineMetrics) -> Vec<TextRun> {
    if text.is_empty() {
        return Vec::new();
    }
    vec![TextRun {
        len: text.len(),
        font: Font {
            family: theme.mono_family.clone(),
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
            ..Default::default()
        },
        color: theme.text,
        background_color: None,
        underline: None,
        strikethrough: None,
    }]
    .into_iter()
    .map(|mut run| {
        run.font.weight = if metrics.bold { FontWeight::BOLD } else { run.font.weight };
        run
    })
    .collect()
}

fn highlighted_runs(
    text: &str,
    spans: &[HighlightSpan],
    metrics: LineMetrics,
    theme: &Theme,
) -> Vec<TextRun> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut bounds = vec![0, text.len()];
    for span in spans {
        bounds.push(span.range.start.min(text.len()));
        bounds.push(span.range.end.min(text.len()));
    }
    bounds.sort_unstable();
    bounds.dedup();
    let mut runs = Vec::new();
    for pair in bounds.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b || !text.is_char_boundary(a) || !text.is_char_boundary(b) {
            continue;
        }
        let (color, weight, style) = spans
            .iter()
            .find(|s| s.range.start <= a && b <= s.range.end)
            .map(|s| (s.color, s.weight, s.style))
            .unwrap_or((theme.text, FontWeight::NORMAL, FontStyle::Normal));
        runs.push(TextRun {
            len: b - a,
            font: Font {
                family: theme.mono_family.clone(),
                weight: if metrics.bold { FontWeight::BOLD } else { weight },
                style,
                ..Default::default()
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    if runs.is_empty() {
        return single_run(text, theme, metrics);
    }
    runs
}
