//! Holds block drags to the real canvas: `tests/parity/drag.sh` drags blocks
//! around a BlockCanvas (press, eight moves, release) and records the edit
//! each drop sent. Replaying the same pointer here must send the same edit.

use std::collections::HashMap;

use blockstitch_view::drag::{BlockDrag, Board, Edit, Press};
use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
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

/// Edits the drop sent, and how the painted frame before it differs.
fn replay(geo: &Geometry, g: &Gesture) -> (Vec<Edit>, Vec<String>) {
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
    let Some(picked) = board.pick(&cx, g.from.0, g.from.1) else {
        return (vec![], vec![]);
    };
    // QtTest sends whole pixels.
    let qt = |v: f64| (v + 0.5).floor();
    let press = Press {
        picked,
        x: qt(g.from.0),
        y: qt(g.from.1),
    };
    let mut drag: Option<BlockDrag> = None;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        let (x, y) = (
            qt(g.from.0 + (g.to.0 - g.from.0) * t),
            qt(g.from.1 + (g.to.1 - g.from.1) * t),
        );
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
        let icons = Icons::default();
        let painter = Painter {
            dark: false,
            registry: Some(&registry),
            measure: &measure,
            fonts: &geo.scene.fonts,
            icons: &icons,
        };
        let mut ours = vec![];
        painter.paint_frame(&d.frame(&cx, &board).unwrap(), &mut ours);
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
    }
    let (x, y) = (qt(g.to.0), qt(g.to.1));
    let inside = (0.0..=900.0).contains(&x) && (0.0..=560.0).contains(&y);
    (vec![d.end(x, y, inside)], diffs)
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
        let (ours, diffs) = replay(geo, g);
        if ours != g.edits {
            bad.push(format!(
                "{} {:?} -> {:?}\n  qml  {:?}\n  rust {:?}",
                g.doc, g.from, g.to, g.edits, ours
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

/// Every block, nested ones too, by id.
fn ids(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if let (Some(Value::String(id)), Some(Value::String(_))) = (o.get("id"), o.get("type"))
            {
                out.push(id.clone());
            }
            o.values().for_each(|v| ids(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| ids(v, out)),
        _ => {}
    }
}

#[test]
fn every_edit_applies_to_json_and_keeps_every_block() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Gesture> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/drag/trace.json")).unwrap())
            .unwrap();
    for g in &trace {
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
        let mut before = vec![];
        ids(&Value::Array(strands.clone()), &mut before);
        let edit = &g.edits[0];
        let applied = blockstitch_view::drag::apply(&cx, &mut strands, edit, || "new".into());
        assert_eq!(applied, !matches!(edit, Edit::Outside { .. }), "{edit:?}");
        let mut after = vec![];
        ids(&Value::Array(strands), &mut after);
        before.sort();
        after.sort();
        assert_eq!(before, after, "{edit:?}");
    }
}

/// Each fixture block picked up by id, listing where the keyboard can put
/// it: every snap a pointer drag made is listed, the tail's own spot is
/// listed, and dropping at any of them keeps every block.
#[test]
fn keyboard_targets_cover_pointer_snaps_and_keep_every_block() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Gesture> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/drag/trace.json")).unwrap())
            .unwrap();
    let mut names: Vec<&str> = trace.iter().map(|g| g.doc.as_str()).collect();
    names.sort();
    names.dedup();
    let mut checked = 0;
    for name in names {
        let geo: Geometry = serde_json::from_str(
            &std::fs::read_to_string(format!("{root}/geometry/{name}.json")).unwrap(),
        )
        .unwrap();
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
        let origin = (40.0, 40.0);
        let nodes: Vec<_> = strands
            .iter()
            .map(|s| {
                cx.strand(s.id, s.x + origin.0, s.y + origin.1, s.blocks)
                    .unwrap()
            })
            .collect();
        let board = Board {
            strands: &strands,
            nodes: &nodes,
            origin,
        };
        let mut every = vec![];
        ids(&Value::Array(doc.strands.clone()), &mut every);
        every.sort();
        for id in &every {
            let Some(picked) = board.picked(&cx, id) else {
                continue;
            };
            let press = Press {
                x: picked.x,
                y: picked.y,
                picked,
            };
            let Some(drag) = BlockDrag::begin(&cx, &board, &press).unwrap() else {
                continue;
            };
            let targets = drag.drop_targets();
            if !drag.whole && !drag.fixed {
                assert!(
                    targets
                        .iter()
                        .any(|t| t.target == drag.strand && t.path == drag.path),
                    "{name} {id}: its own spot"
                );
            }
            // A pointer drag of the same block snaps only where the keys can go.
            for g in trace.iter().filter(|g| g.doc == name) {
                let snapped = match &g.edits[..] {
                    [
                        Edit::TailMerged {
                            strand,
                            path,
                            target,
                            target_path,
                            ..
                        },
                    ] if *strand == drag.strand && *path == drag.path => {
                        Some((target, target_path))
                    }
                    [
                        Edit::StrandsMerged {
                            strand,
                            target,
                            path,
                            ..
                        },
                    ] if drag.whole && *strand == drag.strand => Some((target, path)),
                    _ => None,
                };
                if let Some((target, path)) = snapped {
                    assert!(
                        targets
                            .iter()
                            .any(|t| &t.target == target && &t.path == path),
                        "{name} {id}: {target} {path:?} not listed"
                    );
                }
            }
            for t in targets {
                let mut d = drag.clone();
                d.aim(Some(t.clone()), (t.x, t.y));
                let edit = d.finish();
                let mut json = doc.strands.clone();
                assert!(
                    blockstitch_view::drag::apply(&cx, &mut json, &edit, || "new".into()),
                    "{name} {id}: {edit:?}"
                );
                let mut after = vec![];
                ids(&Value::Array(json), &mut after);
                after.sort();
                assert_eq!(after, every, "{name} {id}: {edit:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 20, "{checked}");
}
