//! List and dict editor cards on GPUI's test platform: every gesture of
//! `tests/parity/collections-trace.sh` (header drags, buttons, typing,
//! scrolling) must send what the QML cards sent.

use std::cell::RefCell;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::collections::{DictData, ListData};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::Registry;
use gpui::{
    Focusable, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, point,
    px, size,
};
use serde::Deserialize;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

#[derive(Deserialize)]
struct Script {
    gestures: Vec<Gesture>,
}

#[derive(Deserialize)]
struct Gesture {
    name: String,
    #[serde(default)]
    lists: Vec<ListData>,
    #[serde(default)]
    dicts: Vec<DictData>,
    steps: Vec<Vec<Value>>,
}

#[derive(Deserialize)]
struct Logged {
    name: String,
    log: Vec<Value>,
}

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => serde_json::json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        v => v.clone(),
    }
}

#[gpui::test]
fn every_card_gesture_sends_what_qml_sent(cx: &mut TestAppContext) {
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/{p}")).unwrap();
    let script: Script = serde_json::from_str(&read("collections/script.json")).unwrap();
    let trace: Vec<Logged> =
        serde_json::from_str(&read("fixtures/collections/trace.json")).unwrap();
    let shown: Vec<Shown> = serde_json::from_str(&read("fixtures/collections/paint.json")).unwrap();
    let mut measures = vec![];
    let mut fonts = vec![];
    for s in &shown {
        measures.extend(s.measures.iter().cloned());
        fonts.extend(s.fonts.iter().copied());
    }
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, Some(Table::new(&measures)), fonts));
        StitchCanvas::new(
            kit,
            Rc::new(Registry::default()),
            Document::default(),
            (900.0, 560.0),
            (450.0, 280.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    // Focus changes reach listeners only in an active window.
    cx.update(|window, _| window.activate_window());
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::Collection(e) = ev {
                s.borrow_mut().push(norm(&serde_json::to_value(e).unwrap()));
            }
        })
        .detach();
    });
    let at = |x: f64, y: f64| point(px(x as f32), px(y as f32));
    let num = |v: &Value| v.as_f64().unwrap();
    let none = Modifiers::none();
    let mut bad = vec![];
    for (g, t) in script.gestures.iter().zip(&trace) {
        assert_eq!(g.name, t.name);
        // Cards made afresh, as the QML test empties its lists first.
        for doc in [
            Document::default(),
            Document {
                list_editors: g.lists.clone(),
                dict_editors: g.dicts.clone(),
                ..Default::default()
            },
        ] {
            cx.update(|_, cx| {
                view.update(cx, |c, cx| {
                    c.set_document(doc);
                    cx.notify();
                })
            });
            cx.run_until_parked();
        }
        // The keyboard starts elsewhere, as the test root has it.
        cx.update(|window, cx| view.update(cx, |c, cx| window.focus(&c.focus_handle(cx), cx)));
        seen.borrow_mut().clear();
        for s in &g.steps {
            match s[0].as_str().unwrap() {
                "drag" => {
                    let (fx, fy, tx, ty) = (num(&s[1]), num(&s[2]), num(&s[3]), num(&s[4]));
                    cx.simulate_mouse_move(at(fx, fy), None, none);
                    cx.simulate_mouse_down(at(fx, fy), MouseButton::Left, none);
                    for i in 1..=8 {
                        let k = f64::from(i) / 8.0;
                        let p = (fx + (tx - fx) * k, fy + (ty - fy) * k);
                        // QtTest sends whole pixels.
                        cx.simulate_mouse_move(
                            at((p.0 + 0.5).floor(), (p.1 + 0.5).floor()),
                            MouseButton::Left,
                            none,
                        );
                    }
                    cx.simulate_mouse_up(at(tx, ty), MouseButton::Left, none);
                }
                "click" => {
                    let p = at(num(&s[1]), num(&s[2]));
                    cx.simulate_mouse_move(p, None, none);
                    cx.simulate_click(p, none);
                }
                "type" => cx.simulate_input(s[1].as_str().unwrap()),
                "key" => cx.simulate_keystrokes(&crate::keys(match s[1].as_str().unwrap() {
                    "selectAll" => "ctrl-a",
                    "Return" => "enter",
                    _ => "end",
                })),
                "wheel" => {
                    let p = at(num(&s[1]), num(&s[2]));
                    cx.simulate_mouse_move(p, None, none);
                    cx.simulate_event(ScrollEvent {
                        position: p,
                        delta: ScrollDelta::Lines(point(0.0, (num(&s[3]) / 40.0) as f32)),
                        modifiers: none,
                        touch_phase: TouchPhase::Moved,
                        source: Default::default(),
                    });
                }
                _ => {}
            }
            // A frame, which delivers focus changes as a real one would.
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
        }
        let want: Vec<Value> = t.log.iter().map(norm).collect();
        if *seen.borrow() != want {
            bad.push(format!(
                "{}\n  qml  {}\n  gpui {}",
                g.name,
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
