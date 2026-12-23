use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};

use crate::Selection;

/// Consecutive typing within this gap is undone as one step.
const GROUP_GAP: Duration = Duration::from_millis(1000);
/// Caps undo memory during very long editing sessions.
const MAX_UNDO_STEPS: usize = 10_000;
const MAX_UNDO_BYTES: usize = 50 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// Typed text; merges with adjacent typing.
    Type,
    /// Backspace or delete; merges with adjacent deletions.
    Delete,
    /// IME composition; every update until the commit is one step.
    Compose,
    /// Anything else (paste, formatting, ...); always its own step.
    Other,
}

#[derive(Clone, Debug)]
pub(crate) struct Edit {
    pub start: usize,
    pub removed: String,
    pub inserted: String,
}

impl Edit {
    pub fn removed_range(&self) -> Range<usize> {
        self.start..self.start + self.removed.len()
    }
    pub fn inserted_range(&self) -> Range<usize> {
        self.start..self.start + self.inserted.len()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Step {
    id: u64,
    kind: EditKind,
    at: Instant,
    pub edits: Vec<Edit>,
    pub before: Selection,
    pub after: Selection,
}

impl Step {
    fn byte_size(&self) -> usize {
        self.edits.iter().map(|e| e.removed.len() + e.inserted.len()).sum()
    }
}

#[derive(Default)]
pub(crate) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    undo_bytes: usize,
    next_id: u64,
    sealed: bool,
}

impl History {
    /// Identifies the current text state; equal ids mean equal text.
    pub fn state(&self) -> u64 {
        self.undo.back().map_or(0, |step| step.id)
    }

    /// Stops the next edit from merging into the current step.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    pub fn record(&mut self, edit: Edit, kind: EditKind, before: Selection, after: Selection, now: Instant) {
        self.redo.clear();
        self.next_id += 1;
        let id = self.next_id;
        if !self.sealed
            && let Some(last) = self.undo.back_mut()
            && merges(last, &edit, kind, now)
        {
            let prev_bytes = last.byte_size();
            push_coalesced(&mut last.edits, edit);
            if last.edits.iter().all(|edit| edit.removed.is_empty() && edit.inserted.is_empty()) {
                // A cancelled composition leaves nothing to undo.
                self.undo_bytes = self.undo_bytes.saturating_sub(prev_bytes);
                self.undo.pop_back();
                self.sealed = true;
            } else {
                let new_bytes = last.byte_size();
                self.undo_bytes = self.undo_bytes.saturating_sub(prev_bytes) + new_bytes;
                (last.id, last.at, last.after) = (id, now, after);
                self.evict_old();
            }
            return;
        }
        self.sealed = false;
        let step = Step { id, kind, at: now, edits: vec![edit], before, after };
        self.undo_bytes += step.byte_size();
        self.undo.push_back(step);
        self.evict_old();
    }

    /// Records several edits as a single, sealed undo step.
    pub fn record_batch(&mut self, edits: Vec<Edit>, before: Selection, after: Selection, now: Instant) {
        if edits.is_empty() {
            return;
        }
        self.redo.clear();
        self.next_id += 1;
        let id = self.next_id;
        self.sealed = true;
        let step = Step { id, kind: EditKind::Other, at: now, edits, before, after };
        self.undo_bytes += step.byte_size();
        self.undo.push_back(step);
        self.evict_old();
    }

    pub fn undo(&mut self) -> Option<&Step> {
        self.sealed = true;
        let step = self.undo.pop_back()?;
        self.undo_bytes = self.undo_bytes.saturating_sub(step.byte_size());
        self.redo.push(step);
        self.redo.last()
    }

    pub fn redo(&mut self) -> Option<&Step> {
        self.sealed = true;
        let step = self.redo.pop()?;
        self.undo_bytes += step.byte_size();
        self.undo.push_back(step);
        self.undo.back()
    }

    fn evict_old(&mut self) {
        while self.undo.len() > 1 && (self.undo.len() > MAX_UNDO_STEPS || self.undo_bytes > MAX_UNDO_BYTES) {
            if let Some(oldest) = self.undo.pop_front() {
                self.undo_bytes = self.undo_bytes.saturating_sub(oldest.byte_size());
            }
        }
    }
}

fn merges(last: &Step, edit: &Edit, kind: EditKind, now: Instant) -> bool {
    if last.kind != kind {
        return false;
    }
    let Some(prev) = last.edits.last() else {
        return false;
    };
    let recent = now.duration_since(last.at) < GROUP_GAP;
    match kind {
        EditKind::Compose => true,
        EditKind::Type => {
            recent
                && edit.removed.is_empty()
                && edit.start == prev.inserted_range().end
                && !edit.inserted.contains('\n')
        }
        EditKind::Delete => recent && (edit.removed_range().end == prev.start || edit.start == prev.start),
        EditKind::Other => false,
    }
}

/// Appends `edit`, folding it into the previous one where that loses nothing, so
/// long typing runs and compositions stay small.
fn push_coalesced(edits: &mut Vec<Edit>, edit: Edit) {
    let Some(prev) = edits.last_mut() else {
        edits.push(edit);
        return;
    };
    if edit.removed.is_empty() && edit.start == prev.inserted_range().end {
        prev.inserted.push_str(&edit.inserted);
    } else if edit.removed_range() == prev.inserted_range() {
        prev.inserted = edit.inserted;
    } else if edit.inserted.is_empty() && prev.inserted.is_empty() && edit.start == prev.start {
        prev.removed.push_str(&edit.removed);
    } else if edit.inserted.is_empty() && prev.inserted.is_empty() && edit.removed_range().end == prev.start {
        prev.removed.insert_str(0, &edit.removed);
        prev.start = edit.start;
    } else {
        edits.push(edit);
    }
}
