//! Holds the right-click menus to the real canvas: `tests/parity/menu.sh`
//! right-clicks a grid over a BlockCanvas and records each menu that opens
//! and what a row sends. The same points here must open the same menus.

use std::collections::HashMap;

use blockstitch_view::drag::Board;
use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::menus::{self, HostItem, MenuSetup};
use blockstitch_view::paint::zoom_button_at;
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::snap::StrandRef;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Click {
    doc: String,
    origin: (f64, f64),
    at: (f64, f64),
    menus: Vec<Opened>,
    picked: Option<usize>,
    sent: Vec<Value>,
}

#[derive(Deserialize)]
struct Opened {
    x: f64,
    y: f64,
    rows: Vec<Value>,
}

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Document,
}

#[derive(Deserialize)]
struct SceneAt {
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

/// The host menus tst_MenuTrace.qml sets up.
pub fn setup(doc: &str) -> MenuSetup {
    let host = |id: &str, icon: &str, text: &str, danger: bool| HostItem {
        id: id.into(),
        icon: icon.into(),
        text: text.into(),
        danger,
    };
    MenuSetup {
        block_menu: vec![
            host("run", "play", "Run strand", false),
            host("forget", "eraser", "Forget", true),
        ],
        canvas_menu: vec![host("tidy", "layout-grid", "Tidy up", false)],
        can_paste: doc == "pieces",
        ..Default::default()
    }
}

#[test]
fn right_clicks_open_what_qml_opened() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let trace: Vec<Click> =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/menu/trace.json")).unwrap())
            .unwrap();
    let mut docs: HashMap<String, Geometry> = HashMap::new();
    let mut bad = vec![];
    for t in &trace {
        if std::env::var("MENU_DOC").is_ok_and(|d| d != t.doc) {
            continue;
        }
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
        // The zoom buttons sit over the canvas and keep their clicks.
        let target = if zoom_button_at(900.0, 560.0, t.at.0, t.at.1).is_some() {
            menus::Target::Nothing
        } else {
            menus::target(&cx, &board, t.at.0, t.at.1)
        };
        let menu = menus::menu(&target, &setup(&t.doc), false);
        let rows: Vec<Value> = menu
            .iter()
            .map(|(m, _)| {
                json!({"text": m.text, "iconName": m.icon_name, "danger": m.danger, "enabled": m.enabled})
            })
            .collect();
        let theirs: Vec<Value> = t.menus.iter().flat_map(|m| m.rows.clone()).collect();
        let mut why = vec![];
        if rows != theirs {
            why.push(format!("rows\n    qml  {theirs:?}\n    rust {rows:?}"));
        }
        if let Some(m) = t.menus.first() {
            let at = menus::place(menu.len(), t.at.0, t.at.1, (1000.0, 560.0));
            if at != (m.x, m.y) {
                why.push(format!("at qml {:?} rust {at:?}", (m.x, m.y)));
            }
        }
        if let Some(k) = t.picked.filter(|_| why.is_empty()) {
            // A disabled row takes no click.
            let ours: Vec<Value> = menus::sent(&target, &menu[k].1)
                .filter(|_| menu[k].0.enabled)
                .into_iter()
                .map(|s| {
                    let mut v = serde_json::to_value(s).unwrap();
                    // The trace keeps an instruction's id.
                    if let Some(i) = v.get_mut("instruction") {
                        *i = i["id"].clone();
                    }
                    v
                })
                .collect();
            if ours != t.sent {
                why.push(format!("sent\n    qml  {:?}\n    rust {ours:?}", t.sent));
            }
        }
        if !why.is_empty() {
            bad.push(format!(
                "{} at {:?} {target:?}\n  {}",
                t.doc,
                t.at,
                why.join("\n  ")
            ));
        }
    }
    let n = bad.len();
    bad.truncate(std::env::var("MENU_ALL").map_or(8, |_| 9999));
    assert!(
        n == 0,
        "{n} of {} clicks differ:\n{}",
        trace.len(),
        bad.join("\n")
    );
}
