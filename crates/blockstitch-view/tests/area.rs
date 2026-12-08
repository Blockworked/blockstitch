//! Holds text area editing to Qt's: `tests/parity/area.sh` clicks into a
//! comment's text and a block's text box and presses keys, and the same
//! clicks and keys must leave the cursor, selection and text where Qt did.
//! Qt's cursor rectangles stand in for text measuring.

use blockstitch_view::area::{Area, AreaKey, Lines};
use blockstitch_view::edit::{Key, LineEdit};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Step {
    gesture: Gesture,
    area: (f64, f64, f64, f64),
    rects: Vec<(f64, f64, f64)>,
    state: State,
    log: Vec<Value>,
}

#[derive(Deserialize)]
struct Gesture {
    target: String,
    at: (f64, f64),
    keys: Vec<String>,
    away: bool,
}

#[derive(Deserialize)]
struct State {
    cursor: usize,
    start: usize,
    end: usize,
    text: String,
    focus: bool,
}

/// Qt's lines and prefix widths, read off its cursor rectangles.
fn lines(text: &str, rects: &[(f64, f64, f64)]) -> (Lines, Vec<usize>) {
    let chars: Vec<char> = text.chars().collect();
    // Rectangles are per UTF-16 unit; these texts are all one unit a char.
    assert_eq!(chars.len() + 1, rects.len());
    let mut breaks = vec![];
    let mut starts = vec![0];
    for i in 1..rects.len() {
        if rects[i].1 > rects[i - 1].1 {
            starts.push(i);
            if chars[i - 1] != '\n' {
                breaks.push(i);
            }
        }
    }
    (Lines::new(text, &breaks), starts)
}

fn key(k: &str) -> (AreaKey, bool) {
    match k {
        "Up" => (AreaKey::Up, false),
        "Down" => (AreaKey::Down, false),
        "ShiftUp" => (AreaKey::Up, true),
        "ShiftDown" => (AreaKey::Down, true),
        "Left" => (AreaKey::Line(Key::Left), false),
        "Right" => (AreaKey::Line(Key::Right), false),
        "Home" => (AreaKey::Line(Key::Home), false),
        "End" => (AreaKey::Line(Key::End), false),
        "ShiftEnd" => (AreaKey::Line(Key::End), true),
        "CtrlHome" => (AreaKey::Start, false),
        "CtrlEnd" => (AreaKey::End, false),
        "CtrlLeft" => (AreaKey::Line(Key::WordLeft), false),
        "CtrlRight" => (AreaKey::Line(Key::WordRight), false),
        "SelectAll" => (AreaKey::Line(Key::SelectAll), false),
        "Undo" => (AreaKey::Line(Key::Undo), false),
        "Redo" => (AreaKey::Line(Key::Redo), false),
        "Backspace" => (AreaKey::Line(Key::Backspace), false),
        "Delete" => (AreaKey::Line(Key::Delete), false),
        "Return" => (AreaKey::Newline, false),
        k => panic!("no key {k}"),
    }
}

#[test]
fn text_areas_edit_as_qt_edits() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");
    let script: Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/area/script.json")).unwrap())
            .unwrap();
    let steps: Vec<Step> = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/fixtures/area/trace.json")).unwrap(),
    )
    .unwrap();
    let mut bad = vec![];
    for s in &steps {
        let g = &s.gesture;
        if !s.state.focus && g.keys.iter().all(|k| k != "Escape") {
            // The click missed the area.
            continue;
        }
        // New lines move the lines under later keys: those gestures are
        // about a box's scrolling, which the GPUI test holds.
        if g.keys.iter().any(|k| k == "Return") {
            continue;
        }
        let text = script[&g.target].as_str().unwrap();
        let (lines, starts) = lines(text, &s.rects);
        let mut area = Area::default();
        let mut edit = LineEdit::new(text);
        let units: Vec<u16> = text.encode_utf16().collect();
        // A string's width: read off any line it starts, as text measures alike.
        let width = |prefix: &str| {
            let p: Vec<u16> = prefix.encode_utf16().collect();
            starts
                .iter()
                .find(|&&st| units[st..].starts_with(&p))
                .map_or_else(
                    || panic!("no line starts {prefix:?}"),
                    |&st| s.rects[st + p.len()].0 - s.rects[st].0,
                )
        };
        // QtTest clicks whole pixels of the window.
        let x = (s.area.0 + g.at.0).round() - s.area.0;
        let y = (s.area.1 + g.at.1).round() - s.area.1;
        let line = starts
            .iter()
            .rposition(|&st| s.rects[st].1 <= y)
            .unwrap_or(0);
        area.press(
            &mut edit,
            &lines,
            line,
            x - s.rects[lines.start(line)].0,
            &width,
            false,
        );
        for k in &g.keys {
            if let Some(t) = k.strip_prefix("t:") {
                edit.insert(t);
                area.forget();
                continue;
            }
            if k == "Escape" {
                break;
            }
            // Qt's text area leaves Page Up and Page Down to its scroll view.
            if k.starts_with("Page") {
                continue;
            }
            let (k, shift) = key(k);
            // Lines are the untouched text's: no gesture moves after typing.
            area.key(&mut edit, k, shift, &lines, &width);
        }
        let sel = edit.selection();
        let ours = (edit.cursor(), sel.start, sel.end, edit.text());
        let theirs = (
            s.state.cursor,
            s.state.start,
            s.state.end,
            s.state.text.clone(),
        );
        if ours != theirs {
            bad.push(format!(
                "{} {:?} {:?}\n  qt   {theirs:?}\n  rust {ours:?}",
                g.target, g.at, g.keys
            ));
        }
        let changed = edit.text() != text;
        let sent = changed && (g.away || g.keys.iter().any(|k| k == "Escape"));
        if sent != !s.log.is_empty() {
            bad.push(format!(
                "{} {:?} {:?}: sent {sent}, Qt {:?}",
                g.target, g.at, g.keys, s.log
            ));
        }
    }
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
