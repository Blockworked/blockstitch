//! Holds comment cards and floating values to the real canvas:
//! `tests/parity/comments.sh` paints them over the basic document in a few
//! states, and Rust must paint the same list, strands included.

use std::collections::HashMap;

use blockstitch_view::comments::{self, Comment, Floating};
use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::rows::{Operator, Registry, Row};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    state: Value,
    origin: (f64, f64),
    items: Vec<Value>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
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
            None => v.is_null() || v == &Value::Bool(false) || k == "body",
        }),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same(v, w))
        }
        _ => rust == qml,
    }
}

/// The numbers of a straight-line path.
fn line(svg: &str) -> Option<Vec<f64>> {
    let rest = svg.strip_prefix('M')?;
    let (a, b) = rest.split_once(" L")?;
    let n: Vec<f64> = a
        .split(' ')
        .chain(b.split(' '))
        .filter_map(|s| s.parse().ok())
        .collect();
    (n.len() == 4).then_some(n)
}

/// A connector as QML draws it, in its Shape's own frame, moved to the
/// scene's so it reads like Rust's.
fn absolute(q: &Value) -> Value {
    let mut q = q.clone();
    if q["kind"] == "path"
        && q.get("surface").is_none_or(Value::is_null)
        && let Some(n) = q["svg"].as_str().and_then(line)
    {
        let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
        q["svg"] = serde_json::json!([n[0] + x, n[1] + y, n[2] + x, n[3] + y]);
        q["x"] = 0.into();
        q["y"] = 0.into();
    }
    q
}

#[test]
fn comments_and_floating_values_paint_as_qml_painted() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let states: Vec<Shown> = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/comments/paint.json")).unwrap(),
    )
    .unwrap();
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/geometry/basic.json")).unwrap(),
    )
    .unwrap();
    let doc = &geo.document;
    let mut registry = Registry::default();
    registry.register_rows(doc.rows.clone());
    registry.register_operators(doc.operators.clone());
    let icons = Icons::default();
    let mut bad = vec![];
    for s in &states {
        let name = s.state["name"].as_str().unwrap_or("");
        let mut all = geo.measures.clone();
        all.extend(geo.scene.measures.iter().cloned());
        all.extend(s.measures.iter().cloned());
        let measure = Table::new(&all);
        let mut fonts = s.fonts.clone();
        fonts.extend(geo.scene.fonts.iter().copied());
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
        let painter = Painter {
            dark: s.state["mode"].as_str() != Some("light"),
            registry: Some(&registry),
            measure: &measure,
            fonts: &fonts,
            icons: &icons,
        };
        let o = s.origin;
        let nodes: Vec<_> = doc
            .strands
            .iter()
            .map(|st| {
                cx.strand(
                    st["id"].as_str().unwrap(),
                    st["x"].as_f64().unwrap() + o.0,
                    st["y"].as_f64().unwrap() + o.1,
                    st["instructions"].as_array().unwrap(),
                )
                .unwrap()
            })
            .collect();
        let list: Vec<Comment> =
            serde_json::from_value(s.state.get("comments").cloned().unwrap_or_default())
                .unwrap_or_default();
        let floating: Vec<Floating> =
            serde_json::from_value(s.state.get("floating").cloned().unwrap_or_default())
                .unwrap_or_default();
        let cards: Vec<_> = list
            .iter()
            .map(|c| (comments::card(&cx, &painter, c, o), c))
            .collect();
        let mut ours = comments::connectors(&painter, &cards, &nodes);
        for n in &nodes {
            painter.paint(n, 0.0, 0.0, &mut ours);
        }
        for (card, c) in &cards {
            comments::paint_card(&cx, &painter, card, c, &mut ours);
        }
        for f in &floating {
            let n = comments::floating(&cx, f, o).unwrap();
            painter.paint(&n, 0.0, 0.0, &mut ours);
        }
        let ours: Vec<Value> = ours
            .iter()
            .map(|i| {
                let mut v = absolute(&serde_json::to_value(i).unwrap());
                if v.get("surface").is_some_and(|s| !s.is_null()) {
                    v.as_object_mut().unwrap().remove("svg");
                }
                v
            })
            .collect();
        let theirs: Vec<Value> = s.items.iter().map(absolute).collect();
        let mut diffs = vec![];
        for (i, (r, q)) in ours.iter().zip(&theirs).enumerate() {
            if !same(r, q) && diffs.len() < 4 {
                diffs.push(format!("  #{i}\n    qml  {q}\n    rust {r}"));
            }
        }
        if ours.len() != theirs.len() {
            diffs.push(format!(
                "  QML painted {}, Rust {}",
                theirs.len(),
                ours.len()
            ));
        }
        if !diffs.is_empty() {
            bad.push(format!("{name}:\n{}", diffs.join("\n")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
