use std::ops::Range;

/// A source range to leave out of the visible text, optionally showing something
/// else in its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hide {
    pub range: Range<usize>,
    pub replacement: &'static str,
}

#[derive(Clone, Debug)]
struct Cut {
    source: Range<usize>,
    display: Range<usize>,
}

/// One line's visible text, and the mapping between it and the source line.
/// Offsets are bytes from the start of the line.
#[derive(Clone, Debug, Default)]
pub struct LineDisplay {
    pub text: String,
    cuts: Vec<Cut>,
}

/// Visual marker painted in the hanging left gutter of a list item so wrapped
/// continuation lines align with the item's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GutterMarker {
    Bullet,
    Number(String),
    Checkbox(bool),
}

/// A line's display mapping together with metadata for hidden block/widget marks.
#[derive(Clone, Debug, Default)]
pub struct DisplayLine {
    pub display: LineDisplay,
    pub gutter: Option<GutterMarker>,
    pub rule_hidden: bool,
    pub fence_hidden: bool,
}

impl LineDisplay {
    /// `hides` must be sorted, non-overlapping and on character boundaries.
    pub fn new(line: &str, hides: &[Hide]) -> Self {
        let mut text = String::with_capacity(line.len());
        let mut cuts = Vec::with_capacity(hides.len());
        let mut at = 0;
        for hide in hides {
            debug_assert!(hide.range.start >= at && hide.range.end <= line.len());
            text.push_str(&line[at..hide.range.start]);
            let start = text.len();
            text.push_str(hide.replacement);
            cuts.push(Cut { source: hide.range.clone(), display: start..text.len() });
            at = hide.range.end;
        }
        text.push_str(&line[at..]);
        Self { text, cuts }
    }

    /// Where a source offset appears. Offsets inside hidden text map to its start.
    pub fn to_display(&self, source: usize) -> usize {
        let ix = self.cuts.partition_point(|cut| cut.source.end <= source);
        if let Some(cut) = self.cuts.get(ix)
            && source >= cut.source.start
        {
            return cut.display.start;
        }
        match ix.checked_sub(1).map(|ix| &self.cuts[ix]) {
            Some(cut) => cut.display.end + (source - cut.source.end),
            None => source,
        }
    }

    /// The source offset for a visible one. Where hidden text sits exactly at
    /// `display`, `after` picks the far side of it instead of the near side.
    pub fn to_source(&self, display: usize, after: bool) -> usize {
        let mut result = display;
        for cut in &self.cuts {
            if display < cut.display.start {
                break;
            }
            if display == cut.display.start && !after {
                return result.min(cut.source.start);
            }
            if display < cut.display.end {
                return cut.source.start;
            }
            result = cut.source.end + (display - cut.display.end);
        }
        result
    }

    /// If `source` is strictly inside a hidden range, snaps it to the end
    /// (`forward == true`) or start (`forward == false`) of that range.
    pub fn snap_out(&self, source: usize, forward: bool) -> usize {
        for cut in &self.cuts {
            if source > cut.source.start && source < cut.source.end {
                return if forward { cut.source.end } else { cut.source.start };
            }
        }
        source
    }

    /// Whether `source` lies strictly inside a hidden source range.
    pub fn is_inside_hidden(&self, source: usize) -> bool {
        self.cuts.iter().any(|cut| source > cut.source.start && source < cut.source.end)
    }
}

/// Source-mode display: the visible text is the source line.
pub fn build_line_display(line_text: &str) -> DisplayLine {
    DisplayLine { display: LineDisplay::new(line_text, &[]), ..Default::default() }
}
