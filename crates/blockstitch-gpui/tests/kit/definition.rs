//! Make a Block on GPUI's test platform: every gesture of
//! `tests/parity/definition-gestures.sh` (clicks on pieces, buttons and
//! popups, typing, keys) must leave the editor as the QML one was left.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::definition::StitchDefinition;
use blockstitch_view::definition::{Config, Definition, Popup, Sent};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use gpui::{Focusable, Modifiers, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

#[derive(Deserialize)]
struct Case {
    name: String,
    def: Option<Value>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    #[serde(default)]
    gesture: Option<Value>,
    #[serde(default)]
    at: Option<(f64, f64)>,
    state: Value,
}

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

fn popup_name(p: &Popup) -> &'static str {
    match p {
        Popup::Appearance => "BlockAppearancePopup",
        Popup::Icon => "BlockIconPopup",
        Popup::Inputs => "BlockInputsPopup",
        Popup::Details => "Popup",
    }
}

fn state(d: &Definition, popups: &[Popup], sent: &[Sent]) -> Value {
    let pieces: Vec<Value> = d
        .pieces
        .iter()
        .map(|p| {
            json!({
                "component": p.component, "kind": p.kind, "name": p.name, "valueType": p.value_type,
                "id": p.id, "defaultKind": p.default_kind, "defaultText": p.default_text,
                "json": p.json.clone().map(Value::Object), "multiline": p.multiline,
            })
        })
        .collect();
    let sent: Vec<Value> = sent
        .iter()
        .map(|s| match s {
            Sent::Create(draft) => json!({"kind": "create", "draft": draft}),
            Sent::Edit(id, draft) => json!({"kind": "edit", "blockId": id, "draft": draft}),
            Sent::Cancel => json!({"kind": "cancel"}),
        })
        .collect();
    json!({
        "popups": popups.iter().map(popup_name).collect::<Vec<_>>(),
        "pieces": pieces, "selected": d.selected, "editing": d.editing,
        "editorText": d.editor_text, "shape": d.shape, "color": d.color, "icon": d.icon,
        "identifier": d.identifier, "description": d.description, "separators": d.separators,
        "custom": {"open": d.custom_open, "hue": d.hue, "saturation": d.saturation, "value": d.value},
        "sent": sent,
    })
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()))
}

fn normalise(v: &mut Value, names: &mut HashMap<String, String>) {
    match v {
        Value::String(s) if is_uuid(s) => {
            let n = names.len();
            *s = names
                .entry(s.clone())
                .or_insert_with(|| format!("#{n}"))
                .clone();
        }
        Value::Array(a) => a.iter_mut().for_each(|v| normalise(v, names)),
        Value::Object(m) => m.values_mut().for_each(|v| normalise(v, names)),
        _ => {}
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-6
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

#[gpui::test]
fn every_definition_gesture_leaves_what_qml_left(cx: &mut TestAppContext) {
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/{p}")).unwrap();
    let cases: Vec<Case> =
        serde_json::from_str(&read("fixtures/definition-gestures/trace.json")).unwrap();
    let mut measures = vec![];
    let mut fonts = vec![];
    for f in [
        "fixtures/definition-paint/paint.json",
        "fixtures/definition-popups/popups.json",
    ] {
        let shown: Vec<Shown> = serde_json::from_str(&read(f)).unwrap();
        for s in shown {
            measures.extend(s.measures);
            fonts.extend(s.fonts);
        }
    }
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&measures)), fonts));
        StitchDefinition::new(
            kit,
            Definition::new(Config::default(), 7),
            (760.0, 620.0),
            (1000.0, 800.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(1000.0), px(800.0)));
    cx.update(|window, _| window.activate_window());
    let sent = Rc::new(std::cell::RefCell::new(vec![]));
    let s = sent.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev, _| {
            let blockstitch_gpui::definition::DefinitionEvent::Sent(x) = ev;
            s.borrow_mut().push(x.clone());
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
    let mut bad = vec![];
    let mut steps = 0;
    for case in &cases {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.load(case.def.as_ref(), cx);
                window.focus(&v.focus_handle(cx), cx);
            })
        });
        sent.borrow_mut().clear();
        cx.simulate_mouse_move(at(999.0, 799.0), None, none);
        frame(cx);
        let (mut a, mut b) = (HashMap::new(), HashMap::new());
        for (i, step) in case.steps.iter().enumerate() {
            if let Some(g) = &step.gesture {
                if let Some((x, y)) = step.at {
                    cx.simulate_mouse_move(at(x, y), None, none);
                    frame(cx);
                    cx.simulate_click(at(x, y), none);
                }
                if let Some(t) = g.get("type").and_then(Value::as_str) {
                    cx.simulate_input(t);
                }
                if let Some(k) = g.get("key").and_then(Value::as_str) {
                    cx.simulate_keystrokes(match k {
                        "Return" => "enter",
                        "Escape" => "escape",
                        "Backspace" => "backspace",
                        "End" => "end",
                        "Home" => "home",
                        "Tab" => "tab",
                        k => panic!("key {k}"),
                    });
                }
                frame(cx);
            }
            let mut ours = cx.update(|_, cx| {
                let v = view.read(cx);
                state(&v.d, v.popups(), &sent.borrow())
            });
            let mut qml = step.state.clone();
            normalise(&mut ours, &mut a);
            normalise(&mut qml, &mut b);
            let popups: Vec<Value> = qml["popups"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p != &&json!("QQuickRectangle"))
                .cloned()
                .collect();
            qml["popups"] = Value::Array(popups);
            steps += 1;
            for key in ours.as_object().unwrap().keys() {
                if !same(&ours[key], &qml[key]) {
                    bad.push(format!(
                        "{} step {i} {}: {key}\n  qml  {}\n  gpui {}",
                        case.name,
                        step.gesture.clone().unwrap_or(Value::Null),
                        qml[key],
                        ours[key]
                    ));
                    break;
                }
            }
        }
    }
    assert!(steps >= 90, "{steps} steps");
    assert!(
        bad.is_empty(),
        "{} steps differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

fn embedded(
    cx: &mut TestAppContext,
) -> (gpui::Entity<StitchDefinition>, &mut gpui::VisualTestContext) {
    use gpui::{Context, Entity, Render, Window, div, prelude::*};
    struct Host(Entity<StitchDefinition>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().pl(px(350.)).pt(px(90.)).child(self.0.clone())
        }
    }
    let (host, cx) = cx.add_window_view(|_, cx| {
        Host(cx.new(|cx| {
            let kit = Rc::new(Kit::new(cx, false, None, vec![]));
            StitchDefinition::new(
                kit,
                Definition::new(Config::default(), 7),
                (760., 620.),
                (760., 620.),
                cx,
            )
        }))
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.run_until_parked();
    (cx.update(|_, app| host.read(app).0.clone()), cx)
}

#[gpui::test]
fn embedded_preview_scrolls_in_local_coordinates(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
    let (view, cx) = embedded(cx);
    let panel = |cx: &mut gpui::VisualTestContext| cx.update(|_, app| view.read(app).panel());
    let before = panel(cx);
    let (x, y, w, h) = before.preview;
    let position = point(
        px(350. + (x + w - 20.) as f32),
        px(90. + (y + h / 2.) as f32),
    );
    cx.simulate_mouse_move(position, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-20.))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    cx.run_until_parked();
    assert_eq!(panel(cx).scroll.1, before.scroll.1 + 20.);
}

#[gpui::test]
fn nested_icon_picker_scrolls_and_selects_the_visible_tile(cx: &mut TestAppContext) {
    use blockstitch_view::icons::Icons;
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
    let (view, cx) = embedded(cx);
    let names = Icons::names();
    let none = Modifiers::none();
    // First tile in a nine-column grid inside the padded editor.
    let tile = point(px(350. + 132. + 27.), px(90. + 106. + 26.));
    for (position, delta, expected) in [
        (tile, ScrollDelta::Pixels(point(px(0.), px(-52.))), 9),
        (tile, ScrollDelta::Lines(point(0., -1.)), 9),
        (
            point(tile.x, tile.y - px(55.)),
            ScrollDelta::Lines(point(0., -1.)),
            0,
        ),
    ] {
        cx.update(|_, app| {
            view.update(app, |v, cx| {
                v.load(None, cx);
                v.open_popup(Popup::Appearance);
                v.open_popup(Popup::Icon);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(position, None, none);
        cx.simulate_event(ScrollEvent {
            position,
            delta,
            modifiers: none,
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(tile, None, none);
        cx.simulate_click(tile, none);
        cx.run_until_parked();
        cx.update(|_, app| {
            let v = view.read(app);
            assert_eq!(v.popups(), &[Popup::Appearance]);
            assert_eq!(v.d.icon, names[expected]);
        });
    }
}
