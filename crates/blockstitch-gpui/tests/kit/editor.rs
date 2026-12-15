//! A palette entry dragged onto the canvas through real pointer events: the
//! ghost follows the pointer, and the drop reaches the host as the edit the
//! canvas's own drop rules give.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas, TrashEdit};
use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::editor::StitchEditor;
use blockstitch_gpui::palette::{PaletteEvent, StitchPalette};
use blockstitch_view::layout::{Kind, Node};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::palette::Config;
use blockstitch_view::palette_drag::PaletteEdit;
use blockstitch_view::palette_panel::{Target, Trash};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::value_drag::Location;
use gpui::{AppContext, Modifiers, MouseButton, MouseDownEvent, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

#[gpui::test]
fn drag_to_trash_replays_qt_deletion_commands(cx: &mut TestAppContext) {
    replay_trash(cx, false);
}

#[gpui::test]
fn an_overlaid_palette_owns_drops_on_the_covered_canvas(cx: &mut TestAppContext) {
    replay_trash(cx, true);
}

fn replay_trash(cx: &mut TestAppContext, overlay: bool) {
    use blockstitch_view::comments::{Floating, floating};
    use gpui::{Context, Entity, Render, Window, div, prelude::*};

    struct Host(Entity<StitchEditor>, bool);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if !self.1 {
                return self.0.clone().into_any_element();
            }
            let editor = self.0.read(cx);
            div()
                .relative()
                .size_full()
                .child(editor.canvas.clone())
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .occlude()
                        .child(editor.palette.clone()),
                )
                .into_any_element()
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Case {
        source: String,
        to: (f32, f32),
        locked: bool,
        over_trash: bool,
        edits: Vec<TrashEdit>,
    }
    #[derive(Deserialize)]
    struct Trace {
        strand: Value,
        floating: Floating,
        row: Row,
        origin: (f64, f64),
        cases: Vec<Case>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/palette-drag/trash.json"
    ))
    .unwrap();
    let doc = Document {
        strands: vec![trace.strand],
        floating: vec![trace.floating],
        ..Default::default()
    };
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([("Wait".into(), trace.row)]));
    let registry = Rc::new(registry);
    let (host, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let palette = cx.new(|cx| {
            let mut palette =
                StitchPalette::new(kit.clone(), registry.clone(), Config::default(), window, cx);
            palette.state.width = 200.0;
            palette.state.height = 560.0;
            palette
        });
        let canvas = cx.new(|cx| {
            let mut canvas = StitchCanvas::new(
                kit.clone(),
                registry,
                doc.clone(),
                (700.0, 560.0),
                trace.origin,
                cx,
            );
            canvas.set_duration_scale(0.0);
            canvas
        });
        Host(
            cx.new(|cx| StitchEditor::new(kit, palette, canvas, cx)),
            overlay,
        )
    });
    let editor = cx.update(|_, app| host.read(app).0.clone());
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();

    let seen = Rc::new(RefCell::new(Vec::new()));
    let (canvas, palette) = cx.update(|_, cx| {
        let log = seen.clone();
        cx.subscribe(&editor, move |_, event: &CanvasEvent, _| {
            log.borrow_mut().push(event.clone());
        })
        .detach();
        let editor = editor.read(cx);
        (editor.canvas.clone(), editor.palette.clone())
    });
    for case in trace.cases {
        let from = cx.update(|_, app| {
            editor.update(app, |editor, cx| {
                editor.switch_document(doc.clone(), cx);
                editor.set_palette_locked(case.locked, cx);
            });
            let canvas = canvas.read(app);
            let layout = canvas.layout();
            let strand = layout
                .strand(
                    "s",
                    40.0 + trace.origin.0,
                    40.0 + trace.origin.1,
                    doc.strands[0]["instructions"].as_array().unwrap(),
                )
                .unwrap();
            let hit = if case.source == "floating" {
                let node = floating(&layout, &doc.floating[0], trace.origin).unwrap();
                (node.x + node.w / 2.0, node.y + 1.0)
            } else {
                let mut hit = None;
                strand.walk(0.0, 0.0, &mut |node, x, y| match &node.kind {
                    Kind::Block { id, .. } if id == &case.source => hit = Some((x + 6.0, y + 14.0)),
                    Kind::Chip {
                        draggable: true, ..
                    } if case.source == "field" => {
                        hit = Some((x + node.w / 2.0, y + 1.0));
                    }
                    _ => {}
                });
                hit.unwrap_or_else(|| panic!("{} missing from strand", case.source))
            };
            let (ox, oy) = canvas.to_view(point(px(0.0), px(0.0)));
            point(px((hit.0 - ox) as f32), px((hit.1 - oy) as f32))
        });
        cx.run_until_parked();
        let none = Modifiers::none();
        let to = point(px(case.to.0), px(case.to.1));
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
        cx.run_until_parked();
        let trash = cx.update(|_, app| palette.read(app).state.trash);
        assert_eq!(
            trash,
            if case.over_trash {
                Trash::Armed
            } else {
                Trash::Active
            },
            "{}",
            case.source
        );
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, app| palette.read(app).state.trash),
            Trash::Off
        );
        let actual = std::mem::take(&mut *seen.borrow_mut());
        let expected: Vec<_> = case.edits.into_iter().map(CanvasEvent::Trash).collect();
        assert_eq!(actual, expected, "{}", case.source);
    }
}

#[gpui::test]
fn key_fields_replay_qt_capture_without_starting_a_drag(cx: &mut TestAppContext) {
    #[derive(Deserialize)]
    struct Gesture {
        r#move: (f32, f32),
        canvas: Vec<Location>,
        palette: usize,
    }
    #[derive(Deserialize)]
    struct Trace {
        row: Row,
        instruction: Value,
        gestures: Vec<Gesture>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/fields/key.json"
    ))
    .unwrap();
    let kind = trace.instruction["type"].as_str().unwrap().to_owned();
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(kind.clone(), trace.row)]));
    let registry = Rc::new(registry);
    let config = Config {
        instruction_types: vec![kind.clone()],
        prefabs: HashMap::from([(kind.clone(), trace.instruction.clone())]),
        ..Default::default()
    };
    let doc = Document {
        strands: vec![serde_json::json!({
            "id": "strand", "x": 140, "y": 140, "instructions": [trace.instruction]
        })],
        ..Default::default()
    };
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let palette =
            cx.new(|cx| StitchPalette::new(kit.clone(), registry.clone(), config, window, cx));
        let canvas = cx.new(|cx| {
            StitchCanvas::new(kit.clone(), registry, doc, (600.0, 560.0), (0.0, 0.0), cx)
        });
        StitchEditor::new(kit, palette, canvas, cx)
    });
    cx.simulate_resize(size(px(1000.0), px(560.0)));
    cx.run_until_parked();
    let canvas_events = Rc::new(RefCell::new(vec![]));
    let palette_events = Rc::new(RefCell::new(vec![]));
    let (canvas_key, palette_key) = cx.update(|_, cx| {
        let editor = editor.read(cx);
        let canvas = editor.canvas.clone();
        let palette = editor.palette.clone();
        let canvas_log = canvas_events.clone();
        cx.subscribe(&canvas, move |_, ev: &CanvasEvent, _| {
            canvas_log.borrow_mut().push(ev.clone());
        })
        .detach();
        let palette_log = palette_events.clone();
        cx.subscribe(&palette, move |_, ev: &PaletteEvent, _| {
            palette_log.borrow_mut().push(ev.clone());
        })
        .detach();

        let key_at = |block: &Node, (x, y)| {
            let mut key = None;
            block.walk(x, y, &mut |node, x, y| {
                if matches!(node.kind, Kind::Keycap) {
                    key = Some(point(
                        px((x + node.w / 2.0) as f32),
                        px((y + node.h / 2.0) as f32),
                    ));
                }
            });
            key.unwrap_or_else(|| panic!("key field in {block:?}"))
        };
        let canvas = canvas.read(cx);
        let (ox, oy) = canvas.to_view(point(px(0.0), px(0.0)));
        let block = canvas
            .layout()
            .block(&canvas.document().strands[0]["instructions"][0])
            .unwrap();
        let canvas_key = key_at(&block, (140.0 - ox, 140.0 - oy));
        let panel = palette.read(cx).panel();
        let palette_key = panel
            .hits
            .iter()
            .find_map(|hit| {
                let Target::Entry { spec, node, .. } = &hit.target else {
                    return None;
                };
                (spec["instruction"]["type"] == kind).then(|| key_at(node, (hit.x, hit.y)))
            })
            .expect("palette key block");
        (canvas_key, palette_key)
    });

    for gesture in trace.gestures {
        let delta = point(px(gesture.r#move.0), px(gesture.r#move.1));
        let none = Modifiers::none();
        for from in [canvas_key, palette_key] {
            cx.simulate_mouse_move(from, None, none);
            cx.simulate_mouse_down(from, MouseButton::Left, none);
            cx.simulate_mouse_move(from + delta, Some(MouseButton::Left), none);
            cx.simulate_mouse_up(from + delta, MouseButton::Left, none);
            cx.run_until_parked();
        }
        let expected: Vec<_> = gesture
            .canvas
            .into_iter()
            .map(CanvasEvent::KeyCaptureRequested)
            .collect();
        assert_eq!(
            *canvas_events.borrow(),
            expected,
            "move {:?}",
            gesture.r#move
        );
        canvas_events.borrow_mut().clear();
        let palette_events = std::mem::take(&mut *palette_events.borrow_mut());
        assert_eq!(palette_events.len(), gesture.palette, "{palette_events:?}");
        assert!(
            palette_events
                .iter()
                .all(|event| matches!(event, PaletteEvent::KeyCaptureRequested))
        );
    }
}

#[derive(Deserialize)]
struct PaletteDump {
    states: Vec<Shown>,
    document: PaletteDoc,
}
#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}
#[derive(Deserialize)]
struct PaletteDoc {
    config: Config,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
}
#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    document: Doc,
}
#[derive(Deserialize)]
struct Doc {
    strands: Vec<Value>,
    variables: Vec<String>,
}

#[gpui::test]
fn an_entry_dragged_onto_the_canvas_drops_there(cx: &mut TestAppContext) {
    let dump: PaletteDump = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/palette-paint/blockstitch.json")).unwrap(),
    )
    .unwrap();
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/basic.json")).unwrap(),
    )
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(dump.document.rows.clone());
    registry.register_operators(dump.document.operators.clone());
    let registry = Rc::new(registry);
    let mut all: Vec<Measured> = dump
        .states
        .iter()
        .flat_map(|s| s.measures.clone())
        .collect();
    all.extend(geo.measures.clone());
    let mut fonts: Vec<FontMetrics> = vec![];
    for f in dump.states.iter().flat_map(|s| s.fonts.iter()) {
        if !fonts
            .iter()
            .any(|g| g.size == f.size && g.weight == f.weight)
        {
            fonts.push(*f);
        }
    }
    let config = dump.document.config.clone();
    let doc = Document {
        strands: geo.document.strands.clone(),
        variables: geo.document.variables.clone(),
        ..Default::default()
    };
    // Document (0, 0) far off, so the drop lands on empty canvas.
    let origin = (-3000.0, -3000.0);
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, false, Some(Table::new(&all)), fonts));
        let palette =
            cx.new(|cx| StitchPalette::new(kit.clone(), registry.clone(), config, window, cx));
        let canvas = cx.new(|cx| {
            StitchCanvas::new(
                kit.clone(),
                registry.clone(),
                doc,
                (600.0, 700.0),
                origin,
                cx,
            )
        });
        StitchEditor::new(kit, palette, canvas, cx)
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    cx.run_until_parked();
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::Palette(e) = ev {
                s.borrow_mut().push(e.clone());
            }
        })
        .detach();
    });
    let (palette, canvas) = cx.update(|_, cx| {
        let e = editor.read(cx);
        (e.palette.clone(), e.canvas.clone())
    });
    // The first block entry.
    let panel = cx.update(|_, cx| palette.read(cx).panel());
    let hit = panel
        .hits
        .iter()
        .find(|h| matches!(&h.target, Target::Entry { spec, .. } if spec["kind"] != "value"))
        .expect("a block entry")
        .clone();
    let Target::Entry { spec, .. } = &hit.target else {
        unreachable!()
    };
    let from = point(px((hit.x + 10.0) as f32), px((hit.y + 10.0) as f32));
    let none = Modifiers::none();
    let to = point(px(700.0), px(400.0));
    // The palette need not own keyboard focus to cancel its drag.
    for blur in [false, true] {
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        assert!(
            !cx.update(|_, app| editor.read(app).ghost_items(app))
                .is_empty()
        );
        if blur {
            cx.deactivate_window();
        } else {
            cx.simulate_keystrokes("escape");
        }
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        cx.run_until_parked();
        assert!(
            cx.update(|_, app| editor.read(app).ghost_items(app))
                .is_empty()
        );
        assert!(cx.update(|_, app| canvas.read(app).palette_ghost().is_none()));
        assert!(!cx.update(|_, app| palette.read(app).state.dragging));
        assert!(seen.borrow().is_empty());
    }
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();

    // A host refresh keeps a valid drag, but changing its targets ends it.
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    let original = cx.update(|_, app| editor.read(app).ghost_items(app));
    for zoom in [1.5, 1.0] {
        canvas.update(cx, |c, cx| {
            c.set_zoom(zoom);
            cx.notify();
        });
        cx.run_until_parked();
        let ghost = cx.update(|_, app| editor.read(app).ghost_items(app));
        let expected = blockstitch_view::scene::transform(
            &original,
            zoom,
            700. * (1. - zoom),
            400. * (1. - zoom),
        );
        assert_eq!(ghost, expected);
    }
    // Zoom clamps the viewport. Restore the offscreen origin for the drop below.
    canvas.update(cx, |c, _| c.show_origin(origin));
    for changed in [false, true] {
        canvas.update(cx, |c, cx| {
            let mut doc = c.document().clone();
            if changed {
                doc.variables.push("new target".into());
            }
            c.set_document(doc);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, app| canvas.read(app).palette_ghost().is_none()),
            changed
        );
        assert_eq!(
            cx.update(|_, app| editor.read(app).ghost_items(app).is_empty()),
            changed
        );
        assert_eq!(
            cx.update(|_, app| palette.read(app).state.dragging),
            !changed
        );
    }
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert!(seen.borrow().is_empty());

    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        cx.simulate_mouse_move(from + (to - from) * t, MouseButton::Left, none);
    }
    cx.run_until_parked();
    // The ghost follows the pointer, held where it was picked up.
    let ghost = cx.update(|_, cx| editor.read(cx).ghost_items(cx));
    assert!(!ghost.is_empty(), "no ghost mid-drag");
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
    let (vx, vy) = cx.update(|_, cx| canvas.read(cx).to_view(to));
    let dropped = seen.borrow().clone();
    let [
        PaletteEdit::AddStrand {
            x, y, instruction, ..
        },
    ] = dropped.as_slice()
    else {
        panic!("dropped {dropped:?}");
    };
    assert_eq!(instruction["type"], spec["instruction"]["type"]);
    assert_eq!(
        (*x, *y),
        (
            (vx - origin.0 - 10.0).round(),
            (vy - origin.1 - 10.0).round()
        )
    );
    assert!(
        cx.update(|_, cx| editor.read(cx).ghost_items(cx))
            .is_empty()
    );

    cx.simulate_event(MouseDownEvent {
        position: from,
        modifiers: none,
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(from, MouseButton::Left, none);
    cx.run_until_parked();
    let events = seen.borrow();
    let Some(PaletteEdit::AddStrand {
        x,
        y,
        instruction: activated,
        ..
    }) = events.get(1)
    else {
        panic!("activation edit missing: {events:?}");
    };
    assert_eq!((*x, *y), (80.0 - origin.0, 80.0 - origin.1));
    assert_eq!(activated["type"], instruction["type"]);
    assert_ne!(activated["id"], instruction["id"]);
}

#[gpui::test]
fn palette_options_reach_across_the_divider_without_editing_the_canvas(cx: &mut TestAppContext) {
    use std::time::Duration;
    let definition = |id: &str| {
        serde_json::json!({
            "id":id, "shape":"Normal", "pieces":[
                {"kind":"Label","id":"l","text":"An option at the far end of this long block"},
                {"kind":"Input","id":"opt","name":"which match","value_type":"Bool",
                 "component":true,"default_value":{"kind":"Bool","value":false}}
            ]
        })
    };
    let registry = Rc::new(Registry::default());
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let palette = cx.new(|cx| {
            let mut palette = StitchPalette::new(
                kit.clone(),
                registry.clone(),
                Config {
                    block_definitions: vec![definition("first"), definition("second")],
                    ..Default::default()
                },
                window,
                cx,
            );
            palette.state.category = "custom".into();
            palette.state.width = 190.;
            palette.state.height = 520.;
            palette
        });
        let canvas = cx.new(|cx| {
            StitchCanvas::new(
                kit.clone(),
                registry,
                Document::default(),
                (710., 520.),
                (0., 0.),
                cx,
            )
        });
        StitchEditor::new(kit, palette, canvas, cx)
    });
    cx.simulate_resize(size(px(900.), px(520.)));
    cx.run_until_parked();
    let palette = cx.update(|_, app| editor.read(app).palette.clone());
    let entry = |cx: &mut gpui::VisualTestContext, id: &str| {
        cx.update(|_, app| {
            palette.read(app).panel().hits.into_iter().find(|hit| {
            matches!(&hit.target,Target::Entry {spec,..} if spec["instruction"]["block_id"] == id)
        }).unwrap()
        })
    };
    for add in [true, false] {
        let hit = entry(cx, "first");
        let Target::Entry { node, .. } = &hit.target else {
            unreachable!()
        };
        let mut button = None;
        node.walk(hit.x, hit.y, &mut |n, x, y| {
            if matches!(
                (&n.kind, add),
                (Kind::AddComponent(_), true) | (Kind::RemoveComponent(_), false)
            ) {
                button = Some(point(px((x + n.w / 2.) as f32), px((y + n.h / 2.) as f32)));
            }
        });
        let button = button.unwrap();
        assert!(button.x > px(190.));
        let none = Modifiers::none();
        cx.simulate_mouse_move(point(px(hit.x as f32 + 8.), button.y), None, none);
        cx.run_until_parked();
        for x in [px(188.), px(208.), button.x] {
            cx.simulate_mouse_move(point(x, button.y), None, none);
            cx.run_until_parked();
        }
        cx.executor().advance_clock(Duration::from_millis(410));
        cx.run_until_parked();
        let expected = if add {
            "Add an option"
        } else {
            "Remove which match"
        };
        assert_eq!(
            cx.update(|_, app| palette.read(app).shown_tooltip().map(str::to_owned))
                .as_deref(),
            Some(expected)
        );
        cx.simulate_click(button, none);
        cx.run_until_parked();
        if add {
            assert!(cx.update(|_, app| palette.read(app).open_menu().is_some()));
            cx.simulate_keystrokes("down enter");
            cx.run_until_parked();
        }
        let Target::Entry { spec, .. } = entry(cx, "first").target else {
            unreachable!()
        };
        assert_eq!(
            spec["instruction"]["args"][0]["op"],
            if add { "True" } else { "False" }
        );
        let Target::Entry { spec, .. } = entry(cx, "second").target else {
            unreachable!()
        };
        assert_eq!(spec["instruction"]["args"][0]["op"], "False");
        assert!(cx.update(|_, app| {
            editor
                .read(app)
                .canvas
                .read(app)
                .document()
                .strands
                .is_empty()
        }));
    }
}
