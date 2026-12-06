//! Holds list and dict editor cards to the real canvas:
//! `tests/parity/collections.sh` opens them in a few states, and Rust must
//! paint the same list.

use blockstitch_view::collections::{Card, DictData, ListData, Look};
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    state: Value,
    items: Vec<Value>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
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

#[test]
fn collection_cards_paint_as_qml_painted() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let states: Vec<Shown> = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/collections/paint.json")).unwrap(),
    )
    .unwrap();
    let icons = Icons::default();
    let mut bad = vec![];
    for s in &states {
        let name = s.state["name"].as_str().unwrap_or("");
        let measure = Table::new(&s.measures);
        let painter = Painter {
            dark: s.state["mode"].as_str() != Some("light"),
            registry: None,
            measure: &measure,
            fonts: &s.fonts,
            icons: &icons,
        };
        let lists: Vec<ListData> =
            serde_json::from_value(s.state.get("lists").cloned().unwrap_or_default())
                .unwrap_or_default();
        let dicts: Vec<DictData> =
            serde_json::from_value(s.state.get("dicts").cloned().unwrap_or_default())
                .unwrap_or_default();
        let overlay = (900.0, 560.0);
        let mut ours = vec![];
        let cards = lists
            .iter()
            .filter(|l| l.editor_visible)
            .map(|l| Card::list(l, overlay, 0.0))
            .chain(
                dicts
                    .iter()
                    .filter(|d| d.editor_visible)
                    .map(|d| Card::dict(d, overlay, 0.0)),
            );
        for c in cards {
            c.paint(&painter, Look::default(), &mut ours);
        }
        let ours: Vec<Value> = ours
            .iter()
            .map(|i| serde_json::to_value(i).unwrap())
            .collect();
        let mut diffs = vec![];
        for (i, (r, q)) in ours.iter().zip(&s.items).enumerate() {
            if !same(r, q) && diffs.len() < 4 {
                diffs.push(format!("  #{i}\n    qml  {q}\n    rust {r}"));
            }
        }
        if ours.len() != s.items.len() {
            diffs.push(format!(
                "  QML painted {}, Rust {}",
                s.items.len(),
                ours.len()
            ));
        }
        if !diffs.is_empty() {
            bad.push(format!("{name}:\n{}", diffs.join("\n")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
