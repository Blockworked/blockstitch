//! Blocks go into, around and out of a floating reporter's branches.

use std::cell::RefCell;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::comments::Floating;
use blockstitch_view::drag::Edit;
use blockstitch_view::layout::Kind;
use blockstitch_view::rows::Registry;
use blockstitch_view::scene::Item;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value, json};

const BRANCH: &str =
    r#"@reporter-branch:{"location":{"kind":"Floating","floating_id":"mega","path":[]},"slot":0}"#;

fn wait(id: &str) -> Value {
    json!({"id": id, "type": "Wait", "duration": {"kind": "Number", "value": 10}})
}

fn doc(strand: &[&str], branch: &[&str]) -> Document {
    let blocks = |ids: &[&str]| ids.iter().map(|id| wait(id)).collect::<Vec<_>>();
    let strands = if strand.is_empty() {
        vec![]
    } else {
        vec![json!({"id": "strand", "x": 40, "y": 40, "instructions": blocks(strand)})]
    };
    Document {
        strands,
        floating: vec![Floating {
            id: "mega".into(),
            origin_block_id: None,
            x: 400.0,
            y: 100.0,
            value: json!({"kind": "Call", "block_id": "custom", "args": [],
                "branches": [blocks(branch), []]}),
        }],
        definitions: vec![json!({"id": "custom", "shape": "ReturnsText", "pieces": [
            {"kind": "Label", "text": "reporter"},
            {"kind": "Branch", "name": "first"},
            {"kind": "Branch", "name": "second"},
        ]})],
        ..Default::default()
    }
}

type Seen = Rc<RefCell<Vec<Edit>>>;

fn open(
    cx: &mut TestAppContext,
    doc: Document,
) -> (Entity<StitchCanvas>, Seen, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(Registry::default()),
            doc,
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    let seen = Seen::default();
    cx.update(|_, app| {
        let log = seen.clone();
        app.subscribe(&view, move |_, event: &CanvasEvent, _| {
            if let CanvasEvent::Edit(edit) = event {
                log.borrow_mut().push(edit.clone());
            }
        })
        .detach();
        view.update(app, |canvas, _| canvas.set_duration_scale(0.0));
    });
    cx.run_until_parked();
    (view, seen, cx)
}

type Spot = (f64, f64, f64, f64);

fn block(view: &Entity<StitchCanvas>, cx: &mut VisualTestContext, id: &str) -> Spot {
    cx.update(|_, app| {
        view.read(app)
            .node_rect(|k| matches!(k, Kind::Block { id: b, .. } if b == id))
            .unwrap_or_else(|| panic!("no block {id}"))
    })
}

fn reporter(view: &Entity<StitchCanvas>, cx: &mut VisualTestContext) -> Spot {
    cx.update(|_, app| {
        view.read(app)
            .node_rect(|k| matches!(k, Kind::Floating { .. }))
            .unwrap()
    })
}

fn at((x, y): (f64, f64)) -> gpui::Point<gpui::Pixels> {
    point(px(x as f32), px(y as f32))
}

/// The top-left the first branch's blocks sit at.
fn mouth(view: &Entity<StitchCanvas>, cx: &mut VisualTestContext) -> (f64, f64) {
    cx.update(|_, app| {
        let canvas = view.read(app);
        let mut full = canvas.document().clone();
        full.floating[0].value["branches"][0] = json!([wait("probe")]);
        let node =
            blockstitch_view::comments::floating(&canvas.layout(), &full.floating[0], (0.0, 0.0))
                .unwrap();
        let mut spot = None;
        node.walk(0.0, 0.0, &mut |n, x, y| {
            if matches!(&n.kind, Kind::Block { id, .. } if id == "probe") {
                spot = Some((x, y));
            }
        });
        spot.unwrap()
    })
}

/// Lifts block `id` by its label's end and holds it with its corner at `to`.
fn lift(view: &Entity<StitchCanvas>, cx: &mut VisualTestContext, id: &str, to: (f64, f64)) {
    let (x, y, ..) = block(view, cx, id);
    let grab = (5.0, 8.0);
    let from = at((x + grab.0, y + grab.1));
    let to = at((to.0 + grab.0, to.1 + grab.1));
    let none = Modifiers::none();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(
        from + point(px(12.0), px(0.0)),
        Some(MouseButton::Left),
        none,
    );
    cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
}

fn drop_at(cx: &mut VisualTestContext, to: (f64, f64)) {
    cx.simulate_mouse_up(
        at((to.0 + 5.0, to.1 + 8.0)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
}

/// The tallest silhouette, which is the reporter's.
fn tallest(view: &Entity<StitchCanvas>, cx: &mut VisualTestContext) -> f64 {
    let items = cx.update(|_, app| view.read(app).items());
    items
        .iter()
        .filter_map(|item| match item {
            Item::Path {
                surface: Some(s), ..
            } => Some(s.height),
            _ => None,
        })
        .fold(0.0, f64::max)
}

#[gpui::test]
fn a_block_drops_into_a_floating_reporters_branch(cx: &mut TestAppContext) {
    let (view, seen, cx) = open(cx, doc(&["moved"], &[]));
    let to = mouth(&view, cx);
    let closed = tallest(&view, cx);
    lift(&view, cx, "moved", (to.0 + 6.0, to.1 + 4.0));
    let items = cx.update(|_, app| view.read(app).items());
    let name = items
        .iter()
        .position(|item| matches!(item, Item::Text(t) if t.text == "reporter"))
        .unwrap();
    let held = items.iter().rposition(|item| {
        matches!(item, Item::Path { x, y, surface: Some(_), .. }
            if (x - to.0 - 6.0).abs() < 0.01 && (y - to.1 - 4.0).abs() < 0.01)
    });
    assert!(
        held.expect("the held block paints") > name,
        "it hides behind the reporter"
    );
    assert!(tallest(&view, cx) >= closed, "the mouth makes room");
    drop_at(cx, (to.0 + 6.0, to.1 + 4.0));
    let edits = seen.borrow();
    let [
        Edit::StrandsMerged {
            strand,
            target,
            path,
            ..
        },
    ] = &edits[..]
    else {
        panic!("{edits:?}");
    };
    assert_eq!((strand.as_str(), target.as_str()), ("strand", BRANCH));
    assert_eq!(path.len(), 1);
    assert_eq!(path[0].index, 0);
}

#[gpui::test]
fn a_full_branch_opens_and_takes_another_block(cx: &mut TestAppContext) {
    let (view, seen, cx) = open(cx, doc(&["moved"], &["first"]));
    let before = tallest(&view, cx);
    let (x, y, _, h) = block(&view, cx, "first");
    let to = (x + 6.0, y + h + 4.0);
    lift(&view, cx, "moved", to);
    assert!(tallest(&view, cx) > before, "the mouth makes room");
    drop_at(cx, to);
    let edits = seen.borrow();
    let [Edit::StrandsMerged { target, path, .. }] = &edits[..] else {
        panic!("{edits:?}");
    };
    assert_eq!(target, BRANCH);
    assert_eq!(path[0].index, 1);
}

#[gpui::test]
fn a_block_comes_out_of_a_branch(cx: &mut TestAppContext) {
    let (view, seen, cx) = open(cx, doc(&[], &["first", "second"]));
    let whole = reporter(&view, cx);
    lift(&view, cx, "second", (100.0, 400.0));
    assert!(tallest(&view, cx) < whole.3, "its row closes behind it");
    drop_at(cx, (100.0, 400.0));
    {
        let edits = seen.borrow();
        let [Edit::InstructionSplit { strand, path, x, y }] = &edits[..] else {
            panic!("{edits:?}");
        };
        assert_eq!(strand, BRANCH);
        assert_eq!(path[0].index, 1);
        assert_eq!((*x, *y), (100.0, 400.0));
    }
    // The host's answer keeps the reporter and both blocks usable.
    view.update(cx, |canvas, cx| {
        canvas.set_document(doc(&["second"], &["first"]));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(reporter(&view, cx).3 < whole.3);
}

#[gpui::test]
fn a_block_let_go_where_it_was_stays_there(cx: &mut TestAppContext) {
    let (view, seen, cx) = open(cx, doc(&[], &["first"]));
    let (x, y, ..) = block(&view, cx, "first");
    let before = cx.update(|_, app| view.read(app).items());
    lift(&view, cx, "first", (x + 3.0, y + 3.0));
    drop_at(cx, (x + 3.0, y + 3.0));
    cx.simulate_mouse_move(at((850.0, 20.0)), None, Modifiers::none());
    cx.run_until_parked();
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
    assert_eq!(before, cx.update(|_, app| view.read(app).items()));
}

#[gpui::test]
fn a_reporter_inside_a_branch_opens_its_settings(cx: &mut TestAppContext) {
    let mut doc = doc(&[], &[]);
    doc.definitions.extend([
        json!({"id": "host", "shape": "Statement", "pieces": [
            {"kind": "Input", "id": "in", "name": "In"},
        ]}),
        json!({"id": "tuned", "shape": "ReturnsValue", "pieces": [
            {"kind": "Input", "id": "mode", "name": "Mode"},
            {"kind": "Button", "id": "options", "text": "Options", "title": "Configure",
                "inputs": ["mode"]},
        ]}),
    ]);
    let tuned = json!({"kind": "Call", "block_id": "tuned", "args": [
        {"kind": "Text", "value": "fast"},
    ]});
    doc.floating[0].value["branches"][0] = json!([
        {"id": "call", "type": "CallBlock", "block_id": "host", "args": [tuned]},
    ]);
    let (view, _, cx) = open(cx, doc);
    let (x, y, w, h) = cx.update(|_, app| {
        view.read(app)
            .node_rect(|k| matches!(k, Kind::ReporterSettings { .. }))
            .expect("a settings button")
    });
    let button = at((x + w / 2.0, y + h / 2.0));
    cx.simulate_mouse_move(button, None, Modifiers::none());
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.update(|_, app| view.read(app).settings_dialog().is_some()));
}
