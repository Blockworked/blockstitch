//! Button pieces on GPUI's test platform: `tests/parity/buttons.sh` clicks
//! and drags every action button (one without a custom screen) on a real
//! BlockCanvas at two zooms; the canvas must send the same
//! `pieceActionRequested`, and none once a drag pans the canvas. How far
//! Qt's Flickable pans depends on event timing, so each gesture starts
//! where Qt's view was instead.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};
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
    name: String,
    gesture: String,
    path: Vec<(f64, f64)>,
    sent: Vec<Value>,
    /// Qt's view after the gesture: where the document origin shows.
    origin: (f64, f64),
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
}

/// An event as the trace names the QML signal.
fn named(ev: &CanvasEvent) -> Value {
    match ev {
        CanvasEvent::PieceActionRequested { action, at } => {
            json!([
                "pieceActionRequested",
                action,
                at.strand,
                at.path,
                at.instruction
            ])
        }
        other => json!(["other", format!("{other:?}")]),
    }
}

#[gpui::test]
fn button_pieces_click_as_qml(cx: &mut TestAppContext) {
    let runs: Vec<Run> = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/buttons/trace.json")).unwrap(),
    )
    .unwrap();
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/pieces.json")).unwrap(),
    )
    .unwrap();
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
    let mut bad = vec![];
    for run in &runs {
        let mut registry = Registry::default();
        registry.register_rows(geo.document.rows.clone());
        registry.register_operators(geo.document.operators.clone());
        let doc = Document {
            strands: geo.document.strands.clone(),
            variables: geo.document.variables.clone(),
            ..Default::default()
        };
        let fonts = geo.scene.fonts.clone();
        let all = all.clone();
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
        let mut start = run.origin;
        for g in &run.gestures {
            cx.update(|_, cx| view.update(cx, |c, _| c.show_origin(start)));
            start = g.origin;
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
            if got != want {
                bad.push(format!(
                    "zoom {} {} {}\n  qml  {want}\n  gpui {got}",
                    run.zoom, g.name, g.gesture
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
