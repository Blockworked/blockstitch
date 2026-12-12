//! Holds the Rust layout to the real QML: `tests/parity/geometry.sh` dumps
//! where Qt put every block, mouth, chip, leaf, dropdown, icon and text of
//! each document in `tests/parity/docs`, and the engine must put each in the
//! same place, fed the same text widths, with the same silhouette path.
//! Regenerate the fixtures after a layout change in QML.

use std::collections::HashMap;

use blockstitch_view::layout::{Context, Kind, Node};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::silhouette::{self, Surface};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Dump {
    strands: Vec<StrandAt>,
    boxes: Vec<Rect>,
    measures: Vec<Measured>,
    document: Document,
}

#[derive(Deserialize)]
struct StrandAt {
    id: String,
    x: f64,
    y: f64,
    sx: f64,
    sy: f64,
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

#[derive(Debug, Deserialize, PartialEq)]
struct Rect {
    #[serde(rename = "type")]
    ty: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    surface: Option<Surface>,
    #[serde(default)]
    svg: Option<String>,
}

fn boxes(strand: &Node) -> Vec<Rect> {
    let mut out = vec![];
    strand.walk(0.0, 0.0, &mut |n, x, y| {
        let mut surface = None;
        let (ty, id, name, text) = match &n.kind {
            Kind::Block { id, .. } => ("InstructionBlock", Some(id.clone()), None, None),
            Kind::Surface { surface: s, .. } => {
                surface = Some(s.clone());
                ("BlockSurface", None, None, None)
            }
            Kind::DefinitionGroup { .. } => ("DefinitionGroup", None, None, None),
            Kind::Mouth => ("BlockMouth", None, None, None),
            Kind::Chip { .. } => ("ValueChip", None, None, None),
            Kind::Leaf { text, .. } => ("TextLeaf", None, None, Some(text.clone())),
            Kind::Combo { text, .. } => ("StitchComboBox", None, None, Some(text.clone())),
            Kind::Icon { name, .. } => ("LucideIcon", None, Some(name.clone()), None),
            Kind::TextField { text, .. } => ("StitchTextField", None, None, Some(text.clone())),
            Kind::EnumLeaf { text, .. } => ("EnumLeaf", None, None, Some(text.clone())),
            Kind::BoxLeaf { text, .. } => ("BoxLeaf", None, None, Some(text.clone())),
            Kind::Button { .. } => ("PieceButton", None, None, None),
            Kind::Capsule => ("ComponentCapsule", None, None, None),
            Kind::AddComponent(_) => ("AddComponent", None, None, None),
            Kind::RemoveComponent(_) => ("RemoveComponent", None, None, None),
            Kind::Keycap => ("KeycapLeaf", None, None, None),
            Kind::Pick { .. } => ("PickLeaf", None, None, None),
            Kind::Summary { .. } => ("SummaryLeaf", None, None, None),
            Kind::Badge => ("Badge", None, None, None),
            Kind::Boxes => ("Boxes", None, None, None),
            Kind::Text { text, .. } => ("QQuickText", None, None, Some(text.clone())),
            _ => return,
        };
        let svg = surface
            .as_ref()
            .map(|s| silhouette::to_svg(&silhouette::outline(s)));
        out.push(Rect {
            ty: ty.into(),
            x,
            y,
            w: n.w,
            h: n.h,
            id,
            name,
            text,
            surface,
            svg,
        });
    });
    out
}

#[test]
fn every_document_matches_qml() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/geometry"
    );
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let failures: Vec<String> = paths.iter().filter_map(|p| check(p).err()).collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn check(path: &std::path::Path) -> Result<(), String> {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let dump: Dump = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut registry = Registry::default();
    registry.register_rows(dump.document.rows.clone());
    registry.register_operators(dump.document.operators.clone());
    let measure = Table::new(&dump.measures);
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

    // Strands sit at their document position plus the canvas's pan, which is
    // the same for every strand.
    let pan = (
        dump.strands[0].x - dump.strands[0].sx,
        dump.strands[0].y - dump.strands[0].sy,
    );
    let mut ours = vec![];
    for s in &dump.document.strands {
        let id = s["id"].as_str().unwrap();
        let at = dump
            .strands
            .iter()
            .find(|d| d.id == id)
            .expect("strand in dump");
        let (x, y) = (
            s["x"].as_f64().unwrap() + pan.0,
            s["y"].as_f64().unwrap() + pan.1,
        );
        if (x, y) != (at.x, at.y) {
            return Err(format!(
                "{name}: strand {id} at {:?}, QML has {:?}",
                (x, y),
                (at.x, at.y)
            ));
        }
        let node = cx
            .strand(id, x, y, s["instructions"].as_array().unwrap())
            .map_err(|e| format!("{name}: can't lay out {}", e.0))?;
        ours.extend(boxes(&node));
    }

    let mut bad = vec![];
    for (i, (q, r)) in dump.boxes.iter().zip(&ours).enumerate() {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        if q.ty != r.ty
            || q.id != r.id
            || q.name != r.name
            || q.text != r.text
            || !near(q.x, r.x)
            || !near(q.y, r.y)
            || !near(q.w, r.w)
            || !near(q.h, r.h)
            || q.surface != r.surface
            || q.svg != r.svg
        {
            bad.push(format!("#{i}\n  qml  {q:?}\n  rust {r:?}"));
        }
    }
    if dump.boxes.len() != ours.len() {
        bad.push(format!(
            "QML has {} boxes, Rust {}",
            dump.boxes.len(),
            ours.len()
        ));
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{name}: {} of {} boxes differ:\n{}",
            bad.len(),
            dump.boxes.len(),
            bad.join("\n")
        ))
    }
}
