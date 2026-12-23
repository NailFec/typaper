//! Line-change bookkeeping for the source editor.

/// The line range that changed after an edit, used to splice the virtualized list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineChange {
    pub start: usize,
    pub old: usize,
    pub new: usize,
}
