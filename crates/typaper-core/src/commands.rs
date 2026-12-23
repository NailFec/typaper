//! Typst-aware editing commands.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use crate::{Document, EditKind, LineChange, Selection, config::EditorConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineFormat {
    Bold,
    Italic,
    Strikethrough,
    Code,
}

impl InlineFormat {
    fn delimiter(self) -> &'static str {
        match self {
            Self::Bold => "*",
            Self::Italic => "_",
            Self::Strikethrough => "",
            Self::Code => "`",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoPairOutcome {
    Edited(LineChange),
    Moved(usize),
}

/// Classification of a link destination for safe Ctrl+click handling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Web(String),
    TypstFile(PathBuf),
    Blocked,
}

pub fn classify_link(dest: &str, current_file: Option<&Path>) -> LinkTarget {
    let dest = dest.trim();
    if dest.is_empty() || dest.starts_with('#') {
        return LinkTarget::Blocked;
    }
    let lower = dest.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return LinkTarget::Web(dest.to_string());
    }
    if has_url_scheme(dest) {
        return LinkTarget::Blocked;
    }
    let path_part = dest.split(['#', '?']).next().unwrap_or("");
    if path_part.is_empty() {
        return LinkTarget::Blocked;
    }
    let rel = Path::new(path_part);
    if rel.is_absolute() {
        return LinkTarget::Blocked;
    }
    let is_typ = rel.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("typ"));
    if !is_typ {
        return LinkTarget::Blocked;
    }
    let Some(current) = current_file else {
        return LinkTarget::Blocked;
    };
    let Some(parent) = current.parent() else {
        return LinkTarget::Blocked;
    };
    LinkTarget::TypstFile(parent.join(rel))
}

fn has_url_scheme(dest: &str) -> bool {
    dest.split_once(':').is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// Inserts a newline, continuing Typst lists when the current line is a list item.
pub fn enter(doc: &mut Document) -> Vec<LineChange> {
    let selection = doc.selection();
    let newline = doc.newline().to_string();
    if !selection.is_empty() {
        return vec![doc.edit(selection.range(), &newline, EditKind::Other)];
    }
    let head = selection.head;
    let buffer = doc.buffer();
    let line = buffer.line_of(head);
    let range = buffer.line_range(line);
    let text = buffer.line_text(line);
    let prefix_len = head.saturating_sub(range.start).min(text.len());
    let before = &text[..prefix_len];
    if let Some(cont) = list_continuation(before) {
        if before.trim().is_empty() || is_empty_list_item(before) {
            // Empty list item: outdent by removing the marker.
            let marker = list_marker_range(&text);
            if let Some(marker) = marker {
                let abs = range.start + marker.start..range.start + marker.end;
                return vec![doc.edit(abs, "", EditKind::Other)];
            }
        }
        let insert = format!("{newline}{cont}");
        return vec![doc.edit(head..head, &insert, EditKind::Other)];
    }
    vec![doc.edit(head..head, &newline, EditKind::Other)]
}

fn list_continuation(before: &str) -> Option<String> {
    let indent_len = before.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
    let rest = &before[indent_len..];
    let indent = &before[..indent_len];
    if rest.starts_with("- ") {
        return Some(format!("{indent}- "));
    }
    if rest.starts_with("+ ") {
        return Some(format!("{indent}+ "));
    }
    if rest.starts_with("/ ") {
        return Some(format!("{indent}/ "));
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && rest[digits..].starts_with(". ") {
        let n: u32 = rest[..digits].parse().unwrap_or(1);
        return Some(format!("{indent}{}. ", n + 1));
    }
    None
}

fn is_empty_list_item(before: &str) -> bool {
    let trimmed = before.trim();
    matches!(trimmed, "-" | "+" | "/")
        || trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
            && trimmed.ends_with('.')
            && trimmed.len() > 1
}

fn list_marker_range(text: &str) -> Option<Range<usize>> {
    let indent = text.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
    let rest = &text[indent..];
    if rest.starts_with("- ") || rest.starts_with("+ ") || rest.starts_with("/ ") {
        return Some(indent..indent + 2);
    }
    if rest == "-" || rest == "+" || rest == "/" {
        return Some(indent..indent + 1);
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && rest[digits..].starts_with(". ") {
        return Some(indent..indent + digits + 2);
    }
    if digits > 0 && rest[digits..] == *"." {
        return Some(indent..indent + digits + 1);
    }
    None
}

pub fn indent(doc: &mut Document, outdent: bool) -> Vec<LineChange> {
    let selection = doc.selection();
    let range = selection.range();
    let buffer = doc.buffer();
    let first = buffer.line_of(range.start);
    let last = buffer.line_of(if range.is_empty() { range.end } else { range.end.saturating_sub(1) });
    if first == last && range.is_empty() && !outdent {
        return vec![doc.edit(range, "  ", EditKind::Other)];
    }
    let mut edits = Vec::new();
    for line in first..=last {
        let lr = buffer.line_range(line);
        let text = buffer.line_text(line);
        if outdent {
            let remove = if text.starts_with('\t') {
                1
            } else {
                text.bytes().take(2).take_while(|&b| b == b' ').count()
            };
            if remove > 0 {
                edits.push((lr.start..lr.start + remove, String::new()));
            }
        } else if !text.is_empty() || first == last {
            edits.push((lr.start..lr.start, "  ".to_string()));
        }
    }
    if edits.is_empty() {
        return Vec::new();
    }
    let after = Selection {
        anchor: adjust_offset(selection.anchor, &edits),
        head: adjust_offset(selection.head, &edits),
    };
    doc.edit_batch(&edits, after)
}

fn adjust_offset(offset: usize, edits: &[(Range<usize>, String)]) -> usize {
    let mut delta: isize = 0;
    for (range, text) in edits {
        if offset < range.start {
            break;
        }
        if offset <= range.end {
            return (range.start as isize + delta + text.len() as isize).max(0) as usize;
        }
        delta += text.len() as isize - range.len() as isize;
    }
    (offset as isize + delta).max(0) as usize
}

pub fn toggle_inline(doc: &mut Document, format: InlineFormat) -> Vec<LineChange> {
    if format == InlineFormat::Strikethrough {
        return toggle_wrap(doc, "#strike[", "]");
    }
    let delim = format.delimiter();
    toggle_wrap(doc, delim, delim)
}

pub fn toggle_link(doc: &mut Document) -> Vec<LineChange> {
    let selection = doc.selection();
    let range = selection.range();
    if range.is_empty() {
        let start = range.start;
        let change = doc.edit(range, "#link(\"\")[]", EditKind::Other);
        let caret = start + "#link(\"".len();
        doc.select(Selection::caret(caret));
        return vec![change];
    }
    let inner = doc.buffer().slice(range.clone()).into_owned();
    let wrapped = format!("#link(\"\")[{inner}]");
    let change = doc.edit(range.clone(), &wrapped, EditKind::Other);
    doc.select(Selection::caret(range.start + "#link(\"".len()));
    vec![change]
}

fn toggle_wrap(doc: &mut Document, open: &str, close: &str) -> Vec<LineChange> {
    let selection = doc.selection();
    let range = selection.range();
    let buffer = doc.buffer();
    if range.is_empty() {
        let insert = format!("{open}{close}");
        let change = doc.edit(range.clone(), &insert, EditKind::Other);
        doc.select(Selection::caret(range.start + open.len()));
        return vec![change];
    }
    let selected = buffer.slice(range.clone());
    if selected.starts_with(open) && selected.ends_with(close) && selected.len() >= open.len() + close.len() {
        let inner = selected[open.len()..selected.len() - close.len()].to_string();
        let after = Selection { anchor: range.start, head: range.start + inner.len() };
        return doc.edit_batch(&[(range, inner)], after);
    }
    let start = range.start.saturating_sub(open.len());
    let end = (range.end + close.len()).min(buffer.len());
    if start + open.len() == range.start
        && range.end + close.len() == end
        && buffer.slice(start..range.start) == open
        && buffer.slice(range.end..end) == close
    {
        let inner = buffer.slice(range.clone()).into_owned();
        let after = Selection { anchor: start, head: start + inner.len() };
        return doc.edit_batch(&[(start..end, inner)], after);
    }
    let wrapped = format!("{open}{selected}{close}");
    let after =
        Selection { anchor: range.start + open.len(), head: range.start + open.len() + selected.len() };
    doc.edit_batch(&[(range, wrapped)], after)
}

pub fn set_heading(doc: &mut Document, level: u8) -> Vec<LineChange> {
    let selection = doc.selection();
    let range = selection.range();
    let buffer = doc.buffer();
    let first = buffer.line_of(range.start);
    let last = buffer.line_of(if range.is_empty() { range.end } else { range.end.saturating_sub(1) });
    let mut edits = Vec::new();
    let mut all_same = true;
    for line in first..=last {
        let lr = buffer.line_range(line);
        let text = buffer.line_text(line);
        let indent = text.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
        let rest = &text[indent..];
        let current = rest.bytes().take_while(|&b| b == b'=').count();
        let has_heading = current > 0 && rest[current..].starts_with([' ', '\t']);
        if !(has_heading && current == level as usize) {
            all_same = false;
        }
        let body = if has_heading { rest[current..].trim_start() } else { rest };
        let replacement = if level == 0 || (all_same && has_heading && current == level as usize) {
            format!("{}{body}", &text[..indent])
        } else {
            format!("{}{} {body}", &text[..indent], "=".repeat(level as usize))
        };
        if replacement != text {
            edits.push((lr, replacement));
        }
    }
    // Recompute all_same after the first pass: if every selected heading already
    // has this level, strip headings instead.
    if level > 0 {
        let mut every = true;
        for line in first..=last {
            let text = buffer.line_text(line);
            let rest = text.trim_start();
            let current = rest.bytes().take_while(|&b| b == b'=').count();
            if current != level as usize || !rest[current..].starts_with([' ', '\t']) {
                every = false;
                break;
            }
        }
        if every {
            edits.clear();
            for line in first..=last {
                let lr = buffer.line_range(line);
                let text = buffer.line_text(line);
                let indent = text.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
                let rest = &text[indent..];
                let current = rest.bytes().take_while(|&b| b == b'=').count();
                let body = rest[current..].trim_start();
                edits.push((lr, format!("{}{body}", &text[..indent])));
            }
        }
    }
    if edits.is_empty() {
        return Vec::new();
    }
    let after = Selection::caret(adjust_offset(selection.head, &edits));
    doc.edit_batch(&edits, after)
}

pub fn try_auto_pair_type(doc: &mut Document, text: &str, cfg: &EditorConfig) -> Option<AutoPairOutcome> {
    if text.chars().count() != 1 {
        return None;
    }
    let ch = text.chars().next()?;
    let selection = doc.selection();
    if !selection.is_empty() {
        return None;
    }
    let head = selection.head;
    let buffer = doc.buffer();
    let next = buffer.slice(head..buffer.next_or_end(head));
    if matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`' | '$' | '*' | '_')
        && next.starts_with(ch)
        && cfg.auto_pair_enabled(ch)
    {
        return Some(AutoPairOutcome::Moved(head + ch.len_utf8()));
    }
    if !cfg.auto_pair_enabled(ch) {
        return None;
    }
    let closer = match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' => '"',
        '\'' => '\'',
        '`' => '`',
        '$' => '$',
        '*' => '*',
        '_' => '_',
        _ => return None,
    };
    if head > 0 {
        let prev = buffer.slice(buffer.prev_or_start(head)..head);
        if prev.chars().next().is_some_and(|c| c.is_alphanumeric())
            && matches!(ch, '*' | '_' | '$' | '\'' | '"')
        {
            return None;
        }
    }
    let insert = format!("{ch}{closer}");
    let change = doc.edit(head..head, &insert, EditKind::Type);
    doc.select(Selection::caret(head + ch.len_utf8()));
    Some(AutoPairOutcome::Edited(change))
}

pub fn try_auto_pair_backspace(doc: &mut Document, cfg: &EditorConfig) -> Option<LineChange> {
    let selection = doc.selection();
    if !selection.is_empty() || selection.head == 0 {
        return None;
    }
    let head = selection.head;
    let buffer = doc.buffer();
    if head >= buffer.len() {
        return None;
    }
    let prev = buffer.slice(buffer.prev_or_start(head)..head);
    let next = buffer.slice(head..buffer.next_or_end(head));
    let open = prev.chars().next()?;
    let close = next.chars().next()?;
    if !cfg.auto_pair_enabled(open) {
        return None;
    }
    let paired = matches!(
        (open, close),
        ('(', ')')
            | ('[', ']')
            | ('{', '}')
            | ('"', '"')
            | ('\'', '\'')
            | ('`', '`')
            | ('$', '$')
            | ('*', '*')
            | ('_', '_')
    );
    if !paired {
        return None;
    }
    Some(doc.edit(buffer.prev_or_start(head)..buffer.next_or_end(head), "", EditKind::Delete))
}

trait BufferNav {
    fn prev_or_start(&self, offset: usize) -> usize;
    fn next_or_end(&self, offset: usize) -> usize;
}

impl BufferNav for crate::Buffer {
    fn prev_or_start(&self, offset: usize) -> usize {
        crate::movement::prev_grapheme(self, offset)
    }
    fn next_or_end(&self, offset: usize) -> usize {
        crate::movement::next_grapheme(self, offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    fn text(doc: &Document) -> String {
        doc.buffer().slice(0..doc.buffer().len()).into_owned()
    }

    #[test]
    fn enter_continues_and_exits_lists() {
        let mut doc = Document::new("- item");
        doc.select(Selection::caret(6));
        enter(&mut doc);
        assert_eq!(text(&doc), "- item\n- ");
        enter(&mut doc);
        assert_eq!(text(&doc), "- item\n");
    }

    #[test]
    fn bold_wraps_selection() {
        let mut doc = Document::new("hello");
        doc.select(Selection { anchor: 0, head: 5 });
        toggle_inline(&mut doc, InlineFormat::Bold);
        assert_eq!(text(&doc), "*hello*");
    }

    #[test]
    fn heading_sets_equals_prefix() {
        let mut doc = Document::new("Title");
        set_heading(&mut doc, 1);
        assert_eq!(text(&doc), "= Title");
        set_heading(&mut doc, 1);
        assert_eq!(text(&doc), "Title");
    }
}
