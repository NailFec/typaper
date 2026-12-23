use std::{ops::Range, path::Path, time::Instant};

use crate::{
    Buffer, EditKind, LineChange,
    file::{self, FileError, Stamp},
    history::{Edit, History},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Where the selection started.
    pub anchor: usize,
    /// Where the caret is.
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self { anchor: at, head: at }
    }
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// An open document: text, undo history and selection.
pub struct Document {
    buffer: Buffer,
    history: History,
    selection: Selection,
    newline: &'static str,
    bom: bool,
    /// The history state that is on disk.
    saved: u64,
    stamp: Option<Stamp>,
}

/// Everything a background save needs.
pub struct SaveJob {
    text: ropey::Rope,
    bom: bool,
    state: u64,
    expected: Option<Stamp>,
}

impl SaveJob {
    /// Saves even if the file changed on disk.
    pub fn force(mut self) -> Self {
        self.expected = None;
        self
    }

    pub fn run(&self, path: &Path) -> Result<Saved, FileError> {
        let stamp = file::save(path, &self.text, self.bom, self.expected)?;
        Ok(Saved { state: self.state, stamp })
    }
}

pub struct Saved {
    state: u64,
    stamp: Stamp,
}

impl Document {
    pub fn new(text: &str) -> Self {
        Self::from_buffer(Buffer::new(text), false, None)
    }

    pub fn load(path: &Path) -> Result<Self, FileError> {
        let loaded = file::load(path)?;
        Ok(Self::from_buffer(Buffer::from_rope(loaded.text), loaded.bom, Some(loaded.stamp)))
    }

    fn from_buffer(buffer: Buffer, bom: bool, stamp: Option<Stamp>) -> Self {
        let first_end = buffer.line_range(0).end;
        let crlf = first_end < buffer.len() && buffer.rope().byte(first_end) == b'\r';
        Self {
            buffer,
            history: History::default(),
            selection: Selection::default(),
            newline: if crlf { "\r\n" } else { "\n" },
            bom,
            saved: 0,
            stamp,
        }
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Moves the caret; the next edit starts a new undo step.
    pub fn select(&mut self, selection: Selection) {
        let selection = Selection {
            anchor: self.buffer.clamp(selection.anchor),
            head: self.buffer.clamp(selection.head),
        };
        if selection != self.selection {
            self.selection = selection;
            self.history.seal();
        }
    }

    /// The line ending new lines should use.
    pub fn newline(&self) -> &'static str {
        self.newline
    }

    /// Converts line endings of text from elsewhere to the document's.
    pub fn normalize_newlines(&self, text: &str) -> String {
        let unix = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.newline == "\n" { unix } else { unix.replace('\n', self.newline) }
    }

    /// Replaces `range` and puts the caret at `caret`, an offset into the new text.
    pub fn edit_at(
        &mut self,
        range: Range<usize>,
        text: &str,
        caret: Selection,
        kind: EditKind,
        now: Instant,
    ) -> LineChange {
        let edit = Edit {
            start: range.start,
            removed: self.buffer.slice(range).into_owned(),
            inserted: text.to_owned(),
        };
        let before = self.selection;
        let change = self.apply(edit.start, edit.removed.len(), text);
        self.selection =
            Selection { anchor: self.buffer.clamp(caret.anchor), head: self.buffer.clamp(caret.head) };
        self.history.record(edit, kind, before, self.selection, now);
        change
    }

    /// Replaces `range` and puts the caret after the new text.
    pub fn edit(&mut self, range: Range<usize>, text: &str, kind: EditKind) -> LineChange {
        let caret = Selection::caret(range.start + text.len());
        self.edit_at(range, text, caret, kind, Instant::now())
    }

    /// Applies a set of non-overlapping edits (in ascending byte-offset order
    /// against the current text) as a single undo step, then sets `after` as
    /// the new selection.
    pub fn edit_batch(&mut self, edits: &[(Range<usize>, String)], after: Selection) -> Vec<LineChange> {
        if edits.is_empty() {
            self.select(after);
            return Vec::new();
        }
        let before = self.selection;
        let mut recorded = Vec::with_capacity(edits.len());
        let mut changes = Vec::with_capacity(edits.len());
        // Apply from highest offset to lowest so earlier offsets stay valid;
        // replay (redo) applies in this same order and undo unwinds in reverse.
        for (range, text) in edits.iter().rev() {
            let edit = Edit {
                start: range.start,
                removed: self.buffer.slice(range.clone()).into_owned(),
                inserted: text.clone(),
            };
            let change = self.apply(edit.start, edit.removed.len(), &edit.inserted);
            recorded.push(edit);
            changes.push(change);
        }
        self.selection =
            Selection { anchor: self.buffer.clamp(after.anchor), head: self.buffer.clamp(after.head) };
        self.history.record_batch(recorded, before, self.selection, Instant::now());
        changes
    }

    /// Makes the next edit its own undo step.
    pub fn seal_undo(&mut self) {
        self.history.seal();
    }

    pub fn undo(&mut self) -> Vec<LineChange> {
        let Some(step) = self.history.undo() else { return Vec::new() };
        let (edits, selection) = (step.edits.clone(), step.before);
        let changes = edits
            .iter()
            .rev()
            .map(|edit| self.apply(edit.start, edit.inserted.len(), &edit.removed))
            .collect();
        self.selection = selection;
        changes
    }

    pub fn redo(&mut self) -> Vec<LineChange> {
        let Some(step) = self.history.redo() else { return Vec::new() };
        let (edits, selection) = (step.edits.clone(), step.after);
        let changes =
            edits.iter().map(|edit| self.apply(edit.start, edit.removed.len(), &edit.inserted)).collect();
        self.selection = selection;
        changes
    }

    fn apply(&mut self, start: usize, removed: usize, text: &str) -> LineChange {
        let old_end = start + removed;
        let first = self.buffer.line_of(start);
        let old = self.buffer.line_of(old_end) - first + 1;
        self.buffer.replace(start..old_end, text);
        let new_end = start + text.len();
        LineChange { start: first, old, new: self.buffer.line_of(new_end) - first + 1 }
    }

    pub fn is_dirty(&self) -> bool {
        self.history.state() != self.saved
    }

    /// Takes a cheap snapshot to save on another thread.
    pub fn save_job(&mut self) -> SaveJob {
        // Later edits must not merge into the step that is being saved.
        self.history.seal();
        SaveJob {
            text: self.buffer.rope().clone(),
            bom: self.bom,
            state: self.history.state(),
            expected: self.stamp,
        }
    }

    pub fn finish_save(&mut self, saved: Saved) {
        self.saved = saved.state;
        self.stamp = Some(saved.stamp);
    }

    pub fn stamp(&self) -> Option<Stamp> {
        self.stamp
    }
}
