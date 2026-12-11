//! Holds the text field's editing to Qt: `tests/parity/text.sh` drives a
//! real StitchTextField through `text/script.json` with key events, and
//! LineEdit must end every step with Qt's text, cursor, selected text and
//! undo/redo availability.

use blockstitch_view::edit::{Key, LineEdit};
use serde::Deserialize;

#[derive(Deserialize)]
struct Trace {
    steps: Vec<Step>,
    states: Vec<State>,
}

#[derive(Deserialize, Debug)]
struct Step {
    #[serde(rename = "type")]
    typed: Option<String>,
    insert: Option<String>,
    key: Option<String>,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    ctrl: bool,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct State {
    text: String,
    cursor: usize,
    selected: String,
    can_undo: bool,
    can_redo: bool,
}

fn state(e: &LineEdit) -> State {
    State {
        text: e.text(),
        cursor: e.cursor(),
        selected: e.selected_text(),
        can_undo: e.can_undo(),
        can_redo: e.can_redo(),
    }
}

/// Linux's key bindings, as Qt's QKeySequence maps them.
fn apply(e: &mut LineEdit, s: &Step, clipboard: &mut String) {
    if let Some(t) = &s.typed {
        for ch in t.chars() {
            e.insert(&ch.to_string());
        }
        return;
    }
    if let Some(t) = &s.insert {
        e.insert_at(e.cursor(), t);
        return;
    }
    let key = match (s.key.as_deref().unwrap(), s.ctrl) {
        ("Left", false) => Key::Left,
        ("Right", false) => Key::Right,
        ("Left", true) => Key::WordLeft,
        ("Right", true) => Key::WordRight,
        ("Home", _) => Key::Home,
        ("End", _) => Key::End,
        ("Backspace", false) => Key::Backspace,
        ("Backspace", true) => Key::DeleteWordBack,
        ("Delete", false) => Key::Delete,
        ("Delete", true) => Key::DeleteWordForward,
        ("A", true) => Key::SelectAll,
        ("Z", true) if s.shift => Key::Redo,
        ("Z", true) => Key::Undo,
        ("Y", true) => Key::Redo,
        ("Up" | "Down", _) => return,
        ("C", true) => {
            if let Some(c) = e.copy() {
                *clipboard = c;
            }
            return;
        }
        ("X", true) => {
            if let Some(c) = e.cut() {
                *clipboard = c;
            }
            return;
        }
        ("V", true) => {
            e.paste(&clipboard.clone());
            return;
        }
        other => panic!("no binding for {other:?}"),
    };
    let shift = s.shift && !matches!(key, Key::Redo);
    e.key(key, shift);
}

#[test]
fn edits_like_qt() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/text/trace.json"
    );
    let trace: Trace = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut e = LineEdit::default();
    let mut clipboard = String::new();
    assert_eq!(state(&e), trace.states[0]);
    let mut bad = vec![];
    for (i, (step, want)) in trace.steps.iter().zip(&trace.states[1..]).enumerate() {
        apply(&mut e, step, &mut clipboard);
        let got = state(&e);
        if &got != want {
            bad.push(format!("#{i} {step:?}\n  qt   {want:?}\n  rust {got:?}"));
            // Carry on from Qt's state would need its history; stop here.
            break;
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn password_reads_words_off_the_mask_and_never_copies() {
    let mut e = LineEdit::new("ab cd.ef");
    e.password = true;
    // Bullets hold no spaces or separators: one word, end to end.
    e.key(Key::Home, false);
    e.key(Key::WordRight, false);
    assert_eq!(e.cursor(), 8);
    e.key(Key::WordLeft, true);
    assert_eq!(e.selection(), 0..8);
    assert_eq!(e.copy(), None);
    assert_eq!(e.cut(), None);
    assert_eq!(e.text(), "ab cd.ef", "a password cut takes nothing");
    // One step per UTF-16 unit, as Qt's mask has one bullet per unit.
    let mut e = LineEdit::new("a\u{1F600}");
    e.password = true;
    e.key(Key::Left, false);
    assert_eq!(e.cursor(), 2);
    e.select_word_at(0);
    assert_eq!(e.selection(), 0..3);
    e.key(Key::Backspace, false);
    assert_eq!(e.text(), "");
    e.key(Key::Undo, false);
    assert_eq!(
        e.text(),
        "a\u{1F600}",
        "undo still works, as TextInput's does"
    );
}
