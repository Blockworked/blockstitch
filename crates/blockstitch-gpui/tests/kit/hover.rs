//! Hovering on GPUI's test platform: the pointer crosses the grid of
//! `tests/parity/hover.sh` over each document, dark and light, and after every
//! move the canvas must paint the silhouettes QML painted, outlined and
//! lifted the same.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::scene::Item;
use gpui::{Modifiers, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

/// A silhouette's box and outline color, plus its place in paint order when lit.
type Silhouette = (f64, f64, f64, f64, String, Option<usize>);

#[derive(Deserialize)]
struct Run {
    doc: String,
    mode: String,
    origin: (f64, f64),
    rest: Vec<(f64, f64, f64, f64, String)>,
    points: Vec<Point>,
}

#[derive(Deserialize)]
struct Point {
    at: (f64, f64),
    #[serde(default)]
    lit: Vec<(f64, f64, f64, f64, String, usize)>,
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

fn surfaces(items: &[Item]) -> Vec<(f64, f64, f64, f64, String)> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Path {
                x,
                y,
                stroke,
                surface: Some(s),
                ..
            } => Some((
                *x,
                *y,
                s.width,
                s.height,
                stroke.clone().unwrap_or_default(),
            )),
            _ => None,
        })
        // What shows, as the trace records it.
        .filter(|s| s.0 < 900.0 && s.1 < 560.0 && s.0 + s.2 > 0.0 && s.1 + s.3 > 0.0)
        .collect()
}

fn close(a: &(f64, f64, f64, f64, String), b: &(f64, f64, f64, f64, String)) -> bool {
    let near = |p: f64, q: f64| (p - q).abs() < 0.01;
    near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2) && near(a.3, b.3) && a.4 == b.4
}

/// The silhouettes not painted at rest, each with its place in paint order.
fn lit(
    now: &[(f64, f64, f64, f64, String)],
    rest: &[(f64, f64, f64, f64, String)],
) -> Vec<Silhouette> {
    now.iter()
        .enumerate()
        .filter(|(_, s)| !rest.iter().any(|r| close(s, r)))
        .map(|(i, s)| (s.0, s.1, s.2, s.3, s.4.clone(), Some(i)))
        .collect()
}

fn same(a: &[Silhouette], b: &[Silhouette]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            close(
                &(p.0, p.1, p.2, p.3, p.4.clone()),
                &(q.0, q.1, q.2, q.3, q.4.clone()),
            ) && p.5 == q.5
        })
}

#[gpui::test]
fn hovering_lights_what_qml_lit(cx: &mut TestAppContext) {
    let runs: Vec<Run> =
        serde_json::from_str(&std::fs::read_to_string(format!("{ROOT}/hover/trace.json")).unwrap())
            .unwrap();
    let mut bad = vec![];
    for run in &runs {
        let geo: Geometry = serde_json::from_str(
            &std::fs::read_to_string(format!("{ROOT}/geometry/{}.json", run.doc)).unwrap(),
        )
        .unwrap();
        let mut registry = Registry::default();
        registry.register_rows(geo.document.rows.clone());
        registry.register_operators(geo.document.operators.clone());
        let mut all = geo.measures.clone();
        all.extend(geo.scene.measures.iter().cloned());
        let doc = Document {
            strands: geo.document.strands.clone(),
            variables: geo.document.variables.clone(),
            lists: geo.document.lists.clone(),
            definitions: geo.document.definitions.clone(),
            ..Default::default()
        };
        let fonts = geo.scene.fonts.clone();
        let dark = run.mode == "dark";
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&all)), fonts));
            StitchCanvas::new(kit, Rc::new(registry), doc, (900.0, 560.0), run.origin, cx)
        });
        // As wide as the QML canvas, so the rest point is off it.
        cx.simulate_resize(size(px(900.0), px(560.0)));
        let none = Modifiers::none();
        cx.simulate_mouse_move(point(px(950.0), px(300.0)), None, none);
        cx.run_until_parked();
        let rest = cx.update(|_, app| surfaces(&view.read(app).items()));
        let rest_ok =
            rest.len() == run.rest.len() && rest.iter().zip(&run.rest).all(|(a, b)| close(a, b));
        if !rest_ok {
            bad.push(format!(
                "{} {} at rest\n  qml  {:?}\n  gpui {:?}",
                run.doc, run.mode, run.rest, rest
            ));
            continue;
        }
        for p in &run.points {
            cx.simulate_mouse_move(point(px(p.at.0 as f32), px(p.at.1 as f32)), None, none);
            let ours = cx.update(|_, app| lit(&surfaces(&view.read(app).items()), &rest));
            let theirs: Vec<Silhouette> = p
                .lit
                .iter()
                .map(|l| (l.0, l.1, l.2, l.3, l.4.clone(), Some(l.5)))
                .collect();
            if !same(&ours, &theirs) {
                bad.push(format!(
                    "{} {} {:?}\n  qml  {:?}\n  gpui {:?}",
                    run.doc, run.mode, p.at, theirs, ours
                ));
            }
        }
    }
    let shown: Vec<_> = bad.iter().take(25).cloned().collect();
    assert!(
        bad.is_empty(),
        "{} hover points differ:\n{}",
        bad.len(),
        shown.join("\n")
    );
}
