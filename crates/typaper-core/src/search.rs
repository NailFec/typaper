//! Plain-text and regex Find & Replace engine with live replacement expansion.

use std::ops::Range;

use regex::RegexBuilder;

const MAX_MATCHES: usize = 50_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub query: String,
    pub replacement: String,
    pub use_regex: bool,
    pub case_sensitive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub range: Range<usize>,
    /// Expanded replacement text for this specific match (resolving `$1`, `${name}` in regex mode).
    pub replacement_preview: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub matches: Vec<SearchMatch>,
    pub regex_error: Option<String>,
}

/// Finds all matches of `opts.query` in `text`, computing each match's exact
/// expanded replacement text for real-time preview.
pub fn find_all(text: &str, opts: &SearchOptions) -> SearchResult {
    if opts.query.is_empty() {
        return SearchResult::default();
    }

    if opts.use_regex {
        let compiled =
            RegexBuilder::new(&opts.query).case_insensitive(!opts.case_sensitive).multi_line(true).build();
        match compiled {
            Ok(re) => {
                let mut matches = Vec::new();
                for caps in re.captures_iter(text) {
                    let Some(m) = caps.get(0) else { continue };
                    if m.start() == m.end() {
                        continue;
                    }
                    let mut expanded = String::new();
                    caps.expand(&opts.replacement, &mut expanded);
                    matches.push(SearchMatch { range: m.start()..m.end(), replacement_preview: expanded });
                    if matches.len() >= MAX_MATCHES {
                        break;
                    }
                }
                SearchResult { matches, regex_error: None }
            }
            Err(err) => SearchResult { matches: Vec::new(), regex_error: Some(err.to_string()) },
        }
    } else if opts.case_sensitive {
        let mut matches = Vec::new();
        for (start, matched) in text.match_indices(&opts.query) {
            matches.push(SearchMatch {
                range: start..start + matched.len(),
                replacement_preview: opts.replacement.clone(),
            });
            if matches.len() >= MAX_MATCHES {
                break;
            }
        }
        SearchResult { matches, regex_error: None }
    } else {
        // Case-insensitive literal search using regex::escape so UTF-8 offsets
        // stay 100% exact even when Unicode case-folding changes byte length.
        let escaped = regex::escape(&opts.query);
        let Ok(re) = RegexBuilder::new(&escaped).case_insensitive(true).build() else {
            return SearchResult::default();
        };
        let mut matches = Vec::new();
        for m in re.find_iter(text) {
            matches.push(SearchMatch {
                range: m.start()..m.end(),
                replacement_preview: opts.replacement.clone(),
            });
            if matches.len() >= MAX_MATCHES {
                break;
            }
        }
        SearchResult { matches, regex_error: None }
    }
}

/// Computes a preview of `line_text` (whose buffer range is `line_range`) after
/// applying all matches intersecting that line.
pub fn preview_line_replaced(
    line_text: &str,
    line_range: Range<usize>,
    matches: &[SearchMatch],
) -> Option<String> {
    let first = matches.partition_point(|m| m.range.end <= line_range.start);
    let mut result = String::with_capacity(line_text.len());
    let mut cursor = 0usize;
    let mut touched = false;
    for m in &matches[first..] {
        if m.range.start >= line_range.end {
            break;
        }
        let a = m.range.start.saturating_sub(line_range.start).min(line_text.len());
        let b = m.range.end.saturating_sub(line_range.start).min(line_text.len());
        if a < cursor || b <= a || !line_text.is_char_boundary(a) || !line_text.is_char_boundary(b) {
            continue;
        }
        result.push_str(&line_text[cursor..a]);
        result.push_str(&m.replacement_preview);
        cursor = b;
        touched = true;
    }
    if !touched {
        return None;
    }
    result.push_str(&line_text[cursor..]);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_regex_search_with_capture_preview() {
        let text = "foo 123, Foo 456";
        let res = find_all(
            text,
            &SearchOptions {
                query: "foo".into(),
                replacement: "bar".into(),
                use_regex: false,
                case_sensitive: false,
            },
        );
        assert_eq!(res.matches.len(), 2);
        assert_eq!(res.matches[0].range, 0..3);
        assert_eq!(res.matches[1].range, 9..12);

        let re_res = find_all(
            text,
            &SearchOptions {
                query: r"(?i)(foo) (\d+)".into(),
                replacement: "[$2:$1]".into(),
                use_regex: true,
                case_sensitive: false,
            },
        );
        assert!(re_res.regex_error.is_none());
        assert_eq!(re_res.matches.len(), 2);
        assert_eq!(re_res.matches[0].replacement_preview, "[123:foo]");
        assert_eq!(re_res.matches[1].replacement_preview, "[456:Foo]");
        assert_eq!(
            preview_line_replaced(text, 0..text.len(), &re_res.matches).as_deref(),
            Some("[123:foo], [456:Foo]")
        );
    }

    #[test]
    fn invalid_regex_returns_error_without_panic() {
        let res = find_all(
            "abc",
            &SearchOptions { query: "[unclosed".into(), use_regex: true, ..Default::default() },
        );
        assert!(res.matches.is_empty());
        assert!(res.regex_error.is_some());
    }
}
