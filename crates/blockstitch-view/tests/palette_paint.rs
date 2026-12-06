//! Holds the palette panel's paint to the real `PalettePanel`:
//! `tests/parity/palette-paint.sh` records what it paints in each layout,
//! search, scroll, theme and trash state, and Rust must give the same list.

use std::collections::HashMap;

use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::palette::{Config, Palette};
use blockstitch_view::palette_panel::{State, Trash, View};
use blockstitch_view::rows::{Operator, Registry, Row};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Dump {
    states: Vec<Shown>,
    document: Document,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Shown {
    state: Value,
    items: Vec<Value>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
    rail_width: f64,
    content_width: f64,
    scrolled: f64,
}

#[derive(Deserialize)]
struct Document {
    config: Config,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
}

fn same(rust: &Value, qml: &Value) -> bool {
    match (rust, qml) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(w) => same(v, w),
            None => v.is_null() || v == &Value::Bool(false) || k == "svg" || k == "body",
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
            o.remove(k);
        }
    }
    v.to_string()
}

fn state(v: &Value, scrolled: f64, rail: f64) -> State {
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    let n = |k: &str| v.get(k).and_then(Value::as_f64);
    let layout = s("layout").unwrap_or("rail").to_string();
    State {
        category: s("category")
            .map(str::to_string)
            .unwrap_or_else(|| "all".into()),
        layout: layout.clone(),
        flyout_open: v
            .get("flyoutOpen")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        search: s("search").unwrap_or("").into(),
        // A closed flyout is as wide as its rail (see the harness).
        width: n("width").unwrap_or(if layout == "flyout" && v.get("flyoutOpen").is_none() {
            rail
        } else {
            318.0
        }),
        height: n("height").unwrap_or(700.0),
        scroll: scrolled,
        trash: match s("trash") {
            Some("active") => Trash::Active,
            Some("armed") => Trash::Armed,
            _ => Trash::Off,
        },
        ..Default::default()
    }
}

#[test]
fn every_state_paints_like_qml() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/palette-paint"
    );
    let only: Option<usize> = std::env::var("PALETTE_STATE")
        .ok()
        .and_then(|s| s.parse().ok());
    let mut report = vec![];
    for name in ["blockstitch", "host"] {
        let dump: Dump =
            serde_json::from_str(&std::fs::read_to_string(format!("{dir}/{name}.json")).unwrap())
                .unwrap();
        let mut registry = Registry::default();
        registry.register_rows(dump.document.rows.clone());
        registry.register_operators(dump.document.operators.clone());
        let mut config = dump.document.config.clone();
        if config.accordion_category.is_empty() {
            config.accordion_category = "events".into();
        }
        let palette = Palette {
            config: &config,
            registry: &registry,
        };
        let names = |l: &[Value]| -> Vec<String> {
            l.iter()
                .map(|v| v["name"].as_str().unwrap_or("").to_string())
                .collect()
        };
        let lists = names(&config.lists);
        let dicts = names(&config.dicts);
        let icons = Icons::default();
        let all: Vec<Measured> = dump
            .states
            .iter()
            .flat_map(|s| s.measures.clone())
            .collect();
        for (i, shown) in dump.states.iter().enumerate() {
            if only.is_some_and(|o| o != i) {
                continue;
            }
            // Text measures the same in every state; a hidden rail's labels
            // are only measured where it shows.
            let measure = Table::new(&all);
            let cx = Context {
                registry: &registry,
                measure: &measure,
                variables: &config.variables,
                lists: &lists,
                dicts: &dicts,
                definitions: &config.block_definitions,
                origin: Default::default(),
                look: None,
                trail: Default::default(),
            };
            let dark = shown.state.get("mode").and_then(Value::as_str) == Some("dark");
            let painter = Painter {
                dark,
                registry: Some(&registry),
                measure: &measure,
                fonts: &shown.fonts,
                icons: &icons,
            };
            let view = View {
                palette: &palette,
                cx: &cx,
                painter: &painter,
            };
            let what = format!("{name} #{i} {}", shown.state);
            let panel = match view.paint(&state(&shown.state, shown.scrolled, shown.rail_width)) {
                Ok(p) => p,
                Err(e) => {
                    report.push(format!("{what}: {e:?}"));
                    continue;
                }
            };
            if panel.rail_width != shown.rail_width || panel.content_width != shown.content_width {
                report.push(format!(
                    "{what}: rail {} content {}, QML {} {}",
                    panel.rail_width, panel.content_width, shown.rail_width, shown.content_width
                ));
            }
            let ours: Vec<Value> = panel
                .items
                .iter()
                .map(|i| serde_json::to_value(i).unwrap())
                .collect();
            let mut bad = 0;
            for (k, (r, q)) in ours.iter().zip(&shown.items).enumerate() {
                if !same(r, q) {
                    bad += 1;
                    if bad <= 4 {
                        report.push(format!(
                            "{what} item {k}\n  qml  {}\n  rust {}",
                            short(q),
                            short(r)
                        ));
                    }
                }
            }
            if bad > 0 || ours.len() != shown.items.len() {
                report.push(format!(
                    "{what}: {bad} differ; QML {} items, Rust {}",
                    shown.items.len(),
                    ours.len()
                ));
            }
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
