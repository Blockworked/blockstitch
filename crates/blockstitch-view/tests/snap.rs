//! Holds the Rust snap rules to the real QML: `tests/parity/snap.sh` sweeps a
//! ghost over each document, as a palette drag and as every block picked up,
//! and records where `BlockCanvas.findSnap` attached it. Each row of the
//! fixture is the result from that y down until the next row.

use std::collections::HashMap;

use blockstitch_view::layout::Context;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::snap::{self, Source, Stack, Step, StrandRef};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Sweep {
    origin: (f64, f64),
    xs: Vec<f64>,
    ys: (f64, f64, f64),
    scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
struct Scenario {
    name: String,
    source: Option<SourceAt>,
    height: f64,
    cap: bool,
    connector: String,
    whole: bool,
    hits: Vec<Vec<Value>>,
}

#[derive(Deserialize)]
struct SourceAt {
    #[serde(rename = "strandId")]
    strand: String,
    path: Vec<Step>,
}

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    document: Document,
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

#[test]
fn every_sweep_matches_qml() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(format!("{root}/snap"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = vec![];
    for p in &paths {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let sweep: Sweep = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        // The document and Qt's text widths come from the geometry dump.
        let geo: Geometry = serde_json::from_str(
            &std::fs::read_to_string(format!("{root}/geometry/{name}")).unwrap(),
        )
        .unwrap();
        failures.extend(check(&name, &sweep, &geo));
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn check(name: &str, sweep: &Sweep, geo: &Geometry) -> Vec<String> {
    let doc = &geo.document;
    let mut registry = Registry::default();
    registry.register_rows(doc.rows.clone());
    registry.register_operators(doc.operators.clone());
    let measure = Table::new(&geo.measures);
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
    let mut bad = vec![];
    for sc in &sweep.scenarios {
        let source = sc.source.as_ref().map(|s| Source {
            strand: &s.strand,
            path: &s.path,
            whole: sc.whole,
        });
        let containers = match snap::containers(&cx, &strands, &[], sweep.origin, source) {
            Ok(c) => c,
            Err(e) => {
                bad.push(format!("{name} {}: can't lay out {}", sc.name, e.0));
                continue;
            }
        };
        let stack = Stack {
            height: sc.height,
            ends_cap: sc.cap,
            connector: &sc.connector,
        };
        for &x in &sweep.xs {
            let rows: Vec<&Vec<Value>> = sc
                .hits
                .iter()
                .filter(|h| h[0].as_f64() == Some(x))
                .collect();
            let mut prev: Option<(String, Vec<Step>)> = None;
            let mut y = sweep.ys.0;
            while y <= sweep.ys.1 {
                let want = rows
                    .iter()
                    .rev()
                    .find(|h| h[1].as_f64().unwrap() <= y)
                    .map(|h| &h[2..])
                    .unwrap_or(&[]);
                let got = snap::find_snap(
                    &containers,
                    (x, y),
                    sweep.origin.1,
                    source,
                    prev.as_ref().map(|(t, p)| (t.as_str(), p.as_slice())),
                    stack,
                );
                let ours: Vec<Value> = match &got {
                    Some(s) => vec![
                        s.target.clone().into(),
                        serde_json::to_string(&s.path).unwrap().into(),
                        s.x.into(),
                        s.y.into(),
                        s.target_y.map(Value::from).unwrap_or(Value::Null),
                        s.empty.into(),
                        s.at_end.into(),
                    ],
                    None => vec![],
                };
                if !same(want, &ours) {
                    bad.push(format!(
                        "{name} {} at ({x}, {y}): qml {want:?}, rust {ours:?}",
                        sc.name
                    ));
                }
                prev = got.map(|s| (s.target, s.path));
                y += sweep.ys.2;
            }
        }
    }
    bad
}

fn same(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| match (a.as_f64(), b.as_f64()) {
                (Some(x), Some(y)) => (x - y).abs() < 1e-6,
                _ => a == b,
            })
}
