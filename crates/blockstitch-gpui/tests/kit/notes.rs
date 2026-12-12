//! Comments and floating values on GPUI's test platform: every gesture of
//! `tests/parity/notes.sh` (card drags, collapse clicks, menu rows, floating
//! value drags) must send what the QML canvas sent.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::comments::{Comment, Floating};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

#[derive(Deserialize)]
struct Script {
    comments: Vec<Comment>,
    floating: Vec<Floating>,
}

#[derive(Deserialize)]
struct Step {
    gesture: Value,
    origin: (f64, f64),
    log: Vec<Value>,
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

fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => serde_json::json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        v => v.clone(),
    }
}

fn pair(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

const WINDOW: (f64, f64) = (1000.0, 560.0);

#[gpui::test]
fn every_note_gesture_sends_what_qml_sent(cx: &mut TestAppContext) {
    let script: Script = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/notes/script.json")).unwrap(),
    )
    .unwrap();
    let trace: Vec<Step> = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/fixtures/notes/trace.json")).unwrap(),
    )
    .unwrap();
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/fixtures/geometry/basic.json")).unwrap(),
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
        comments: script.comments.clone(),
        floating: script.floating.clone(),
        ..Default::default()
    };
    let fonts = geo.scene.fonts.clone();
    let origin = trace[0].origin;
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
        StitchCanvas::new(kit, registry, doc.clone(), (900.0, 560.0), origin, cx)
    });
    cx.simulate_resize(size(px(WINDOW.0 as f32), px(WINDOW.1 as f32)));
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
            let mut v = match ev {
                CanvasEvent::Value(e) => serde_json::to_value(e).unwrap(),
                CanvasEvent::Note(e) => serde_json::to_value(e).unwrap(),
                CanvasEvent::Menu(e) => serde_json::to_value(e).unwrap(),
                CanvasEvent::Edit(e) => serde_json::to_value(e).unwrap(),
                CanvasEvent::Palette(_)
                | CanvasEvent::Collection(_)
                | CanvasEvent::KeyCaptureRequested(_)
                | CanvasEvent::Trash(_)
                | CanvasEvent::InstructionEdited(_)
                | CanvasEvent::BreakpointClicked(_)
                | CanvasEvent::MarkClicked(_)
                | CanvasEvent::PaletteDragStarted { .. }
                | CanvasEvent::PaletteDragMoved(_)
                | CanvasEvent::PaletteDragEnded(_)
                | CanvasEvent::PaletteDragCanceled
                | CanvasEvent::RunBranchRequested { .. }
                | CanvasEvent::PickRequested(_)
                | CanvasEvent::PieceActionRequested { .. } => return,
            };
            // The trace names Details' argument `details`.
            if v["kind"] == "detailsRequested" {
                v = serde_json::json!({"kind": "detailsRequested", "details": v["type"]});
            }
            s.borrow_mut().push(norm(&v));
        })
        .detach();
    });
    let at = |(x, y): (f64, f64)| point(px(x as f32), px(y as f32));
    let none = Modifiers::none();
    let mut bad = vec![];
    for step in &trace {
        let g = &step.gesture;
        cx.update(|_, cx| {
            view.update(cx, |c, _| {
                c.set_document(doc.clone());
                c.show_origin(step.origin);
            })
        });
        seen.borrow_mut().clear();
        match g["kind"].as_str().unwrap() {
            "drag" => {
                let (from, to) = (pair(&g["from"]), pair(&g["to"]));
                cx.simulate_mouse_move(at(from), None, none);
                cx.simulate_mouse_down(at(from), MouseButton::Left, none);
                for i in 1..=8 {
                    let t = f64::from(i) / 8.0;
                    let p = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                    let p = ((p.0 + 0.5).floor(), (p.1 + 0.5).floor());
                    cx.simulate_mouse_move(at(p), MouseButton::Left, none);
                }
                cx.simulate_mouse_up(at(to), MouseButton::Left, none);
            }
            "click" => {
                let p = at(pair(&g["at"]));
                cx.simulate_mouse_move(p, None, none);
                cx.simulate_click(p, none);
            }
            _ => {
                let (x, y) = pair(&g["at"]);
                cx.simulate_mouse_move(at((x, y)), None, none);
                cx.simulate_mouse_down(at((x, y)), MouseButton::Right, none);
                cx.simulate_mouse_up(at((x, y)), MouseButton::Right, none);
                cx.run_until_parked();
                let texts: Vec<String> = cx.update(|_, cx| {
                    view.read(cx)
                        .open_menu()
                        .map(|m| m.read(cx).items.iter().map(|i| i.text.clone()).collect())
                        .unwrap_or_default()
                });
                match texts.iter().position(|t| g["row"] == **t) {
                    Some(k) => {
                        // Placed as QML's menu is, kept in the window.
                        let h = 34.0 * texts.len() as f64 + 10.0;
                        let my = y.min(WINDOW.1 - h);
                        let row = at((x + 5.0 + 105.0, my + 5.0 + 34.0 * k as f64 + 17.0));
                        cx.simulate_mouse_move(row, None, none);
                        cx.simulate_click(row, none);
                    }
                    None => bad.push(format!("{g}: no row, menu {texts:?}")),
                }
                cx.run_until_parked();
                if cx.update(|_, cx| view.read(cx).open_menu().is_some()) {
                    cx.simulate_keystrokes("escape");
                }
            }
        }
        cx.run_until_parked();
        let want: Vec<Value> = step.log.iter().map(norm).collect();
        if *seen.borrow() != want {
            bad.push(format!(
                "{g}\n  qml  {}\n  gpui {}",
                serde_json::to_string(&want).unwrap(),
                serde_json::to_string(&*seen.borrow()).unwrap()
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} gestures differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
