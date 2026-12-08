//! The dialogs on GPUI's test platform: every step of
//! `tests/parity/dialogs-gestures.sh` (typing, keys, buttons, the checkbox,
//! a press outside) goes in as pointer and key events, and must emit what
//! the QML emitted and leave the same texts and changes.

#[path = "../../blockstitch-view/tests/support/dialog_state.rs"]
mod dialog_state;

use std::cell::RefCell;
use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::dialog::{DialogEvent, StitchDialog};
use blockstitch_view::dialogs::{Kind, Part, Signal};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use dialog_state::dialog;
use gpui::{Modifiers, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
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

#[gpui::test]
fn every_dialog_gesture_does_what_qml_did(cx: &mut TestAppContext) {
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/{p}")).unwrap();
    let shown: Vec<Shown> =
        serde_json::from_str(&read("fixtures/dialogs-paint/paint.json")).unwrap();
    let mut measures = vec![];
    let mut fonts = vec![];
    for s in shown {
        measures.extend(s.measures);
        fonts.extend(s.fonts);
    }
    let states: Vec<Value> = serde_json::from_str(&read("dialogs-paint/states.json")).unwrap();
    let script: Vec<Value> = serde_json::from_str(&read("dialogs-gestures/script.json")).unwrap();
    let trace: Vec<Value> =
        serde_json::from_str(&read("fixtures/dialogs-gestures/trace.json")).unwrap();
    let mut trace = trace.iter();
    let mut bad = vec![];
    let none = Modifiers::none();
    let at = |x: f64, y: f64| point(px(x as f32), px(y as f32));
    let frame = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    };
    for case in &script {
        let st = states[case["state"].as_u64().unwrap() as usize].clone();
        let ww = st.get("width").and_then(Value::as_f64).unwrap_or(900.0);
        let wh = st.get("height").and_then(Value::as_f64).unwrap_or(700.0);
        let dark = st.get("mode").and_then(Value::as_str) == Some("dark");
        let (m, f) = (measures.clone(), fonts.clone());
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&m)), f));
            StitchDialog::new(kit, dialog(&st), (ww, wh), cx)
        });
        cx.simulate_resize(size(px(ww as f32), px(wh as f32)));
        cx.update(|window, _| window.activate_window());
        let emitted = Rc::new(RefCell::new(vec![]));
        let e = emitted.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev, _| {
                let DialogEvent::Signal(s) = ev;
                e.borrow_mut().push(s.clone());
            })
            .detach();
        });
        frame(cx);
        frame(cx);
        for (n, s) in case["steps"].as_array().unwrap().iter().enumerate() {
            emitted.borrow_mut().clear();
            if let Some(click) = s.get("click").and_then(Value::as_str) {
                let i = s.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let (x, y) = if click == "outside" {
                    (5.0, 5.0)
                } else {
                    let panel = cx.update(|window, cx| view.read(cx).paint(window, cx));
                    let settings = matches!(st["dialog"].as_str(), Some("settings"));
                    let part = match click {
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
                    let (x, y, w, h) = panel.hits.iter().find(|h| h.1 == part).unwrap().0;
                    (x + w / 2.0, y + h / 2.0)
                };
                cx.simulate_mouse_move(at(x, y), None, none);
                frame(cx);
                cx.simulate_click(at(x, y), none);
                frame(cx);
            } else if let Some(key) = s.get("key").and_then(Value::as_str) {
                let k = match key {
                    "Return" => "enter",
                    "Escape" => "escape",
                    "Ctrl+Return" => "ctrl-enter",
                    "Ctrl+A" => "ctrl-a",
                    "Ctrl+End" => "ctrl-end",
                    "Backspace" => "backspace",
                    o => panic!("no key {o}"),
                };
                cx.simulate_keystrokes(k);
                frame(cx);
            } else {
                let text = s["type"].as_str().unwrap();
                for (j, part) in text.split('\n').enumerate() {
                    if j > 0 {
                        cx.simulate_keystrokes("enter");
                    }
                    if !part.is_empty() {
                        cx.simulate_input(part);
                    }
                }
                frame(cx);
            }
            let q = trace.next().unwrap();
            let ours = cx.update(|_, cx| {
                let v = view.read(cx);
                let d = &v.dialog;
                let text = |p: Part| {
                    v.control(p)
                        .and_then(|c| c.read(cx).text())
                        .unwrap_or_default()
                };
                let (mut fields, mut areas) = (vec![], vec![]);
                if d.visible {
                    match &d.kind {
                        Kind::Name { .. } => fields.push(text(Part::Field(0))),
                        Kind::Text { .. } => areas.push(text(Part::Area(0))),
                        Kind::Screen { fields: f, .. } => {
                            fields.extend((0..f.len()).map(|i| text(Part::Field(i))))
                        }
                        Kind::Settings { fields: f, .. } => {
                            for (i, f) in f.iter().enumerate() {
                                if f.multiline {
                                    areas.push(text(Part::Area(i)));
                                } else if !f.bool && f.choices.is_empty() {
                                    fields.push(text(Part::Field(i)));
                                }
                            }
                        }
                    }
                }
                let (error, error_text, valid, changes) = match &d.kind {
                    Kind::Name { error, .. } => {
                        (json!(error), Value::Null, Value::Null, Value::Null)
                    }
                    Kind::Settings { error, changes, .. } => (
                        Value::Null,
                        json!(error),
                        json!(d.valid()),
                        Value::Object(changes.clone()),
                    ),
                    _ => (Value::Null, Value::Null, Value::Null, Value::Null),
                };
                json!({
                    "signals": emitted.borrow().iter().map(signal_json).collect::<Vec<_>>(),
                    "visible": d.visible, "error": error, "errorText": error_text, "valid": valid,
                    "changes": changes, "fields": fields, "areas": areas,
                })
            });
            for k in ours.as_object().unwrap().keys() {
                if ours[k] != q[k] {
                    bad.push(format!(
                        "{} step {n} {s}: {k}\n  qml  {}\n  gpui {}",
                        case["case"], q[k], ours[k]
                    ));
                }
            }
        }
    }
    assert!(trace.next().is_none());
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
