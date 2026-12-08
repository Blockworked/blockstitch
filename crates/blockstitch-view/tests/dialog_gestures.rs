//! Holds the dialogs' behaviour to the real QML: `tests/parity/dialogs-gestures.sh`
//! types, presses keys and clicks through each dialog, and the model must
//! emit the same signals and hold the same texts and changes after each step.

#[path = "support/dialog_state.rs"]
mod dialog_state;

use std::collections::HashMap;

use blockstitch_view::dialogs::{Dialog, DialogLook, Kind, Part, Signal};
use blockstitch_view::edit::{Key, LineEdit};
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{Measured, Table, TextMeasure};
use blockstitch_view::paint::{FontMetrics, Painter};
use dialog_state::dialog;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

/// Qt's widths where it measured them, a rough 7 px a character elsewhere:
/// typing only moves text, never what a click lands on.
struct Loose(Table);

impl TextMeasure for Loose {
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.0
            .lookup("text", text, size, weight)
            .unwrap_or((7.0 * text.chars().count() as f64, 16.0))
    }
    fn advance(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.text(text, size, weight).0
    }
    fn input(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.text(text, size, weight).0
    }
    fn edit(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        (self.text(text, size, weight).0, 1.0)
    }
    fn line_height(&self, size: f64, weight: u16) -> f64 {
        self.0.line_height(size, weight)
    }
    fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> (f64, f64, Vec<usize>) {
        match self.0.lookup("wrap", text, size, weight) {
            Some((w, h)) => (w, h, self.wrap(text, size, weight, width)),
            None => {
                let (w, h) = self.text(text, size, weight);
                (w.min(width), h, vec![])
            }
        }
    }
    fn wrap(&self, text: &str, size: f64, weight: u16, width: f64) -> Vec<usize> {
        self.0.breaks(text, size, weight).unwrap_or_else(|| {
            let _ = width;
            text.char_indices()
                .filter(|(_, c)| *c == '\n')
                .map(|(i, _)| text[..i].chars().count() + 1)
                .collect()
        })
    }
}

fn fixture(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/");
    std::fs::read_to_string(format!("{dir}{name}")).unwrap()
}

fn signal_json(s: &Signal) -> Value {
    match s {
        Signal::Accepted => json!({ "accepted": true }),
        Signal::Rejected => json!({ "rejected": true }),
        Signal::Submitted(n, t) => json!({ "submitted": n, "renameTarget": t }),
        Signal::TextAccepted(t) => json!({ "textAccepted": t }),
        Signal::ApplyRequested(c) => json!({ "applyRequested": c }),
    }
}

/// The text a field or area opens with.
fn opening_text(d: &Dialog, part: Part) -> String {
    let shown = |v: Option<&Value>| match v.and_then(|v| v.get("value")) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    match (&d.kind, part) {
        (Kind::Name { text, .. }, _) => text.clone(),
        (Kind::Text { draft, .. }, _) => draft.clone(),
        (Kind::Screen { fields, .. }, Part::Field(i)) => fields[i].clone(),
        (Kind::Settings { fields, values, .. }, Part::Field(i)) => shown(values.get(&fields[i].id)),
        (Kind::Settings { fields, .. }, Part::Area(i)) => shown(d.current(&fields[i].id)),
        _ => String::new(),
    }
}

struct Session {
    d: Dialog,
    focus: Option<Part>,
    edits: HashMap<Part, LineEdit>,
}

impl Session {
    fn editor(&mut self, part: Part) -> &mut LineEdit {
        let text = opening_text(&self.d, part);
        self.edits
            .entry(part)
            .or_insert_with(|| LineEdit::new(&text))
    }
    fn text_of(&mut self, part: Part) -> String {
        self.editor(part).text()
    }
    fn read_only(&self, part: Part) -> bool {
        matches!(
            (&self.d.kind, part),
            (
                Kind::Text {
                    read_only: true,
                    ..
                },
                Part::Area(_)
            )
        )
    }
    fn change(&mut self, f: impl FnOnce(&mut LineEdit)) {
        let Some(part) = self
            .focus
            .filter(|p| matches!(p, Part::Field(_) | Part::Area(_)))
        else {
            return;
        };
        if self.read_only(part) {
            return;
        }
        let e = self.editor(part);
        let before = e.text();
        f(e);
        let after = e.text();
        if after != before {
            self.d.edited(part, &after);
        }
    }
    fn key(&mut self, key: &str) -> Vec<Signal> {
        let area = matches!(self.focus, Some(Part::Area(_)));
        match key {
            "Escape" => self.d.escape(),
            "Return" if area => {
                self.change(|e| e.insert("\n"));
                vec![]
            }
            "Return" | "Ctrl+Return" => match self.focus {
                Some(p) => self.d.enter(p),
                None => vec![],
            },
            "Ctrl+A" => {
                if let Some(p) = self.focus {
                    let e = self.editor(p);
                    let n = e.len();
                    e.select(0, n);
                }
                vec![]
            }
            "Ctrl+End" => {
                if let Some(p) = self.focus {
                    let e = self.editor(p);
                    let n = e.len();
                    e.move_cursor(n, false);
                }
                vec![]
            }
            "Backspace" => {
                self.change(|e| e.key(Key::Backspace, false));
                vec![]
            }
            k => panic!("no key {k}"),
        }
    }
}

#[test]
fn every_dialog_gesture_matches_qml() {
    let states: Vec<Value> = serde_json::from_str(&fixture("dialogs-paint/states.json")).unwrap();
    let paint: Vec<Shown> =
        serde_json::from_str(&fixture("fixtures/dialogs-paint/paint.json")).unwrap();
    let all: Vec<Measured> = paint.iter().flat_map(|s| s.measures.clone()).collect();
    let measure = Loose(Table::new(&all));
    let icons = Icons::default();
    let script: Vec<Value> =
        serde_json::from_str(&fixture("dialogs-gestures/script.json")).unwrap();
    let trace: Vec<Value> =
        serde_json::from_str(&fixture("fixtures/dialogs-gestures/trace.json")).unwrap();
    let mut trace = trace.iter();
    let mut report = vec![];
    for c in &script {
        let n = c["state"].as_u64().unwrap() as usize;
        let st = &states[n];
        let p = Painter {
            dark: st.get("mode").and_then(Value::as_str) == Some("dark"),
            registry: None,
            measure: &measure,
            fonts: &paint[n].fonts,
            icons: &icons,
        };
        let ww = st.get("width").and_then(Value::as_f64).unwrap_or(900.0);
        let wh = st.get("height").and_then(Value::as_f64).unwrap_or(700.0);
        let d = dialog(st);
        let mut s = Session {
            focus: d.opening_focus(),
            d,
            edits: HashMap::new(),
        };
        if let Kind::Name { rename, .. } = &s.d.kind
            && !rename.is_empty()
        {
            let e = s.editor(Part::Field(0));
            let n = e.len();
            e.select(0, n);
        }
        for (k, step) in c["steps"].as_array().unwrap().iter().enumerate() {
            let what = format!("{} step {k} {step}", c["case"]);
            let look = DialogLook {
                focus: s.focus,
                ..Default::default()
            };
            let panel = s.d.paint(&p, ww, wh, &look);
            let signals = if let Some(click) = step.get("click").and_then(Value::as_str) {
                let i = step.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let settings = matches!(s.d.kind, Kind::Settings { .. });
                let part = match click {
                    "outside" => Part::Outside,
                    "x" => Part::Close,
                    "ok" => Part::Button(0),
                    "cancel" if settings => Part::Button(0),
                    "cancel" => Part::Button(1),
                    "apply" => Part::Button(1),
                    "check" => Part::Check(i),
                    "field" => Part::Field(i),
                    "area" => Part::Area(i),
                    o => panic!("no part {o}"),
                };
                let at = if part == Part::Outside {
                    (5.0, 5.0)
                } else {
                    let (x, y, w, h) = panel
                        .hits
                        .iter()
                        .find(|h| h.1 == part)
                        .unwrap_or_else(|| panic!("{what}: no hit"))
                        .0;
                    (x + w / 2.0, y + h / 2.0)
                };
                let hit = panel.hit(at.0, at.1);
                if hit != part {
                    report.push(format!("{what}: clicked {part:?} but hit {hit:?}"));
                }
                if s.d.takes_focus(part) {
                    s.focus = Some(part);
                    if let Part::Field(_) | Part::Area(_) = part {
                        let e = s.editor(part);
                        let n = e.len();
                        e.move_cursor(n, false);
                    }
                }
                s.d.click(hit)
            } else if let Some(key) = step.get("key").and_then(Value::as_str) {
                s.key(key)
            } else {
                let mut out = vec![];
                for ch in step["type"].as_str().unwrap().chars() {
                    if ch == '\n' {
                        out.extend(s.key("Return"));
                    } else {
                        s.change(|e| e.insert(&ch.to_string()));
                    }
                }
                out
            };
            let q = trace.next().unwrap();
            let visible = s.d.visible;
            let (mut fields, mut areas) = (vec![], vec![]);
            if visible {
                match &s.d.kind.clone() {
                    Kind::Name { .. } => fields.push(s.text_of(Part::Field(0))),
                    Kind::Text { .. } => areas.push(s.text_of(Part::Area(0))),
                    Kind::Screen { fields: f, .. } => {
                        for i in 0..f.len() {
                            fields.push(s.text_of(Part::Field(i)));
                        }
                    }
                    Kind::Settings { fields: f, .. } => {
                        for (i, f) in f.iter().enumerate() {
                            if f.multiline {
                                areas.push(s.text_of(Part::Area(i)));
                            } else if !f.bool && f.choices.is_empty() {
                                fields.push(s.text_of(Part::Field(i)));
                            }
                        }
                    }
                }
            }
            let (error, error_text, valid, changes) = match &s.d.kind {
                Kind::Name { error, .. } => (json!(error), Value::Null, Value::Null, Value::Null),
                Kind::Settings { error, changes, .. } => (
                    Value::Null,
                    json!(error),
                    json!(s.d.valid()),
                    Value::Object(changes.clone()),
                ),
                _ => (Value::Null, Value::Null, Value::Null, Value::Null),
            };
            let ours = json!({
                "signals": signals.iter().map(signal_json).collect::<Vec<_>>(),
                "visible": visible, "error": error, "errorText": error_text, "valid": valid,
                "changes": changes, "fields": fields, "areas": areas,
            });
            for key in ours.as_object().unwrap().keys() {
                if ours[key] != q[key] {
                    report.push(format!(
                        "{what}: {key}\n  qml  {}\n  rust {}",
                        q[key], ours[key]
                    ));
                }
            }
        }
    }
    assert!(trace.next().is_none(), "trace has steps the script doesn't");
    assert!(report.is_empty(), "{}", report.join("\n"));
}
