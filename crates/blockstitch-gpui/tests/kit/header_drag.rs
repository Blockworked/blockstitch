//! Header drags on GPUI's test platform: `tests/parity/header-drag.sh` taps,
//! wobbles and drags every visible branch piece of a custom block header's
//! call-site preview and every header parameter on a real BlockCanvas, at
//! two zooms; the canvas must send the same palette drag and Run branch
//! events, and `StitchEditor` must carry such a drag to a palette drop.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::editor::StitchEditor;
use blockstitch_gpui::palette::StitchPalette;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::palette::Config;
use blockstitch_view::palette_drag::PaletteEdit;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{AppContext, Modifiers, MouseButton, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

#[derive(Deserialize)]
struct Run {
    zoom: f64,
    origin: (f64, f64),
    gestures: Vec<Gesture>,
}

#[derive(Deserialize)]
struct Gesture {
    source: String,
    name: String,
    gesture: String,
    path: Vec<(f64, f64)>,
    sent: Vec<Value>,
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
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
    #[serde(default)]
    definitions: Vec<Value>,
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(p), Value::Number(q)) => {
            (p.as_f64().unwrap() - q.as_f64().unwrap()).abs() < 0.01
        }
        (Value::Array(p), Value::Array(q)) => {
            p.len() == q.len() && p.iter().zip(q).all(|(x, y)| same(x, y))
        }
        (Value::Object(p), Value::Object(q)) => {
            p.len() == q.len() && p.iter().all(|(k, v)| q.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// An event as the trace names the QML signal.
fn named(ev: &CanvasEvent) -> Value {
    match ev {
        CanvasEvent::PaletteDragStarted { spec, at, offset } => {
            json!(["paletteDragStarted", spec, at.0, at.1, offset.0, offset.1])
        }
        CanvasEvent::PaletteDragMoved(at) => json!(["paletteDragMoved", at.0, at.1]),
        CanvasEvent::PaletteDragEnded(at) => json!(["paletteDragEnded", at.0, at.1]),
        CanvasEvent::PaletteDragCanceled => json!(["paletteDragCanceled"]),
        CanvasEvent::RunBranchRequested { strand, path, name } => {
            json!(["runBranchRequested", strand, path, name])
        }
        other => json!(["other", format!("{other:?}")]),
    }
}

fn setup() -> (Geometry, Registry, Vec<Measured>) {
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/custom.json")).unwrap(),
    )
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(geo.document.rows.clone());
    registry.register_operators(geo.document.operators.clone());
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
    (geo, registry, all)
}

#[gpui::test]
fn header_pieces_drag_as_qml(cx: &mut TestAppContext) {
    let runs: Vec<Run> = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/header-drag/trace.json")).unwrap(),
    )
    .unwrap();
    let mut bad = vec![];
    for run in &runs {
        let (geo, registry, all) = setup();
        let doc = Document {
            strands: geo.document.strands.clone(),
            variables: geo.document.variables.clone(),
            definitions: geo.document.definitions.clone(),
            ..Default::default()
        };
        let fonts = geo.scene.fonts.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
            let mut c =
                StitchCanvas::new(kit, Rc::new(registry), doc, (900.0, 700.0), run.origin, cx);
            c.set_zoom(run.zoom);
            c.show_origin(run.origin);
            c
        });
        cx.simulate_resize(size(px(900.0), px(700.0)));
        let sent = Rc::new(RefCell::new(vec![]));
        let s = sent.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
                s.borrow_mut().push(named(ev))
            })
            .detach();
        });
        let none = Modifiers::none();
        let at = |p: (f64, f64)| point(px(p.0 as f32), px(p.1 as f32));
        for g in &run.gestures {
            sent.borrow_mut().clear();
            cx.simulate_mouse_move(at(g.path[0]), None, none);
            cx.simulate_mouse_down(at(g.path[0]), MouseButton::Left, none);
            for p in &g.path[1..] {
                cx.simulate_mouse_move(at(*p), Some(MouseButton::Left), none);
            }
            cx.simulate_mouse_up(at(*g.path.last().unwrap()), MouseButton::Left, none);
            cx.simulate_mouse_move(at((950.0, 650.0)), None, none);
            cx.run_until_parked();
            let got = Value::Array(sent.borrow().clone());
            let want = Value::Array(g.sent.clone());
            if !same(&got, &want) {
                bad.push(format!(
                    "zoom {} {} {} {}\n  qml  {want}\n  gpui {got}",
                    run.zoom, g.source, g.name, g.gesture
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

#[gpui::test]
fn a_branch_piece_dragged_out_drops_a_run_branch(cx: &mut TestAppContext) {
    let (geo, registry, all) = setup();
    let registry = Rc::new(registry);
    let doc = Document {
        strands: geo.document.strands.clone(),
        variables: geo.document.variables.clone(),
        definitions: geo.document.definitions.clone(),
        ..Default::default()
    };
    let fonts = geo.scene.fonts.clone();
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
        let palette = cx.new(|cx| {
            StitchPalette::new(kit.clone(), registry.clone(), Config::default(), window, cx)
        });
        let canvas = cx.new(|cx| {
            StitchCanvas::new(
                kit.clone(),
                registry.clone(),
                doc,
                (900.0, 700.0),
                (450.0, 350.0),
                cx,
            )
        });
        StitchEditor::new(kit, palette, canvas, cx)
    });
    cx.simulate_resize(size(px(1200.0), px(700.0)));
    cx.run_until_parked();
    let dropped = Rc::new(RefCell::new(vec![]));
    let d = dropped.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::Palette(e) = ev {
                d.borrow_mut().push(e.clone());
            }
        })
        .detach();
    });
    let canvas = cx.update(|_, cx| editor.read(cx).canvas.clone());
    // The canvas's top left in the window.
    let (ox, oy) = cx.update(|_, cx| {
        let (x, y) = canvas.read(cx).to_view(point(px(0.0), px(0.0)));
        (-x, -y)
    });
    // The "body" piece of h3's preview, as the trace found it at zoom 1.
    let at = |x: f64, y: f64| point(px((x + ox) as f32), px((y + oy) as f32));
    let none = Modifiers::none();
    // Losing the window cancels the canvas press and the editor's ghost.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_mouse_move(at(499.0, 19.0), None, none);
    cx.simulate_mouse_down(at(499.0, 19.0), MouseButton::Left, none);
    cx.simulate_mouse_move(at(699.0, 579.0), MouseButton::Left, none);
    assert!(
        !cx.update(|_, app| editor.read(app).ghost_items(app))
            .is_empty()
    );
    cx.deactivate_window();
    assert!(
        cx.update(|_, app| editor.read(app).ghost_items(app))
            .is_empty()
    );
    cx.update(|window, _| window.activate_window());
    cx.simulate_mouse_up(at(699.0, 579.0), MouseButton::Left, none);
    assert!(dropped.borrow().is_empty());

    cx.simulate_mouse_move(at(499.0, 19.0), None, none);
    cx.simulate_mouse_down(at(499.0, 19.0), MouseButton::Left, none);
    for i in 1..=8 {
        let t = f64::from(i) / 8.0;
        cx.simulate_mouse_move(
            at(499.0 + 200.0 * t, 19.0 + 560.0 * t),
            Some(MouseButton::Left),
            none,
        );
    }
    let ghost = cx.update(|_, cx| editor.read(cx).ghost_items(cx));
    assert!(!ghost.is_empty(), "no ghost mid-drag");
    cx.simulate_mouse_up(at(699.0, 579.0), MouseButton::Left, none);
    cx.run_until_parked();
    let dropped = dropped.borrow().clone();
    let [PaletteEdit::AddStrand { instruction, .. }] = dropped.as_slice() else {
        panic!("dropped {dropped:?}");
    };
    assert_eq!(instruction["type"], "RunBranch");
    assert_eq!(instruction["name"], "body");
}
