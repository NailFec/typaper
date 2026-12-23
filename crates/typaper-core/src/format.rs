//! Manual Typst source cleanup.

use crate::config::FormatConfig;

/// Trims trailing whitespace and optionally ensures a final newline.
pub fn format_typst(source: &str, config: &FormatConfig, newline: &str) -> String {
    let unix = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = unix.split('\n').map(str::to_string).collect();
    if config.trim_trailing_whitespace {
        for line in &mut lines {
            let trimmed = line.trim_end_matches([' ', '\t']);
            if trimmed.len() != line.len() {
                *line = trimmed.to_string();
            }
        }
    }
    if config.collapse_blank_lines {
        let mut collapsed = Vec::with_capacity(lines.len());
        let mut blanks = 0usize;
        for line in lines {
            if line.is_empty() {
                blanks += 1;
                if blanks <= 2 {
                    collapsed.push(line);
                }
            } else {
                blanks = 0;
                collapsed.push(line);
            }
        }
        lines = collapsed;
    }
    let mut out = lines.join("\n");
    if config.ensure_final_newline && !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if newline != "\n" {
        out = out.replace('\n', newline);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_ensures_final_newline() {
        let cfg = FormatConfig::default();
        assert_eq!(format_typst("= Title  \nbody", &cfg, "\n"), "= Title\nbody\n");
    }
}
