//! A palette entry dragged onto the canvas through real pointer events: the
//! ghost follows the pointer, and the drop reaches the host as the edit the
//! canvas's own drop rules give.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::editor::StitchEditor;
use blockstitch_gpui::palette::{PaletteEvent, StitchPalette};
use blockstitch_view::layout::{Kind, Node};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::palette::Config;
use blockstitch_view::palette_drag::PaletteEdit;
use blockstitch_view::palette_panel::Target;
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::value_drag::Location;
use gpui::{AppContext, Modifiers, MouseButton, MouseDownEvent, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

#[gpui::test]
fn key_fields_replay_qt_capture_without_starting_a_drag(cx: &mut TestAppContext) {
    #[derive(Deserialize)]
    struct Gesture {
        r#move: (f32, f32),
        canvas: Vec<Location>,
        palette: usize,
    }
    #[derive(Deserialize)]
    struct Trace {
        row: Row,
        instruction: Value,
        gestures: Vec<Gesture>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../tests/parity/fixtures/fields/key.json"
    ))
    .unwrap();
    let kind = trace.instruction["type"].as_str().unwrap().to_owned();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(kind.clone(), trace.row)]));
    let registry = Rc::new(registry);
    let config = Config {
        instruction_types: vec![kind.clone()],
        prefabs: HashMap::from([(kind.clone(), trace.instruction.clone())]),
        ..Default::default()
    };
    let doc = Document {
        strands: vec![serde_json::json!({
            "id": "strand", "x": 140, "y": 140, "instructions": [trace.instruction]
        })],
        ..Default::default()
    };
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let palette =
            cx.new(|cx| StitchPalette::new(kit.clone(), registry.clone(), config, window, cx));
        let canvas = cx.new(|cx| {
            StitchCanvas::new(kit.clone(), registry, doc, (600.0, 560.0), (0.0, 0.0), cx)
        });
        StitchEditor::new(kit, palette, canvas, cx)
    });
    cx.simulate_resize(size(px(1000.0), px(560.0)));
    cx.run_until_parked();
    let canvas_events = Rc::new(RefCell::new(vec![]));
    let palette_events = Rc::new(RefCell::new(vec![]));
    let (canvas_key, palette_key) = cx.update(|_, cx| {
        let editor = editor.read(cx);
        let canvas = editor.canvas.clone();
        let palette = editor.palette.clone();
        let canvas_log = canvas_events.clone();
        cx.subscribe(&canvas, move |_, ev: &CanvasEvent, _| {
            canvas_log.borrow_mut().push(ev.clone());
        })
        .detach();
        let palette_log = palette_events.clone();
        cx.subscribe(&palette, move |_, ev: &PaletteEvent, _| {
            palette_log.borrow_mut().push(ev.clone());
        })
        .detach();

        let key_at = |block: &Node, (x, y)| {
            let mut key = None;
            block.walk(x, y, &mut |node, x, y| {
                if matches!(node.kind, Kind::Keycap) {
                    key = Some(point(
                        px((x + node.w / 2.0) as f32),
                        px((y + node.h / 2.0) as f32),
                    ));
                }
            });
            key.unwrap_or_else(|| panic!("key field in {block:?}"))
        };
        let canvas = canvas.read(cx);
        let (ox, oy) = canvas.to_view(point(px(0.0), px(0.0)));
        let block = canvas
            .layout()
            .block(&canvas.document().strands[0]["instructions"][0])
            .unwrap();
        let canvas_key = key_at(&block, (140.0 - ox, 140.0 - oy));
        let panel = palette.read(cx).panel();
        let palette_key = panel
            .hits
            .iter()
            .find_map(|hit| {
                let Target::Entry { spec, node } = &hit.target else {
                    return None;
                };
                (spec["instruction"]["type"] == kind).then(|| key_at(node, (hit.x, hit.y)))
            })
            .expect("palette key block");
        (canvas_key, palette_key)
    });

    for gesture in trace.gestures {
        let delta = point(px(gesture.r#move.0), px(gesture.r#move.1));
        let none = Modifiers::none();
        for from in [canvas_key, palette_key] {
            cx.simulate_mouse_move(from, None, none);
            cx.simulate_mouse_down(from, MouseButton::Left, none);
            cx.simulate_mouse_move(from + delta, Some(MouseButton::Left), none);
            cx.simulate_mouse_up(from + delta, MouseButton::Left, none);
            cx.run_until_parked();
        }
        let expected: Vec<_> = gesture
            .canvas
            .into_iter()
            .map(CanvasEvent::KeyCaptureRequested)
            .collect();
        assert_eq!(
            *canvas_events.borrow(),
            expected,
            "move {:?}",
            gesture.r#move
        );
        canvas_events.borrow_mut().clear();
        let palette_events = std::mem::take(&mut *palette_events.borrow_mut());
        assert_eq!(palette_events.len(), gesture.palette, "{palette_events:?}");
        assert!(
            palette_events
                .iter()
                .all(|event| matches!(event, PaletteEvent::KeyCaptureRequested))
        );
    }
}

#[derive(Deserialize)]
struct PaletteDump {
    states: Vec<Shown>,
    document: PaletteDoc,
}
#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}
#[derive(Deserialize)]
struct PaletteDoc {
    config: Config,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
}
#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    document: Doc,
}
#[derive(Deserialize)]
struct Doc {
    strands: Vec<Value>,
    variables: Vec<String>,
}

#[gpui::test]
fn an_entry_dragged_onto_the_canvas_drops_there(cx: &mut TestAppContext) {
    let dump: PaletteDump = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/palette-paint/blockstitch.json")).unwrap(),
    )
    .unwrap();
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/basic.json")).unwrap(),
    )
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(dump.document.rows.clone());
    registry.register_operators(dump.document.operators.clone());
    let registry = Rc::new(registry);
    let mut all: Vec<Measured> = dump
        .states
        .iter()
        .flat_map(|s| s.measures.clone())
        .collect();
    all.extend(geo.measures.clone());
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
    let doc = Document {
        strands: geo.document.strands.clone(),
        variables: geo.document.variables.clone(),
        ..Default::default()
    };
    // Document (0, 0) far off, so the drop lands on empty canvas.
    let origin = (-3000.0, -3000.0);
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
        let palette =
            cx.new(|cx| StitchPalette::new(kit.clone(), registry.clone(), config, window, cx));
        let canvas = cx.new(|cx| {
            StitchCanvas::new(
                kit.clone(),
                registry.clone(),
                doc,
                (600.0, 700.0),
                origin,
                cx,
            )
        });
        StitchEditor::new(kit, palette, canvas, cx)
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    cx.run_until_parked();
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::Palette(e) = ev {
                s.borrow_mut().push(e.clone());
            }
        })
        .detach();
    });
    let (palette, canvas) = cx.update(|_, cx| {
        let e = editor.read(cx);
        (e.palette.clone(), e.canvas.clone())
    });
    // The first block entry.
    let panel = cx.update(|_, cx| palette.read(cx).panel());
    let hit = panel
        .hits
        .iter()
        .find(|h| matches!(&h.target, Target::Entry { spec, .. } if spec["kind"] != "value"))
        .expect("a block entry")
        .clone();
    let Target::Entry { spec, .. } = &hit.target else {
        unreachable!()
    };
    let from = point(px((hit.x + 10.0) as f32), px((hit.y + 10.0) as f32));
    let none = Modifiers::none();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    let to = point(px(700.0), px(400.0));
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        cx.simulate_mouse_move(from + (to - from) * t, MouseButton::Left, none);
    }
    cx.run_until_parked();
    // The ghost follows the pointer, held where it was picked up.
    let ghost = cx.update(|_, cx| editor.read(cx).ghost_items(cx));
    assert!(!ghost.is_empty(), "no ghost mid-drag");
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
    let (vx, vy) = cx.update(|_, cx| canvas.read(cx).to_view(to));
    let dropped = seen.borrow().clone();
    let [
        PaletteEdit::AddStrand {
            x, y, instruction, ..
        },
    ] = dropped.as_slice()
    else {
        panic!("dropped {dropped:?}");
    };
    assert_eq!(instruction["type"], spec["instruction"]["type"]);
    assert_eq!(
        (*x, *y),
        (
            (vx - origin.0 - 10.0).round(),
            (vy - origin.1 - 10.0).round()
        )
    );
    assert!(
        cx.update(|_, cx| editor.read(cx).ghost_items(cx))
            .is_empty()
    );

    cx.simulate_event(MouseDownEvent {
        position: from,
        modifiers: none,
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(from, MouseButton::Left, none);
    cx.run_until_parked();
    let events = seen.borrow();
    let Some(PaletteEdit::AddStrand {
        x,
        y,
        instruction: activated,
        ..
    }) = events.get(1)
    else {
        panic!("activation edit missing: {events:?}");
    };
    assert_eq!((*x, *y), (80.0 - origin.0, 80.0 - origin.1));
    assert_eq!(activated["type"], instruction["type"]);
    assert_ne!(activated["id"], instruction["id"]);
}
