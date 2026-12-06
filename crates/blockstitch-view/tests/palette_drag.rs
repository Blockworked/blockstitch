//! Holds palette drags to the real controller: `tests/parity/palette-drag.sh`
//! drags palette entries onto a BlockCanvas through PaletteDragController and
//! records what each drop submitted. Replaying the same pointer here must
//! submit the same, and paint the same gap mid-drag.

use std::collections::HashMap;

use blockstitch_view::drag::Board;
use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::palette_drag::{self, PaletteDrag};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::scene::Item;
use blockstitch_view::snap::StrandRef;
use blockstitch_view::value_drag;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Trace {
    gestures: Vec<Gesture>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
struct Gesture {
    doc: String,
    entry: String,
    spec: Value,
    origin: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
    offset: (f64, f64),
    ghost: Ghost,
    edits: Vec<Value>,
    scene: Option<Vec<Value>>,
}

#[derive(Deserialize)]
struct Ghost {
    w: f64,
    h: f64,
}

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Document,
}

#[derive(Deserialize)]
struct SceneAt {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
struct Document {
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

const STEPS: usize = 8;

fn same(rust: &Value, qml: &Value) -> bool {
    match (rust, qml) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Object(a), Value::Object(b)) => {
            a.iter().all(|(k, v)| match b.get(k) {
                Some(w) => same(v, w),
                None => v.is_null() || v == &Value::Bool(false),
            }) && b.iter().all(|(k, v)| a.contains_key(k) || v.is_null())
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same(v, w))
        }
        _ => rust == qml,
    }
}

fn short(v: &Value) -> String {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for k in ["surface", "family"] {
            o.remove(k);
        }
    }
    v.to_string()
}

fn compare(theirs: &[Value], ours: &[Item]) -> Vec<String> {
    let ours: Vec<Value> = ours
        .iter()
        .map(|i| {
            let mut v = serde_json::to_value(i).unwrap();
            let o = v.as_object_mut().unwrap();
            if o.contains_key("surface") {
                o.remove("svg");
            }
            o.remove("body");
            v
        })
        .collect();
    let mut diffs = vec![];
    for (i, (r, q)) in ours.iter().zip(theirs).enumerate() {
        if !same_item(r, q) && diffs.len() < 6 {
            diffs.push(format!(
                "  #{i}\n    qml  {}\n    rust {}",
                short(q),
                short(r)
            ));
        }
    }
    if ours.len() != theirs.len() {
        diffs.push(format!(
            "  QML painted {} items, Rust {}",
            theirs.len(),
            ours.len()
        ));
    }
    diffs
}

/// Items compare one way: QML's extra fields don't count.
fn same_item(rust: &Value, qml: &Value) -> bool {
    match (rust, qml) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(w) => same_item(v, w),
            None => v.is_null() || v == &Value::Bool(false),
        }),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same_item(v, w))
        }
        _ => rust == qml,
    }
}

#[test]
fn every_palette_drag_submits_what_qml_submitted() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Trace = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/palette-drag/trace.json")).unwrap(),
    )
    .unwrap();
    let only = std::env::var("PALETTE_DRAG_ENTRY").ok();
    let mut bad = vec![];
    let mut geos: HashMap<String, Geometry> = HashMap::new();
    for g in &trace.gestures {
        if only.as_deref().is_some_and(|o| !g.entry.contains(o)) {
            continue;
        }
        let geo = geos.entry(g.doc.clone()).or_insert_with(|| {
            serde_json::from_str(
                &std::fs::read_to_string(format!("{root}/geometry/{}.json", g.doc)).unwrap(),
            )
            .unwrap()
        });
        let doc = &geo.document;
        let mut registry = Registry::default();
        registry.register_rows(doc.rows.clone());
        registry.register_operators(doc.operators.clone());
        let mut all = geo.measures.clone();
        all.extend(geo.scene.measures.iter().cloned());
        all.extend(trace.measures.iter().cloned());
        let measure = Table::new(&all);
        let cx = Context {
            registry: &registry,
            measure: &measure,
            variables: &doc.variables,
            lists: &doc.lists,
            dicts: &[],
            definitions: &doc.definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        };
        let strands: Vec<StrandRef> = doc
            .strands
            .iter()
            .map(|s| StrandRef {
                id: s["id"].as_str().unwrap(),
                x: s["x"].as_f64().unwrap(),
                y: s["y"].as_f64().unwrap(),
                blocks: s["instructions"].as_array().unwrap(),
            })
            .collect();
        let nodes: Vec<_> = strands
            .iter()
            .map(|s| {
                cx.strand(s.id, s.x + g.origin.0, s.y + g.origin.1, s.blocks)
                    .unwrap()
            })
            .collect();
        let board = Board {
            strands: &strands,
            nodes: &nodes,
            origin: g.origin,
        };
        let slots = value_drag::slots(&cx, &board);
        let what = format!("{} {} {:?}", g.doc, g.entry, g.to);
        let Some(mut d) = PaletteDrag::begin(&cx, &board, &g.spec, g.offset, "new").unwrap() else {
            bad.push(format!("{what}: no drag"));
            continue;
        };
        if (d.ghost.w - g.ghost.w).abs() > 1e-6 || (d.ghost.h - g.ghost.h).abs() > 1e-6 {
            bad.push(format!(
                "{what}: ghost {}x{}, QML {}x{}",
                d.ghost.w, d.ghost.h, g.ghost.w, g.ghost.h
            ));
        }
        let inside = |(x, y): (f64, f64)| (0.0..=900.0).contains(&x) && (0.0..=560.0).contains(&y);
        // `begin` moves to its own point first.
        d.move_to(&slots, g.from.0, g.from.1, inside(g.from));
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let p = (
                g.from.0 + (g.to.0 - g.from.0) * t,
                g.from.1 + (g.to.1 - g.from.1) * t,
            );
            d.move_to(&slots, p.0, p.1, inside(p));
        }
        if let Some(theirs) = &g.scene
            && let Some(frame) = d.frame(&cx, &board)
        {
            let icons = Icons::default();
            let painter = Painter {
                dark: false,
                registry: Some(&registry),
                measure: &measure,
                fonts: &geo.scene.fonts,
                icons: &icons,
            };
            let mut ours = vec![];
            painter.paint_frame(&frame.unwrap(), &mut ours);
            let diffs = compare(theirs, &ours);
            if !diffs.is_empty() {
                bad.push(format!("{what} mid-drag:\n{}", diffs.join("\n")));
            }
        }
        let edit = d.end(g.to.0, g.to.1, inside(g.to), &doc.variables);
        // A JSON host can apply every drop but a floating value.
        if let Some(e) = &edit {
            let (mut strands, mut vars) = (doc.strands.clone(), doc.variables.clone());
            let applied = palette_drag::apply(&cx, &mut strands, &mut vars, e, || "s".into());
            if applied == matches!(e, palette_drag::PaletteEdit::CreateFloatingValue { .. }) {
                bad.push(format!("{what}: applying {e:?} gave {applied}"));
            }
        }
        let ours: Vec<Value> = edit
            .iter()
            .map(|e| serde_json::to_value(e).unwrap())
            .collect();
        let same_edits =
            ours.len() == g.edits.len() && ours.iter().zip(&g.edits).all(|(a, b)| same(a, b));
        if !same_edits {
            bad.push(format!(
                "{what}\n  qml  {}\n  rust {}",
                serde_json::to_string(&g.edits).unwrap(),
                serde_json::to_string(&ours).unwrap()
            ));
        }
    }
    let n = bad.len();
    bad.truncate(if std::env::var("PALETTE_DRAG_ALL").is_ok() {
        usize::MAX
    } else {
        12
    });
    assert!(n == 0, "{n} gestures differ:\n{}", bad.join("\n"));
}
