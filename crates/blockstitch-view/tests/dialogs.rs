//! Holds blockstitch's dialogs to the real QML: `tests/parity/dialogs-paint.sh`
//! opens each dialog in a state and records what the overlay paints; Rust
//! must give the same list.

use blockstitch_view::dialogs::{Dialog, DialogLook, Kind, SettingsField};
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
    #[serde(rename = "box")]
    frame: Value,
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

fn dialog(st: &Value) -> Dialog {
    let s = |k: &str| st.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
    let kind = match s("dialog").as_str() {
        "name" => Kind::Name {
            noun: s("noun"),
            rename: s("rename"),
            placeholder: s("placeholder"),
            text: s("rename"),
            error: s("error"),
        },
        "text" => Kind::Text {
            text: s("text"),
            monospace: b("monospace"),
            read_only: b("readOnly"),
        },
        "settings" => {
            let values = st["values"].as_object().unwrap().clone();
            Kind::Settings {
                fields: st["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(SettingsField::from_json)
                    .collect(),
                initial: values.clone(),
                values,
                error: s("error"),
                invalid: false,
            }
        }
        _ => Kind::Screen {
            title: s("title"),
            description: s("description"),
            fields: (1..=st["fields"].as_u64().unwrap_or(0))
                .map(|i| format!("Field {i}"))
                .collect(),
        },
    };
    Dialog::new(kind)
}

#[test]
fn every_dialog_paints_like_qml() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/dialogs-paint/paint.json"
    );
    let shown: Vec<Shown> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let all: Vec<Measured> = shown.iter().flat_map(|s| s.measures.clone()).collect();
    let measure = Table::new(&all);
    let icons = Icons::default();
    let mut report = vec![];
    for (i, s) in shown.iter().enumerate() {
        let st = &s.state;
        let painter = Painter {
            dark: st.get("mode").and_then(Value::as_str) == Some("dark"),
            registry: None,
            measure: &measure,
            fonts: &s.fonts,
            icons: &icons,
        };
        let d = dialog(st);
        let w = st.get("width").and_then(Value::as_f64).unwrap_or(900.0);
        let h = st.get("height").and_then(Value::as_f64).unwrap_or(700.0);
        let look = DialogLook {
            focus: d.opening_focus(),
            ..Default::default()
        };
        let panel = d.paint(&painter, w, h, &look);
        let ours: Vec<Value> = panel
            .items
            .iter()
            .map(|i| serde_json::to_value(i).unwrap())
            .collect();
        let what = format!(
            "#{i} {}",
            st.to_string().chars().take(90).collect::<String>()
        );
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
        let b = &s.frame;
        let f = panel.frame;
        if (f.0 - b["x"].as_f64().unwrap()).abs() > 1e-6
            || (f.3 - b["h"].as_f64().unwrap()).abs() > 1e-6
        {
            report.push(format!("{what}: box {b} but Rust {f:?}"));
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
