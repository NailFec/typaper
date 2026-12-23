//! Document outline extraction and active heading breadcrumb paths.

use crate::Document;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadingEntry {
    pub level: u8,
    pub title: String,
    pub line: usize,
    pub byte_offset: usize,
}

/// Extracts Typst headings (`= Title`) in document order, skipping comments and raw blocks.
pub fn extract_headings(doc: &Document) -> Vec<HeadingEntry> {
    let buffer = doc.buffer();
    let mut out = Vec::new();
    let mut in_raw = false;
    let mut raw_fence = 0usize;
    for line in 0..buffer.line_count() {
        let raw = buffer.line_text(line);
        let trimmed = raw.trim_start();
        if let Some(fence) = raw_fence_len(trimmed) {
            if in_raw {
                if fence >= raw_fence {
                    in_raw = false;
                    raw_fence = 0;
                }
            } else {
                in_raw = true;
                raw_fence = fence;
            }
            continue;
        }
        if in_raw {
            continue;
        }
        if let Some((level, title)) = heading_parts(trimmed)
            && !title.is_empty()
        {
            out.push(HeadingEntry { level, title, line, byte_offset: buffer.line_start(line) });
        }
    }
    out
}

fn raw_fence_len(trimmed: &str) -> Option<usize> {
    let n = trimmed.bytes().take_while(|&b| b == b'`').count();
    (n >= 3).then_some(n)
}

fn heading_parts(trimmed: &str) -> Option<(u8, String)> {
    if trimmed.starts_with("//") {
        return None;
    }
    let hashes = trimmed.bytes().take_while(|&b| b == b'=').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if rest.is_empty() {
        return Some((hashes as u8, String::new()));
    }
    if !(rest.starts_with(' ') || rest.starts_with('\t')) {
        return None;
    }
    Some((hashes as u8, rest.trim().to_string()))
}

/// Computes the active ancestor heading path (`h1 > h2 > h3`) at `caret_line`.
pub fn heading_path_at(headings: &[HeadingEntry], caret_line: usize) -> Vec<&HeadingEntry> {
    let mut stack: Vec<&HeadingEntry> = Vec::new();
    for h in headings {
        if h.line > caret_line {
            break;
        }
        while stack.last().is_some_and(|top| top.level >= h.level) {
            stack.pop();
        }
        stack.push(h);
    }
    stack
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_typst_headings_and_breadcrumb_path() {
        let src =
            "= Guide\nintro\n== Setup\nsteps\n=== Linux\napt\n== Usage\nrun\n```\n= not a heading\n```\n";
        let doc = Document::new(src);
        let headings = extract_headings(&doc);
        assert_eq!(headings.len(), 4);
        assert_eq!(headings[0].title, "Guide");
        assert_eq!(headings[2].title, "Linux");
        let path: Vec<&str> = heading_path_at(&headings, 5).iter().map(|h| h.title.as_str()).collect();
        assert_eq!(path, vec!["Guide", "Setup", "Linux"]);
    }
}
