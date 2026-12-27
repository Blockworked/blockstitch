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

#[test]
fn condition_menu_hits_the_nested_input_and_preserves_its_empty_value() {
    use blockstitch_view::value_drag::fill_condition;
    let registry = Registry::default();
    let empty = json!({"kind":"Bool"});
    let test = json!({"kind":"Op","op":"True","args":[]});
    let mut draft = json!({"kind":"Op","op":"And","args":[test,empty]});
    let blocks = [json!({"type":"If","id":"i","condition":draft,"body":[]})];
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
    for enabled in [false, true] {
        if enabled {
            registry
                .conditions
                .replace(vec![("Yes".into(), test.clone())]);
        }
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
        let mut seen = 0;
        nodes[0].walk(0., 0., &mut |node, x, y| {
            if !matches!(
                node.kind,
                Kind::Chip {
                    boolean: true,
                    draggable: false,
                    ..
                }
            ) {
                return;
            }
            seen += 1;
            let target = pick_row_control(&cx, &board, x + node.w / 2., y + node.h / 2.);
            if !enabled {
                assert!(target.is_none());
                return;
            }
            let menu = target.expect("empty test menu");
            assert_eq!(menu.choices[0].label, "Yes");
            let RowControl::Condition {
                location,
                expressions,
            } = menu.target
            else {
                panic!()
            };
            assert_eq!(location.path(), &[1]);
            assert!(fill_condition(
                &mut draft,
                location.path(),
                expressions[0].clone()
            ));
            assert_eq!(draft["args"][0], test);
            assert_eq!(draft["args"][1]["saved"], empty);
            assert!(!fill_condition(&mut draft, location.path(), test.clone()));
            assert!(!fill_condition(&mut draft, &[8], test.clone()));
        });
        assert_eq!(seen, 1);
    }
}

#[test]
fn a_wrapped_if_else_keeps_the_two_drop_targets_below_its_condition() {
    use blockstitch_view::{snap, value_drag::slots};
    let mut registry = Registry::default();
    registry.operators.insert(
        "Key".into(),
        serde_json::from_value(json!({
            "prefix":"key", "suffix":"held?", "result":"bool",
            "enumArg": {"index":0,"options":[{"value":"space","label":"Space"}]}
        }))
        .unwrap(),
    );
    let key = json!({"kind":"Op","op":"Key","args":[{"kind":"Text","value":"space"}]});
    let condition = json!({"kind":"Op", "op":"And", "args":[key,key]});
    let blocks = [
        json!({"type":"IfElse","id":"i","condition":condition,
            "then_body":[{"type":"Repeat","id":"r","count":{"kind":"Number","value":2},"body":[]}],
            "else_body":[]}),
        json!({"type":"While","id":"w","condition":condition,"body":[]}),
    ];
    let strands = [StrandRef {
        id: "s",
        x: 0.,
        y: 0.,
        blocks: &blocks,
    }];
    for width in [256., 184., 560.] {
        registry.row_width = Some(width);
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
        let nodes = [cx.strand("s", 0., 0., &blocks).unwrap()];
        let board = Board {
            strands: &strands,
            nodes: &nodes,
            origin: (0., 0.),
        };
        let targets = snap::containers(&cx, &strands, &[], (0., 0.), None).unwrap();
        assert_eq!(targets.len(), 5);
        let mut mouths = vec![];
        nodes[0].walk(0., 0., &mut |node, x, y| {
            if matches!(node.kind, Kind::Mouth) {
                mouths.push(y);
            }
            if let Kind::Block { surface, ty, .. } = &node.kind {
                if ty != "Repeat" {
                    assert_eq!(surface.head_height > 50., width < 560.);
                }
            }
            if matches!(node.kind, Kind::Combo { .. }) {
                assert!(
                    x >= 0. && x + node.w <= width,
                    "key outside {width}: {x} {}",
                    node.w
                );
            }
        });
        assert_eq!(mouths, targets[1..].iter().map(|c| c.y).collect::<Vec<_>>());
        let tops = &nodes[0].children;
        assert_eq!(targets[0].heights, [tops[0].h, tops[1].h]);
        assert_eq!(tops[1].y, tops[0].h - 8.);
        let args = slots(&cx, &board);
        let keys: Vec<_> = args.iter().filter(|s| s.value["op"] == "Key").collect();
        assert_eq!(keys.len(), 4);
        assert_eq!(keys[0].location.path(), &[0]);
        assert_eq!(keys[1].location.path(), &[1]);
        if width < 560. {
            assert!(keys[0].y + keys[0].h <= keys[1].y);
        }
    }
}

#[test]
fn a_key_menu_opens_from_the_key_or_its_disclosure_arrow() {
    let mut registry = Registry::default();
    registry.key_menus.push("WhenKey".into());
    registry.rows.insert(
        "WhenKey".into(),
        serde_json::from_value(json!({
            "head":[{"kind":"dropdown","key":"key","options":[
                {"value":"space","label":"Space"},{"value":"left arrow","label":"Left arrow"}
            ]}]
        }))
        .unwrap(),
    );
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
    for key in ["space", "left arrow"] {
        let blocks = [json!({"type":"WhenKey","id":"event","key":key})];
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
        let mut seen = false;
        nodes[0].walk(0., 0., &mut |node, x, y| {
            if !matches!(node.kind, Kind::Combo { keycap: true, .. }) {
                return;
            }
            let [cap, arrow] = node.children.as_slice() else {
                panic!("missing key or arrow")
            };
            assert!(matches!(&arrow.kind,Kind::Icon{name,..} if name=="chevron-down"));
            assert!(cap.x + cap.w < arrow.x && arrow.x + arrow.w <= node.w);
            for hit in [cap, arrow] {
                let found =
                    pick_row_control(&cx, &board, x + hit.x + hit.w / 2., y + hit.y + hit.h / 2.)
                        .unwrap();
                assert!(found.keycap);
                assert_eq!(found.choices.len(), 2);
                assert_eq!(found.choices[found.selected.unwrap()].value, key);
            }
            seen = true;
        });
        assert!(seen);
    }
}
