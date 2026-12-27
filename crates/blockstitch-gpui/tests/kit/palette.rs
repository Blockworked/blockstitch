//! The palette on GPUI's test platform, driven through real pointer and key
//! events: clicking through the rail, chips, tiles, accordion and flyout, and
//! typing a search, must reach the states QML painted
//! (`tests/parity/palette-paint.sh`), and a press dragged off an entry must
//! start a drag of that entry.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::palette::{PaletteEvent, StitchPalette};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::palette::Config;
use blockstitch_view::palette_panel::Target;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Dump {
    states: Vec<Shown>,
    document: Document,
}

#[derive(Deserialize)]
struct Shown {
    state: Value,
    items: Vec<Value>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
struct Document {
    config: Config,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
}

fn same(rust: &Value, qml: &Value) -> bool {
    match (rust, qml) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(w) => same(v, w),
            None => v.is_null() || v == &Value::Bool(false) || k == "svg" || k == "body",
        }),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same(v, w))
        }
        _ => rust == qml,
    }
}

fn load() -> Dump {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/palette-paint/blockstitch.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    dump: &Dump,
) -> (Entity<StitchPalette>, &'a mut VisualTestContext) {
    open_with_registry(cx, dump, Registry::default())
}

fn open_with_registry<'a>(
    cx: &'a mut TestAppContext,
    dump: &Dump,
    mut registry: Registry,
) -> (Entity<StitchPalette>, &'a mut VisualTestContext) {
    registry.register_rows(dump.document.rows.clone());
    registry.register_operators(dump.document.operators.clone());
    let registry = Rc::new(registry);
    let all: Vec<Measured> = dump
        .states
        .iter()
        .flat_map(|s| s.measures.clone())
        .collect();
    // Every state's Qt font metrics, so sizes one state lacks aren't GPUI's.
    let mut fonts: Vec<FontMetrics> = vec![];
    for f in dump.states.iter().flat_map(|s| s.fonts.iter()) {
        if !fonts
            .iter()
            .any(|g| g.size == f.size && g.weight == f.weight)
        {
            fonts.push(*f);
        }
    }
    let config = dump.document.config.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
        StitchPalette::new(kit, registry, config, window, cx)
    });
    cx.simulate_resize(size(px(400.0), px(760.0)));
    cx.run_until_parked();
    (view, cx)
}

/// The panel now against the QML state that `state` names.
fn check(
    view: &Entity<StitchPalette>,
    cx: &mut VisualTestContext,
    dump: &Dump,
    state: Value,
) -> Vec<String> {
    let shown = dump
        .states
        .iter()
        .find(|s| s.state == state)
        .unwrap_or_else(|| panic!("no QML state {state}"));
    // QML's states were painted with the pointer away.
    cx.simulate_mouse_move(point(px(395.0), px(755.0)), None, Modifiers::none());
    cx.run_until_parked();
    let panel = cx.update(|_, cx| view.read(cx).panel());
    let ours: Vec<Value> = panel
        .items
        .iter()
        .map(|i| serde_json::to_value(i).unwrap())
        .collect();
    let diffs: Vec<String> = ours
        .iter()
        .zip(&shown.items)
        .enumerate()
        .filter(|(_, (r, q))| !same(r, q))
        .map(|(i, (r, q))| format!("  #{i}\n    qml  {q}\n    gpui {r}"))
        .collect();
    if !diffs.is_empty() || ours.len() != shown.items.len() {
        vec![format!(
            "{state}: {} items differ; QML {}, GPUI {}\n{}",
            diffs.len(),
            shown.items.len(),
            ours.len(),
            diffs.iter().take(3).cloned().collect::<Vec<_>>().join("\n")
        )]
    } else {
        vec![]
    }
}

fn hit_centre(
    view: &Entity<StitchPalette>,
    cx: &mut VisualTestContext,
    want: impl Fn(&Target) -> bool,
) -> (f32, f32) {
    let panel = cx.update(|_, cx| view.read(cx).panel());
    let h = panel
        .hits
        .iter()
        .find(|h| want(&h.target))
        .expect("a hit for the target");
    ((h.x + h.w / 2.0) as f32, (h.y + h.h / 2.0) as f32)
}

fn click(cx: &mut VisualTestContext, (x, y): (f32, f32)) {
    let p = point(px(x), px(y));
    let none = Modifiers::none();
    cx.simulate_mouse_move(p, None, none);
    cx.simulate_mouse_down(p, MouseButton::Left, none);
    cx.simulate_mouse_up(p, MouseButton::Left, none);
    cx.run_until_parked();
}

#[gpui::test]
fn clicks_reach_what_qml_painted(cx: &mut TestAppContext) {
    let dump = load();
    let (view, cx) = open(cx, &dump);
    let mut bad = check(&view, cx, &dump, serde_json::json!({"layout": "rail"}));
    for id in ["events", "control", "data", "operators", "custom"] {
        let at = hit_centre(&view, cx, |t| matches!(t, Target::Rail(r) if r == id));
        click(cx, at);
        bad.extend(check(
            &view,
            cx,
            &dump,
            serde_json::json!({"layout": "rail", "category": id}),
        ));
    }
    for layout in ["chips", "accordion", "tiles"] {
        cx.update(|_, cx| view.update(cx, |p, cx| p.set_layout(layout, cx)));
        let at = match layout {
            "chips" => hit_centre(
                &view,
                cx,
                |t| matches!(t, Target::Chip(c) if c == "control"),
            ),
            "tiles" => hit_centre(
                &view,
                cx,
                |t| matches!(t, Target::Tile(c) if c == "control"),
            ),
            _ => hit_centre(
                &view,
                cx,
                |t| matches!(t, Target::Header(c) if c == "control"),
            ),
        };
        click(cx, at);
        bad.extend(check(
            &view,
            cx,
            &dump,
            serde_json::json!({"layout": layout, "category": "control"}),
        ));
    }
    // Back to the grid, then the accordion closed again.
    let at = hit_centre(&view, cx, |t| matches!(t, Target::Back));
    click(cx, at);
    bad.extend(check(
        &view,
        cx,
        &dump,
        serde_json::json!({"layout": "tiles"}),
    ));
    cx.update(|_, cx| view.update(cx, |p, cx| p.set_layout("flyout", cx)));
    let at = hit_centre(
        &view,
        cx,
        |t| matches!(t, Target::Rail(c) if c == "control"),
    );
    click(cx, at);
    cx.update(|_, cx| view.update(cx, |p, _| p.state.width = 318.0));
    bad.extend(check(
        &view,
        cx,
        &dump,
        serde_json::json!({"layout": "flyout", "category": "control", "flyoutOpen": true}),
    ));
    cx.update(|_, cx| {
        view.update(cx, |p, _| {
            p.state.dragging = true;
            assert!(p.panel().search_items.is_empty());
            p.state.dragging = false;
            assert!(!p.panel().search_items.is_empty());
        })
    });
    let open = cx.update(|_, cx| view.read(cx).state.flyout_open);
    click(cx, at);
    let closed = !cx.update(|_, cx| view.read(cx).state.flyout_open);
    if !open || !closed {
        bad.push("the flyout should open and close from its rail".into());
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[gpui::test]
fn typing_a_search_shows_what_qml_showed(cx: &mut TestAppContext) {
    let dump = load();
    let (view, cx) = open(cx, &dump);
    let (x, y, _, _) = cx.update(|_, cx| view.read(cx).panel().search_rect);
    click(cx, ((x + 20.0) as f32, (y + 10.0) as f32));
    cx.simulate_input("set");
    cx.run_until_parked();
    let mut bad = check(
        &view,
        cx,
        &dump,
        serde_json::json!({"layout": "rail", "search": "set"}),
    );
    let at = hit_centre(&view, cx, |t| matches!(t, Target::ClearSearch));
    // A release over the clear icon belongs to the original press.
    let clear = point(px(at.0), px(at.1));
    let none = Modifiers::none();
    let outside = point(px(380.0), px(220.0));
    cx.simulate_mouse_down(outside, MouseButton::Left, none);
    cx.simulate_mouse_move(clear, MouseButton::Left, none);
    cx.simulate_mouse_up(clear, MouseButton::Left, none);
    assert_eq!(
        cx.update(|_, app| view.read(app).state.search.clone()),
        "set"
    );
    click(cx, at);
    bad.extend(check(
        &view,
        cx,
        &dump,
        serde_json::json!({"layout": "rail"}),
    ));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[gpui::test]
fn dragging_an_entry_starts_its_drag(cx: &mut TestAppContext) {
    let dump = load();
    let (view, cx) = open(cx, &dump);
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &PaletteEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    let panel = cx.update(|_, cx| view.read(cx).panel());
    let hit = panel
        .hits
        .iter()
        .find(|h| matches!(h.target, Target::Entry { .. }))
        .unwrap()
        .clone();
    let from = point(px((hit.x + 10.0) as f32), px((hit.y + 10.0) as f32));
    let none = Modifiers::none();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    for i in 1..=4 {
        let p = point(from.x + px(30.0 * i as f32), from.y + px(5.0 * i as f32));
        cx.simulate_mouse_move(p, MouseButton::Left, none);
    }
    cx.simulate_mouse_up(from + point(px(120.0), px(20.0)), MouseButton::Left, none);
    cx.run_until_parked();
    let seen = seen.borrow();
    let Some(PaletteEvent::DragStarted { spec, offset, .. }) = seen.first() else {
        panic!("no drag: {seen:?}");
    };
    let Target::Entry { spec: want, .. } = &hit.target else {
        unreachable!()
    };
    assert_eq!(spec, want);
    assert_eq!(*offset, (10.0, 10.0));
    assert!(matches!(seen.last(), Some(PaletteEvent::DragEnded(_))));
    assert!(!cx.update(|_, cx| view.read(cx).state.dragging));
}

#[gpui::test]
fn variable_set_value_replays_qt_opt_in(cx: &mut TestAppContext) {
    // tests/qml/tst_BlockMenu.qml::test_setValueIsOptIn uses the score chip.
    let config: Config =
        serde_json::from_value(serde_json::json!({"variables": ["score"]})).unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        StitchPalette::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            config,
            window,
            cx,
        )
    });
    cx.simulate_resize(size(px(580.0), px(600.0)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &PaletteEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
        .detach();
    });
    let (x, y) = hit_centre(&view, cx, |target| {
        matches!(target, Target::Entry { spec, .. }
            if spec["value"]["kind"] == "Var" && spec["value"]["name"] == "score")
    });
    let at = point(px(x), px(y));
    let rows = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        cx.update(|_, app| {
            view.read(app)
                .open_menu()
                .expect("variable menu")
                .read(app)
                .items
                .iter()
                .map(|item| (item.text.clone(), item.icon_name.clone(), item.danger))
                .collect::<Vec<_>>()
        })
    };
    let rename = ("Rename variable".into(), "equal".into(), false);
    let delete = ("Delete variable".into(), "trash".into(), true);
    assert_eq!(rows(cx), [rename.clone(), delete.clone()]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(seen.borrow().is_empty());

    cx.update(|_, app| {
        view.update(app, |palette, cx| {
            palette.config.offer_set_variable_value = true;
            cx.notify();
        })
    });
    assert_eq!(
        rows(cx),
        [("Set value".into(), "pencil".into(), false), rename, delete]
    );
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert!(matches!(
        seen.borrow().as_slice(),
        [PaletteEvent::SetVariableValueRequested(name)] if name == "score"
    ));
    assert!(cx.update(|_, app| view.read(app).open_menu().is_none()));
}

#[gpui::test]
fn palette_draft_replays_qt_drag_and_activation(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    use gpui::MouseDownEvent;

    fn instruction(spec: &Value) -> Value {
        let mut instruction = spec["instruction"].clone();
        // The GPUI layout uses a temporary ID until the host inserts the block.
        assert_eq!(
            instruction.as_object_mut().unwrap().remove("id").unwrap(),
            "palette-TestFields"
        );
        instruction
    }

    let trace: Value = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/fields/palette.json"
    ))
    .unwrap();
    let row = serde_json::from_str::<Value>(include_str!(
        "../../../../tests/parity/fixtures/fields/trace.json"
    ))
    .unwrap()["row"]
        .clone();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(
        "TestFields".into(),
        serde_json::from_value(row).unwrap(),
    )]));
    let (view, cx) = cx.add_window_view(|window, cx| {
        StitchPalette::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Config {
                instruction_types: vec!["TestFields".into()],
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.simulate_resize(size(px(420.0), px(760.0)));
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &PaletteEvent, _| match event {
            PaletteEvent::DragStarted { spec, .. } | PaletteEvent::Activated(spec) => {
                seen.borrow_mut().push(instruction(spec));
            }
            _ => {}
        })
        .detach();
    });
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    let entry = |cx: &mut VisualTestContext| {
        cx.update(|_, app| {
            let panel = view.read(app).panel();
            panel.hits.into_iter().find(|hit| {
                matches!(&hit.target, Target::Entry { spec, .. } if spec["instruction"]["type"] == "TestFields")
            }).expect("palette entry")
        })
    };
    frame(cx);
    let hit = entry(cx);
    let Target::Entry { node, .. } = &hit.target else {
        unreachable!()
    };
    let mut add = None;
    node.walk(hit.x, hit.y, &mut |node, x, y| {
        if matches!(node.kind, Kind::AddComponent(_)) {
            add = Some(point(
                px((x + node.w / 2.0) as f32),
                px((y + node.h / 2.0) as f32),
            ));
        }
    });
    let none = Modifiers::none();
    let add = add.unwrap();
    cx.simulate_mouse_move(add, None, none);
    frame(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(410));
    frame(cx);
    assert!(cx.update(|_, app| view.read(app).shown_tooltip() == Some("Add an option")));
    cx.simulate_mouse_down(add, MouseButton::Left, none);
    frame(cx);
    assert!(
        cx.update(|_, app| view.read(app).open_menu().is_none()
            && view.read(app).shown_tooltip().is_none())
    );
    let lit = |cx: &mut VisualTestContext| cx.update(|_, app| view.read(app).option_lit());
    assert!(lit(cx), "the pressed + stays lit");
    cx.simulate_mouse_up(add, MouseButton::Left, none);
    frame(cx);
    cx.update(|_, app| {
        let menu = view.read(app).open_menu().unwrap();
        assert_eq!(menu.read(app).items[0].icon_name, "list-ordered");
    });
    assert!(lit(cx), "the + stays lit under its menu");
    cx.simulate_keystrokes("down enter");
    frame(cx);
    assert!(!lit(cx));
    let hit = entry(cx);
    let Target::Entry { spec, node, .. } = &hit.target else {
        unreachable!()
    };
    assert_eq!(instruction(spec), trace["edits"][0]);
    let mut field = None;
    node.walk(hit.x, hit.y, &mut |node, x, y| {
        if matches!(&node.kind, Kind::TextField { placeholder, .. } if placeholder == "Note") {
            field = Some(point(
                px((x + node.w / 2.0) as f32),
                px((y + node.h / 2.0) as f32),
            ));
        }
    });
    cx.simulate_click(field.unwrap(), none);
    frame(cx);
    cx.simulate_input("z");
    frame(cx);
    let Target::Entry { spec, .. } = entry(cx).target else {
        unreachable!()
    };
    assert_eq!(instruction(&spec), trace["edits"][0]);
    let label = point(px((hit.x + 10.0) as f32), px((hit.y + hit.h / 2.0) as f32));
    let outside = point(px(390.0), px(400.0));
    cx.simulate_mouse_down(label, MouseButton::Left, none);
    cx.simulate_mouse_move(outside, Some(MouseButton::Left), none);
    cx.simulate_mouse_up(outside, MouseButton::Left, none);
    frame(cx);
    let Target::Entry { spec, .. } = entry(cx).target else {
        unreachable!()
    };
    assert_eq!(instruction(&spec), trace["edits"][1]);
    cx.simulate_event(MouseDownEvent {
        position: label,
        button: MouseButton::Left,
        modifiers: none,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(label, MouseButton::Left, none);
    assert_eq!(
        *seen.borrow(),
        [trace["dragged"].clone(), trace["activated"].clone()]
    );
    assert!(cx.update(|_, app| view.read(app).config.prefabs.is_empty()));
}

#[gpui::test]
fn operator_draft_replays_qt_drag_and_activation(cx: &mut TestAppContext) {
    replay_value_draft(
        cx,
        include_str!("../../../../tests/parity/fixtures/fields/operator-draft.json"),
        "value",
        "0",
    );
}

#[gpui::test]
fn instruction_value_draft_replays_qt_drag_and_activation(cx: &mut TestAppContext) {
    replay_value_draft(
        cx,
        include_str!("../../../../tests/parity/fixtures/fields/instruction-draft.json"),
        "instruction",
        "7",
    );
}

fn replay_value_draft(
    cx: &mut TestAppContext,
    fixture: &str,
    payload: &'static str,
    original_text: &str,
) {
    use blockstitch_view::layout::Kind;
    use gpui::MouseDownEvent;

    let trace: Value = serde_json::from_str(fixture).unwrap();
    let mut registry = Registry::default();
    let config = if payload == "instruction" {
        registry.register_rows(HashMap::from([(
            "TestInlineValue".into(),
            serde_json::from_value(trace["row"].clone()).unwrap(),
        )]));
        Config {
            instruction_types: vec!["TestInlineValue".into()],
            prefabs: HashMap::from([("TestInlineValue".into(), trace["before"].clone())]),
            ..Default::default()
        }
    } else {
        Config {
            operator_prefabs: HashMap::from([("Div".into(), trace["before"].clone())]),
            ..Default::default()
        }
    };
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut palette = StitchPalette::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            config,
            window,
            cx,
        );
        if payload == "value" {
            palette.set_category("operators", cx);
        }
        palette
    });
    cx.simulate_resize(size(px(420.0), px(760.0)));
    cx.update(|window, _| window.activate_window());
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, app| {
        let seen = seen.clone();
        app.subscribe(&view, move |_, event: &PaletteEvent, _| match event {
            PaletteEvent::DragStarted { spec, .. } | PaletteEvent::Activated(spec) => {
                seen.borrow_mut().push(spec[payload].clone())
            }
            _ => {}
        })
        .detach();
    });
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    let entry = |cx: &mut VisualTestContext| {
        cx.update(|_, app| {
            view.read(app)
                .panel()
                .hits
                .into_iter()
                .find(|hit| match &hit.target {
                    Target::Entry {
                        operator: Some(name),
                        ..
                    } => payload == "value" && name == "Div",
                    Target::Entry { spec, .. } => spec["instruction"]["type"] == "TestInlineValue",
                    _ => false,
                })
                .expect("palette entry")
        })
    };
    frame(cx);
    let hit = entry(cx);
    let Target::Entry { node, .. } = &hit.target else {
        unreachable!()
    };
    let mut leaf = None;
    node.walk(hit.x, hit.y, &mut |node, x, y| {
        if matches!(&node.kind, Kind::Leaf { text, .. } if text == original_text) {
            leaf = Some(point(
                px((x + node.w / 2.0) as f32),
                px((y + node.h / 2.0) as f32),
            ));
        }
    });
    let none = Modifiers::none();
    let leaf = leaf.expect("editable value");
    cx.simulate_mouse_move(leaf, None, none);
    cx.simulate_click(leaf, none);
    frame(cx);
    cx.simulate_keystrokes(&crate::keys("ctrl-a"));
    cx.simulate_input(trace["change"].as_str().unwrap());
    cx.simulate_keystrokes("enter");
    frame(cx);
    let hit = entry(cx);
    let Target::Entry { spec, .. } = &hit.target else {
        unreachable!()
    };
    assert_eq!(spec[payload], trace["changes"][0]);
    let edge = point(
        px((hit.x + if payload == "value" { 2.0 } else { 10.0 }) as f32),
        px((hit.y + hit.h / 2.0) as f32),
    );
    let outside = point(px(390.0), px(350.0));
    cx.simulate_mouse_move(edge, None, none);
    cx.simulate_mouse_down(edge, MouseButton::Left, none);
    cx.simulate_mouse_move(outside, Some(MouseButton::Left), none);
    cx.simulate_mouse_up(outside, MouseButton::Left, none);
    frame(cx);
    cx.simulate_event(MouseDownEvent {
        position: edge,
        button: MouseButton::Left,
        modifiers: none,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(edge, MouseButton::Left, none);
    frame(cx);
    assert_eq!(
        *seen.borrow(),
        [trace["dragged"].clone(), trace["activated"].clone()]
    );
    assert_eq!(
        cx.update(|_, app| {
            let config = &view.read(app).config;
            if payload == "value" {
                config.operator_prefabs["Div"].clone()
            } else {
                config.prefabs["TestInlineValue"].clone()
            }
        }),
        trace["before"]
    );
}

#[gpui::test]
fn an_unsupported_row_does_not_hide_the_code_box_or_rail(cx: &mut TestAppContext) {
    use blockstitch_view::scene::Item;
    use serde_json::json;

    let mut registry = Registry::default();
    registry.register_rows(serde_json::from_value(json!({
        "Bad": {"head":[{"kind":"dropdown","key":"choice","options":"unknown"}]},
        "Script": {"head":[{"kind":"value","key":"code","field":"Code","box":true,"monospace":true}]}
    })).unwrap());
    let config = serde_json::from_value(json!({
        "instructionTypes":["Bad","Script"],
        "sections":[{"category":"input","items":["Bad","Script"]}],
        "prefabs":{"Script":{"code":{"kind":"Text","value":"one\ntwo"}}}
    }))
    .unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        StitchPalette::new(kit, Rc::new(registry), config, window, cx)
    });
    let panel = cx.update(|_, app| view.read(app).panel());
    assert!(panel.rail_width > 0.0);
    assert!(panel.items.iter().any(|item| matches!(item, Item::Text(t)
        if t.text == "one\ntwo" && t.family.as_deref() == Some("monospace"))));
    assert!(!panel.hits.iter().any(|hit| matches!(&hit.target,
        Target::Entry { spec, .. } if spec["type"] == "Bad")));
}

#[gpui::test]
fn hover_lights_only_the_visible_entry_under_the_pointer(cx: &mut TestAppContext) {
    use blockstitch_view::paint::theme;
    use blockstitch_view::scene::Item;
    use gpui::{
        Context, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, Window, div, prelude::*,
    };
    use serde_json::json;

    struct Host(Entity<StitchPalette>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().pl(px(52.0)).pt(px(73.0)).child(self.0.clone())
        }
    }

    let mut registry = Registry::default();
    registry.register_rows(
        serde_json::from_value(json!({
            "WhenRun": {"shape":"header","head":[{"kind":"label","text":"WHEN RUN"}]},
            "Next": {"head":[{"kind":"label","text":"Next"}]}
        }))
        .unwrap(),
    );
    let config = serde_json::from_value(json!({
        "instructionTypes":["WhenRun","Next"],
        "variables":["counter"],
        "sections":[{"category":"events","items":["WhenRun","Next","@variables"]}]
    }))
    .unwrap();
    let (host, cx) = cx.add_window_view(|window, cx| {
        Host(cx.new(|cx| {
            let kit = Rc::new(Kit::new(cx, true, None, vec![]));
            let mut p = StitchPalette::new(kit, Rc::new(registry), config, window, cx);
            p.state.category = "events".into();
            p.state.height = 148.0;
            p
        }))
    });
    cx.simulate_resize(size(px(480.0), px(350.0)));
    cx.run_until_parked();
    let view = cx.update(|_, app| host.read(app).0.clone());
    let first = cx.update(|_, app| {
        view.read(app)
            .panel()
            .hits
            .into_iter()
            .find(|h| matches!(&h.target, Target::Entry { spec, .. } if spec["type"] == "WhenRun"))
            .unwrap()
    });
    let at = point(
        px(52.0 + first.x as f32 + 10.0),
        px(73.0 + first.y as f32 + 12.0),
    );
    let check = |cx: &mut VisualTestContext, expected: Option<(usize, f64)>| {
        cx.run_until_parked();
        cx.update(|_, app| {
            let p = view.read(app);
            let panel = p.panel();
            let expected: Vec<_> = expected
                .into_iter()
                .map(|(row, width)| {
                    let hit = panel
                        .hits
                        .iter()
                        .filter(|h| matches!(h.target, Target::Entry { .. }))
                        .nth(row)
                        .unwrap();
                    (hit.x, hit.y, width)
                })
                .collect();
            for items in [&p.visible_items(), &panel.items] {
                let outlines: Vec<_> = items
                    .iter()
                    .filter_map(|item| match item {
                        Item::Path {
                            x,
                            y,
                            stroke: Some(color),
                            stroke_width,
                            ..
                        } if color == theme("accent", true) => Some((*x, *y, *stroke_width)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(outlines, expected);
            }
        });
    };
    let none = Modifiers::none();
    check(cx, None);
    cx.simulate_mouse_move(at, None, none);
    check(cx, Some((0, 1.3)));
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-67.5))),
        modifiers: none,
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    check(cx, Some((1, 1.3)));
    cx.update(|_, app| view.update(app, |p, cx| p.set_search("counter", cx)));
    check(cx, Some((0, 1.6)));
    cx.update(|_, app| view.update(app, |p, cx| p.set_search("", cx)));
    check(cx, Some((0, 1.3)));
    cx.simulate_mouse_move(point(px(12.0), px(12.0)), None, none);
    check(cx, None);
    cx.simulate_mouse_move(at, None, none);
    check(cx, Some((0, 1.3)));
    cx.simulate_event(gpui::MouseExitEvent::default());
    check(cx, None);
}

#[gpui::test]
fn large_catalog_reuses_layout_through_hover_scroll_search_and_drag(cx: &mut TestAppContext) {
    use blockstitch_view::palette::SectionSpec;
    use blockstitch_view::rows::Resolver;
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
    use serde_json::json;
    use std::cell::Cell;

    let calls = Rc::new(Cell::new(0usize));
    let count = calls.clone();
    let mut registry = Registry::default();
    let row: Row =
        serde_json::from_value(json!({"head":[{"kind":"label","text":"Sample"}]})).unwrap();
    registry.resolver = Some(Resolver(Rc::new(move |_, _| {
        count.set(count.get() + 1);
        None
    })));
    let names: Vec<_> = (0..1024).map(|i| format!("Sample{i}")).collect();
    for name in &names {
        registry.rows.insert(name.clone(), row.clone());
    }
    let config = Config {
        prefabs: HashMap::from([("Sample0".into(), json!({"label":"old"}))]),
        instruction_types: names.clone(),
        sections: vec![SectionSpec {
            category: "events".into(),
            items: names,
            ..Default::default()
        }],
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let mut p = StitchPalette::new(kit, Rc::new(registry), config, window, cx);
        p.state.category = "events".into();
        p.state.height = 360.0;
        p
    });
    cx.simulate_resize(size(px(440.0), px(400.0)));
    cx.run_until_parked();
    calls.set(0);
    let full = cx.update(|_, app| view.read(app).panel());
    let baseline = calls.replace(0);
    let rows: Vec<_> = full
        .hits
        .iter()
        .filter(|h| matches!(&h.target, Target::Entry { .. }))
        .collect();
    assert_eq!(rows.len(), 1024);
    assert!(baseline >= rows.len());
    let none = Modifiers::none();
    let at = point(px((rows[0].x + 8.0) as f32), px((rows[0].y + 10.0) as f32));
    let notifications = Rc::new(Cell::new(0));
    let n = notifications.clone();
    cx.update(|_, app| {
        app.observe(&view, move |_, _| n.set(n.get() + 1)).detach();
    });
    cx.simulate_mouse_move(at, None, none);
    assert!(notifications.get() > 0, "entering a row must request paint");
    notifications.set(0);
    for i in 0..64 {
        cx.simulate_mouse_move(at + point(px(i as f32 / 8.0), px(0.0)), None, none);
    }
    assert_eq!(
        notifications.get(),
        0,
        "motion inside a row invalidated the view"
    );
    for _ in 0..32 {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(-8.0))),
            modifiers: none,
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
    }
    let scroll = cx.update(|_, app| view.read(app).state.scroll);
    assert_eq!(scroll, 32.0 * 8.0, "pixel streams must not accelerate");
    assert_eq!(calls.get(), 0, "pointer and scroll must reuse the catalog");
    let seen = Rc::new(RefCell::new(vec![]));
    let events = seen.clone();
    cx.update(|_, app| {
        app.subscribe(&view, move |_, ev: &PaletteEvent, _| {
            events.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    let hit = rows.iter().find(|h| h.y > scroll + 120.0).unwrap();
    let from = point(px((hit.x + 6.0) as f32), px((hit.y - scroll + 9.0) as f32));
    let to = point(px(380.0), px(220.0));
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    let Target::Entry { spec: expected, .. } = &hit.target else {
        unreachable!()
    };
    assert!(
        matches!(seen.borrow().first(), Some(PaletteEvent::DragStarted { spec, offset, .. })
        if spec == expected && *offset == (6.0, 9.0))
    );
    let drag = calls.replace(0);
    assert!(drag < 10, "drag resolved {drag} rows");

    // Search from far down the list. A previous scroll must not hide the match.
    let (x, y, _, _) = full.search_rect;
    click(cx, ((x + 10.0) as f32, (y + 10.0) as f32));
    cx.simulate_input("Sample1018");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(32));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, app| view.read(app).state.scroll), 0.0);
    assert_eq!(
        cx.update(|_, app| view.read(app).state.search.clone()),
        "Sample1018"
    );
    let search = calls.replace(0);
    assert!(
        (1..10).contains(&search),
        "one match resolved {search} rows"
    );
    // A pending keystroke must not restore the query after an explicit clear.
    cx.simulate_input("x");
    cx.update(|_, app| view.update(app, |p, cx| p.set_search("", cx)));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(32));
    cx.run_until_parked();
    assert!(cx.update(|_, app| view.read(app).state.search.is_empty()));
    assert_eq!(calls.get(), 0, "clearing search should restore the catalog");
    use blockstitch_view::palette_panel::Trash;
    for trash in [Trash::Active, Trash::Armed, Trash::Off] {
        cx.update(|_, app| view.update(app, |p, cx| p.set_trash(trash, cx)));
        cx.run_until_parked();
    }
    assert_eq!(calls.get(), 0, "trash overlay rebuilt the catalog");
    eprintln!(
        "1024 entries, {} items, {baseline} resolver calls per full layout, 0 for 64 moves and 32 scrolls, {drag} for drag, {search} for query, 0 for clear",
        full.items.len()
    );

    // Height changes move the bottom of the viewport without reflowing rows.
    let top = full
        .hits
        .iter()
        .find(|h| matches!(h.target, Target::List))
        .unwrap()
        .y;
    for height in [180., 375., 220., 360.] {
        view.update(cx, |p, cx| {
            p.state.height = height;
            p.state.scroll = f64::MAX;
            cx.notify();
        });
        cx.run_until_parked();
        let (visible, scroll) = cx.update(|_, app| {
            let p = view.read(app);
            (p.visible_items(), p.state.scroll)
        });
        assert_eq!(scroll, full.list_height - (height - top));
        assert!(visible.len() < full.items.len() / 10);
        let clips = visible.iter().filter(|item| {
            matches!(item, blockstitch_view::scene::Item::Clip { y, h, .. }
                if *y == top && *h == height - top)
        });
        assert_eq!(clips.count(), 2);
    }
    view.update(cx, |p, cx| {
        p.state.scroll = 0.;
        cx.notify();
    });
    cx.run_until_parked();
    let resize = calls.replace(0);
    eprintln!("4 height changes made {resize} resolver calls");

    // The host can mutate a same-length prefab without changing the list of types.
    cx.update(|_, app| {
        view.update(app, |p, cx| {
            p.config
                .prefabs
                .insert("Sample0".into(), json!({"label":"new"}));
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(calls.get() >= baseline);
    seen.borrow_mut().clear();
    cx.simulate_mouse_move(at, None, none);
    cx.simulate_mouse_down(at, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert!(
        matches!(seen.borrow().first(), Some(PaletteEvent::DragStarted { spec, .. })
        if spec["instruction"]["label"] == "new")
    );

    // The flyout hides the filtered list for the duration of a drag.
    view.update(cx, |p, cx| {
        p.set_layout("flyout", cx);
        p.state.flyout_open = true;
        p.set_search("Sample", cx);
    });
    cx.run_until_parked();
    let filtered = cx.update(|_, app| view.read(app).panel());
    let first = filtered
        .hits
        .iter()
        .find(|h| matches!(h.target, Target::Entry { .. }))
        .unwrap();
    let from = point(px(first.x as f32 + 8.), px(first.y as f32 + 10.));
    calls.set(0);
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.run_until_parked();
    assert!(!cx.update(|_, app| view.read(app).flyout_shown()));
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
    assert!(cx.update(|_, app| view.read(app).flyout_shown()));
    let reopen = calls.get();
    eprintln!("filtered flyout drag made {reopen} resolver calls");
    assert_eq!((resize, reopen), (0, 0));
}

#[gpui::test]
fn scrolling_a_pressed_row_away_does_not_drag_it(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
    let dump = load();
    let (view, cx) = open(cx, &dump);
    let (x, y) = hit_centre(&view, cx, |t| matches!(t, Target::Entry { .. }));
    let at = point(px(x), px(y));
    let none = Modifiers::none();
    cx.simulate_mouse_move(at, None, none);
    cx.simulate_mouse_down(at, MouseButton::Left, none);
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(-12.))),
        modifiers: none,
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    assert!(cx.update(|_, app| view.read(app).state.scroll > 0.));
    cx.simulate_mouse_move(point(px(380.), px(400.)), MouseButton::Left, none);
    assert!(!cx.update(|_, app| view.read(app).state.dragging));
}

#[gpui::test]
fn entry_help_follows_the_visible_row_and_clears_on_press(cx: &mut TestAppContext) {
    let dump = load();
    let mut registry = Registry::default();
    for name in &dump.document.config.instruction_types {
        registry.help.insert(name.clone(), "Start here".into());
    }
    let (view, cx) = open_with_registry(cx, &dump, registry);
    let panel = cx.update(|_, cx| view.read(cx).panel());
    let hit = panel
        .hits
        .iter()
        .find(|h| matches!(h.target, Target::Entry { operator: None, .. }))
        .unwrap();
    let at = point(px((hit.x + 10.) as f32), px((hit.y + 12.) as f32));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(510));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(view.read(cx).shown_tooltip(), Some("Start here")));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(view.read(cx).shown_tooltip(), None));
}

#[gpui::test]
fn quick_add_search_enter_uses_the_visible_draft_and_ignores_no_match(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    use serde_json::json;
    let registry = Registry {
        quick_add: true,
        ..Default::default()
    };
    registry.conditions.replace(vec![(
        "Always".into(),
        json!({"kind":"Op","op":"True","args":[]}),
    )]);
    let config = Config {
        instruction_types: vec!["If".into()],
        prefabs: HashMap::from([("If".into(), json!({"body":[],"condition":{"kind":"Bool"}}))]),
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|window, cx| {
        StitchPalette::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            config,
            window,
            cx,
        )
    });
    cx.simulate_resize(size(px(400.), px(760.)));
    cx.run_until_parked();
    let activated = Rc::new(RefCell::new(vec![]));
    let panel = cx.update(|_, app| {
        let events = activated.clone();
        app.subscribe(&view, move |_, event: &PaletteEvent, _| {
            if let PaletteEvent::Activated(spec) = event {
                events.borrow_mut().push(spec.clone());
            }
        })
        .detach();
        view.read(app).panel()
    });
    let search = point(
        px((panel.search_rect.0 + 26.) as f32),
        px((panel.search_rect.1 + 14.) as f32),
    );
    cx.simulate_click(search, Modifiers::none());
    cx.simulate_input("zzmissing");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(activated.borrow().is_empty());
    cx.simulate_keystrokes(&crate::keys("ctrl-a"));
    cx.simulate_input("if");
    cx.run_until_parked();
    let mut hole = None;
    for hit in cx.update(|_, app| view.read(app).panel()).hits {
        if let Target::Entry { spec, node, .. } = hit.target
            && spec["instruction"]["type"] == "If"
        {
            node.walk(hit.x, hit.y, &mut |child, x, y| {
                if matches!(
                    child.kind,
                    Kind::Chip {
                        boolean: true,
                        draggable: false,
                        ..
                    }
                ) {
                    hole = Some(point(
                        px((x + child.w / 2.) as f32),
                        px((y + child.h / 2.) as f32),
                    ));
                }
            });
        }
    }
    cx.simulate_click(hole.expect("condition preview"), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.update(|_, app| view.read(app).open_menu().is_some()));
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    cx.simulate_click(search, Modifiers::none());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let activated = activated.borrow();
    assert_eq!(activated.len(), 1);
    assert_eq!(activated[0]["instruction"]["condition"]["op"], "True");
    assert_eq!(
        activated[0]["instruction"]["condition"]["saved"]["kind"],
        "Bool"
    );
    assert!(cx.update(|_, app| view.read(app).state.search.is_empty()));
}

#[gpui::test]
fn a_search_preset_keeps_its_edits_separate_from_the_regular_draft(cx: &mut TestAppContext) {
    use blockstitch_view::layout::Kind;
    use serde_json::json;
    let mut registry = Registry::default();
    registry
        .aliases
        .insert("If".into(), vec!["always".into(), "never".into()]);
    registry.conditions.replace(vec![(
        "Yes".into(),
        json!({"kind":"Op","op":"True","args":[]}),
    )]);
    let mut config = Config {
        instruction_types: vec!["If".into()],
        prefabs: HashMap::from([("If".into(), json!({"body":[],"condition":{"kind":"Bool"}}))]),
        ..Default::default()
    };
    config.search_presets.to_mut().insert(
        "always".into(),
        json!({"type":"If","condition":{"kind":"Op","op":"True","args":[]}}),
    );
    config.search_presets.to_mut().insert(
        "never".into(),
        json!({"type":"If","condition":{"kind":"Op","op":"False","args":[]}}),
    );
    let (view, cx) = cx.add_window_view(|window, cx| {
        StitchPalette::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            config,
            window,
            cx,
        )
    });
    cx.simulate_resize(size(px(400.), px(760.)));
    cx.run_until_parked();
    let show = |query: &str, cx: &mut VisualTestContext| {
        view.update(cx, |palette, cx| palette.set_search(query, cx));
        cx.run_until_parked();
        let panel = cx.update(|_, app| view.read(app).panel());
        for hit in panel.hits {
            if let Target::Entry { spec, node, .. } = hit.target
                && spec["instruction"]["type"] == "If"
            {
                let mut hole = None;
                node.walk(hit.x, hit.y, &mut |n, x, y| {
                    if matches!(
                        n.kind,
                        Kind::Chip {
                            boolean: true,
                            draggable: false,
                            ..
                        }
                    ) {
                        hole = Some(point(px((x + n.w / 2.) as f32), px((y + n.h / 2.) as f32)));
                    }
                });
                assert_eq!(spec["instruction"]["body"], json!([]));
                return (spec["instruction"]["condition"].clone(), hole);
            }
        }
        panic!("No If preview for {query}");
    };
    assert_eq!(show("  NEVER ", cx).0["op"], "False");
    let (_, hole) = show("if", cx);
    cx.simulate_click(hole.unwrap(), Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert_eq!(show("if", cx).0["op"], "True");
    assert_eq!(show("never", cx).0["op"], "False");
    assert_eq!(show("always", cx).0["op"], "True");
    assert_eq!(show("", cx).0["op"], "True");
}
