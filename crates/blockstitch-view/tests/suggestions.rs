use blockstitch_view::{
    drag::Board,
    layout::{Context, Kind},
    measure::TextMeasure,
    rows::{Choice, Input, Registry, Suggestions},
    snap::StrandRef,
    value_drag::{RowControl, pick_leaf, pick_row_control},
};
use serde_json::json;
use std::rc::Rc;

struct Metrics;
impl TextMeasure for Metrics {
    fn text(&self, s: &str, size: f64, _: u16) -> (f64, f64) {
        (s.len() as f64 * 7., size)
    }
    fn advance(&self, s: &str, size: f64, w: u16) -> f64 {
        self.text(s, size, w).0
    }
    fn input(&self, s: &str, size: f64, w: u16) -> f64 {
        self.advance(s, size, w)
    }
    fn edit(&self, s: &str, size: f64, w: u16) -> (f64, f64) {
        (self.input(s, size, w), 1.)
    }
    fn line_height(&self, size: f64, _: u16) -> f64 {
        size
    }
}

#[test]
fn suggestions_preserve_typing_and_target_the_same_slot() {
    let mut registry = Registry::default();
    registry.rows.insert(
        "Send".into(),
        serde_json::from_value(json!({"head":[
            {"kind":"text","key":"channel"},
            {"kind":"value","key":"recipient","field":"Recipient"},
            {"kind":"value","key":"message","field":"Message"}
        ]}))
        .unwrap(),
    );
    registry.suggestions = Some(Suggestions(Rc::new(|_, input| {
        let name = match input {
            Input::Text("channel") => "news",
            Input::Slot("Recipient") => "reader",
            Input::Argument(1) => "word",
            _ => return vec![],
        };
        vec![Choice {
            value: name.into(),
            label: name.into(),
        }]
    })));
    let cx = Context {
        registry: &registry,
        measure: &Metrics,
        variables: &[],
        lists: &[],
        dicts: &[],
        definitions: &[],
        origin: Default::default(),
        look: None,
        trail: Default::default(),
    };
    let blocks = [json!({"type":"Send","id":"one","channel":"custom",
        "recipient":{"kind":"Text","value":"other"},
        "message":{"kind":"Op","op":"Join","args":[{"kind":"Text","value":"hello"},{"kind":"Text","value":"world"}]}
    })];
    let nodes = [cx.strand("s", 0., 0., &blocks).unwrap()];
    let board = Board {
        strands: &[StrandRef {
            id: "s",
            x: 0.,
            y: 0.,
            blocks: &blocks,
        }],
        nodes: &nodes,
        origin: (0., 0.),
    };
    let mut seen = vec![];
    let mut leaves = vec![];
    nodes[0].walk(0., 0., &mut |node, x, y| {
        let (x, y) = (x + node.w / 2., y + node.h / 2.);
        match &node.kind {
            Kind::Combo { .. } => {
                let menu = pick_row_control(&cx, &board, x, y).unwrap();
                let name = menu.choices[0].value.clone();
                match menu.target {
                    RowControl::Instruction { key, .. } => assert_eq!(key, "channel"),
                    RowControl::Value(loc) => {
                        let encoded = serde_json::to_value(loc).unwrap();
                        let field = if name == "word" {
                            "Message"
                        } else {
                            "Recipient"
                        };
                        assert!(encoded.to_string().contains(field), "{encoded}");
                        if name == "word" {
                            assert_eq!(encoded["path"], json!([1]));
                        }
                    }
                    _ => panic!("expected editable input"),
                }
                seen.push(name);
            }
            Kind::Leaf { .. } => leaves.push(pick_leaf(&cx, &board, x, y).unwrap().text),
            _ => {}
        }
    });
    assert_eq!(seen, ["news", "reader", "word"]);
    assert_eq!(leaves, ["other", "hello", "world"]);
}

#[test]
fn numeric_presets_show_labels_but_edit_the_original_value() {
    use blockstitch_view::value_drag::edit_field_text;
    let mut registry = Registry::default();
    registry.rows.insert(
        "Mode".into(),
        serde_json::from_value(json!({"head":[
            {"kind":"value","key":"enabled","field":"ModeValue"}
        ]}))
        .unwrap(),
    );
    registry.suggestions = Some(Suggestions(Rc::new(|_, input| {
        assert!(matches!(input, Input::Slot("ModeValue")));
        vec![
            Choice {
                value: "1".into(),
                label: "On".into(),
            },
            Choice {
                value: "0".into(),
                label: "Off".into(),
            },
        ]
    })));
    let cx = Context {
        registry: &registry,
        measure: &Metrics,
        variables: &[],
        lists: &[],
        dicts: &[],
        definitions: &[],
        origin: Default::default(),
        look: None,
        trail: Default::default(),
    };
    let blocks = [json!({"type":"Mode","id":"m","enabled":{"kind":"Number","value":1}})];
    let nodes = [cx.strand("s", 0., 0., &blocks).unwrap()];
    let board = Board {
        strands: &[StrandRef {
            id: "s",
            x: 0.,
            y: 0.,
            blocks: &blocks,
        }],
        nodes: &nodes,
        origin: (0., 0.),
    };
    let mut changed = [json!({"id":"s","instructions":blocks})];
    let mut seen = false;
    nodes[0].walk(0., 0., &mut |node, x, y| {
        let (x, y) = (x + node.w / 2., y + node.h / 2.);
        match &node.kind {
            Kind::Leaf { label, .. } => {
                assert_eq!(label.as_deref(), Some("On"));
                assert_eq!(pick_leaf(&cx, &board, x, y).unwrap().text, "1");
                seen = true;
            }
            Kind::Combo { .. } => {
                let menu = pick_row_control(&cx, &board, x, y).unwrap();
                let RowControl::Value(loc) = menu.target else {
                    panic!("missing numeric menu")
                };
                assert!(edit_field_text(
                    &cx,
                    &mut changed,
                    &loc,
                    &menu.choices[1].value
                ));
            }
            _ => {}
        }
    });
    assert!(seen);
    assert_eq!(
        changed[0]["instructions"][0]["enabled"],
        json!({"kind":"Number","value":0})
    );
}
