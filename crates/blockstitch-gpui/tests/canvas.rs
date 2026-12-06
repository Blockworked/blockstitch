//! The canvas on GPUI's test platform, driven through real pointer events:
//! every gesture of the QML drag and value traces (`tests/parity/drag.sh`,
//! `value.sh`) must send the same edits the QML canvas sent.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Gesture {
    doc: String,
    origin: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
    edits: Vec<Value>,
}

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Doc,
}

#[derive(Deserialize)]
struct SceneAt {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
struct Doc {
    strands: Vec<Value>,
    variables: Vec<String>,
    #[serde(default)]
    lists: Vec<String>,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
    #[serde(default)]
    definitions: Vec<Value>,
}

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

/// Numbers as floats, so 3 and 3.0 compare equal.
fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => serde_json::json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        v => v.clone(),
    }
}

#[gpui::test]
fn every_drag_sends_what_qml_sent(cx: &mut TestAppContext) {
    replay("drag", cx);
}

#[gpui::test]
fn every_value_drag_sends_what_qml_sent(cx: &mut TestAppContext) {
    replay("value", cx);
}

fn replay(trace: &str, cx: &mut TestAppContext) {
    let trace: Vec<Gesture> = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/{trace}/trace.json")).unwrap(),
    )
    .unwrap();
    let mut bad = vec![];
    for name in ["basic", "pieces"] {
        let geo: Geometry = serde_json::from_str(
            &std::fs::read_to_string(format!("{ROOT}/geometry/{name}.json")).unwrap(),
        )
        .unwrap();
        let mut registry = Registry::default();
        registry.register_rows(geo.document.rows.clone());
        registry.register_operators(geo.document.operators.clone());
        let registry = Rc::new(registry);
        let mut all = geo.measures.clone();
        all.extend(geo.scene.measures.iter().cloned());
        let doc = Document {
            strands: geo.document.strands.clone(),
            variables: geo.document.variables.clone(),
            lists: geo.document.lists.clone(),
            definitions: geo.document.definitions.clone(),
        };
        let gestures: Vec<&Gesture> = trace.iter().filter(|g| g.doc == name).collect();
        let origin = gestures[0].origin;
        let fonts = geo.scene.fonts.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
            StitchCanvas::new(kit, registry, doc.clone(), (900.0, 560.0), origin)
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
                let v = match ev {
                    CanvasEvent::Edit(e) => serde_json::to_value(e),
                    CanvasEvent::Value(e) => serde_json::to_value(e),
                };
                s.borrow_mut().push(norm(&v.unwrap()));
            })
            .detach();
        });
        // QtTest sent whole pixels.
        let at = |x: f64, y: f64| point(px((x + 0.5).floor() as f32), px((y + 0.5).floor() as f32));
        for g in gestures {
            cx.update(|_, cx| {
                view.update(cx, |c, _| {
                    c.set_document(doc.clone());
                    c.show_origin(g.origin);
                })
            });
            seen.borrow_mut().clear();
            let none = Modifiers::none();
            cx.simulate_mouse_move(at(g.from.0, g.from.1), None, none);
            cx.simulate_mouse_down(at(g.from.0, g.from.1), MouseButton::Left, none);
            for i in 1..=8 {
                let t = f64::from(i) / 8.0;
                let p = at(
                    g.from.0 + (g.to.0 - g.from.0) * t,
                    g.from.1 + (g.to.1 - g.from.1) * t,
                );
                cx.simulate_mouse_move(p, MouseButton::Left, none);
            }
            cx.simulate_mouse_up(at(g.to.0, g.to.1), MouseButton::Left, none);
            cx.run_until_parked();
            if *seen.borrow() != g.edits.iter().map(norm).collect::<Vec<_>>() {
                bad.push(format!(
                    "{name} {:?} -> {:?}\n  qml  {:?}\n  gpui {:?}",
                    g.from,
                    g.to,
                    g.edits,
                    seen.borrow()
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} gestures differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
