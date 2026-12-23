use std::{borrow::Cow, ops::Range};

use ropey::Rope;

/// The document text. All offsets are byte offsets unless named otherwise.
///
/// Lines end at `\n`; a `\r` before it belongs to the line ending. A lone `\r`
/// is ordinary text, so it survives a load and save.
#[derive(Clone, Default)]
pub struct Buffer {
    rope: Rope,
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        Self { rope: Rope::from_str(text) }
    }

    pub fn from_rope(rope: Rope) -> Self {
        Self { rope }
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn len(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Always at least 1; text ending in a newline has an empty last line.
    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn line_of(&self, offset: usize) -> usize {
        self.rope.byte_to_line(offset.min(self.len()))
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_byte(line.min(self.line_count()))
    }

    /// The line's text range without its line ending.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.line_start(line);
        let mut end = self.line_start(line + 1);
        if end > start && self.rope.byte(end - 1) == b'\n' {
            end -= 1;
            if end > start && self.rope.byte(end - 1) == b'\r' {
                end -= 1;
            }
        }
        start..end
    }

    pub fn line_text(&self, line: usize) -> Cow<'_, str> {
        self.slice(self.line_range(line))
    }

    pub fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        self.rope.byte_slice(range).into()
    }

    /// Moves `offset` back to a character boundary, clamping it to the text.
    pub fn clamp(&self, offset: usize) -> usize {
        let offset = offset.min(self.len());
        self.rope.char_to_byte(self.rope.byte_to_char(offset))
    }

    /// Replaces `range`, which must lie on character boundaries.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let start = self.rope.byte_to_char(range.start);
        if !range.is_empty() {
            let end = self.rope.byte_to_char(range.end);
            self.rope.remove(start..end);
        }
        if !text.is_empty() {
            self.rope.insert(start, text);
        }
    }

    pub fn to_utf16(&self, offset: usize) -> usize {
        let char = self.rope.byte_to_char(offset.min(self.len()));
        self.rope.char_to_utf16_cu(char)
    }

    pub fn from_utf16(&self, offset: usize) -> usize {
        let char = self.rope.utf16_cu_to_char(offset.min(self.len_utf16()));
        self.rope.char_to_byte(char)
    }

    pub fn len_utf16(&self) -> usize {
        self.rope.len_utf16_cu()
    }
}
