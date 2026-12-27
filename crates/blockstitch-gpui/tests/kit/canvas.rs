//! The canvas on GPUI's test platform, driven through real pointer events:
//! every gesture of the QML drag and value traces (`tests/parity/drag.sh`,
//! `value.sh`) and every typing of the edit trace (`edit.sh`) must send the
//! same edits the QML canvas sent.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::lookup::Lookup;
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

#[gpui::test]
fn text_selection_and_background_pan_follow_qt(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    use blockstitch_view::scene::Item;
    use gpui::{Pixels, Point, VisualTestContext};
    use serde_json::json;

    #[derive(Deserialize)]
    struct Drag {
        start: (f32, f32),
        step: (f32, f32),
        count: u16,
    }
    #[derive(Deserialize)]
    struct Trace {
        row: Row,
        instruction: Value,
        selection: Drag,
        pan: Drag,
        edits: Vec<Value>,
    }

    let source = include_str!("../../../../tests/parity/fixtures/fields/pan.json");
    let trace: Trace = serde_json::from_str(source).unwrap();
    let expected: Value = serde_json::from_str(source).unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(
        trace.instruction["type"].as_str().unwrap().into(),
        trace.row,
    )]));
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![json!({
                    "id": "strand", "x": 40, "y": 40, "instructions": [trace.instruction]
                })],
                ..Default::default()
            },
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    let events = Rc::new(RefCell::new(vec![]));
    let field = cx.update(|_, app| {
        let log = events.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            log.borrow_mut().push(event.clone());
        })
        .detach();
        let canvas = view.read(app);
        let block = canvas
            .layout()
            .block(&canvas.document().strands[0]["instructions"][0])
            .unwrap();
        let mut field = None;
        block.walk(40.0, 40.0, &mut |node, x, y| {
            if matches!(node.kind, Kind::TextField { .. }) {
                field = Some(point(px(x as f32), px(y as f32)));
            }
        });
        field.expect("text field in the row")
    });
    let drag = |cx: &mut VisualTestContext, offset: Point<Pixels>, gesture: &Drag| {
        let from = offset + point(px(gesture.start.0), px(gesture.start.1));
        let step = point(px(gesture.step.0), px(gesture.step.1));
        let none = Modifiers::none();
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        for n in 1..=gesture.count {
            cx.simulate_mouse_move(from + step * f32::from(n), Some(MouseButton::Left), none);
        }
        cx.simulate_mouse_up(
            from + step * f32::from(gesture.count),
            MouseButton::Left,
            none,
        );
        cx.run_until_parked();
    };
    let block_at = |cx: &mut VisualTestContext| {
        cx.update(|_, app| {
            view.read(app)
                .items()
                .into_iter()
                .find_map(|item| match item {
                    Item::Path {
                        x,
                        y,
                        surface: Some(_),
                        ..
                    } => Some((x, y)),
                    _ => None,
                })
                .expect("painted block")
        })
    };
    let before = block_at(cx);
    drag(cx, field, &trace.selection);
    let selected = cx.update(|_, app| {
        view.read(app)
            .typing_state()
            .is_some_and(|(_, selection, _)| !selection.is_empty())
    });
    assert_eq!(json!(selected), expected["selection"]["selected"]);
    assert_eq!(
        json!(block_at(cx) != before),
        expected["selection"]["panned"]
    );
    drag(cx, point(px(0.0), px(0.0)), &trace.pan);
    let after = block_at(cx);
    assert_eq!(
        json!((before.1 - after.1).signum() as i32),
        expected["pan"]["direction"]
    );
    assert_eq!(trace.edits.len(), 0);
    assert!(events.borrow().is_empty(), "{:?}", events.borrow());
}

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
            ..Default::default()
        };
        let gestures: Vec<&Gesture> = trace.iter().filter(|g| g.doc == name).collect();
        let origin = gestures[0].origin;
        let fonts = geo.scene.fonts.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
            StitchCanvas::new(kit, registry, doc.clone(), (900.0, 560.0), origin, cx)
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
                let v = match ev {
                    CanvasEvent::Edit(e) => serde_json::to_value(e),
                    CanvasEvent::Value(e) => serde_json::to_value(e),
                    CanvasEvent::Menu(_)
                    | CanvasEvent::Palette(_)
                    | CanvasEvent::Note(_)
                    | CanvasEvent::Collection(_)
                    | CanvasEvent::InstructionEdited(_)
                    | CanvasEvent::KeyCaptureRequested(_)
                    | CanvasEvent::Trash(_)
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

#[derive(Deserialize)]
struct Typing {
    doc: String,
    origin: (f64, f64),
    at: (f64, f64),
    typed: String,
    blur: bool,
    edits: Vec<Value>,
}

#[gpui::test]
fn typing_into_fields_sends_what_qml_sent(cx: &mut TestAppContext) {
    let trace: Vec<Typing> =
        serde_json::from_str(&std::fs::read_to_string(format!("{ROOT}/edit/trace.json")).unwrap())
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
            ..Default::default()
        };
        let typings: Vec<&Typing> = trace.iter().filter(|t| t.doc == name).collect();
        let fonts = geo.scene.fonts.clone();
        let origin = typings[0].origin;
        let (view, cx) = cx.add_window_view(|_, cx| {
            // Typed text is measured by GPUI; the rest as Qt measured it.
            let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
            StitchCanvas::new(kit, registry, doc.clone(), (900.0, 560.0), origin, cx)
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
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
        let at = |x: f64, y: f64| point(px((x + 0.5).floor() as f32), px((y + 0.5).floor() as f32));
        let none = Modifiers::none();
        for t in typings {
            cx.update(|_, cx| {
                view.update(cx, |c, _| {
                    c.set_document(doc.clone());
                    c.show_origin(t.origin);
                })
            });
            cx.run_until_parked();
            seen.borrow_mut().clear();
            let p = at(t.at.0, t.at.1);
            cx.simulate_mouse_move(p, None, none);
            cx.simulate_click(p, none);
            cx.simulate_keystrokes(&crate::keys("ctrl-a"));
            if t.typed.is_empty() {
                cx.simulate_keystrokes("backspace");
            } else {
                cx.simulate_input(&t.typed);
            }
            if t.blur {
                // A press on the empty canvas takes the keyboard away.
                cx.simulate_click(at(895.0, 5.0), none);
            } else {
                cx.simulate_keystrokes("enter");
            }
            cx.run_until_parked();
            let want: Vec<Value> = t.edits.iter().map(norm).collect();
            if *seen.borrow() != want {
                bad.push(format!(
                    "{name} {:?} {:?}\n  qml  {:?}\n  gpui {:?}",
                    t.at,
                    t.typed,
                    want,
                    seen.borrow()
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} typings differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[derive(Deserialize)]
struct Click {
    doc: String,
    origin: (f64, f64),
    at: (f64, f64),
    menus: Vec<Opened>,
    picked: Option<usize>,
    sent: Vec<Value>,
}

#[derive(Deserialize)]
struct Opened {
    x: f64,
    y: f64,
    rows: Vec<Value>,
}

#[gpui::test]
fn right_clicks_open_what_qml_opened(cx: &mut TestAppContext) {
    use blockstitch_view::menus::{HostItem, MenuSetup};
    let trace: Vec<Click> =
        serde_json::from_str(&std::fs::read_to_string(format!("{ROOT}/menu/trace.json")).unwrap())
            .unwrap();
    let host = |id: &str, icon: &str, text: &str, danger: bool| HostItem {
        id: id.into(),
        icon: icon.into(),
        text: text.into(),
        danger,
    };
    let mut bad = vec![];
    for name in ["basic", "pieces", "custom"] {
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
            ..Default::default()
        };
        let clicks: Vec<&Click> = trace.iter().filter(|t| t.doc == name).collect();
        let fonts = geo.scene.fonts.clone();
        let origin = clicks[0].origin;
        let setup = MenuSetup {
            block_menu: vec![
                host("run", "play", "Run strand", false),
                host("forget", "eraser", "Forget", true),
            ],
            canvas_menu: vec![host("tidy", "layout-grid", "Tidy up", false)],
            can_paste: name == "pieces",
            ..Default::default()
        };
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
            let mut c = StitchCanvas::new(kit, registry, doc.clone(), (900.0, 560.0), origin, cx);
            c.set_menu_setup(setup);
            c
        });
        // The QML test window, which keeps a menu inside it.
        cx.simulate_resize(size(px(1000.0), px(560.0)));
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
                if let CanvasEvent::Menu(e) = ev {
                    let mut v = serde_json::to_value(e).unwrap();
                    // The trace keeps an instruction's id.
                    if let Some(i) = v.get_mut("instruction") {
                        *i = i["id"].clone();
                    }
                    s.borrow_mut().push(norm(&v));
                }
            })
            .detach();
        });
        let at = |x: f64, y: f64| point(px(x as f32), px(y as f32));
        let none = Modifiers::none();
        for t in clicks {
            cx.update(|_, cx| view.update(cx, |c, _| c.show_origin(t.origin)));
            seen.borrow_mut().clear();
            let p = at(t.at.0, t.at.1);
            cx.simulate_mouse_move(p, None, none);
            cx.simulate_mouse_down(p, MouseButton::Right, none);
            cx.simulate_mouse_up(p, MouseButton::Right, none);
            cx.run_until_parked();
            let rows: Vec<Value> = cx.update(|_, cx| {
                view.read(cx)
                    .open_menu()
                    .map(|m| {
                        m.read(cx)
                            .items
                            .iter()
                            .map(|i| {
                                serde_json::json!({"text": i.text, "iconName": i.icon_name,
                                    "danger": i.danger, "enabled": i.enabled})
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            });
            let theirs: Vec<Value> = t.menus.iter().flat_map(|m| m.rows.clone()).collect();
            if rows != theirs {
                bad.push(format!(
                    "{name} {:?} rows\n  qml  {theirs:?}\n  gpui {rows:?}",
                    t.at
                ));
            }
            if let (Some(k), Some(m)) = (t.picked, t.menus.first()) {
                // QML's row, where QML stood it: a different placement misses.
                let row = at(m.x + 110.0, m.y + 5.0 + 34.0 * k as f64 + 17.0);
                cx.simulate_mouse_move(row, None, none);
                cx.simulate_click(row, none);
                cx.run_until_parked();
                let want: Vec<Value> = t.sent.iter().map(norm).collect();
                if *seen.borrow() != want {
                    bad.push(format!(
                        "{name} {:?} row {k}\n  qml  {want:?}\n  gpui {:?}",
                        t.at,
                        seen.borrow()
                    ));
                }
            }
            if cx.update(|_, cx| view.read(cx).open_menu().is_some()) {
                cx.simulate_keystrokes("escape");
                cx.run_until_parked();
            }
        }
    }
    let n = bad.len();
    bad.truncate(8);
    assert!(n == 0, "{n} right clicks differ:\n{}", bad.join("\n"));
}

#[derive(Deserialize)]
struct PaletteTrace {
    gestures: Vec<PaletteGesture>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
struct PaletteGesture {
    doc: String,
    entry: String,
    spec: Value,
    origin: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
    offset: (f64, f64),
    edits: Vec<Value>,
}

/// `tests/parity/palette-drag.sh`'s drags, handed to the canvas as a host
/// hands it a palette drag, must drop what QML dropped.
#[gpui::test]
fn every_palette_drag_drops_what_qml_dropped(cx: &mut TestAppContext) {
    let trace: PaletteTrace = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/palette-drag/trace.json")).unwrap(),
    )
    .unwrap();
    let mut bad = vec![];
    for name in ["basic", "pieces", "custom"] {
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
        all.extend(trace.measures.iter().cloned());
        let doc = Document {
            strands: geo.document.strands.clone(),
            variables: geo.document.variables.clone(),
            lists: geo.document.lists.clone(),
            definitions: geo.document.definitions.clone(),
            ..Default::default()
        };
        let gestures: Vec<&PaletteGesture> =
            trace.gestures.iter().filter(|g| g.doc == name).collect();
        let fonts = geo.scene.fonts.clone();
        let origin = gestures[0].origin;
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
            StitchCanvas::new(kit, registry, doc.clone(), (900.0, 560.0), origin, cx)
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
                if let CanvasEvent::Palette(e) = ev {
                    s.borrow_mut().push(norm(&serde_json::to_value(e).unwrap()));
                }
            })
            .detach();
        });
        for g in gestures {
            seen.borrow_mut().clear();
            cx.update(|_, cx| {
                view.update(cx, |c, cx| {
                    c.set_document(doc.clone());
                    c.show_origin(g.origin);
                    c.palette_begin(&g.spec, g.offset, "new", cx);
                    c.palette_move(g.from, cx);
                    for i in 1..=8 {
                        let t = f64::from(i) / 8.0;
                        let p = (
                            g.from.0 + (g.to.0 - g.from.0) * t,
                            g.from.1 + (g.to.1 - g.from.1) * t,
                        );
                        c.palette_move(p, cx);
                    }
                    c.palette_end(g.to, cx);
                })
            });
            cx.run_until_parked();
            if *seen.borrow() != g.edits.iter().map(norm).collect::<Vec<_>>() {
                bad.push(format!(
                    "{name} {} -> {:?}\n  qml  {:?}\n  gpui {:?}",
                    g.entry,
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
        bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[gpui::test]
fn palette_landing_replays_qt_document_and_reply_order(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;
    use serde_json::json;
    use std::time::Duration;

    #[derive(Deserialize)]
    struct Trial {
        actions: Vec<String>,
        held: Vec<bool>,
        edit: Value,
    }
    #[derive(Deserialize)]
    struct LandingTrace {
        spec: Value,
        to: (f64, f64),
        offset: (f64, f64),
        origin: (f64, f64),
        traces: Vec<Trial>,
    }
    let trace: LandingTrace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/palette-drag/landing.json"
    ))
    .unwrap();
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/basic.json")).unwrap(),
    )
    .unwrap();
    let doc = Document {
        strands: geo.document.strands,
        ..Default::default()
    };
    let mut registry = Registry::default();
    registry.register_rows(geo.document.rows);
    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(
                cx,
                false,
                Some(Table::new(&geo.measures)),
                geo.scene.fonts,
            )),
            Rc::new(registry),
            doc.clone(),
            (900.0, 560.0),
            trace.origin,
            cx,
        )
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Palette(edit) = event {
                seen.borrow_mut().push(serde_json::to_value(edit).unwrap());
            }
        })
        .detach();
    });
    for trial in trace.traces {
        let mut published = false;
        let id = cx.update(|_, app| {
            view.update(app, |canvas, cx| {
                canvas.set_document(doc.clone());
                assert!(canvas.palette_begin(&trace.spec, trace.offset, "new", cx));
                canvas.palette_move(trace.to, cx);
                canvas.palette_end(trace.to, cx);
                canvas.pending_palette_drop().unwrap()
            })
        });
        let edits = std::mem::take(&mut *seen.borrow_mut());
        assert_eq!(
            edits.iter().map(norm).collect::<Vec<_>>(),
            [norm(&trial.edit)]
        );
        let x = trial.edit["x"].as_f64().unwrap();
        let y = trial.edit["y"].as_f64().unwrap();
        let assert_state = |canvas: &StitchCanvas, held, published| {
            assert_eq!(
                canvas.pending_palette_drop() == Some(id),
                held,
                "actions {:?}",
                trial.actions
            );
            let has_block_at_landing = canvas.items().into_iter().any(|item| matches!(item,
                Item::Path { x: px, y: py, surface: Some(_), .. }
                if (px - x - trace.origin.0).abs() < 0.01 && (py - y - trace.origin.1).abs() < 0.01
            ));
            assert_eq!(
                has_block_at_landing,
                held || published,
                "actions {:?}",
                trial.actions
            );
        };
        cx.update(|_, app| assert_state(view.read(app), trial.held[0], published));
        for (action, held) in trial.actions.iter().zip(trial.held.iter().skip(1)) {
            if action == "timeout" {
                cx.run_until_parked();
                clock.advance_clock(Duration::from_millis(1501));
                cx.run_until_parked();
            }
            cx.update(|_, app| view.update(app, |canvas, cx| {
                match action.as_str() {
                    "same" => canvas.set_document(doc.clone()),
                    "accept" => canvas.reply_to_palette_drop(id, true, cx),
                    "reject" => canvas.reply_to_palette_drop(id, false, cx),
                    "switch" => canvas.switch_document(doc.clone(), cx),
                    "publish" => {
                        published = true;
                        let mut changed = doc.clone();
                        changed.strands.push(json!({
                            "id": "inserted", "x": x, "y": y, "instructions": [trial.edit["instruction"]]
                        }));
                        canvas.set_document(changed);
                    }
                    "timeout" => {}
                    _ => panic!("unknown action {action}"),
                }
                assert_state(canvas, *held, published);
            }));
        }
    }
}

#[gpui::test]
fn palette_lock_and_host_variable_fields_replay_qt(cx: &mut TestAppContext) {
    #[derive(Deserialize)]
    struct Trace {
        row: Row,
        fields: HashMap<String, Vec<String>>,
        spec: Value,
        from: (f64, f64),
        offset: (f64, f64),
        origin: (f64, f64),
        edits: Vec<Value>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/palette-drag/variable.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    let kind = trace.spec["instruction"]["type"].as_str().unwrap();
    registry.register_rows(HashMap::from([(kind.into(), trace.row)]));
    registry.register_variable_fields(trace.fields);
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document::default(),
            (900.0, 560.0),
            trace.origin,
            cx,
        )
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let log = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Palette(edit) = event {
                log.borrow_mut().push(serde_json::to_value(edit).unwrap());
            }
        })
        .detach();
        view.update(app, |canvas, cx| {
            canvas.set_palette_locked(true, cx);
            assert!(!canvas.palette_begin(&trace.spec, trace.offset, "new", cx));
            canvas.palette_activate(&trace.spec, "new", cx);
            canvas.set_palette_locked(false, cx);
            assert!(canvas.palette_begin(&trace.spec, trace.offset, "new", cx));
            canvas.palette_move(trace.from, cx);
            canvas.set_palette_locked(true, cx);
            assert!(canvas.palette_ghost().is_none());
            canvas.palette_end(trace.from, cx);
            canvas.set_palette_locked(false, cx);
            canvas.palette_activate(&trace.spec, "new", cx);
            canvas.set_document(Document {
                variables: vec!["my variable".into()],
                ..Default::default()
            });
            canvas.palette_activate(&trace.spec, "new", cx);
        });
    });
    assert_eq!(
        seen.borrow().iter().map(norm).collect::<Vec<_>>(),
        trace.edits.iter().map(norm).collect::<Vec<_>>()
    );
}

// DropHandoff's release-to-document case with an asynchronous host.
#[gpui::test]
fn dropped_stack_stays_at_landing_until_confirmation_or_timeout(cx: &mut TestAppContext) {
    let clock = cx.executor();
    use blockstitch_view::scene::Item;
    use serde_json::json;
    use std::time::Duration;

    let mut doc = Document {
        strands: vec![json!({
            "id": "source", "x": 40, "y": 40,
            "instructions": [{"id": "moved", "type": "Wait", "duration": {"kind": "Number", "value": 100}}]
        })],
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            doc.clone(),
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.update(|window, app| {
        window.refresh();
        window.draw(app).clear(app);
    });
    let position = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, app| {
            view.read(app)
                .items()
                .into_iter()
                .find_map(|item| match item {
                    Item::Path {
                        x,
                        y,
                        surface: Some(_),
                        ..
                    } => Some((x, y)),
                    _ => None,
                })
                .expect("stack outline")
        })
    };
    assert_eq!(position(cx), (40.0, 40.0));
    let drag = |cx: &mut gpui::VisualTestContext, from, to| {
        let p = |(x, y)| point(px(x), px(y));
        let none = Modifiers::none();
        cx.simulate_mouse_down(p(from), MouseButton::Left, none);
        cx.simulate_mouse_move(p(to), Some(MouseButton::Left), none);
        cx.simulate_mouse_up(p(to), MouseButton::Left, none);
        cx.run_until_parked();
    };
    drag(cx, (50.0, 50.0), (310.0, 110.0));
    assert_eq!(position(cx), (300.0, 100.0));
    cx.update(|_, app| view.update(app, |canvas, _| canvas.set_document(doc.clone())));
    assert_eq!(
        position(cx),
        (300.0, 100.0),
        "unchanged snapshots preserve the landing"
    );
    doc.strands[0]["x"] = 300.into();
    doc.strands[0]["y"] = 100.into();
    cx.update(|_, app| view.update(app, |canvas, _| canvas.set_document(doc.clone())));
    assert_eq!(position(cx), (300.0, 100.0), "confirmation lands in place");
    drag(cx, (310.0, 110.0), (510.0, 210.0));
    assert_eq!(position(cx), (500.0, 200.0));
    clock.advance_clock(Duration::from_millis(1501));
    cx.run_until_parked();
    assert_eq!(
        position(cx),
        (300.0, 100.0),
        "timeout restores the last document"
    );
}

#[gpui::test]
fn selecting_a_canvas_dropdown_sends_its_wire_value(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    use serde_json::json;

    let row = serde_json::from_value(json!({
        "head": [
            {"kind": "dropdown", "key": "mode", "options": [
                {"value": "a", "label": "First"}, {"value": "b", "label": "Second"}
            ]},
            {"kind": "value", "key": "argument", "field": "TestArg", "options": [
                {"value": "10", "label": "Ten"}, {"value": "20", "label": "Twenty"}
            ]}
        ]
    }))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("Choose".into(), row)]));
    let instruction = json!({"id": "block", "type": "Choose", "mode": "a",
        "argument": {"kind": "Text", "value": "10"}});
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![
                    json!({"id": "strand", "x": 40, "y": 40, "instructions": [instruction]}),
                ],
                ..Default::default()
            },
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    let seen = Rc::new(RefCell::new(vec![]));
    cx.update(|window, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
        .detach();
        window.refresh();
        window.draw(app).clear(app);
    });
    let picks = cx.update(|_, app| {
        let mut picks = vec![];
        let root = view.read(app).layout().block(&instruction).unwrap();
        root.walk(40.0, 40.0, &mut |node, x, y| {
            if matches!(node.kind, Kind::Combo { .. } | Kind::EnumLeaf { .. }) {
                picks.push(point(px((x + 10.0) as f32), px((y + 10.0) as f32)));
            }
        });
        picks
    });
    assert_eq!(picks.len(), 2);
    for pick in picks {
        cx.simulate_click(pick, Modifiers::none());
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.simulate_keystrokes("down down enter");
        cx.run_until_parked();
    }
    assert_eq!(
        seen.borrow()[..],
        [
            CanvasEvent::InstructionEdited(blockstitch_view::value_drag::InstructionAt {
                strand: "strand".into(),
                path: vec![blockstitch_view::snap::Step {
                    index: 0,
                    slot: None
                }],
                instruction: json!({"id": "block", "type": "Choose", "mode": "b",
                    "argument": {"kind": "Text", "value": "10"}}),
            }),
            CanvasEvent::Value(blockstitch_view::value_drag::ValueEdit::ValueEdited {
                location: blockstitch_view::value_drag::Location::Field {
                    strand_id: "strand".into(),
                    index: vec![blockstitch_view::snap::Step {
                        index: 0,
                        slot: None
                    }],
                    field_id: "TestArg".into(),
                    path: vec![],
                },
                text: "20".into(),
            }),
        ]
    );
}

#[gpui::test]
fn component_edits_replay_the_qt_instruction_log(cx: &mut TestAppContext) {
    use blockstitch_view::{layout::Kind, value_drag::InstructionAt};
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        row: Row,
        edits: Vec<InstructionAt>,
    }

    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/fields/trace.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("TestFields".into(), trace.row)]));
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![json!({"id":"strand","x":40,"y":40,"instructions":[
                    {"id":"field-block","type":"TestFields"}
                ]})],
                ..Default::default()
            },
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let seen = Rc::new(RefCell::new(vec![]));
    cx.update(|_, app| {
        let log = seen.clone();
        app.subscribe(&view, move |canvas, event: &CanvasEvent, app| {
            let CanvasEvent::InstructionEdited(edit) = event else {
                return;
            };
            log.borrow_mut().push(edit.clone());
            canvas.update(app, |canvas, cx| {
                let mut doc = canvas.document().clone();
                doc.strands[0]["instructions"][0] = edit.instruction.clone();
                canvas.set_document(doc);
                cx.notify();
            });
        })
        .detach();
    });

    let frame = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    let add = |kind: &Kind| matches!(kind, Kind::AddComponent(_));
    let dropdown = |kind: &Kind| matches!(kind, Kind::Combo { .. });
    let text = |kind: &Kind| matches!(kind, Kind::TextField { .. });
    let remove = |kind: &Kind| matches!(kind, Kind::RemoveComponent(_));
    let steps: [&dyn Fn(&Kind) -> bool; 4] = [&add, &dropdown, &text, &remove];
    for (step, matches) in steps.into_iter().enumerate() {
        frame(cx);
        let hit = cx.update(|_, app| {
            let canvas = view.read(app);
            let instruction = &canvas.document().strands[0]["instructions"][0];
            let block = canvas.layout().block(instruction).unwrap();
            let mut hit = None;
            block.walk(40.0, 40.0, &mut |node, x, y| {
                if matches(&node.kind) {
                    hit = Some(point(
                        px((x + node.w / 2.0) as f32),
                        px((y + node.h / 2.0) as f32),
                    ));
                }
            });
            hit.expect("field control in the row")
        });
        if step == 0 || step == 3 {
            let none = Modifiers::none();
            cx.simulate_mouse_move(hit, None, none);
            frame(cx);
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(410));
            frame(cx);
            let (icon, tone, tip) = if step == 0 {
                ("plus", "accent", "Add an option")
            } else {
                ("x", "danger", "Remove which match")
            };
            cx.update(|_,app| {
                let c = view.read(app);
                assert_eq!(c.shown_tooltip(),Some(tip));
                assert!(c.items().iter().any(|item| matches!(item,
                    blockstitch_view::scene::Item::Icon { name,color,.. } if name == icon && color == blockstitch_view::paint::theme(tone,false))));
            });
            // Release away from the control must not edit the block or open its menu.
            let away = point(px(800.), px(440.));
            cx.simulate_mouse_down(hit, MouseButton::Left, none);
            cx.simulate_mouse_move(away, Some(MouseButton::Left), none);
            cx.simulate_mouse_up(away, MouseButton::Left, none);
            frame(cx);
            assert_eq!(seen.borrow().len(), step);
            assert!(cx.update(|_, app| view.read(app).shown_tooltip().is_none()));
        }
        cx.simulate_click(hit, Modifiers::none());
        frame(cx);
        match step {
            0 => cx.simulate_keystrokes("down enter"),
            1 => cx.simulate_keystrokes("down down enter"),
            2 => {
                cx.simulate_input("z");
                cx.simulate_click(point(px(800.0), px(440.0)), Modifiers::none());
            }
            _ => {}
        }
        frame(cx);
    }
    assert_eq!(*seen.borrow(), trace.edits);
}

#[gpui::test]
fn boolean_slots_and_restored_values_replay_qt(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;
    use blockstitch_view::value_drag::{self, ValueEdit};

    #[derive(Deserialize)]
    struct Trace {
        measures: Vec<Measured>,
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        strands: Vec<Value>,
        origin: (f64, f64),
        from: (f32, f32),
        #[serde(rename = "move")]
        moved: (f32, f32),
        to: (f32, f32),
        during: Value,
        hover: Option<Vec<Item>>,
        menu: Option<Vec<String>>,
        highlight: Option<Vec<Item>>,
        paint: Vec<Item>,
        restored: Value,
        edits: Value,
    }

    fn check_paint(canvas: &StitchCanvas, expected: &[Item], name: &str) {
        let items = canvas.items();
        assert!(!expected.is_empty());
        for wanted in expected {
            assert!(
                items.iter().any(|item| match (item, wanted) {
                    (Item::Text(a), Item::Text(b)) => (a.x, a.y, &a.text) == (b.x, b.y, &b.text),
                    _ => item == wanted,
                }),
                "{name}: missing {wanted:?} in {items:?}"
            );
        }
    }

    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/value/boolean-slot.json"
    ))
    .unwrap();
    let registry = Rc::new(Registry::default());
    assert_eq!(trace.cases.len(), 9);
    for case in trace.cases {
        let (view, cx) = cx.add_window_view(|_, cx| {
            StitchCanvas::new(
                Rc::new(Kit::new(
                    cx,
                    false,
                    Some(Table::new(&trace.measures)),
                    vec![],
                )),
                registry.clone(),
                Document {
                    strands: case.strands.clone(),
                    ..Default::default()
                },
                (900.0, 560.0),
                case.origin,
                cx,
            )
        });
        cx.simulate_resize(size(px(900.0), px(560.0)));
        let seen = Rc::new(RefCell::new(vec![]));
        cx.update(|window, app| {
            let seen = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                let edit = match event {
                    CanvasEvent::Value(edit) => serde_json::to_value(edit),
                    CanvasEvent::Edit(edit) => serde_json::to_value(edit),
                    other => panic!("unexpected event: {other:?}"),
                };
                seen.borrow_mut().push(edit.unwrap());
            })
            .detach();
            window.refresh();
            window.draw(app).clear(app);
        });
        let at = |(x, y)| point(px(x), px(y));
        let none = Modifiers::none();
        let left = MouseButton::Left;
        let name = &case.name;
        let log = || norm(&Value::Array(seen.borrow().clone()));
        if let Some(menu) = case.menu {
            let p = at(case.from);
            cx.simulate_mouse_move(p, None, none);
            cx.update(|_, app| check_paint(view.read(app), case.hover.as_ref().unwrap(), name));
            cx.simulate_mouse_down(p, MouseButton::Right, none);
            cx.simulate_mouse_up(p, MouseButton::Right, none);
            cx.run_until_parked();
            cx.update(|_, app| {
                let open = view.read(app).open_menu().unwrap();
                let rows: Vec<_> = open
                    .read(app)
                    .items
                    .iter()
                    .map(|row| row.text.clone())
                    .collect();
                assert_eq!(rows, menu);
            });
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
        }
        cx.simulate_mouse_down(at(case.from), left, none);
        cx.simulate_mouse_move(at(case.moved), Some(left), none);
        assert_eq!(log(), norm(&case.during), "{name} during drag");
        cx.update(|_, app| check_paint(view.read(app), &case.paint, name));
        if case.to != case.moved {
            cx.simulate_mouse_move(at(case.to), Some(left), none);
        }
        if let Some(highlight) = case.highlight {
            cx.update(|_, app| check_paint(view.read(app), &highlight, name));
        }
        cx.simulate_mouse_up(at(case.to), left, none);
        cx.run_until_parked();
        assert_eq!(log(), norm(&case.edits), "{name} after release");
        cx.update(|_, app| {
            let canvas = view.read(app);
            assert_eq!(canvas.document().strands, case.strands);
            let mut strands = case.strands;
            for event in seen.borrow().iter() {
                if event["kind"] == "strandMoved" {
                    continue;
                }
                let edit: ValueEdit = serde_json::from_value(event.clone()).unwrap();
                let source = match &edit {
                    ValueEdit::ValueDragOutside { location, .. } => location,
                    ValueEdit::ValueMoveRequested { from, .. } => from,
                    _ => panic!("{name}: unexpected {edit:?}"),
                };
                let layout = canvas.layout();
                assert!(value_drag::apply(&layout, &mut strands, &edit));
                assert_eq!(
                    Lookup::new(layout.registry, &strands, &[]).value(source),
                    Some(&case.restored),
                    "{name}"
                );
            }
        });
    }
}

#[gpui::test]
fn drag_after_edit_replays_qt_before_the_document_refreshes(cx: &mut TestAppContext) {
    #[derive(Deserialize)]
    struct Trace {
        rows: HashMap<String, Row>,
        measures: Vec<Measured>,
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        strand: Value,
        origin: (f64, f64),
        click: Option<(f32, f32)>,
        text: String,
        from: (f32, f32),
        #[serde(rename = "move")]
        moved: (f32, f32),
        to: (f32, f32),
        during: Value,
        edits: Value,
    }

    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/drag/after-edit.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(trace.rows);
    let registry = Rc::new(registry);
    assert_eq!(trace.cases.len(), 3);
    for case in trace.cases {
        let (view, cx) = cx.add_window_view(|_, cx| {
            StitchCanvas::new(
                Rc::new(Kit::new(
                    cx,
                    false,
                    Some(Table::new(&trace.measures)),
                    vec![],
                )),
                registry.clone(),
                Document {
                    strands: vec![case.strand.clone()],
                    ..Default::default()
                },
                (900.0, 560.0),
                case.origin,
                cx,
            )
        });
        cx.simulate_resize(size(px(900.0), px(560.0)));
        let seen = Rc::new(RefCell::new(vec![]));
        cx.update(|window, app| {
            let seen = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                let edit = match event {
                    CanvasEvent::Value(edit) => serde_json::to_value(edit),
                    CanvasEvent::Edit(edit) => serde_json::to_value(edit),
                    other => panic!("unexpected event: {other:?}"),
                };
                seen.borrow_mut().push(edit.unwrap());
            })
            .detach();
            window.refresh();
            window.draw(app).clear(app);
        });
        let at = |(x, y)| point(px(x), px(y));
        let none = Modifiers::none();
        let left = MouseButton::Left;
        if let Some(click) = case.click {
            cx.simulate_click(at(click), none);
            cx.simulate_keystrokes(&crate::keys("ctrl-a"));
            for ch in case.text.chars() {
                cx.simulate_keystrokes(&ch.to_string());
            }
        }
        assert!(seen.borrow().is_empty());
        cx.simulate_mouse_down(at(case.from), left, none);
        cx.simulate_mouse_move(at(case.moved), Some(left), none);
        let log = || norm(&Value::Array(seen.borrow().clone()));
        assert_eq!(log(), norm(&case.during), "dragging after {:?}", case.text);
        if case.to != case.moved {
            cx.simulate_mouse_move(at(case.to), Some(left), none);
        }
        cx.simulate_mouse_up(at(case.to), left, none);
        cx.run_until_parked();
        assert_eq!(log(), norm(&case.edits), "released after {:?}", case.text);
        cx.update(|_, app| assert_eq!(view.read(app).document().strands, [case.strand]));
    }
}

#[gpui::test]
fn custom_statement_settings_replay_qt_conflict_and_apply(cx: &mut TestAppContext) {
    use blockstitch_view::dialogs::{Kind as DialogKind, Part};
    use blockstitch_view::layout::Kind;
    use blockstitch_view::value_drag::InstructionAt;
    use gpui::VisualTestContext;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        definition: Value,
        instruction: Value,
        stale: Value,
        unrelated: Value,
        error: String,
        change: String,
        edits: Vec<InstructionAt>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/fields/settings.json"
    ))
    .unwrap();
    let document = |instruction: &Value| Document {
        strands: vec![json!({"id": "strand", "x": 40, "y": 40, "instructions": [instruction]})],
        definitions: vec![trace.definition.clone()],
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            document(&trace.instruction),
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    frame(cx);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let button = cx.update(|_, app| {
        let log = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            log.borrow_mut().push(event.clone());
        })
        .detach();
        let block = view.read(app).layout().block(&trace.instruction).unwrap();
        let mut button = None;
        block.walk(40.0, 40.0, &mut |node, x, y| {
            if matches!(&node.kind, Kind::Button { screen: Some(id), .. } if id == "options") {
                button = Some(point(
                    px((x + node.w / 2.0) as f32),
                    px((y + node.h / 2.0) as f32),
                ));
            }
        });
        button.expect("custom settings button in the call row")
    });
    cx.simulate_click(button, Modifiers::none());
    frame(cx);
    let dialog = cx.update(|_, app| view.read(app).settings_dialog().unwrap());
    let hit = |cx: &mut VisualTestContext, part| {
        cx.update(|window, app| {
            let panel = dialog.read(app).paint(window, app);
            let ((x, y, w, h), _, _) = panel
                .hits
                .iter()
                .find(|(_, p, _)| *p == part)
                .expect("dialog part");
            point(px((x + w / 2.0) as f32), px((y + h / 2.0) as f32))
        })
    };
    let count = hit(cx, Part::Field(0));
    cx.simulate_mouse_move(count, None, Modifiers::none());
    cx.simulate_click(count, Modifiers::none());
    cx.simulate_keystrokes(&crate::keys("ctrl-a"));
    cx.simulate_input(&trace.change);
    frame(cx);
    cx.update(|_, app| {
        let form = &dialog.read(app).dialog;
        assert_eq!(
            form.current("count").unwrap()["value"].as_f64(),
            trace.change.parse().ok()
        );
    });
    cx.update(|_, app| {
        view.update(app, |c, cx| {
            c.set_document(document(&trace.stale));
            cx.notify();
        })
    });
    frame(cx);
    let apply = hit(cx, Part::Button(1));
    cx.simulate_mouse_move(apply, None, Modifiers::none());
    frame(cx);
    cx.simulate_click(apply, Modifiers::none());
    frame(cx);
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
    cx.update(|_, app| {
        let DialogKind::Settings { error, .. } = &dialog.read(app).dialog.kind else {
            unreachable!()
        };
        assert_eq!(*error, trace.error);
        view.update(app, |c, cx| {
            c.set_document(document(&trace.unrelated));
            cx.notify();
        });
    });
    frame(cx);
    let apply = hit(cx, Part::Button(1));
    cx.simulate_mouse_move(apply, None, Modifiers::none());
    frame(cx);
    cx.simulate_click(apply, Modifiers::none());
    frame(cx);
    let expected: Vec<_> = trace
        .edits
        .into_iter()
        .map(CanvasEvent::InstructionEdited)
        .collect();
    assert_eq!(*seen.borrow(), expected);
    assert!(cx.update(|_, app| view.read(app).settings_dialog().is_none()));
}

#[gpui::test]
fn custom_reporter_settings_replay_qt_and_keep_saved_value(cx: &mut TestAppContext) {
    use blockstitch_view::comments::{Floating, floating};
    use blockstitch_view::dialogs::Part;
    use blockstitch_view::layout::Kind;
    use blockstitch_view::value_drag::{Location, ValueEdit};
    use gpui::VisualTestContext;

    #[derive(Deserialize)]
    struct Replacement {
        location: Location,
        value: Value,
    }
    #[derive(Deserialize)]
    struct Trace {
        definition: Value,
        floating: Floating,
        edits: Vec<Replacement>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/fields/reporter-settings.json"
    ))
    .unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            Document {
                floating: vec![trace.floating.clone()],
                definitions: vec![trace.definition],
                ..Default::default()
            },
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    frame(cx);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let button =
        cx.update(|_, app| {
            let log = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                log.borrow_mut().push(event.clone());
            })
            .detach();
            let node = floating(&view.read(app).layout(), &trace.floating, (0.0, 0.0)).unwrap();
            let mut hit = None;
            node.walk(0.0, 0.0, &mut |node, x, y| {
            if matches!(&node.kind, Kind::ReporterSettings { screen, .. } if screen == "options") {
                hit = Some(point(px((x + node.w / 2.0) as f32), px((y + node.h / 2.0) as f32)));
            }
        });
            hit.expect("custom settings button in the reporter")
        });
    let none = Modifiers::none();
    cx.simulate_mouse_move(button, None, none);
    cx.simulate_click(button, none);
    frame(cx);
    let dialog = cx.update(|_, app| view.read(app).settings_dialog().unwrap());
    let click = |cx: &mut VisualTestContext, part| {
        let pos = cx.update(|window, app| {
            let panel = dialog.read(app).paint(window, app);
            let ((x, y, w, h), _, _) = panel
                .hits
                .iter()
                .find(|(_, p, _)| *p == part)
                .expect("dialog part");
            point(px((x + w / 2.0) as f32), px((y + h / 2.0) as f32))
        });
        cx.simulate_mouse_move(pos, None, none);
        cx.simulate_click(pos, none);
        frame(cx);
    };
    click(cx, Part::Check(0));
    click(cx, Part::Combo(1));
    cx.simulate_keystrokes("down enter");
    frame(cx);
    click(cx, Part::Button(1));
    let expected: Vec<_> = trace
        .edits
        .into_iter()
        .map(|edit| {
            CanvasEvent::Value(ValueEdit::ValueReplaced {
                location: edit.location,
                value: edit.value,
            })
        })
        .collect();
    assert_eq!(*seen.borrow(), expected);
    assert!(cx.update(|_, app| view.read(app).settings_dialog().is_none()));
}

#[gpui::test]
fn settings_replays_qt_nested_leaf_edit_on_apply(cx: &mut TestAppContext) {
    use blockstitch_view::dialogs::Part;
    use blockstitch_view::layout::Kind;
    use blockstitch_view::value_drag::InstructionAt;
    use gpui::VisualTestContext;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        definition: Value,
        instruction: Value,
        path: Vec<usize>,
        change: String,
        edits: Vec<InstructionAt>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/fields/nested-settings.json"
    ))
    .unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| StitchCanvas::new(
        Rc::new(Kit::new(cx, false, None, vec![])),
        Rc::new(Registry::default()),
        Document {
            strands: vec![json!({"id":"strand", "x":40, "y":40, "instructions":[trace.instruction.clone()]})],
            definitions: vec![trace.definition],
            ..Default::default()
        },
        (900.0, 560.0), (0.0, 0.0), cx,
    ));
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.update(|window, _| window.activate_window());
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    frame(cx);
    let emitted = Rc::new(RefCell::new(vec![]));
    let button = cx.update(|_, app| {
        let log = emitted.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            log.borrow_mut().push(event.clone());
        })
        .detach();
        let node = view.read(app).layout().block(&trace.instruction).unwrap();
        let mut button = None;
        node.walk(40.0, 40.0, &mut |node, x, y| {
            if matches!(&node.kind, Kind::Button { screen: Some(id), .. } if id == "options") {
                button = Some(point(
                    px((x + node.w / 2.0) as f32),
                    px((y + node.h / 2.0) as f32),
                ));
            }
        });
        button.expect("settings button")
    });
    let none = Modifiers::none();
    cx.simulate_click(button, none);
    frame(cx);
    let dialog = cx.update(|_, app| view.read(app).settings_dialog().unwrap());
    let (leaf, apply) = cx.update(|window, app| {
        let panel = dialog.read(app).paint(window, app);
        let input = panel
            .reporter_controls
            .iter()
            .find(|input| input.path == trace.path)
            .expect("nested reporter leaf");
        let apply = panel
            .hits
            .iter()
            .find(|(_, part, _)| *part == Part::Button(1))
            .expect("apply button");
        let center = |(x, y, w, h)| point(px((x + w / 2.0) as f32), px((y + h / 2.0) as f32));
        (center(input.bounds), center(apply.0))
    });
    cx.simulate_mouse_move(leaf, None, none);
    cx.simulate_click(leaf, none);
    cx.simulate_keystrokes(&crate::keys("ctrl-a"));
    cx.simulate_input(&trace.change);
    assert!(emitted.borrow().is_empty());
    cx.simulate_mouse_move(apply, None, none);
    cx.simulate_click(apply, none);
    frame(cx);
    let expected: Vec<_> = trace
        .edits
        .into_iter()
        .map(CanvasEvent::InstructionEdited)
        .collect();
    assert_eq!(*emitted.borrow(), expected);
}

#[gpui::test]
fn palette_factories_replay_qt_placement(cx: &mut TestAppContext) {
    use blockstitch_gpui::canvas::PaletteFactories;
    use blockstitch_view::palette_drag::PaletteEdit;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Trace {
        spec: Value,
        value_spec: Value,
        instruction: Value,
        value: Value,
        offset: (f64, f64),
        to: (f64, f64),
        origin: (f64, f64),
        edits: Vec<PaletteEdit>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/palette-drag/factories.json"
    ))
    .unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            Document::default(),
            (900.0, 560.0),
            trace.origin,
            cx,
        )
    });
    let seen = Rc::new(RefCell::new(vec![]));
    cx.update(|_, app| {
        let log = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Palette(edit) = event {
                log.borrow_mut().push(edit.clone());
            }
        })
        .detach();
        view.update(app, |canvas, cx| {
            canvas.set_palette_factories(PaletteFactories {
                instruction: Some(Box::new(move |_| Some(trace.instruction.clone()))),
                value: Some(Box::new(move |_| Some(trace.value.clone()))),
            });
            assert!(canvas.palette_begin(&trace.spec, trace.offset, "generated", cx));
            canvas.palette_move(trace.to, cx);
            canvas.palette_end(trace.to, cx);
            canvas.palette_activate(&trace.value_spec, "generated", cx);
            canvas.set_palette_factories(PaletteFactories {
                value: Some(Box::new(|_| None)),
                ..Default::default()
            });
            canvas.palette_activate(&trace.value_spec, "generated", cx);
            assert!(!canvas.palette_begin(&trace.value_spec, trace.offset, "generated", cx));
        });
    });
    assert_eq!(*seen.borrow(), trace.edits);
}

#[gpui::test]
fn palette_drop_into_empty_reporter_branch_matches_qt(cx: &mut TestAppContext) {
    use blockstitch_view::comments::Floating;
    use blockstitch_view::palette_drag::PaletteEdit;

    #[derive(Deserialize)]
    struct Trace {
        definition: Value,
        floating: Floating,
        spec: Value,
        origin: (f64, f64),
        to: (f64, f64),
        edit: PaletteEdit,
    }

    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/palette-drag/reporter-branch.json"
    ))
    .unwrap();
    let PaletteEdit::InsertInstruction { instruction, .. } = &trace.edit else {
        panic!("Qt should insert into the branch");
    };
    let id = instruction["id"].as_str().unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            Document {
                floating: vec![trace.floating],
                definitions: vec![trace.definition],
                ..Default::default()
            },
            (650.0, 900.0),
            trace.origin,
            cx,
        )
    });
    let seen = Rc::new(RefCell::new(vec![]));
    cx.update(|_, app| {
        let log = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Palette(edit) = event {
                log.borrow_mut().push(edit.clone());
            }
        })
        .detach();
        view.update(app, |canvas, cx| {
            assert!(canvas.palette_begin(&trace.spec, (0.0, 0.0), id, cx));
            canvas.palette_move(trace.to, cx);
            canvas.palette_end(trace.to, cx);
        });
    });
    assert_eq!(*seen.borrow(), [trace.edit]);
}

#[gpui::test]
fn block_menu_replays_qt_host_rows_and_action(cx: &mut TestAppContext) {
    use blockstitch_view::layout::TAB_DEPTH;
    use blockstitch_view::menus::HostItem;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        row: Row,
        strand: String,
        instructions: Vec<Value>,
        rows: Vec<Vec<String>>,
        edits: Vec<Value>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/menu/host.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("MenuTest".into(), trace.row)]));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut canvas = StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![json!({
                    "id": trace.strand, "x": 20, "y": 20, "instructions": trace.instructions
                })],
                ..Default::default()
            },
            (900.0, 600.0),
            (0.0, 0.0),
            cx,
        );
        canvas.set_block_menu_provider(Some(Box::new(|instruction, strand, path| {
            let mut rows = Vec::new();
            if strand == "s1" && path.len() == 1 && path[0].index == 0 && instruction["id"] == "a" {
                rows.push(HostItem {
                    id: "top".into(),
                    text: "Top only".into(),
                    ..Default::default()
                });
            }
            rows.push(HostItem {
                id: "all".into(),
                text: "Everywhere".into(),
                ..Default::default()
            });
            rows
        })));
        canvas
    });
    cx.simulate_resize(size(px(900.0), px(600.0)));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let step = cx.update(|_, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Menu(event) = event {
                seen.borrow_mut().push(serde_json::to_value(event).unwrap());
            }
        })
        .detach();
        view.read(app)
            .layout()
            .block(&trace.instructions[0])
            .unwrap()
            .h
            - TAB_DEPTH
    });
    let none = Modifiers::none();
    for (i, expected) in trace.rows.iter().enumerate() {
        let at = point(px(30.0), px((37.0 + step * i as f64) as f32));
        cx.simulate_mouse_move(at, None, none);
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        cx.simulate_mouse_up(at, MouseButton::Right, none);
        cx.run_until_parked();
        cx.update(|_, app| {
            let menu = view.read(app).open_menu().unwrap();
            let rows = &menu.read(app).items;
            assert_eq!(
                rows.iter()
                    .take_while(|row| row.text != "Copy block")
                    .map(|row| row.text.as_str())
                    .collect::<Vec<_>>(),
                *expected
            );
        });
        if i == 0 {
            cx.simulate_keystrokes("down enter");
        } else {
            cx.simulate_keystrokes("escape");
        }
        cx.run_until_parked();
    }
    assert_eq!(*seen.borrow(), trace.edits);
}

#[gpui::test]
fn block_menu_rows_take_labels_from_the_clicked_strand(cx: &mut TestAppContext) {
    use blockstitch_view::menus::HostItem;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        row: Row,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/menu/host.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("MenuTest".into(), trace.row)]));
    // Blockwork's recording target: the current strand says so.
    let current = Rc::new(RefCell::new("s1".to_string()));
    let target = current.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let strand = |id: &str, y: i64| {
            json!({"id": id, "x": 20, "y": y, "instructions": [{"id": format!("{id}a"), "type": "MenuTest"}]})
        };
        let mut canvas = StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![strand("s1", 20), strand("s2", 220)],
                ..Default::default()
            },
            (900.0, 600.0),
            (0.0, 0.0),
            cx,
        );
        canvas.set_block_menu_provider(Some(Box::new(move |_, strand, _| {
            let text = if *target.borrow() == strand {
                "Recording Target (current)"
            } else {
                "Set Recording Target"
            };
            vec![HostItem {
                id: "recording_target".into(),
                icon: "target".into(),
                text: text.into(),
                ..Default::default()
            }]
        })));
        canvas
    });
    cx.simulate_resize(size(px(900.0), px(600.0)));
    let none = Modifiers::none();
    let first_row = |y: f32, cx: &mut gpui::VisualTestContext| {
        let at = point(px(30.0), px(y));
        cx.simulate_mouse_move(at, None, none);
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        cx.simulate_mouse_up(at, MouseButton::Right, none);
        cx.run_until_parked();
        let text = cx.update(|_, app| {
            let menu = view.read(app).open_menu().unwrap();
            menu.read(app).items[0].text.clone()
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        text
    };
    assert_eq!(first_row(37.0, cx), "Recording Target (current)");
    assert_eq!(first_row(237.0, cx), "Set Recording Target");
    // The rows are asked for again on each open.
    *current.borrow_mut() = "s2".into();
    assert_eq!(first_row(37.0, cx), "Set Recording Target");
    assert_eq!(first_row(237.0, cx), "Recording Target (current)");
}

#[gpui::test]
fn reveal_instruction_centers_and_flashes_the_block(cx: &mut TestAppContext) {
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        row: Row,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/menu/host.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("MenuTest".into(), trace.row)]));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let strand = |id: &str, x: i64, y: i64| {
            json!({"id": id, "x": x, "y": y, "instructions": [{"id": format!("{id}a"), "type": "MenuTest"}]})
        };
        let mut canvas = StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![strand("s1", 20, 20), strand("s2", 1400, 3000)],
                ..Default::default()
            },
            (900.0, 600.0),
            (0.0, 0.0),
            cx,
        );
        canvas.set_duration_scale(0.0);
        canvas
    });
    cx.simulate_resize(size(px(900.0), px(600.0)));
    cx.run_until_parked();
    let revealed = view.update(cx, |c, cx| {
        let missing = c.reveal_instruction("gone", cx);
        (missing, c.reveal_instruction("s2a", cx))
    });
    assert_eq!(revealed, (false, true));
    cx.run_until_parked();
    cx.update(|_, app| {
        let canvas = view.read(app);
        assert_eq!(canvas.run_state().flash.as_deref(), Some("s2a"));
        let picked = canvas
            .pick_block((450.0, 300.0))
            .expect("a block at the view's center");
        assert_eq!(picked.strand, "s2");
    });
}

#[gpui::test]
fn attached_and_detached_tails_keep_the_qt_source_mouth_collapsed(cx: &mut TestAppContext) {
    use blockstitch_view::drag::{Edit, apply};
    use blockstitch_view::scene::Item;
    use gpui::VisualTestContext;

    #[derive(Deserialize)]
    struct Trace {
        tag: String,
        strands: Vec<Value>,
        origin: (f64, f64),
        from: (f32, f32),
        to: (f32, f32),
        idle: f64,
        mouth: f64,
        edits: Vec<Edit>,
    }
    let traces: Vec<Trace> = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/drag/source-collapse.json"
    ))
    .unwrap();
    for trace in traces {
        let doc = Document {
            strands: trace.strands,
            ..Default::default()
        };
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut canvas = StitchCanvas::new(
                Rc::new(Kit::new(cx, false, None, vec![])),
                Rc::new(Registry::default()),
                doc.clone(),
                (1000.0, 700.0),
                trace.origin,
                cx,
            );
            canvas.set_duration_scale(0.0);
            canvas
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let seen = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                if let CanvasEvent::Edit(edit) = event {
                    seen.borrow_mut().push(edit.clone());
                }
            })
            .detach();
        });
        cx.update(|window, app| {
            view.update(app, |canvas, _| canvas.show_origin(trace.origin));
            window.refresh();
            window.draw(app).clear(app);
        });
        let mouth = |cx: &mut VisualTestContext, stage: &str| {
            cx.update(|_, app| {
                view.read(app)
                    .items()
                    .into_iter()
                    .find_map(|item| match item {
                        Item::Path {
                            surface: Some(surface),
                            ..
                        } if surface.shape == "wrap" => surface.mouth_heights.first().copied(),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing source wrapper at {stage} ({})", trace.tag))
            })
        };
        let none = Modifiers::none();
        let p = |(x, y)| point(px(x), px(y));
        assert_eq!(mouth(cx, "idle"), trace.idle, "{}", trace.tag);
        cx.simulate_mouse_move(p(trace.from), None, none);
        cx.simulate_mouse_down(p(trace.from), MouseButton::Left, none);
        cx.simulate_mouse_move(p(trace.to), Some(MouseButton::Left), none);
        cx.run_until_parked();
        assert_eq!(mouth(cx, "moving"), trace.mouth, "{}", trace.tag);
        cx.simulate_mouse_up(p(trace.to), MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), trace.edits, "{}", trace.tag);
        assert_eq!(mouth(cx, "released"), trace.mouth, "{}", trace.tag);
        cx.update(|_, app| {
            view.update(app, |canvas, _| canvas.set_document(doc.clone()));
        });
        assert_eq!(mouth(cx, "stale snapshot"), trace.mouth, "{}", trace.tag);
        cx.update(|_, app| {
            view.update(app, |canvas, _| {
                let mut landed = doc;
                assert!(apply(
                    &canvas.layout(),
                    &mut landed.strands,
                    &seen.borrow()[0],
                    || "detached".into()
                ));
                canvas.set_document(landed);
            });
        });
        assert_eq!(mouth(cx, "confirmed"), trace.mouth, "{}", trace.tag);
    }
}

#[gpui::test]
fn animated_branch_drops_keep_the_qt_confirmation_geometry(cx: &mut TestAppContext) {
    use std::time::Duration;

    use blockstitch_view::drag::{Edit, apply};
    use blockstitch_view::scene::Item;
    use gpui::VisualTestContext;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Trace {
        tag: String,
        strands: Vec<Value>,
        origin: (f64, f64),
        from: (f32, f32),
        preview: Option<(f32, f32)>,
        to: (f32, f32),
        delay: u64,
        deferred: u64,
        landed: (f64, f64),
        idle_mouths: Vec<f64>,
        released_mouths: Vec<f64>,
        first_confirmed_mouths: Vec<f64>,
        mouths: Vec<f64>,
        edits: Vec<Edit>,
    }

    let traces: Vec<Trace> = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/drag/drop-confirmation.json"
    ))
    .unwrap();
    let clock = cx.executor();
    for trace in traces {
        let doc = Document {
            strands: trace.strands,
            ..Default::default()
        };
        let (view, cx) = cx.add_window_view(|_, cx| {
            StitchCanvas::new(
                Rc::new(Kit::new(cx, false, None, vec![])),
                Rc::new(Registry::default()),
                doc.clone(),
                (1000.0, 700.0),
                trace.origin,
                cx,
            )
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let seen = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                if let CanvasEvent::Edit(edit) = event {
                    seen.borrow_mut().push(edit.clone());
                }
            })
            .detach();
            view.update(app, |canvas, _| canvas.show_origin(trace.origin));
        });
        let geometry = |cx: &mut VisualTestContext| {
            cx.update(|window, app| {
                window.refresh();
                window.draw(app).clear(app);
                let mut mouths = None;
                let mut blocks = Vec::new();
                for item in view.read(app).items() {
                    if let Item::Path {
                        x,
                        y,
                        opacity,
                        surface: Some(surface),
                        ..
                    } = item
                        && opacity == 1.0
                    {
                        if surface.shape == "wrap" {
                            assert!(mouths.replace(surface.mouth_heights).is_none());
                        } else {
                            blocks.push((x, y));
                        }
                    }
                }
                assert_eq!(blocks.len(), 1, "one moved block in {}", trace.tag);
                (mouths.expect("source wrapper"), blocks[0])
            })
        };
        let assert_geometry = |cx: &mut VisualTestContext, mouths: &[f64], stage: &str| {
            let (actual, position) = geometry(cx);
            assert_eq!(actual, mouths, "{} at {stage}", trace.tag);
            assert_eq!(position, trace.landed, "{} at {stage}", trace.tag);
        };

        assert_eq!(geometry(cx).0, trace.idle_mouths, "{}", trace.tag);
        let none = Modifiers::none();
        let p = |(x, y)| point(px(x), px(y));
        cx.simulate_mouse_down(p(trace.from), MouseButton::Left, none);
        if let Some(preview) = trace.preview {
            cx.simulate_mouse_move(p(preview), MouseButton::Left, none);
            clock.advance_clock(Duration::from_millis(180));
            geometry(cx);
        }
        cx.simulate_mouse_move(p(trace.to), MouseButton::Left, none);
        clock.advance_clock(Duration::from_millis(trace.delay));
        if trace.preview.is_none() {
            let before = geometry(cx).0[0];
            let idle = trace.idle_mouths[0];
            let closed = trace.released_mouths[0];
            match trace.delay {
                0 => assert_eq!(before, idle),
                40 => assert!(closed < before && before < idle, "{before}"),
                _ => assert_eq!(before, closed),
            }
        }
        cx.simulate_mouse_up(p(trace.to), MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), trace.edits, "{}", trace.tag);
        assert_geometry(cx, &trace.released_mouths, "release");
        if trace.deferred > 0 {
            cx.update(|_, app| view.update(app, |canvas, _| canvas.set_document(doc.clone())));
            for _ in 0..trace.deferred / 20 {
                clock.advance_clock(Duration::from_millis(20));
                assert_geometry(cx, &trace.released_mouths, "awaiting the host");
            }
        }
        cx.update(|_, app| {
            view.update(app, |canvas, _| {
                let mut landed = doc;
                assert!(apply(
                    &canvas.layout(),
                    &mut landed.strands,
                    &seen.borrow()[0],
                    || { "detached".into() }
                ));
                canvas.set_document(landed);
            });
        });
        assert_geometry(cx, &trace.first_confirmed_mouths, "first confirmed frame");
        for _ in 0..12 {
            clock.advance_clock(Duration::from_millis(20));
            assert_geometry(cx, &trace.mouths, "after confirmation");
        }
        clock.advance_clock(Duration::from_millis(1501));
        cx.run_until_parked();
        assert_geometry(cx, &trace.mouths, "past the settle deadline");
    }
}

#[gpui::test]
fn canvas_growth_during_drag_keeps_the_qt_landing(cx: &mut TestAppContext) {
    use blockstitch_view::drag::Edit;
    use blockstitch_view::scene::Item;

    #[derive(Deserialize)]
    struct Trace {
        zoom: f64,
        before: Vec<Value>,
        after: Vec<Value>,
        origin: (f64, f64),
        from: (f32, f32),
        to: (f32, f32),
        landed: (f64, f64),
        edits: Vec<Edit>,
    }
    let traces: Vec<Trace> = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/drag/resize.json"
    ))
    .unwrap();
    for trace in traces {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut canvas = StitchCanvas::new(
                Rc::new(Kit::new(cx, false, None, vec![])),
                Rc::new(Registry::default()),
                Document {
                    strands: trace.before,
                    ..Default::default()
                },
                (1000.0, 700.0),
                (500.0, 350.0),
                cx,
            );
            canvas.set_zoom(trace.zoom);
            canvas.show_origin(trace.origin);
            canvas
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let seen = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                if let CanvasEvent::Edit(edit) = event {
                    seen.borrow_mut().push(edit.clone());
                }
            })
            .detach();
        });
        let none = Modifiers::none();
        let p = |(x, y)| point(px(x), px(y));
        cx.simulate_mouse_down(p(trace.from), MouseButton::Left, none);
        cx.simulate_mouse_move(p(trace.to), MouseButton::Left, none);
        cx.update(|_, app| {
            view.update(app, |canvas, _| {
                canvas.set_document(Document {
                    strands: trace.after,
                    ..Default::default()
                });
            });
        });
        cx.simulate_mouse_move(p(trace.to), MouseButton::Left, none);
        cx.simulate_mouse_up(p(trace.to), MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), trace.edits);
        cx.update(|_, app| {
            assert!(view.read(app).items().iter().any(|item| {
                matches!(item, Item::Path { x, y, surface: Some(_), .. } if (*x, *y) == trace.landed)
            }));
        });
    }
}

#[gpui::test]
fn a_zoomed_snap_lands_at_the_qt_preview(cx: &mut TestAppContext) {
    use blockstitch_view::drag::{Edit, apply};
    use blockstitch_view::scene::Item;
    use gpui::VisualTestContext;

    #[derive(Deserialize)]
    struct Trace {
        strands: Vec<Value>,
        zoom: f64,
        origin: (f64, f64),
        from: (f32, f32),
        to: (f32, f32),
        landing: (f64, f64),
        edits: Vec<Edit>,
    }

    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/drag/snap-gap-resize.json"
    ))
    .unwrap();
    let doc = Document {
        strands: trace.strands,
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut canvas = StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            doc.clone(),
            (1000.0, 700.0),
            (500.0, 350.0),
            cx,
        );
        canvas.set_duration_scale(0.0);
        canvas.set_zoom(trace.zoom);
        canvas.show_origin(trace.origin);
        canvas
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Edit(edit) = event {
                seen.borrow_mut().push(edit.clone());
            }
        })
        .detach();
    });
    let at_landing = |cx: &mut VisualTestContext, preview: bool| {
        cx.update(|_, app| {
            view.read(app).items().into_iter().any(|item| {
                matches!(item, Item::Path { x, y, opacity, surface: Some(surface), .. }
                    if surface.shape == "stack"
                        && (opacity == 0.55) == preview
                        && (x - trace.landing.0).abs() <= 1.0
                        && (y - trace.landing.1).abs() <= 1.0)
            })
        })
    };
    let none = Modifiers::none();
    let p = |(x, y)| point(px(x), px(y));
    cx.simulate_mouse_down(p(trace.from), MouseButton::Left, none);
    cx.simulate_mouse_move(p(trace.to), MouseButton::Left, none);
    cx.run_until_parked();
    assert!(at_landing(cx, true), "snap preview");
    cx.simulate_mouse_up(p(trace.to), MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(*seen.borrow(), trace.edits);
    assert!(at_landing(cx, false), "held landing");
    cx.update(|_, app| {
        view.update(app, |canvas, _| {
            let mut landed = doc;
            assert!(apply(
                &canvas.layout(),
                &mut landed.strands,
                &seen.borrow()[0],
                || "unused".into(),
            ));
            canvas.set_document(landed);
        });
    });
    assert!(at_landing(cx, false), "confirmed landing");
}

#[gpui::test]
fn drops_hold_the_qt_landing_until_document_confirmation_at_each_zoom(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;
    use gpui::VisualTestContext;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Trace {
        tag: String,
        zoom: f64,
        palette: bool,
        initial: Vec<Value>,
        before: (f64, f64),
        origin: (f64, f64),
        from: (f32, f32),
        to: (f32, f32),
        landing: (f64, f64),
        confirmed: Vec<Value>,
        edits: Vec<Value>,
    }

    let traces: Vec<Trace> = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/drag/release.json"
    ))
    .unwrap();
    for trace in traces {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut canvas = StitchCanvas::new(
                Rc::new(Kit::new(cx, false, None, vec![])),
                Rc::new(Registry::default()),
                Document {
                    strands: trace.initial.clone(),
                    ..Default::default()
                },
                (1000.0, 700.0),
                trace.before,
                cx,
            );
            canvas.set_zoom(trace.zoom);
            canvas.show_origin(trace.before);
            canvas
        });
        cx.simulate_resize(size(px(1000.0), px(700.0)));
        let seen = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let seen = seen.clone();
            app.subscribe(&view, move |_, event: &CanvasEvent, _| {
                let edit = match event {
                    CanvasEvent::Edit(edit) => serde_json::to_value(edit),
                    CanvasEvent::Palette(edit) => serde_json::to_value(edit),
                    _ => return,
                };
                seen.borrow_mut().push(norm(&edit.unwrap()));
            })
            .detach();
        });
        let at_landing = |cx: &mut VisualTestContext, phase| {
            cx.update(|_, app| {
                assert!(
                    view.read(app).items().iter().any(|item| {
                        matches!(item, Item::Path { x, y, surface: Some(surface), .. }
                            if surface.shape == "stack"
                                && (*x - trace.landing.0).abs() <= 1.0
                                && (*y - trace.landing.1).abs() <= 1.0)
                    }),
                    "{} {phase}",
                    trace.tag
                );
            });
        };
        let none = Modifiers::none();
        let p = |(x, y)| point(px(x), px(y));
        let to = (f64::from(trace.to.0), f64::from(trace.to.1));
        if trace.palette {
            cx.update(|_, app| {
                view.update(app, |canvas, cx| {
                    canvas.show_origin(trace.origin);
                    let spec = json!({
                        "kind":"instruction","instruction":trace.edits[0]["instruction"]
                    });
                    assert!(canvas.palette_begin(&spec, (10.0, 10.0), "inserted", cx));
                    canvas.palette_move(to, cx);
                    canvas.palette_end(to, cx);
                });
            });
        } else {
            // Pick up the source while visible, then scroll to the recorded drop view.
            cx.simulate_mouse_down(p(trace.from), MouseButton::Left, none);
            cx.simulate_mouse_move(
                p((trace.from.0 + 10.0, trace.from.1)),
                MouseButton::Left,
                none,
            );
            cx.update(|_, app| {
                view.update(app, |canvas, _| canvas.show_origin(trace.origin));
            });
            cx.simulate_mouse_move(p(trace.to), MouseButton::Left, none);
            cx.simulate_mouse_up(p(trace.to), MouseButton::Left, none);
        }
        cx.run_until_parked();
        assert_eq!(
            *seen.borrow(),
            trace.edits.iter().map(norm).collect::<Vec<_>>(),
            "{}",
            trace.tag
        );
        at_landing(cx, "held");
        cx.update(|_, app| {
            view.update(app, |canvas, _| {
                canvas.set_document(Document {
                    strands: trace.confirmed.clone(),
                    ..Default::default()
                });
            });
        });
        at_landing(cx, "document shown");
        if trace.palette {
            cx.update(|_, app| {
                view.update(app, |canvas, cx| {
                    let drop = canvas
                        .pending_palette_drop()
                        .expect("awaiting Qt-style reply");
                    canvas.reply_to_palette_drop(drop, true, cx);
                });
            });
            at_landing(cx, "reply accepted");
        }
    }
}

#[gpui::test]
fn zoom_buttons_follow_qt_center_and_reset(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;

    #[derive(Deserialize)]
    struct Trace {
        strand: Value,
        before: (f64, f64),
        steps: Vec<Step>,
    }
    #[derive(Deserialize)]
    struct Step {
        at: (f32, f32),
        zoom: f64,
        origin: (f64, f64),
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/scroll-view/zoom-buttons.json"
    ))
    .unwrap();
    let strand_x = trace.strand["x"].as_f64().unwrap();
    let strand_y = trace.strand["y"].as_f64().unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut canvas = StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            Document {
                strands: vec![trace.strand],
                ..Default::default()
            },
            (1000.0, 700.0),
            trace.before,
            cx,
        );
        canvas.set_duration_scale(0.0);
        canvas
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    let none = Modifiers::none();
    for step in trace.steps {
        let at = point(px(step.at.0), px(step.at.1));
        cx.simulate_mouse_move(at, None, none);
        cx.simulate_click(at, none);
        cx.run_until_parked();
        cx.update(|_, app| {
            let canvas = view.read(app);
            assert!((canvas.zoom() - step.zoom).abs() < 1e-6);
            let at = canvas
                .items()
                .into_iter()
                .find_map(|item| match item {
                    Item::Path {
                        x,
                        y,
                        surface: Some(_),
                        ..
                    } => Some((x, y)),
                    _ => None,
                })
                .expect("marker block");
            assert!((at.0 - strand_x * step.zoom - step.origin.0).abs() < 1e-6);
            assert!((at.1 - strand_y * step.zoom - step.origin.1).abs() < 1e-6);
        });
    }
}

#[gpui::test]
fn large_drag_paints_only_visible_stacks_and_the_lifted_tail(cx: &mut TestAppContext) {
    use blockstitch_gpui::popups::Pointer;
    use serde_json::json;
    let doc = Document {
        strands: (0..200)
            .map(|i| {
                json!({
                    "id": format!("s{i}"), "x": 40, "y": 40 + i * 110,
                    "instructions": [{
                        "id": format!("b{i}"), "type": "Wait",
                        "duration": {"kind": "Number", "value": 100}
                    }]
                })
            })
            .collect(),
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            doc,
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.update(|window, app| {
        view.update(app, |canvas, cx| {
            let from = (50.0, 50.0);
            assert!(canvas.pick_block(from).is_some());
            canvas.pointer(
                &Pointer::Down {
                    at: from,
                    inside: true,
                    button: MouseButton::Left,
                    count: 1,
                },
                window,
                cx,
            );
            let mut move_to = |canvas: &mut StitchCanvas, x| {
                canvas.pointer(
                    &Pointer::Move {
                        at: (x, 200.0),
                        inside: true,
                    },
                    window,
                    cx,
                )
            };
            move_to(canvas, 300.0);
            let start = std::time::Instant::now();
            for i in 0..100 {
                move_to(canvas, 300.0 + i as f64);
            }
            eprintln!("100 moves {:?}", start.elapsed());
            let start = std::time::Instant::now();
            for i in 0..100 {
                move_to(canvas, 300.0 + i as f64);
                std::hint::black_box(canvas.items());
            }
            eprintln!("100 moves with items {:?}", start.elapsed());
            let start = std::time::Instant::now();
            for _ in 0..50 {
                move_to(canvas, 50.0);
                move_to(canvas, 399.0);
            }
            eprintln!("100 moves crossing a snap {:?}", start.elapsed());
            move_to(canvas, 50.0);
            assert!(
                canvas.items().iter().any(|item| matches!(
                    item,
                    blockstitch_view::scene::Item::Path {
                        opacity: 0.55,
                        surface: Some(_),
                        ..
                    }
                )),
                "the lifted block should snap below the second strand"
            );
            move_to(canvas, 399.0);
            let visible: Vec<_> = canvas
                .items()
                .into_iter()
                .filter_map(|item| match item {
                    blockstitch_view::scene::Item::Path {
                        x,
                        y,
                        surface: Some(_),
                        ..
                    } => Some((x, y)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                visible,
                [
                    (40.0, 150.0),
                    (40.0, 260.0),
                    (40.0, 370.0),
                    (40.0, 480.0),
                    (389.0, 190.0)
                ]
            );
        })
    });
}

fn drag_canvas(cx: &mut gpui::Context<StitchCanvas>) -> StitchCanvas {
    let trace: Value = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/palette-drag/trash.json"
    ))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(
        "Wait".into(),
        serde_json::from_value(trace["row"].clone()).unwrap(),
    )]));
    let doc = Document {
        strands: vec![trace["strand"].clone()],
        floating: vec![serde_json::from_value(trace["floating"].clone()).unwrap()],
        ..Default::default()
    };
    let mut canvas = StitchCanvas::new(
        Rc::new(Kit::new(cx, false, None, vec![])),
        Rc::new(registry),
        doc,
        (900.0, 560.0),
        (0.0, 0.0),
        cx,
    );
    canvas.set_duration_scale(0.0);
    canvas
}

#[gpui::test]
fn escape_and_blur_restore_dragged_blocks_and_values(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    let (view, cx) = cx.add_window_view(|_, cx| drag_canvas(cx));
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    let events = Rc::new(RefCell::new(vec![]));
    let value = cx.update(|_, app| {
        let log = events.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            log.borrow_mut().push(event.clone())
        })
        .detach();
        let (x, y, w, _) = view
            .read(app)
            .node_rect(|k| matches!(k, Kind::Floating { .. }))
            .unwrap();
        point(px((x + w / 2.0) as f32), px((y + 1.0) as f32))
    });
    let scene = |cx: &mut gpui::VisualTestContext| cx.update(|_, app| view.read(app).items());
    let none = Modifiers::none();
    let to = point(px(510.0), px(210.0));
    for from in [point(px(50.0), px(50.0)), value] {
        for blur in [false, true] {
            cx.simulate_mouse_move(to, None, none);
            let before = scene(cx);
            cx.simulate_mouse_down(from, MouseButton::Left, none);
            cx.simulate_mouse_move(point(px(460.0), px(210.0)), Some(MouseButton::Left), none);
            let moved = scene(cx);
            assert_ne!(moved, before);
            cx.update(|_, app| {
                view.update(app, |canvas, _| {
                    canvas.set_document(canvas.document().clone())
                })
            });
            assert_eq!(scene(cx), moved, "a host refresh keeps the lift");
            cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
            assert_ne!(scene(cx), moved);
            if blur {
                cx.update(|window, app| {
                    window.blur(app);
                    window.draw(app).clear(app);
                });
            } else {
                cx.simulate_keystrokes("escape");
            }
            cx.run_until_parked();
            assert!(scene(cx) == before, "gesture from {from:?}, blur={blur}");
            cx.simulate_mouse_up(to, MouseButton::Left, none);
            assert!(events.borrow().is_empty(), "{:?}", events.borrow());
        }
    }
}

#[gpui::test]
fn a_dragged_loose_value_leaves_nothing_behind(cx: &mut TestAppContext) {
    use blockstitch_view::{layout::Kind, scene::Item};
    let (view, cx) = cx.add_window_view(|_, cx| drag_canvas(cx));
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    let (x, y, w, h) = cx.update(|_, app| {
        view.read(app)
            .node_rect(|k| matches!(k, Kind::Floating { .. }))
            .unwrap()
    });
    // Everything painted where the value started.
    let left = |cx: &mut gpui::VisualTestContext| {
        let items = cx.update(|_, app| view.read(app).items());
        items
            .iter()
            .filter(|item| match item {
                Item::Rect { x: ix, y: iy, .. } | Item::Path { x: ix, y: iy, .. } => {
                    (x - 1.0..x + w).contains(ix) && (y - 1.0..y + h).contains(iy)
                }
                _ => false,
            })
            .count()
    };
    assert!(left(cx) > 0);
    let none = Modifiers::none();
    let from = point(px((x + w / 2.0) as f32), px((y + 1.0) as f32));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    for to in [point(px(460.0), px(400.0)), point(px(510.0), px(420.0))] {
        cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
        assert_eq!(left(cx), 0);
    }
    cx.simulate_mouse_up(point(px(510.0), px(420.0)), MouseButton::Left, none);
    assert_eq!(left(cx), 0);
}

#[gpui::test]
fn palette_release_retargets_without_a_last_move(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    use blockstitch_view::palette_drag::PaletteEdit;
    use serde_json::json;
    let (view, cx) = cx.add_window_view(|_, cx| drag_canvas(cx));
    let events = Rc::new(RefCell::new(vec![]));
    cx.update(|_, app| {
        let log = events.clone();
        app.subscribe(&view, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::Palette(edit) = ev {
                log.borrow_mut().push(edit.clone());
            }
        })
        .detach();
        view.update(app, |c, cx| {
            let (x, y, _, _) = c.node_rect(|k| matches!(k, Kind::Chip { .. })).unwrap();
            let slot = (x + 2.0, y + 2.0);
            let free = (600.0, 400.0);
            let value = json!({"kind": "value", "value": {"kind": "Number", "value": 42}});
            let block = json!({
                "kind": "instruction",
                "instruction": c.document().strands[0]["instructions"][0]
            });
            for (spec, from, to) in [
                (&value, slot, (-1.0, 200.0)),
                (&value, free, slot),
                (&value, slot, free),
                (&block, free, (40.0, 90.0)),
                (&block, (40.0, 90.0), free),
            ] {
                assert!(c.palette_begin(spec, (0.0, 0.0), "new", cx));
                c.palette_move(from, cx);
                c.palette_end(to, cx);
            }
        });
    });
    assert!(
        matches!(
            events.borrow().as_slice(),
            [
                PaletteEdit::PutValue { .. },
                PaletteEdit::CreateFloatingValue {
                    x: 600.0,
                    y: 400.0,
                    ..
                },
                PaletteEdit::InsertInstruction { .. },
                PaletteEdit::AddStrand {
                    x: 600.0,
                    y: 400.0,
                    ..
                },
            ]
        ),
        "{:?}",
        events.borrow()
    );
}

#[gpui::test]
fn embedded_canvas_zooms_at_pointer_and_pans_under_a_drag(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;
    use gpui::{
        Context, Entity, Render, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, Window, div,
        prelude::*,
    };
    struct Host(Entity<StitchCanvas>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .pl(px(180.0))
                .pt(px(75.0))
                .child(self.0.clone())
        }
    }
    let (host, cx) = cx.add_window_view(|_, cx| Host(cx.new(drag_canvas)));
    cx.simulate_resize(size(px(1080.0), px(635.0)));
    cx.run_until_parked();
    let view = cx.update(|_, app| host.read(app).0.clone());
    let position = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, app| {
            let c = view.read(app);
            let (x, y) = c
                .items()
                .into_iter()
                .filter_map(|item| match item {
                    Item::Path {
                        x,
                        y,
                        surface: Some(_),
                        ..
                    } => Some((x, y)),
                    _ => None,
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            (x, y, c.zoom())
        })
    };
    let wheel = |position, control| ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0.0, 3.0)),
        modifiers: Modifiers {
            control,
            ..Modifiers::none()
        },
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    };
    let none = Modifiers::none();
    let from = point(px(230.0), px(125.0));
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_event(wheel(from, true));
    cx.run_until_parked();
    let (x, y, k) = position(cx);
    assert!((k - 1.12).abs() < 1e-6);
    assert!(
        (x + 10.0 * k - 50.0).abs() < 1e-6 && (y + 10.0 * k - 50.0).abs() < 1e-6,
        "{x} {y}"
    );
    cx.simulate_event(gpui::PinchEvent {
        position: from,
        phase: TouchPhase::Moved,
        delta: 0.25,
        ..Default::default()
    });
    cx.run_until_parked();
    let (x, y, k) = position(cx);
    assert!((k - 1.4).abs() < 1e-6);
    assert!((x + 10.0 * k - 50.0).abs() < 1e-6 && (y + 10.0 * k - 50.0).abs() < 1e-6);
    let to = point(px(680.0), px(325.0));
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
    let (x, y, _) = position(cx);
    assert!((x + 10.0 * k - 500.0).abs() < 1e-6 && (y + 10.0 * k - 250.0).abs() < 1e-6);
    cx.simulate_event(wheel(to, false));
    cx.run_until_parked();
    assert_eq!(position(cx), (x, y, k));
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(position(cx), (x, y, k));
}

#[gpui::test]
fn keyboard_and_palette_drags_replace_previous_gestures(cx: &mut TestAppContext) {
    use gpui::Focusable;
    use serde_json::json;

    let (view, cx) = cx.add_window_view(|_, cx| drag_canvas(cx));
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let spec = json!({"kind": "value", "value": {"kind": "Number", "value": 42}});
    cx.update(|window, app| {
        window.activate_window();
        window.focus(&view.focus_handle(app), app);
        view.update(app, |c, cx| {
            assert!(c.palette_begin(&spec, (0.0, 0.0), "first", cx));
            c.palette_end((500.0, 400.0), cx);
            assert!(c.pending_palette_drop().is_some());
        });
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("home space");
    view.update(cx, |c, cx| {
        assert!(c.moving_with_keys());
        assert!(
            c.pending_palette_drop().is_none(),
            "the old landing must not cover the keyboard move"
        );
        assert!(c.palette_begin(&spec, (0.0, 0.0), "second", cx));
        assert!(!c.moving_with_keys());
        c.palette_cancel(cx);
        assert!(c.palette_ghost().is_none());
    });
}

#[gpui::test]
fn moving_between_stacks_closes_the_previous_gap_in_place(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;
    use serde_json::json;
    use std::time::Duration;

    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut canvas = drag_canvas(cx);
        let mut doc = canvas.document().clone();
        doc.floating.clear();
        let stack = doc.strands.remove(0);
        for x in [40, 330, 620] {
            let mut strand = stack.clone();
            strand["id"] = json!(format!("s{x}"));
            strand["x"] = json!(x);
            strand["instructions"][0]["id"] = json!(format!("a{x}"));
            strand["instructions"][1]["id"] = json!(format!("b{x}"));
            doc.strands.push(strand);
        }
        canvas.set_duration_scale(1.0);
        canvas.set_document(doc);
        canvas
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let rows = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
            view.read(app)
                .items()
                .into_iter()
                .filter_map(|item| match item {
                    Item::Path {
                        x,
                        y,
                        opacity: 1.0,
                        surface: Some(_),
                        ..
                    } => Some((x, y)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    let idle = rows(cx);
    let y = idle[1].1;
    let spec = json!({"kind": "instruction", "instruction": view.read_with(cx, |c, _| c.document().strands[0]["instructions"][0].clone())});
    view.update(cx, |c, cx| {
        assert!(c.palette_begin(&spec, (0.0, 0.0), "new", cx));
        c.palette_move((40.0, y), cx);
    });
    clock.advance_clock(Duration::from_millis(160));
    let first = rows(cx);
    assert!(first[1].1 > y);
    assert_eq!(&first[2..], &idle[2..]);
    view.update(cx, |c, cx| c.palette_move((620.0, y), cx));
    clock.advance_clock(Duration::from_millis(40));
    let middle = rows(cx);
    assert!(y < middle[1].1 && middle[1].1 < first[1].1);
    assert_eq!(&middle[2..4], &idle[2..4]);
    assert!(middle[5].1 > y);
    clock.advance_clock(Duration::from_millis(140));
    let last = rows(cx);
    assert_eq!(&last[..5], &idle[..5]);
    assert_eq!(last[5].1, first[1].1);
    view.update(cx, |c, cx| c.palette_cancel(cx));
    assert_eq!(rows(cx), idle);
}

// A drop leaves the pointer still, so the canvas must hover by itself.
#[gpui::test]
fn a_dropped_block_hovers_without_another_move(cx: &mut TestAppContext) {
    use serde_json::json;
    use std::time::Duration;

    let clock = cx.executor();
    let wait = json!({"id": "moved", "type": "Wait", "duration": {"kind": "Number", "value": 100}});
    let doc = |x: i32, y: i32| Document {
        strands: vec![json!({"id": "source", "x": x, "y": y, "instructions": [wait.clone()]})],
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            doc(40, 40),
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    let none = Modifiers::none();
    let p = |x, y| point(px(x), px(y));
    let items = |cx: &mut gpui::VisualTestContext| cx.update(|_, app| view.read(app).items());
    let host = |cx: &mut gpui::VisualTestContext, doc: Document| {
        view.update(cx, |canvas, cx| {
            canvas.set_document(doc);
            cx.notify();
        });
        cx.run_until_parked();
    };
    // What shows now must match what a small move would show, and be lit or not.
    let check = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>, lit: bool| {
        let still = items(cx);
        cx.simulate_mouse_move(at + p(1.0, 0.0), None, none);
        assert_eq!(still, items(cx), "a move changed the hover");
        cx.simulate_mouse_move(p(800.0, 500.0), None, none);
        assert_eq!(still != items(cx), lit);
    };
    let drag = |cx: &mut gpui::VisualTestContext, from, to| {
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        cx.run_until_parked();
    };

    drag(cx, p(50.0, 50.0), p(310.0, 110.0));
    host(cx, doc(300, 100));
    check(cx, p(310.0, 110.0), true);

    // The host never answers: the block goes back, away from the pointer.
    drag(cx, p(310.0, 110.0), p(510.0, 210.0));
    clock.advance_clock(Duration::from_millis(1501));
    cx.run_until_parked();
    check(cx, p(510.0, 210.0), false);

    // An undo moves the block out from under a still pointer.
    cx.simulate_mouse_move(p(310.0, 110.0), None, none);
    host(cx, doc(40, 40));
    check(cx, p(310.0, 110.0), false);
}

#[gpui::test]
fn wrapped_rows_keep_fields_clickable_and_stacks_connected(cx: &mut TestAppContext) {
    use blockstitch_view::layout::{Kind, ROW_HEIGHT, TAB_DEPTH};
    use serde_json::json;

    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(
        "Mix".into(),
        serde_json::from_value(json!({"head": [
            {"kind":"label","text":"play sound"},
            {"kind":"text","key":"sound"},
            {"kind":"label","text":"volume"},
            {"kind":"text","key":"volume"},
            {"kind":"label","text":"channel"},
            {"kind":"text","key":"channel"},
            {"kind":"label","text":"caption"},
            {"kind":"text","key":"caption"}
        ]}))
        .unwrap(),
    )]));
    let source = Rc::new(registry);
    let first = json!({"id":"first","type":"Mix","sound":"bounce.wav","volume":"50 percent",
        "channel":"effects","caption":"bouncing ball"});
    let second = json!({"id":"second","type":"Mix","sound":"pop.wav"});
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut canvas = StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            source.clone(),
            Document {
                strands: vec![json!({"id":"test","x":20,"y":20,"instructions":[first, second]})],
                ..Default::default()
            },
            (320., 560.),
            (0., 0.),
            cx,
        );
        canvas.set_wrap_rows(true);
        canvas
    });
    cx.simulate_resize(size(px(320.), px(560.)));
    cx.run_until_parked();
    assert_eq!(
        source.row_width, None,
        "a shared palette keeps its own sizing"
    );
    let rects = |canvas: &StitchCanvas| {
        let (_, top, width, height) = canvas
            .node_rect(|kind| matches!(kind, Kind::Block{id,..} if id=="first"))
            .unwrap();
        let (_, next, ..) = canvas
            .node_rect(|kind| matches!(kind, Kind::Block{id,..} if id=="second"))
            .unwrap();
        assert_eq!(top + height - TAB_DEPTH, next);
        (width, height)
    };
    let caption = cx.update(|_, app| {
        let canvas = view.read(app);
        let (width, height) = rects(canvas);
        assert!(width <= 256. && height > ROW_HEIGHT, "{width} x {height}");
        let (x, y, w, h) = canvas
            .node_rect(|kind| matches!(kind, Kind::TextField{key,..} if key=="caption"))
            .unwrap();
        assert!(x + w <= 20. + width && y + h > 20. + ROW_HEIGHT && y + h < 20. + height);
        point(px((x + w / 2.) as f32), px((y + h / 2.) as f32))
    });
    cx.simulate_click(caption, Modifiers::none());
    cx.run_until_parked();
    cx.update(|_, app| {
        let state = view.read(app).typing_state().unwrap();
        assert_eq!(state.2, "bouncing ball");
    });
    cx.simulate_click(point(px(310.), px(300.)), Modifiers::none());
    cx.run_until_parked();
    cx.update(|_, app| {
        view.update(app, |canvas, _| {
            let narrow = rects(canvas);
            canvas.set_zoom(0.8);
            let (_, _, w, h) = canvas
                .node_rect(|kind| matches!(kind, Kind::Block{id,..} if id=="first"))
                .unwrap();
            assert_eq!((w, h), (narrow.0 * canvas.zoom(), narrow.1 * canvas.zoom()));
            canvas.set_zoom(1.);
            canvas.set_size((920., 560.));
            assert!(rects(canvas).1 < narrow.1);
            canvas.set_size((320., 560.));
            assert_eq!(rects(canvas), narrow);
            canvas.set_wrap_rows(false);
            assert_eq!(rects(canvas).1, ROW_HEIGHT);
        })
    });
}

#[gpui::test]
fn quick_add_respects_connections_empty_conditions_and_existing_stacks(cx: &mut TestAppContext) {
    use blockstitch_view::{layout::Kind, palette_drag::PaletteEdit};
    use serde_json::json;
    let mut registry = Registry {
        quick_add: true,
        ..Default::default()
    };
    registry.register_rows(
        serde_json::from_value(json!({
            "Start":{"shape":"header","head":[{"kind":"label","text":"WHEN RUN"}]},
            "Move":{"head":[{"kind":"label","text":"move"}]},
            "Finish":{"shape":"cap","head":[{"kind":"label","text":"finish"}]}
        }))
        .unwrap(),
    );
    let yes = json!({"kind":"Op","op":"True","args":[]});
    registry
        .conditions
        .replace(vec![("Always".into(), yes.clone())]);
    let start = json!({"id":"start","type":"Start"});
    let when = json!({"id":"if","type":"If","condition":{"kind":"Bool"},"body":[]});
    let strand = json!({"id":"s","x":20,"y":20,"instructions":[start,when]});
    let doc = |strands| Document {
        strands,
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            doc(vec![strand.clone()]),
            (650., 520.),
            (0., 0.),
            cx,
        )
    });
    cx.simulate_resize(size(px(650.), px(520.)));
    cx.run_until_parked();
    let log = Rc::new(RefCell::new(vec![]));
    let point = cx.update(|_, app| {
        let events = log.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Palette(edit) = event {
                events.borrow_mut().push(edit.clone());
            }
        })
        .detach();
        let (x, y, w, h) = view
            .read(app)
            .node_rect(|k| {
                matches!(
                    k,
                    Kind::Chip {
                        boolean: true,
                        draggable: false,
                        ..
                    }
                )
            })
            .unwrap();
        point(px((x + w / 2.) as f32), px((y + h / 2.) as f32))
    });
    cx.simulate_click(point, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    let picked = log.borrow_mut().pop().expect("empty condition has a menu");
    assert!(matches!(&picked, PaletteEdit::PutValue{value,..} if value==&yes));
    let add = |cx: &mut gpui::VisualTestContext, spec: Value| {
        cx.update(|_, app| {
            view.update(app, |canvas, cx| {
                canvas.palette_activate(&spec, "fresh", cx)
            })
        });
        cx.run_until_parked();
        log.borrow_mut().pop().unwrap()
    };
    let test = json!({"kind":"value","value":yes});
    assert_eq!(add(cx, test.clone()), picked);
    let action = json!({"instruction":{"type":"Move"}});
    assert!(
        matches!(add(cx,action.clone()),PaletteEdit::InsertInstruction{strand_id,path,instruction,..}
        if strand_id=="s" && path.len()==1 && path[0].index==2 && instruction["id"]=="fresh")
    );
    assert!(
        matches!(add(cx,json!({"instruction":{"type":"Start"}})),PaletteEdit::AddStrand{x,..} if x>200.)
    );
    let mut other = strand.clone();
    other["x"] = json!(360);
    other["id"] = json!("b");
    other["instructions"][0]["id"] = json!("start2");
    other["instructions"][1]["id"] = json!("if2");
    cx.update(|_, app| {
        view.update(app, |canvas, _| {
            canvas.set_document(doc(vec![strand.clone(), other]))
        })
    });
    assert!(matches!(
        add(cx, test.clone()),
        PaletteEdit::CreateFloatingValue { .. }
    ));
    assert!(matches!(add(cx,action.clone()),PaletteEdit::AddStrand{y,..} if y>150.));
    let mut closed = strand;
    closed["instructions"][1] = json!({"id":"stop","type":"Finish"});
    cx.update(|_, app| view.update(app, |canvas, _| canvas.set_document(doc(vec![closed]))));
    assert!(matches!(add(cx, action), PaletteEdit::AddStrand { .. }));
    assert!(matches!(
        add(cx, test),
        PaletteEdit::CreateFloatingValue { .. }
    ));
}
