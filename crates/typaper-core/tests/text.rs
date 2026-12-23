use std::time::{Duration, Instant};

use proptest::prelude::*;
use typaper_core::{Buffer, Document, EditKind, Hide, LineDisplay, Selection, movement::*};

fn text(doc: &Document) -> String {
    doc.buffer().slice(0..doc.buffer().len()).into_owned()
}

#[test]
fn movement_treats_graphemes_and_line_endings_as_one_step() {
    let buffer = Buffer::new("a👩‍💻é\r\nb");
    let mut at = 0;
    let mut stops = vec![0];
    while at < buffer.len() {
        at = next_grapheme(&buffer, at);
        stops.push(at);
    }
    let mut back = vec![at];
    while at > 0 {
        at = prev_grapheme(&buffer, at);
        back.push(at);
    }
    back.reverse();
    assert_eq!(stops, back);
    assert_eq!(stops.len(), 6);
}

#[test]
fn word_movement() {
    let buffer = Buffer::new("one, two  three\nnext");
    assert_eq!(next_word(&buffer, 0), 3);
    assert_eq!(next_word(&buffer, 8), 15);
    assert_eq!(next_word(&buffer, 15), 16);
    assert_eq!(prev_word(&buffer, 15), 10);
    assert_eq!(prev_word(&buffer, 10), 5);
    assert_eq!(prev_word(&buffer, 16), 15);
    assert_eq!(word_at(&buffer, 6), 5..8);
}

#[test]
fn typing_is_one_undo_step_until_the_caret_moves() {
    let mut doc = Document::new("");
    for (ix, c) in ["a", "b", "c"].iter().enumerate() {
        doc.edit(ix..ix, c, EditKind::Type);
    }
    doc.select(Selection::caret(0));
    doc.edit(0..0, "x", EditKind::Type);
    doc.undo();
    assert_eq!(text(&doc), "abc");
    doc.undo();
    assert_eq!(text(&doc), "");
    doc.redo();
    doc.redo();
    assert_eq!(text(&doc), "xabc");
    assert_eq!(doc.selection(), Selection::caret(1));
}

#[test]
fn a_pause_starts_a_new_undo_step() {
    let mut doc = Document::new("");
    let start = Instant::now();
    doc.edit_at(0..0, "a", Selection::caret(1), EditKind::Type, start);
    doc.edit_at(1..1, "b", Selection::caret(2), EditKind::Type, start + Duration::from_secs(5));
    doc.undo();
    assert_eq!(text(&doc), "a");
}

#[test]
fn backspacing_is_one_step() {
    let mut doc = Document::new("abc");
    doc.edit(2..3, "", EditKind::Delete);
    doc.edit(1..2, "", EditKind::Delete);
    doc.undo();
    assert_eq!(text(&doc), "abc");
}

#[test]
fn a_composition_is_one_step_and_cancelling_leaves_none() {
    let mut doc = Document::new("x");
    doc.edit(1..1, "n", EditKind::Compose);
    doc.edit(1..2, "ni", EditKind::Compose);
    doc.edit(1..3, "你", EditKind::Compose);
    doc.seal_undo();
    assert_eq!(text(&doc), "x你");
    doc.edit(4..4, "h", EditKind::Compose);
    doc.edit(4..5, "", EditKind::Compose);
    doc.seal_undo();
    doc.undo();
    assert_eq!(text(&doc), "x");
    assert!(!doc.is_dirty());
}

#[test]
fn display_mapping() {
    // "a **b** c" shown as "a b c"
    let hides = [Hide { range: 2..4, replacement: "" }, Hide { range: 5..7, replacement: "" }];
    let line = LineDisplay::new("a **b** c", &hides);
    assert_eq!(line.text, "a b c");
    assert_eq!((line.to_display(2), line.to_display(4), line.to_display(7)), (2, 2, 3));
    assert_eq!((line.to_source(2, false), line.to_source(2, true)), (2, 4));
    assert_eq!((line.to_source(3, false), line.to_source(3, true)), (5, 7));
    assert_eq!(line.to_source(5, true), 9);

    let bullet = LineDisplay::new("- x", &[Hide { range: 0..1, replacement: "•" }]);
    assert_eq!(bullet.text, "• x");
    assert_eq!((bullet.to_display(1), bullet.to_source(3, true), bullet.to_source(4, false)), (3, 1, 2));
}

proptest! {
    #[test]
    fn display_offsets_round_trip(line in "[ab中é]{0,20}", cuts in prop::collection::vec(any::<bool>(), 20)) {
        let mut hides: Vec<Hide> = Vec::new();
        for ((start, c), cut) in line.char_indices().zip(cuts) {
            let end = start + c.len_utf8();
            if cut {
                match hides.last_mut() {
                    Some(last) if last.range.end == start => last.range.end = end,
                    _ => hides.push(Hide { range: start..end, replacement: "" }),
                }
            }
        }
        let shown = LineDisplay::new(&line, &hides);
        for display in (0..=shown.text.len()).filter(|ix| shown.text.is_char_boundary(*ix)) {
            for after in [false, true] {
                let source = shown.to_source(display, after);
                prop_assert!(line.is_char_boundary(source));
                prop_assert_eq!(shown.to_display(source), display);
            }
        }
        for source in (0..=line.len()).filter(|ix| line.is_char_boundary(*ix)) {
            prop_assert!(shown.text.is_char_boundary(shown.to_display(source)));
        }
    }

    #[test]
    fn utf16_offsets_round_trip(text in "[a中é👩\n]{0,30}") {
        let buffer = Buffer::new(&text);
        for at in (0..=text.len()).filter(|ix| text.is_char_boundary(*ix)) {
            prop_assert_eq!(buffer.to_utf16(at), text[..at].encode_utf16().count());
            prop_assert_eq!(buffer.from_utf16(buffer.to_utf16(at)), at);
        }
    }
}
