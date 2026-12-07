//! Holds Make a Block's popups to the real `BlockDefinitionEditor`:
//! `tests/parity/definition-popups.sh` opens each popup in a state and
//! records what the overlay paints; Rust must give the same list.

use blockstitch_view::definition::{Config, Definition, Popup};
use blockstitch_view::definition_popups::PopupLook;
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

fn editor(st: &Value) -> Definition {
    let flag = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(true);
    let config = Config {
        allow_defaults: flag("allowDefaults"),
        allow_custom_color: flag("allowCustomColor"),
        ..Config::default()
    };
    let mut d = Definition::new(config, 3);
    if let Some(def) = st.get("def") {
        d.load(def);
    }
    let s = |k: &str| st.get(k).and_then(Value::as_str);
    if let Some(v) = s("color") {
        d.color = v.into();
    }
    if let Some(v) = s("icon") {
        d.icon = v.into();
    }
    if let Some(v) = s("identifier") {
        d.identifier = v.into();
    }
    if let Some(v) = s("description") {
        d.description = v.into();
    }
    match s("popup").unwrap() {
        "appearance" => {
            d.open(Popup::Appearance);
            if st.get("custom") == Some(&Value::Bool(true)) {
                d.toggle_custom();
            }
        }
        "icon" => {
            d.open(Popup::Icon);
            d.icon_search = s("search").unwrap_or("").into();
        }
        "inputs" => d.open(Popup::Inputs),
        _ => d.open(Popup::Details),
    }
    d
}

#[test]
fn every_popup_paints_like_qml() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/definition-popups/popups.json"
    );
    let shown: Vec<Shown> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let all: Vec<Measured> = shown.iter().flat_map(|s| s.measures.clone()).collect();
    let measure = Table::new(&all);
    let icons = Icons::default();
    let only: Option<usize> = std::env::var("POPUP_STATE")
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
        let d = editor(st);
        let w = st.get("width").and_then(Value::as_f64).unwrap_or(1000.0);
        let h = st.get("height").and_then(Value::as_f64).unwrap_or(800.0);
        let panel = d.paint_popup(&painter, w, h, &PopupLook::default());
        let ours: Vec<Value> = panel
            .items
            .iter()
            .map(|i| serde_json::to_value(i).unwrap())
            .collect();
        let mut label = st.clone();
        label.as_object_mut().unwrap().remove("def");
        let what = format!("#{i} {label}");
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
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
