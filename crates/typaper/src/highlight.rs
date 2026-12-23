//! Typst syntax highlighting using the official `typst-syntax` parser.

use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    ops::Range,
};

use gpui::{FontStyle, FontWeight, Hsla, rgb};
use typst_syntax::{LinkedNode, Tag, highlight, parse};

use crate::theme::Theme;

/// Maximum document size to highlight. Larger files fall back to plain text.
const MAX_HIGHLIGHT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct HighlightSpan {
    pub range: Range<usize>,
    pub color: Hsla,
    pub weight: FontWeight,
    pub style: FontStyle,
}

struct CachedHighlight {
    hash: u64,
    dark: bool,
    spans: Vec<HighlightSpan>,
}

thread_local! {
    static CACHE: RefCell<Option<CachedHighlight>> = const { RefCell::new(None) };
}

/// Highlight spans for the whole document, in document byte offsets.
pub fn highlight_document(source: &str, theme: &Theme) -> Vec<HighlightSpan> {
    if source.len() > MAX_HIGHLIGHT_BYTES {
        return Vec::new();
    }
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    let hash = hasher.finish();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(cached) = cache.as_ref()
            && cached.hash == hash
            && cached.dark == theme.dark
        {
            return cached.spans.clone();
        }
        let spans = highlight_uncached(source, theme);
        *cache = Some(CachedHighlight { hash, dark: theme.dark, spans: spans.clone() });
        spans
    })
}

fn highlight_uncached(source: &str, theme: &Theme) -> Vec<HighlightSpan> {
    let root = parse(source);
    let linked = LinkedNode::new(&root);
    let mut spans = Vec::new();
    collect(&linked, theme, &mut spans);
    spans
}

fn collect(node: &LinkedNode<'_>, theme: &Theme, out: &mut Vec<HighlightSpan>) {
    if let Some(tag) = highlight(node) {
        let range = node.range();
        if range.start < range.end {
            let (color, weight, style) = style_for(tag, theme);
            out.push(HighlightSpan { range, color, weight, style });
        }
        return;
    }
    for child in node.children() {
        collect(&child, theme, out);
    }
}

fn style_for(tag: Tag, theme: &Theme) -> (Hsla, FontWeight, FontStyle) {
    let dark = theme.dark;
    match tag {
        Tag::Comment => (theme.muted, FontWeight::NORMAL, FontStyle::Italic),
        Tag::Punctuation => (theme.muted, FontWeight::NORMAL, FontStyle::Normal),
        Tag::Escape => {
            (rgb_hsla(if dark { 0x79c0ff } else { 0x0550ae }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::Strong => (theme.text, FontWeight::BOLD, FontStyle::Normal),
        Tag::Emph => (theme.text, FontWeight::NORMAL, FontStyle::Italic),
        Tag::Link => (theme.link, FontWeight::NORMAL, FontStyle::Normal),
        Tag::Raw => (rgb_hsla(if dark { 0xa5d6ff } else { 0x0a3069 }), FontWeight::NORMAL, FontStyle::Normal),
        Tag::Label | Tag::Ref => {
            (rgb_hsla(if dark { 0xd2a8ff } else { 0x8250df }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::Heading => (theme.accent, FontWeight::BOLD, FontStyle::Normal),
        Tag::ListMarker | Tag::ListTerm => (theme.accent, FontWeight::NORMAL, FontStyle::Normal),
        Tag::MathDelimiter | Tag::MathOperator | Tag::MathGroupingParens => {
            (rgb_hsla(if dark { 0xffa657 } else { 0x953800 }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::Keyword => {
            (rgb_hsla(if dark { 0xff7b72 } else { 0xcf222e }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::Operator => (theme.text, FontWeight::NORMAL, FontStyle::Normal),
        Tag::Number => {
            (rgb_hsla(if dark { 0x79c0ff } else { 0x0550ae }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::String => {
            (rgb_hsla(if dark { 0xa5d6ff } else { 0x0a3069 }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::Function => {
            (rgb_hsla(if dark { 0xd2a8ff } else { 0x8250df }), FontWeight::NORMAL, FontStyle::Normal)
        }
        Tag::Interpolated => (theme.text, FontWeight::NORMAL, FontStyle::Normal),
        Tag::Error => (theme.danger, FontWeight::NORMAL, FontStyle::Normal),
    }
}

fn rgb_hsla(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Spans overlapping one source line, converted to line-relative offsets.
pub fn spans_for_line(spans: &[HighlightSpan], line_start: usize, line_end: usize) -> Vec<HighlightSpan> {
    let mut out = Vec::new();
    for span in spans {
        if span.range.end <= line_start {
            continue;
        }
        if span.range.start >= line_end {
            break;
        }
        let start = span.range.start.max(line_start) - line_start;
        let end = span.range.end.min(line_end) - line_start;
        if start < end {
            out.push(HighlightSpan {
                range: start..end,
                color: span.color,
                weight: span.weight,
                style: span.style,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, ThemeOverride};
    use gpui::WindowAppearance;

    #[test]
    fn highlights_heading_and_comment() {
        let mut theme = Theme::for_window(WindowAppearance::Light, &[]);
        theme.set_override(ThemeOverride::Light, WindowAppearance::Light);
        let spans = highlight_document("= Title\n// note\n", &theme);
        assert!(spans.iter().any(|s| s.weight == FontWeight::BOLD));
        assert!(spans.iter().any(|s| s.style == FontStyle::Italic));
    }
}
