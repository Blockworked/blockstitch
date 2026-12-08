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
    let mut registry = Registry::default();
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
        "../../../tests/parity/fixtures/fields/palette.json"
    ))
    .unwrap();
    let row = serde_json::from_str::<Value>(include_str!(
        "../../../tests/parity/fixtures/fields/trace.json"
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
    cx.simulate_click(add.unwrap(), none);
    frame(cx);
    cx.simulate_keystrokes("down enter");
    frame(cx);
    let hit = entry(cx);
    let Target::Entry { spec, node } = &hit.target else {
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
