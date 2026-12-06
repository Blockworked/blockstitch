//! Holds the Rust painter to the real QML: `tests/parity/geometry.sh` also
//! records what the strands paint (dump.js `strandScene`), and the painter
//! must give the same list, item by item, from the Rust layout.

use std::collections::HashMap;

use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::rows::{Operator, Registry, Row};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Dump {
    mode: String,
    strands: Vec<StrandAt>,
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Document,
}

#[derive(Deserialize)]
struct StrandAt {
    id: String,
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
struct SceneAt {
    items: Vec<Value>,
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

/// Every field the Rust item has must match; QML's extras are ignored.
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
        for k in ["svg", "body", "surface", "family"] {
            if let Some(s) = o.get_mut(k) {
                let t = s.to_string();
                *s = Value::String(t.chars().take(40).collect());
            }
        }
    }
    v.to_string()
}

#[test]
fn every_document_paints_like_qml() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/geometry"
    );
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    let mut report = vec![];
    for p in &paths {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let dump: Dump = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let mut registry = Registry::default();
        registry.register_rows(dump.document.rows.clone());
        registry.register_operators(dump.document.operators.clone());
        let mut all = dump.measures.clone();
        all.extend(dump.scene.measures.iter().cloned());
        let measure = Table::new(&all);
        let cx = Context {
            registry: &registry,
            measure: &measure,
            variables: &dump.document.variables,
            lists: &dump.document.lists,
            dicts: &[],
            definitions: &dump.document.definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        };
        let icons = Icons::default();
        let painter = Painter {
            dark: dump.mode == "dark",
            registry: Some(&registry),
            measure: &measure,
            fonts: &dump.scene.fonts,
            icons: &icons,
        };
        let mut ours = vec![];
        for s in &dump.document.strands {
            let id = s["id"].as_str().unwrap();
            let at = dump.strands.iter().find(|d| d.id == id).unwrap();
            let node = cx
                .strand(id, at.x, at.y, s["instructions"].as_array().unwrap())
                .unwrap();
            painter.paint(&node, 0.0, 0.0, &mut ours);
        }
        let ours: Vec<Value> = ours
            .iter()
            .map(|i| serde_json::to_value(i).unwrap())
            .collect();
        let theirs = &dump.scene.items;
        let mut bad = 0;
        for (i, (r, q)) in ours.iter().zip(theirs).enumerate() {
            if !same(r, q) {
                bad += 1;
                if bad <= 6 {
                    report.push(format!(
                        "{name} #{i}\n  qml  {}\n  rust {}",
                        short(q),
                        short(r)
                    ));
                }
            }
        }
        if ours.len() != theirs.len() || bad > 0 {
            report.push(format!(
                "{name}: {bad} items differ; QML has {}, Rust {}",
                theirs.len(),
                ours.len()
            ));
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
