//! Holds the property form's paint to the real `PropertyForm`:
//! `tests/parity/property-paint.sh` records what it paints in each state of
//! its schema, and Rust must give the same list.

use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::property_form::{FormLook, Input, PropertyForm, What};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    state: Value,
    items: Vec<Value>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
    #[serde(rename = "implicitHeight")]
    implicit_height: f64,
}

fn same(rust: &Value, qml: &Value) -> bool {
    match (rust, qml) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(w) => same(v, w),
            None => {
                v.is_null() || v == &Value::Bool(false) || k == "svg" || k == "body" || k == "items"
            }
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
        for k in [
            "body",
            "surface",
            "family",
            "items",
            "italic",
            "elide",
            "lineHeight",
            "contentHeight",
        ] {
            o.remove(k);
        }
    }
    v.to_string()
}

fn fixture(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/");
    std::fs::read_to_string(format!("{dir}{name}")).unwrap()
}

#[test]
fn every_state_paints_like_qml() {
    let shown: Vec<Shown> =
        serde_json::from_str(&fixture("fixtures/property-paint/paint.json")).unwrap();
    let all_fields: Value = serde_json::from_str(&fixture("property-paint/fields.json")).unwrap();
    let all: Vec<Measured> = shown.iter().flat_map(|s| s.measures.clone()).collect();
    let measure = Table::new(&all);
    let icons = Icons::default();
    let only: Option<usize> = std::env::var("PROPERTY_STATE")
        .ok()
        .and_then(|s| s.parse().ok());
    let mut report = vec![];
    for (i, s) in shown.iter().enumerate() {
        if only.is_some_and(|o| o != i) {
            continue;
        }
        let st = &s.state;
        let painter = Painter {
            dark: st.get("mode").and_then(Value::as_str) == Some("dark"),
            registry: None,
            measure: &measure,
            fonts: &s.fonts,
            icons: &icons,
        };
        let fields = all_fields[st["fields"].as_str().unwrap()]
            .as_array()
            .unwrap()
            .clone();
        let mut form = PropertyForm::new(fields, st["value"].clone());
        form.label_width = st.get("labelWidth").and_then(Value::as_f64).unwrap_or(78.0);
        form.groups = st
            .get("groups")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for l in st
            .get("flip")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            form.flip(l.as_str().unwrap());
        }
        let w = st.get("width").and_then(Value::as_f64).unwrap_or(400.0);
        let look = FormLook::default();
        for name in st
            .get("closeNested")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let paint = form.paint(&painter, (10.0, 10.0), w, &look);
            let key = format!("/{}", name.as_str().unwrap());
            let (_, t) = paint
                .headings
                .iter()
                .find(|(_, t)| t.what == What::Nest(key.clone()))
                .unwrap();
            assert_eq!(form.input(t, Input::Click), None);
        }
        let paint = form.paint(&painter, (10.0, 10.0), w, &look);
        let ours: Vec<Value> = paint
            .items
            .iter()
            .map(|i| serde_json::to_value(i).unwrap())
            .collect();
        let what = format!("#{i} {st}");
        let mut bad = 0;
        for (k, (r, q)) in ours.iter().zip(&s.items).enumerate() {
            if !same(r, q) {
                bad += 1;
                if bad <= 3 {
                    report.push(format!(
                        "{what} item {k}\n  qml  {}\n  rust {}",
                        short(q),
                        short(r)
                    ));
                }
            }
        }
        if bad > 0 || ours.len() != s.items.len() {
            report.push(format!(
                "{what}: {bad} differ; QML {} items, Rust {}",
                s.items.len(),
                ours.len()
            ));
        }
        if (paint.height - s.implicit_height).abs() > 1e-6 {
            report.push(format!(
                "{what}: height {} against QML {}",
                paint.height, s.implicit_height
            ));
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
