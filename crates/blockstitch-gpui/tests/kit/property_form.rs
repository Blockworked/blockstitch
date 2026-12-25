//! The property form on GPUI's test platform: every step of
//! `tests/parity/property-gestures.sh` (typing, switches, combos, sliders,
//! buttons, headings) goes in as pointer and key events, and must report the
//! records the QML reported and leave the same rows and texts.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::property_form::{PropertyEvent, StitchPropertyForm};
use blockstitch_view::controls::Control;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::property_form::{FormPaint, PropertyForm, What, Widget};
use gpui::{Modifiers, TestAppContext, VisualTestContext, div, point, prelude::*, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

fn matches(obj: &str, what: &What) -> bool {
    matches!(
        (obj, what),
        ("property-number", What::Number)
            | ("property-text", What::Text)
            | ("property-multiline", What::Multiline)
            | ("property-json", What::Json)
            | ("property-switch", What::Bool)
            | ("property-optional", What::Optional)
            | ("property-choice", What::Choice)
            | ("property-variant", What::Variant)
            | ("property-slider", What::Slider)
            | ("property-add", What::Add)
            | ("property-remove", What::Remove(_))
            | ("property-vec3", What::Vec3(_))
    )
}

fn find(paint: &FormPaint, t: &Value) -> usize {
    let rows: Vec<String> = t["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap().into())
        .collect();
    let obj = t["obj"].as_str().unwrap();
    let idx = t.get("idx").and_then(Value::as_u64).unwrap_or(0) as usize;
    paint
        .controls
        .iter()
        .enumerate()
        .filter(|(_, (_, c, _))| matches(obj, &c.what) && c.names().starts_with(&rows))
        .nth(idx)
        .map(|(i, _)| i)
        .unwrap_or_else(|| panic!("no {t}"))
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-9
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn frame(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn host_editor_wins_and_reports_what_qml_reported(cx: &mut TestAppContext) {
    let qt: Value = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/property-gestures/host-editor.json"
    ))
    .unwrap();
    let shown = Rc::new(RefCell::new(None));
    let change = Rc::new(RefCell::new(Vec::new()));
    let accept = Rc::new(Cell::new(false));

    let rendered = shown.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let fields = vec![json!({ "name": "tint", "type": "color", "default": "#FFFFFF" })];
        StitchPropertyForm::new(kit, PropertyForm::new(fields, json!({})), 400.0).with_editor(
            "color",
            30.0,
            move |target, edit, _, _| {
                *rendered.borrow_mut() = Some((target.field.clone(), target.value.clone()));
                div()
                    .id("host-color")
                    .size_full()
                    .child(target.value.as_str().unwrap().to_owned())
                    .on_click(move |_, _, cx| edit.submit(json!("#FF0000"), cx))
            },
        )
    });

    let changes = change.clone();
    let accepting = accept.clone();
    cx.update(|window, cx| {
        window.activate_window();
        cx.subscribe(&view, move |v, ev, cx| {
            let PropertyEvent::Changed(next) = ev;
            changes.borrow_mut().push(next.clone());
            if accepting.get() {
                v.update(cx, |v, cx| {
                    v.form.value = next.clone();
                    cx.notify();
                });
            }
        })
        .detach();
    });
    frame(cx);

    let (x, y, w, h) = cx.update(|_, cx| {
        view.update(cx, |v, _| {
            let paint = v.paint();
            assert_eq!(paint.controls.len(), 1);
            let (bounds, target, Widget::Host(kind)) = &paint.controls[0] else {
                panic!("expected a host editor");
            };
            assert_eq!(kind, "color");
            assert_eq!(target.what, What::Host);
            *bounds
        })
    });
    let snapshot = |cx: &mut VisualTestContext| {
        let (field, shown) = shown.borrow().clone().expect("custom editor rendered");
        cx.update(|_, cx| {
            view.update(cx, |v, _| {
                let built_in = v.paint().controls.iter().any(|(_, target, widget)| {
                    matches!(widget, Widget::Control(_)) || v.control(&target.key()).is_some()
                });
                json!({
                    "field": field,
                    "shown": shown,
                    "value": v.form.value,
                    "changes": *change.borrow(),
                    "builtIn": built_in,
                })
            })
        })
    };
    assert_eq!(snapshot(cx), qt["before"]);

    let at = point(px((x + w / 2.0) as f32), px((y + h / 2.0) as f32));
    cx.simulate_click(at, Modifiers::none());
    frame(cx);
    assert_eq!(snapshot(cx), qt["declined"]);

    accept.set(true);
    cx.simulate_click(at, Modifiers::none());
    frame(cx);
    assert_eq!(snapshot(cx), qt["accepted"]);
}

#[gpui::test]
fn every_property_gesture_reports_what_qml_reported(cx: &mut TestAppContext) {
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/{p}")).unwrap();
    let shown: Vec<Shown> =
        serde_json::from_str(&read("fixtures/property-paint/paint.json")).unwrap();
    let mut measures = vec![];
    let mut fonts = vec![];
    for s in shown {
        measures.extend(s.measures);
        fonts.extend(s.fonts);
    }
    let fields: Value = serde_json::from_str(&read("property-paint/fields.json")).unwrap();
    let script: Vec<Value> = serde_json::from_str(&read("property-gestures/script.json")).unwrap();
    let trace: Vec<Value> =
        serde_json::from_str(&read("fixtures/property-gestures/trace.json")).unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&measures)), fonts));
        StitchPropertyForm::new(kit, PropertyForm::new(vec![], json!({})), 400.0)
    });
    cx.simulate_resize(size(px(480.0), px(1400.0)));
    cx.update(|window, _| window.activate_window());
    // The host takes every record, as the harness's `value = next` does.
    let emitted = Rc::new(RefCell::new(vec![]));
    let e = emitted.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |v, ev, cx| {
            let PropertyEvent::Changed(next) = ev;
            e.borrow_mut().push(next.clone());
            v.update(cx, |v, cx| {
                v.form.value = next.clone();
                cx.notify();
            });
        })
        .detach();
    });
    let none = Modifiers::none();
    let at = |x: f64, y: f64| point(px(x as f32), px(y as f32));
    let click = |cx: &mut gpui::VisualTestContext, x: f64, y: f64| {
        cx.simulate_mouse_move(at(x, y), None, none);
        frame(cx);
        cx.simulate_click(at(x, y), none);
        frame(cx);
    };
    let mut bad = vec![];
    let mut n_trace = 0;
    for case in &script {
        let f = fields[case["fields"].as_str().unwrap()]
            .as_array()
            .unwrap()
            .clone();
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.form = PropertyForm::new(f, case["value"].clone());
                cx.notify();
            })
        });
        frame(cx);
        for (n, s) in case["steps"].as_array().unwrap().iter().enumerate() {
            let before = emitted.borrow().len();
            let paint = cx.update(|_, cx| view.update(cx, |v, _| v.paint()));
            if let Some(t) = s.get("type") {
                let i = find(&paint, t);
                let ((x, y, _, _), c, _) = &paint.controls[i];
                click(cx, x + 5.0, y + 5.0);
                cx.simulate_keystrokes(&crate::keys("ctrl-a"));
                let text = s["text"].as_str().unwrap();
                if text.is_empty() {
                    cx.simulate_keystrokes("delete");
                } else {
                    cx.simulate_input(text);
                }
                if c.what != What::Multiline {
                    cx.simulate_keystrokes("enter");
                }
                frame(cx);
            } else if let Some(t) = s.get("toggle") {
                let ((x, y, _, _), _, _) = &paint.controls[find(&paint, t)];
                click(cx, x + 19.0, y + 14.0);
            } else if let Some(t) = s.get("pick") {
                let ((x, y, w, h), _, widget) = &paint.controls[find(&paint, t)];
                let Widget::Control(Control::Combo(combo)) = widget else {
                    panic!()
                };
                click(cx, x + w / 2.0, y + h / 2.0);
                let b = cx.update(|_, cx| {
                    view.update(cx, |v, _| {
                        v.kit().painter().combo_list_box(combo, 0.0, 0.0, *w, *h)
                    })
                });
                let row = s["index"].as_f64().unwrap();
                click(
                    cx,
                    x + b.0 + b.2 / 2.0,
                    y + b.1 + 4.0 + (row + 0.5) * blockstitch_view::popups::COMBO_ROW,
                );
            } else if let Some(t) = s.get("slide") {
                let ((x, y, w, h), _, _) = &paint.controls[find(&paint, t)];
                let px_ = x + 14.0 + s["at"].as_f64().unwrap() * (w - 28.0);
                cx.simulate_mouse_move(at(px_, y + h / 2.0), None, none);
                frame(cx);
                cx.simulate_click(at(px_, y + h / 2.0), none);
                frame(cx);
            } else if let Some(t) = s.get("click") {
                let ((x, y, w, h), _, _) = &paint.controls[find(&paint, t)];
                click(cx, x + w / 2.0, y + h / 2.0);
            } else if let Some(h) = s.get("heading") {
                let names: Vec<String> = h
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r.as_str().unwrap().into())
                    .collect();
                let ((x, y, _, _), _) = paint
                    .headings
                    .iter()
                    .find(|(_, t)| matches!(t.what, What::Nest(_)) && t.names() == names)
                    .unwrap();
                click(cx, x + 4.0, y + 4.0);
            } else if let Some(l) = s.get("section") {
                let ((x, y, _, _), _) = paint
                    .headings
                    .iter()
                    .find(|(_, t)| matches!(&t.what, What::Flip { label, .. } if label == l))
                    .unwrap();
                click(cx, x + 4.0, y + 4.0);
            }
            let q = &trace[n_trace];
            n_trace += 1;
            let (value, rows, texts) = cx.update(|_, cx| {
                view.update(cx, |v, cx| {
                    let paint = v.paint();
                    let texts: Vec<String> = paint
                        .controls
                        .iter()
                        .filter(|(_, t, w)| match w {
                            Widget::Control(Control::Field(_)) | Widget::Area(_) => {
                                let _ = t;
                                true
                            }
                            _ => false,
                        })
                        .map(|(_, t, _)| {
                            v.control(&t.key())
                                .and_then(|c| c.read(cx).text())
                                .unwrap_or_default()
                        })
                        .collect();
                    (v.form.value.clone(), paint.rows, texts)
                })
            });
            let all = emitted.borrow();
            let ours = json!({
                "emitted": all.len() - before,
                "changed": if all.len() > before { all.last().cloned().unwrap() } else { Value::Null },
                "value": value,
                "rows": rows,
                "texts": texts,
            });
            for k in ["emitted", "changed", "value", "rows", "texts"] {
                if !same(&ours[k], &q[k]) {
                    bad.push(format!(
                        "{} step {n} {s}: {k}\n  qml  {}\n  gpui {}",
                        case["case"], q[k], ours[k]
                    ));
                }
            }
        }
    }
    assert_eq!(n_trace, trace.len());
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
