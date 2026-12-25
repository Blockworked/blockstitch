//! Replay Qt's canvas editor gestures, including read-only Record and List
//! previews, at the points recorded by tests/parity/expand.sh.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::dialogs::Part;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{EntityInputHandler, Focusable, Modifiers, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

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
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
    #[serde(default)]
    definitions: Vec<Value>,
}

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        v => v.clone(),
    }
}

#[gpui::test]
fn the_text_editor_opens_and_edits_as_qml(cx: &mut TestAppContext) {
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/{p}")).unwrap();
    let script: Value = serde_json::from_str(&read("expand/script.json")).unwrap();
    let trace: Vec<Value> = serde_json::from_str(&read("fixtures/expand/trace.json")).unwrap();
    assert_eq!(trace.len(), script["gestures"].as_array().unwrap().len());
    let geo: Geometry = serde_json::from_str(&read("fixtures/geometry/custom.json")).unwrap();
    let dialogs: Vec<Shown> =
        serde_json::from_str(&read("fixtures/dialogs-paint/paint.json")).unwrap();
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
    let mut fonts = geo.scene.fonts.clone();
    for s in &dialogs {
        all.extend(s.measures.iter().cloned());
        fonts.extend(s.fonts.iter().copied());
    }
    let mut registry = Registry::default();
    registry.register_rows(geo.document.rows.clone());
    registry.register_operators(geo.document.operators.clone());
    // The first strand only, moved into view, its "dog" made multi-line.
    let mut first = geo.document.strands[0].clone();
    first["x"] = script["at"][0].clone();
    first["y"] = script["at"][1].clone();
    let strands: Vec<Value> =
        serde_json::from_str(&serde_json::to_string(&vec![first]).unwrap().replace(
            r#""value":"dog""#,
            &format!(r#""value":{}"#, script["summary"]),
        ))
        .unwrap();
    let doc = Document {
        strands,
        variables: geo.document.variables.clone(),
        definitions: geo.document.definitions.clone(),
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
        StitchCanvas::new(
            kit,
            Rc::new(registry),
            doc.clone(),
            (900.0, 560.0),
            (450.0, 280.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.update(|window, _| window.activate_window());
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::Value(e) = ev {
                s.borrow_mut().push(norm(&serde_json::to_value(e).unwrap()));
            }
        })
        .detach();
    });
    let none = Modifiers::none();
    let at = |x: f64, y: f64| point(px(x as f32), px(y as f32));
    let frame = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    };
    let editor_text = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            view.read(cx).text_editor().and_then(|d| {
                d.read(cx)
                    .control(Part::Area(0))
                    .and_then(|c| c.read(cx).text())
            })
        })
    };
    let mut bad = vec![];
    for g in &trace {
        let mut doc = doc.clone();
        let structured = match g["actions"][0]["click"].as_str() {
            Some("record") => Some(script["record"].clone()),
            Some("list") => Some(json!([format!(
                "{}{}",
                script["listPrefix"].as_str().unwrap(),
                "x".repeat(script["listLength"].as_u64().unwrap() as usize)
            )])),
            _ => None,
        };
        let inspect = structured.is_some();
        if let Some(value) = structured {
            doc.strands[0]["instructions"][2]["args"][0] =
                json!({"kind": "Structured", "value": value});
        }
        cx.update(|window, cx| {
            view.update(cx, |c, cx| {
                c.set_document(doc.clone());
                c.show_origin((450.0, 280.0));
                window.focus(&c.focus_handle(cx), cx);
            })
        });
        frame(cx);
        seen.borrow_mut().clear();
        let mut opened = None;
        for a in g["actions"].as_array().unwrap() {
            if let Some(p) = a.get("at") {
                let p = at(p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
                cx.simulate_mouse_move(p, None, none);
                frame(cx);
                cx.simulate_click(p, none);
            } else if let Some(t) = a.get("type").and_then(Value::as_str) {
                cx.simulate_input(t);
            } else {
                cx.simulate_keystrokes(&crate::keys(match a["key"].as_str().unwrap() {
                    "ShiftReturn" => "shift-enter",
                    "CtrlReturn" => "ctrl-enter",
                    "Escape" => "escape",
                    "Backspace" => "backspace",
                    "End" => "end",
                    k => panic!("no key {k}"),
                }));
            }
            frame(cx);
            frame(cx);
            if inspect && a["click"] != "close" && a["key"] != "Escape" {
                assert_eq!(editor_text(cx).as_deref(), g["opened"].as_str(), "{a}");
                cx.update(|window, cx| {
                    let d = view.read(cx).text_editor().unwrap();
                    let area = d.read(cx).control(Part::Area(0)).unwrap();
                    assert!(area.read(cx).access_node().read_only);
                    let selection = area.update(cx, |a, cx| {
                        a.selected_text_range(false, window, cx).unwrap()
                    });
                    assert_eq!(selection.range, 0..0);
                });
            }
            if opened.is_none() {
                opened = editor_text(cx);
            }
        }
        let open = cx.update(|_, cx| view.read(cx).text_editor().is_some());
        let want: Vec<Value> = g["log"].as_array().unwrap().iter().map(norm).collect();
        let ours = json!({ "opened": opened, "open": open, "log": *seen.borrow() });
        let theirs = json!({ "opened": g["opened"], "open": g["open"], "log": want });
        if ours != theirs {
            bad.push(format!(
                "{}\n  qml  {theirs}\n  gpui {ours}",
                serde_json::to_string(&g["actions"]).unwrap()
            ));
        }
        if open {
            cx.simulate_keystrokes("escape");
            frame(cx);
        }
    }
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
