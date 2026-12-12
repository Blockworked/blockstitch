//! Picker slots and buttons ask the host for a value: a click sends
//! `PickRequested` with Qt's `pickHandler(action, location, value, anchor)`
//! and the block that holds the slot.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, PickRequest, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::layout::Kind;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{OpPick, Registry, Row};
use blockstitch_view::value_drag::Location;
use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Value,
}

#[derive(Deserialize)]
struct SceneAt {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[gpui::test]
fn picker_slots_and_buttons_ask_the_host(cx: &mut TestAppContext) {
    let mut geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/basic.json")).unwrap(),
    )
    .unwrap();
    // Say's text slot picks a window; Join picks an app for its first arg
    // and a region for the whole operator.
    geo.document["rows"]["Say"]["head"][1]["pick"] =
        json!({"icon": "crosshair", "action": "pickWindow", "tip": "Pick a window"});
    let rows: HashMap<String, Row> = serde_json::from_value(geo.document["rows"].clone()).unwrap();
    let mut registry = Registry::default();
    registry.register_rows(rows);
    let mut join = registry.operator("Join").unwrap().clone();
    join.pick_arg = Some(OpPick {
        index: Some(0),
        action: "pickApp".into(),
        icon: None,
        tip: None,
    });
    join.pick_op = Some(OpPick {
        index: None,
        action: "pickRegion".into(),
        icon: None,
        tip: None,
    });
    registry.register_operators(HashMap::from([("Join".to_string(), join)]));
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
    let doc = Document {
        strands: serde_json::from_value(geo.document["strands"].clone()).unwrap(),
        variables: serde_json::from_value(geo.document["variables"].clone()).unwrap(),
        ..Default::default()
    };
    let fonts = geo.scene.fonts.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, Some(Table::new(&all)), fonts));
        StitchCanvas::new(
            kit,
            Rc::new(registry),
            doc,
            (900.0, 560.0),
            (450.0, 280.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    };
    frame(cx);
    let seen: Rc<RefCell<Vec<PickRequest>>> = Rc::default();
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
            if let CanvasEvent::PickRequested(r) = ev {
                s.borrow_mut().push(r.clone());
            }
        })
        .detach();
    });
    let click = |cx: &mut VisualTestContext, pred: &dyn Fn(&Kind) -> bool| {
        let rect = view
            .read_with(cx, |v, _| v.node_rect(pred))
            .expect("the picker is laid out");
        let (x, y, w, h) = rect;
        let at = point(px((x + w / 2.0) as f32), px((y + h / 2.0) as f32));
        cx.simulate_click(at, Modifiers::none());
        frame(cx);
        let got = seen.borrow_mut().pop().expect("a pick request");
        assert!(seen.borrow().is_empty(), "one request per click");
        (rect, got)
    };

    let (rect, slot) = click(cx, &|k| matches!(k, Kind::Pick { .. }));
    assert_eq!(slot.action, "pickWindow");
    assert_eq!(slot.kind, "Text");
    assert_eq!(slot.value, json!({"kind": "Text", "value": "Hello, world"}));
    let Location::Field {
        strand_id,
        field_id,
        path,
        ..
    } = &slot.location
    else {
        panic!("a field slot: {:?}", slot.location)
    };
    assert_eq!(
        (strand_id.as_str(), field_id.as_str(), path.as_slice()),
        ("a", "SayText", &[][..])
    );
    let held = slot.instruction.as_ref().expect("the holding block");
    assert_eq!(held.instruction["id"], "say");
    assert_eq!(slot.anchor, rect, "the window sits at the canvas origin");

    let (_, arg) = click(cx, &|k| matches!(k, Kind::PickButton { arg: Some(0), .. }));
    assert_eq!(arg.action, "pickApp");
    assert_eq!(arg.kind, "Text");
    assert_eq!(arg.value, json!({"kind": "Text", "value": "score is "}));
    assert_eq!(arg.location.path(), &[0]);
    assert_eq!(arg.instruction.as_ref().unwrap().instruction["id"], "say2");

    let (_, op) = click(cx, &|k| matches!(k, Kind::PickButton { arg: None, .. }));
    assert_eq!(op.action, "pickRegion");
    assert_eq!(op.kind, "Op");
    assert_eq!(op.value["op"], "Join");
    assert_eq!(op.location.path(), &[] as &[usize]);
}
