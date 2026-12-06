//! Holds typing into value fields to the real canvas: `tests/parity/edit.sh`
//! clicks each one-line field of a BlockCanvas, selects all, types, and
//! commits. The same here must paint the same while typing and send the same
//! valueEdited.

use std::collections::HashMap;

use blockstitch_view::drag::{Board, Editing, Look};
use blockstitch_view::edit::{Key, LineEdit};
use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::scene::Item;
use blockstitch_view::snap::StrandRef;
use blockstitch_view::value_drag;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Typing {
    doc: String,
    origin: (f64, f64),
    at: (f64, f64),
    typed: String,
    edits: Vec<Value>,
    scene: Vec<Value>,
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
        if let Some(w) = o.get("surface").and_then(|s| s.get("width")).cloned() {
            o.insert("surfaceWidth".into(), w);
        }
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

#[test]
fn typing_into_every_field_matches_qml() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Typing> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/edit/trace.json")).unwrap())
            .unwrap();
    let mut docs: HashMap<String, Geometry> = HashMap::new();
    let mut bad = vec![];
    for t in &trace {
        let geo = docs.entry(t.doc.clone()).or_insert_with(|| {
            serde_json::from_str(
                &std::fs::read_to_string(format!("{root}/geometry/{}.json", t.doc)).unwrap(),
            )
            .unwrap()
        });
        let doc = &geo.document;
        let mut registry = Registry::default();
        registry.register_rows(doc.rows.clone());
        registry.register_operators(doc.operators.clone());
        let mut all = geo.measures.clone();
        all.extend(geo.scene.measures.iter().cloned());
        // What QML measured the typed text at, from what it painted.
        all.extend(
            t.scene
                .iter()
                .filter(|i| i["input"] == true)
                .map(|i| Measured {
                    kind: "input".into(),
                    text: i["text"].as_str().unwrap().into(),
                    size: i["size"].as_f64().unwrap(),
                    weight: i["weight"].as_u64().unwrap() as u16,
                    w: i["contentWidth"].as_f64().unwrap(),
                    h: 0.0,
                    breaks: vec![],
                }),
        );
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
                cx.strand(s.id, s.x + t.origin.0, s.y + t.origin.1, s.blocks)
                    .unwrap()
            })
            .collect();
        let board = Board {
            strands: &strands,
            nodes: &nodes,
            origin: t.origin,
        };
        let qt = |v: f64| (v + 0.5).floor();
        let Some(leaf) = value_drag::pick_leaf(&cx, &board, qt(t.at.0), qt(t.at.1)) else {
            bad.push(format!("{} {:?}: no field", t.doc, t.at));
            continue;
        };
        let mut edit = LineEdit::new(&leaf.text);
        edit.key(Key::SelectAll, false);
        if t.typed.is_empty() {
            edit.key(Key::Backspace, false);
        } else {
            for ch in t.typed.chars() {
                edit.insert(&ch.to_string());
            }
        }
        let look = Look {
            editing: Some(Editing {
                at: leaf.at.clone(),
                text: edit.text(),
            }),
            ..Default::default()
        };
        let laid = value_drag::lay_out(&cx, &board, &look).unwrap();
        let icons = Icons::default();
        let painter = Painter {
            dark: false,
            registry: Some(&registry),
            measure: &measure,
            fonts: &geo.scene.fonts,
            icons: &icons,
        };
        let mut ours: Vec<Item> = vec![];
        for n in &laid {
            painter.paint(n, 0.0, 0.0, &mut ours);
        }
        let diffs = compare(&t.scene, &ours);
        if !diffs.is_empty() {
            bad.push(format!(
                "{} {:?} {:?} paints differently:\n{}",
                t.doc,
                t.at,
                t.typed,
                diffs.join("\n")
            ));
        }
        let sent: Vec<Value> = leaf
            .commit(&edit.text())
            .iter()
            .map(|e| serde_json::to_value(e).unwrap())
            .collect();
        let agree = sent.len() == t.edits.len()
            && sent
                .iter()
                .zip(&t.edits)
                .all(|(r, q)| same(r, q) && same(q, r));
        if !agree {
            bad.push(format!(
                "{} {:?} {:?}\n  qml  {}\n  rust {}",
                t.doc,
                t.at,
                t.typed,
                Value::from(t.edits.clone()),
                Value::from(sent)
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} differ:\n{}",
        bad.len(),
        trace.len(),
        bad.join("\n")
    );
}
