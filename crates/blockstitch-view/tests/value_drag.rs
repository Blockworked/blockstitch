//! Holds value drags to the real canvas: `tests/parity/value.sh` drags
//! reporters (and the blocks around them) about a BlockCanvas and records
//! what each drop sent. Replaying the same pointer here must send the same.

use std::collections::HashMap;

use blockstitch_view::drag::{BlockDrag, Board, Press};
use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::scene::Item;
use blockstitch_view::snap::StrandRef;
use blockstitch_view::value_drag::{self, ValueDrag, ValueFrame};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Gesture {
    doc: String,
    origin: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
    edits: Vec<Value>,
    /// What the canvas painted before the release, for some gestures.
    scene: Option<Vec<Value>>,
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
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(w) => same(v, w),
            None => v.is_null() || v == &Value::Bool(false),
        }),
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

/// QML's painted scene against ours, item for item.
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
        if !same(r, q) && diffs.len() < 6 {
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

/// What the drop sent, and how the painted frame before it differs.
fn replay(geo: &Geometry, g: &Gesture) -> (Vec<Value>, Vec<String>) {
    let doc = &geo.document;
    let mut registry = Registry::default();
    registry.register_rows(doc.rows.clone());
    registry.register_operators(doc.operators.clone());
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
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
    let icons = Icons::default();
    let painter = Painter {
        dark: false,
        registry: Some(&registry),
        measure: &measure,
        fonts: &geo.scene.fonts,
        icons: &icons,
    };
    // QtTest sends whole pixels.
    let qt = |v: f64| (v + 0.5).floor();
    let points: Vec<(f64, f64)> = (1..=STEPS)
        .map(|i| {
            let t = i as f64 / STEPS as f64;
            (
                qt(g.from.0 + (g.to.0 - g.from.0) * t),
                qt(g.from.1 + (g.to.1 - g.from.1) * t),
            )
        })
        .collect();
    let inside = |(x, y): (f64, f64)| (0.0..=900.0).contains(&x) && (0.0..=560.0).contains(&y);
    let (px, py) = (qt(g.from.0), qt(g.from.1));
    if let Some(source) = value_drag::pick(&cx, &board, px, py) {
        let slots_for = |d: &ValueDrag| {
            let laid = value_drag::lay_out(&cx, &board, &d.look()).unwrap();
            let b = Board {
                strands: &strands,
                nodes: &laid,
                origin: g.origin,
            };
            value_drag::slots(&cx, &b)
        };
        let mut drag: Option<ValueDrag> = None;
        for &p in &points {
            if drag.is_none() && (p.0 - px).hypot(p.1 - py) >= 5.0 {
                let mut d = ValueDrag::begin(&board, source.clone(), px, py);
                d.move_to(&slots_for(&d), px, py, true);
                drag = Some(d);
            }
            if let Some(d) = drag.as_mut() {
                let slots = slots_for(d);
                d.move_to(&slots, p.0, p.1, inside(p));
            }
        }
        let Some(d) = drag else {
            return (vec![], vec![]);
        };
        let mut diffs = vec![];
        if let Some(theirs) = &g.scene {
            let frame = ValueFrame {
                strands: value_drag::lay_out(&cx, &board, &d.look()).unwrap(),
                ghost: d.ghost_node(&cx).unwrap(),
            };
            let mut ours = vec![];
            painter.paint_value_frame(&frame, &mut ours);
            diffs = compare(theirs, &ours);
        }
        let to = (qt(g.to.0), qt(g.to.1));
        let slots = slots_for(&d);
        let edit = d.end(&slots, to.0, to.1, inside(to), g.origin);
        return (
            edit.iter()
                .map(|e| serde_json::to_value(e).unwrap())
                .collect(),
            diffs,
        );
    }
    let Some(picked) = board.pick(&cx, g.from.0, g.from.1) else {
        return (vec![], vec![]);
    };
    let press = Press {
        picked,
        x: px,
        y: py,
    };
    let mut drag: Option<BlockDrag> = None;
    for &(x, y) in &points {
        if drag.is_none() && press.past_threshold(x, y) {
            drag = BlockDrag::begin(&cx, &board, &press).unwrap();
        }
        if let Some(d) = drag.as_mut() {
            d.move_to(x, y);
        }
    }
    let Some(d) = drag else {
        return (vec![], vec![]);
    };
    let mut diffs = vec![];
    if let Some(theirs) = &g.scene {
        let mut ours = vec![];
        painter.paint_frame(&d.frame(&cx, &board).unwrap(), &mut ours);
        diffs = compare(theirs, &ours);
    }
    let to = (qt(g.to.0), qt(g.to.1));
    let edit = d.end(to.0, to.1, inside(to));
    (vec![serde_json::to_value(edit).unwrap()], diffs)
}

#[test]
fn every_value_drag_sends_what_qml_sent() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Gesture> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/value/trace.json")).unwrap())
            .unwrap();
    let mut docs: HashMap<String, Geometry> = HashMap::new();
    let mut bad = vec![];
    for g in &trace {
        let geo = docs.entry(g.doc.clone()).or_insert_with(|| {
            serde_json::from_str(
                &std::fs::read_to_string(format!("{root}/geometry/{}.json", g.doc)).unwrap(),
            )
            .unwrap()
        });
        let (ours, diffs) = replay(geo, g);
        let agree = ours.len() == g.edits.len()
            && ours
                .iter()
                .zip(&g.edits)
                .all(|(r, q)| same(r, q) && same(q, r));
        if !agree {
            bad.push(format!(
                "{} {:?} -> {:?}\n  qml  {}\n  rust {}",
                g.doc,
                g.from,
                g.to,
                Value::from(g.edits.clone()),
                Value::from(ours)
            ));
        }
        if !diffs.is_empty() {
            bad.push(format!(
                "{} {:?} -> {:?} paints differently:\n{}",
                g.doc,
                g.from,
                g.to,
                diffs.join("\n")
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} gestures differ:\n{}",
        bad.len(),
        trace.len(),
        bad.join("\n")
    );
}

#[test]
fn every_slot_move_applies_to_json() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Gesture> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/value/trace.json")).unwrap())
            .unwrap();
    let mut moved = 0;
    for g in &trace {
        let Some(Ok(edit)) = g
            .edits
            .first()
            .map(|e| serde_json::from_value::<value_drag::ValueEdit>(e.clone()))
        else {
            continue;
        };
        let geo: Geometry = serde_json::from_str(
            &std::fs::read_to_string(format!("{root}/geometry/{}.json", g.doc)).unwrap(),
        )
        .unwrap();
        let doc = &geo.document;
        let mut registry = Registry::default();
        registry.register_rows(doc.rows.clone());
        let measure = Table::new(&geo.measures);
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
        let mut strands = doc.strands.clone();
        let applied = value_drag::apply(&cx, &mut strands, &edit);
        let value_drag::ValueEdit::ValueMoveRequested { to: Some(_), .. } = &edit else {
            assert_eq!(
                applied,
                matches!(edit, value_drag::ValueEdit::ValueDragOutside { .. }),
                "{edit:?}"
            );
            continue;
        };
        assert!(applied, "{edit:?}");
        assert_ne!(strands, doc.strands, "{edit:?}");
        moved += 1;
    }
    assert!(moved > 50, "only {moved} slot moves");
}
