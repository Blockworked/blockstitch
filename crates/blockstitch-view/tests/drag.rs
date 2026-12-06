//! Holds block drags to the real canvas: `tests/parity/drag.sh` drags blocks
//! around a BlockCanvas (press, eight moves, release) and records the edit
//! each drop sent. Replaying the same pointer here must send the same edit.

use std::collections::HashMap;

use blockstitch_view::drag::{BlockDrag, Board, Edit, Press};
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::snap::StrandRef;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Gesture {
    doc: String,
    origin: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    document: Document,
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

fn replay(geo: &Geometry, g: &Gesture) -> Vec<Edit> {
    let doc = &geo.document;
    let mut registry = Registry::default();
    registry.register_rows(doc.rows.clone());
    registry.register_operators(doc.operators.clone());
    let measure = Table::new(&geo.measures);
    let cx = Context {
        registry: &registry,
        measure: &measure,
        variables: &doc.variables,
        lists: &doc.lists,
        dicts: &[],
        definitions: &doc.definitions,
        origin: Default::default(),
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
    let Some(picked) = board.pick(&cx, g.from.0, g.from.1) else {
        return vec![];
    };
    let press = Press {
        picked,
        x: g.from.0,
        y: g.from.1,
    };
    let mut drag: Option<BlockDrag> = None;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        let (x, y) = (
            g.from.0 + (g.to.0 - g.from.0) * t,
            g.from.1 + (g.to.1 - g.from.1) * t,
        );
        if drag.is_none() && press.past_threshold(x, y) {
            drag = BlockDrag::begin(&cx, &board, &press).unwrap();
        }
        if let Some(d) = drag.as_mut() {
            d.move_to(x, y);
        }
    }
    let Some(d) = drag else { return vec![] };
    let (x, y) = g.to;
    let inside = (0.0..=900.0).contains(&x) && (0.0..=560.0).contains(&y);
    vec![d.end(x, y, inside)]
}

#[test]
fn every_drag_sends_what_qml_sent() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Gesture> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/drag/trace.json")).unwrap())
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
        let ours = replay(geo, g);
        if ours != g.edits {
            bad.push(format!(
                "{} {:?} -> {:?}\n  qml  {:?}\n  rust {:?}",
                g.doc, g.from, g.to, g.edits, ours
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
