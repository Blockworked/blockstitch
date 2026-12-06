//! Holds the Stitch controls to the real QML: `tests/parity/controls.sh`
//! dumps Gallery.qml, every control in a spread of states, and each must
//! take the same implicit size and paint the same list in the box Qt gave it.

use blockstitch_view::controls::Control;
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Dump {
    mode: String,
    controls: Vec<Shown>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Shown {
    spec: Value,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    implicit_width: f64,
    implicit_height: f64,
    items: Vec<Value>,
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
        _ => rust == qml,
    }
}

fn short(v: &Value) -> String {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for k in ["body", "family"] {
            o.remove(k);
        }
    }
    v.to_string()
}

#[test]
fn every_control_paints_like_qml() {
    let mut report = vec![];
    for mode in ["dark", "light"] {
        let path = format!(
            "{}/../../tests/parity/fixtures/controls/{mode}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let dump: Dump = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let measure = Table::new(&dump.measures);
        let icons = Icons::default();
        let painter = Painter {
            dark: dump.mode == "dark",
            registry: None,
            measure: &measure,
            fonts: &dump.fonts,
            icons: &icons,
        };
        for (i, c) in dump.controls.iter().enumerate() {
            let control: Control = serde_json::from_value(c.spec.clone()).unwrap();
            let what = format!("{mode} #{i} {}", c.spec);
            let (iw, ih) = painter.implicit_size(&control);
            if (iw - c.implicit_width).abs() > 1e-6 || (ih - c.implicit_height).abs() > 1e-6 {
                report.push(format!(
                    "{what}: implicit {iw}x{ih}, QML {}x{}",
                    c.implicit_width, c.implicit_height
                ));
            }
            let mut ours = vec![];
            painter.paint_control(&control, c.x, c.y, c.w, c.h, &mut ours);
            let ours: Vec<Value> = ours
                .iter()
                .map(|i| serde_json::to_value(i).unwrap())
                .collect();
            let bad: Vec<String> = ours
                .iter()
                .zip(&c.items)
                .filter(|(r, q)| !same(r, q))
                .map(|(r, q)| format!("  qml  {}\n  rust {}", short(q), short(r)))
                .collect();
            if !bad.is_empty() || ours.len() != c.items.len() {
                report.push(format!(
                    "{what}: QML {} items, Rust {}\n{}",
                    c.items.len(),
                    ours.len(),
                    bad.join("\n")
                ));
            }
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
