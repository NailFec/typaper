//! Caret movement over the source text. Offsets are byte offsets.
//!
//! Uses `unicode-segmentation` for non-CJK text and lazily initializes `jieba-rs`
//! when a line contains CJK Unified Ideographs so Chinese word navigation
//! (`Ctrl+Left`, `Ctrl+Right`, `Ctrl+Backspace`, double-click) segments natural words.

use std::{ops::Range, sync::OnceLock};

use unicode_segmentation::UnicodeSegmentation;

use crate::Buffer;

fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

fn jieba() -> &'static jieba_rs::Jieba {
    static JIEBA: OnceLock<jieba_rs::Jieba> = OnceLock::new();
    JIEBA.get_or_init(jieba_rs::Jieba::new)
}

/// Returns contiguous byte ranges covering `line`, segmented into words.
fn word_spans(line: &str) -> Vec<Range<usize>> {
    if !line.chars().any(is_cjk) {
        return line.split_word_bound_indices().map(|(ix, w)| ix..ix + w.len()).collect();
    }
    let mut spans = Vec::new();
    let mut pos = 0usize;
    for token in jieba().cut(line, false) {
        let len = token.word.len();
        if len > 0 {
            spans.push(pos..pos + len);
            pos += len;
        }
    }
    if pos < line.len() {
        spans.push(pos..line.len());
    }
    spans
}

/// The previous grapheme boundary; a line ending counts as one step.
pub fn prev_grapheme(buffer: &Buffer, offset: usize) -> usize {
    let line = buffer.line_of(offset);
    let range = buffer.line_range(line);
    if offset <= range.start {
        return if line == 0 { 0 } else { buffer.line_range(line - 1).end };
    }
    let before = buffer.slice(range.start..offset.min(range.end));
    let step = before.graphemes(true).next_back().map_or(0, str::len);
    offset.min(range.end) - step
}

/// The next grapheme boundary; a line ending counts as one step.
pub fn next_grapheme(buffer: &Buffer, offset: usize) -> usize {
    let line = buffer.line_of(offset);
    let range = buffer.line_range(line);
    if offset >= range.end {
        return if line + 1 < buffer.line_count() { buffer.line_start(line + 1) } else { buffer.len() };
    }
    let after = buffer.slice(offset..range.end);
    offset + after.graphemes(true).next().map_or(0, str::len)
}

/// The start of the word before `offset`, or the previous line's end.
pub fn prev_word(buffer: &Buffer, offset: usize) -> usize {
    let range = buffer.line_range(buffer.line_of(offset));
    if offset <= range.start {
        return prev_grapheme(buffer, offset);
    }
    let line = buffer.slice(range.clone());
    let at = offset.min(range.end) - range.start;
    let spans = word_spans(&line);
    for span in spans.into_iter().rev() {
        if span.start >= at {
            continue;
        }
        let piece = &line[span.start..span.end.min(at)];
        if !piece.trim().is_empty() {
            return range.start + span.start;
        }
    }
    range.start
}

/// The end of the word after `offset`, or the next line's start.
pub fn next_word(buffer: &Buffer, offset: usize) -> usize {
    let range = buffer.line_range(buffer.line_of(offset));
    if offset >= range.end {
        return next_grapheme(buffer, offset);
    }
    let line = buffer.slice(range.clone());
    let at = offset - range.start;
    let spans = word_spans(&line);
    for span in spans {
        if span.end <= at {
            continue;
        }
        let piece = &line[span.start.max(at)..span.end];
        if !piece.trim().is_empty() {
            return range.start + span.end;
        }
    }
    range.end
}

/// The word (or run of spaces or punctuation) at `offset`, for double-clicks.
pub fn word_at(buffer: &Buffer, offset: usize) -> Range<usize> {
    let range = buffer.line_range(buffer.line_of(offset));
    let text = buffer.slice(range.clone());
    let at = offset.min(range.end) - range.start;
    word_spans(&text)
        .into_iter()
        .find(|word| word.contains(&at) || word.end == text.len())
        .map_or(range.start..range.start, |word| range.start + word.start..range.start + word.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jieba_segments_chinese_words_for_word_navigation() {
        let buf = Buffer::new("我喜欢使用编辑器");
        let p1 = next_word(&buf, 0);
        let p2 = next_word(&buf, p1);
        let p3 = next_word(&buf, p2);
        let p4 = next_word(&buf, p3);
        assert_eq!(&buf.slice(0..p1), "我");
        assert_eq!(&buf.slice(p1..p2), "喜欢");
        assert_eq!(&buf.slice(p2..p3), "使用");
        assert_eq!(&buf.slice(p3..p4), "编辑器");
        assert_eq!(p4, buf.len());

        assert_eq!(prev_word(&buf, p4), p3);
        assert_eq!(prev_word(&buf, p3), p2);
        assert_eq!(prev_word(&buf, p2), p1);
        assert_eq!(prev_word(&buf, p1), 0);
    }
}
