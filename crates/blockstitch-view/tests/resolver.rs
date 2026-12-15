//! A host's row resolver: a block lays out with the row its instruction
//! resolves to, as QML's function-valued row properties do.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_view::layout::Context;
use blockstitch_view::measure::TextMeasure;
use blockstitch_view::rows::{Registry, Resolver, Row};
use serde_json::{Value, json};

struct Fixed;

impl TextMeasure for Fixed {
    fn text(&self, text: &str, _: f64, _: u16) -> (f64, f64) {
        (text.chars().count() as f64 * 7.0, 16.0)
    }
    fn advance(&self, text: &str, _: f64, _: u16) -> f64 {
        text.chars().count() as f64 * 7.0
    }
    fn input(&self, text: &str, _: f64, _: u16) -> f64 {
        text.chars().count() as f64 * 7.0
    }
    fn edit(&self, text: &str, _: f64, _: u16) -> (f64, f64) {
        (text.chars().count() as f64 * 7.0, 1.0)
    }
    fn line_height(&self, _: f64, _: u16) -> f64 {
        16.0
    }
    fn wrap(&self, _: &str, _: f64, _: u16, _: f64) -> Vec<usize> {
        vec![]
    }
}

fn row(text: &str, shape: Option<&str>) -> Row {
    let mut v = json!({"head": [{"kind": "label", "text": text}]});
    if let Some(shape) = shape {
        v["shape"] = shape.into();
    }
    serde_json::from_value(v).unwrap()
}

#[test]
fn resolved_rows_follow_the_instruction() {
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("Capture".into(), row("static", None))]));
    registry.resolver = Some(Resolver(Rc::new(|ty, ins: &Value| {
        (ty == "Capture").then(|| match ins["image"].as_str() {
            Some(_) => row("x", Some("cap")),
            None => row("capture an image", None),
        })
    })));
    let cx = Context {
        registry: &registry,
        measure: &Fixed,
        variables: &[],
        lists: &[],
        dicts: &[],
        definitions: &[],
        origin: Default::default(),
        look: None,
        trail: Default::default(),
    };
    let empty = json!({"id": "a", "type": "Capture"});
    let set = json!({"id": "a", "type": "Capture", "image": "data:"});
    let (wide, narrow) = (cx.block(&empty).unwrap(), cx.block(&set).unwrap());
    assert!(wide.w > narrow.w, "{} vs {}", wide.w, narrow.w);
    assert!(!cx.is_cap(&empty));
    assert!(cx.is_cap(&set));
}

#[test]
fn a_value_slot_can_name_a_key_of_its_record() {
    let row: Row = serde_json::from_value(json!({"head": [
        {"kind": "value", "field": "GestureMs", "key": "gesture", "index": "ms"}
    ]}))
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("Key".into(), row)]));
    let cx = Context {
        registry: &registry,
        measure: &Fixed,
        variables: &[],
        lists: &[],
        dicts: &[],
        definitions: &[],
        origin: Default::default(),
        look: None,
        trail: Default::default(),
    };
    let short = json!({"id": "k", "type": "Key", "gesture": {"kind": "Double", "ms": {"kind": "Number", "value": 4}}});
    let long = json!({"id": "k", "type": "Key", "gesture": {"kind": "Double", "ms": {"kind": "Text", "value": "a long wait written out in words"}}});
    assert!(cx.block(&long).unwrap().w > cx.block(&short).unwrap().w);
}

#[test]
fn tagged_reporters_hide_the_selector_but_preserve_edit_paths() {
    use blockstitch_view::layout::{Kind, Slot};
    let mut registry = Registry::default();
    let operator = serde_json::from_value(json!({
        "prefix":"is", "infix":"inside", "result":"bool"
    }))
    .unwrap();
    registry.tagged_operators.insert(
        "Read".into(),
        HashMap::from([("contains".into(), operator)]),
    );
    let cx = Context {
        registry: &registry,
        measure: &Fixed,
        variables: &[],
        lists: &[],
        dicts: &[],
        definitions: &[],
        origin: Default::default(),
        look: None,
        trail: Default::default(),
    };
    let mut value = json!({"kind":"Op","op":"Read","args":[
        {"kind":"Text","value":"contains"},
        {"kind":"Text","value":"ball"},
        {"kind":"Text","value":"box"}
    ]});
    let chip = cx.chip(&value, &Default::default()).unwrap();
    assert!(matches!(chip.kind, Kind::Chip { boolean: true, .. }));
    let mut slots = Vec::new();
    let mut words = Vec::new();
    chip.walk(0., 0., &mut |n, _, _| {
        if let Some(Slot::Arg(i)) = n.slot {
            slots.push(i);
        }
        if let Kind::Text { text, .. } = &n.kind {
            words.push(text.clone());
        }
    });
    assert_eq!(slots, [1, 2]);
    assert_eq!(words, ["is", "inside"]);
    value["args"][0]["value"] = "unregistered".into();
    let fallback = cx.chip(&value, &Default::default()).unwrap();
    assert!(matches!(fallback.kind, Kind::Chip { boolean: false, .. }));
    slots.clear();
    fallback.walk(0., 0., &mut |n, _, _| {
        if let Some(Slot::Arg(i)) = n.slot {
            slots.push(i);
        }
    });
    assert_eq!(slots, [0, 1, 2]);
}
