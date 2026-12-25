//! hosting.md's toy host on GPUI's test platform: pointer and key events
//! through the palette and canvas must land in the core document, one undo
//! step per gesture.

use crate::host;
use blockstitch_core::graph::Body;

use blockstitch_core::value::Value;
use blockstitch_gpui::load_fonts;
use blockstitch_view::palette_panel::Target;
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use host::{Block, ToyHost};

fn frame(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
}

/// Presses at `from`, moves there in steps, and lets go (window pixels).
fn drag(cx: &mut VisualTestContext, from: (f64, f64), to: (f64, f64)) {
    let p = |(x, y): (f64, f64)| point(px(x as f32), px(y as f32));
    let none = Modifiers::none();
    cx.simulate_mouse_move(p(from), None, none);
    frame(cx);
    cx.simulate_mouse_down(p(from), MouseButton::Left, none);
    for i in 1..=8 {
        let t = f64::from(i) / 8.0;
        let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        cx.simulate_mouse_move(p(at), Some(MouseButton::Left), none);
        frame(cx);
    }
    cx.simulate_mouse_up(p(to), MouseButton::Left, none);
    frame(cx);
}

fn kinds(list: &Body<Block>) -> Vec<String> {
    list.iter()
        .map(|i| match &i.kind {
            Block::Start => "Start".into(),
            Block::Say { .. } => "Say".into(),
            Block::SetVariable { .. } => "SetVariable".into(),
            Block::Repeat { body, .. } => format!("Repeat[{}]", kinds(body).join(",")),
        })
        .collect()
}

#[gpui::test]
fn gestures_edit_the_core_document(cx: &mut TestAppContext) {
    cx.update(|cx| load_fonts(cx).unwrap());
    let (root, cx) = cx.add_window_view(|window, cx| ToyHost::new(false, window, cx));
    cx.simulate_resize(size(px(1120.0), px(640.0)));
    cx.update(|window, _| window.activate_window());
    frame(cx);
    let canvas = cx.update(|_, cx| root.read(cx).editor.read(cx).canvas.clone());
    // View pixels to window pixels.
    let o = cx.update(|_, cx| canvas.read(cx).to_view(point(px(0.0), px(0.0))));
    let win = |(x, y): (f64, f64)| (x - o.0, y - o.1);
    let graph = |cx: &mut VisualTestContext| cx.update(|_, cx| root.read(cx).host.graph.clone());
    // Finds the first view point (on a 4 px grid) where `f` holds.
    let find =
        |cx: &mut VisualTestContext,
         f: &dyn Fn(&blockstitch_gpui::canvas::StitchCanvas, (f64, f64)) -> bool| {
            cx.update(|_, cx| {
                let c = canvas.read(cx);
                (0..160)
                    .flat_map(|y| (0..200).map(move |x| (f64::from(x) * 4.0, f64::from(y) * 4.0)))
                    .find(|&at| f(c, at))
                    .expect("on the canvas")
            })
        };

    // The header drags the whole strand: 200 px right, 100 down.
    let start = find(cx, &|c, at| {
        c.pick_block(at)
            .is_some_and(|p| p.path.len() == 1 && p.path[0].index == 0)
    });
    drag(cx, win(start), win((start.0 + 200.0, start.1 + 100.0)));
    let g = graph(cx);
    assert_eq!((g.strands[0].x, g.strands[0].y), (240, 140));

    // Undo puts it back, redo moves it again.
    cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    frame(cx);
    assert_eq!((graph(cx).strands[0].x, graph(cx).strands[0].y), (40, 40));
    cx.simulate_keystrokes(&crate::keys("ctrl-shift-z"));
    frame(cx);
    assert_eq!((graph(cx).strands[0].x, graph(cx).strands[0].y), (240, 140));

    // Typing into the say block's text slot is EditFieldText.
    let say = find(cx, &|c, at| {
        c.pick_leaf(at).is_some_and(|l| l.text == "Hello!")
    });
    let p = point(px(win(say).0 as f32), px(win(say).1 as f32));
    cx.simulate_click(p, Modifiers::none());
    frame(cx);
    cx.simulate_keystrokes(&crate::keys("ctrl-a"));
    cx.simulate_input("Hi there");
    cx.simulate_keystrokes("enter");
    frame(cx);
    let g = graph(cx);
    let Block::Repeat { body, .. } = &g.strands[0].instructions[1].kind else {
        panic!("{:?}", kinds(&g.strands[0].instructions))
    };
    assert_eq!(
        body[0].kind,
        Block::Say {
            text: Value::text("Hi there")
        }
    );

    // The repeat block pulled off its strand splits it.
    let repeat = find(cx, &|c, at| {
        c.pick_block(at)
            .is_some_and(|p| p.path.len() == 1 && p.path[0].index == 1)
    });
    drag(cx, win(repeat), win((repeat.0 + 40.0, repeat.1 + 200.0)));
    let g = graph(cx);
    assert_eq!(
        g.strands.len(),
        2,
        "{:?}",
        g.strands
            .iter()
            .map(|s| kinds(&s.instructions))
            .collect::<Vec<_>>()
    );
    assert_eq!(kinds(&g.strands[0].instructions), ["Start"]);
    assert_eq!(kinds(&g.strands[1].instructions), ["Repeat[Say]"]);

    // And dropped back under the header, it merges.
    let repeat = find(cx, &|c, at| {
        c.pick_block(at)
            .is_some_and(|p| p.strand == g.strands[1].id)
    });
    drag(cx, win(repeat), win((repeat.0 - 40.0, repeat.1 - 200.0)));
    let g = graph(cx);
    assert_eq!(g.strands.len(), 1);
    assert_eq!(kinds(&g.strands[0].instructions), ["Start", "Repeat[Say]"]);

    // Four undos walk back to the document we started with.
    for _ in 0..4 {
        cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    }
    frame(cx);
    let g = graph(cx);
    assert_eq!((g.strands[0].x, g.strands[0].y), (40, 40));
    assert_eq!(kinds(&g.strands[0].instructions), ["Start", "Repeat[Say]"]);
    let Block::Repeat { body, .. } = &g.strands[0].instructions[1].kind else {
        panic!()
    };
    assert_eq!(
        body[0].kind,
        Block::Say {
            text: Value::text("Hello!")
        }
    );

    // A palette entry dropped on open canvas is a new strand from its prefab.
    let palette = cx.update(|_, cx| root.read(cx).editor.read(cx).palette.clone());
    cx.update(|_, cx| palette.update(cx, |p, cx| p.set_category("data", cx)));
    frame(cx);
    let panel = cx.update(|_, cx| palette.read(cx).panel());
    let hit = panel
        .hits
        .iter()
        .find(|h| matches!(&h.target, Target::Entry { spec, .. } if spec["instruction"]["type"] == "Say"))
        .expect("a say entry")
        .clone();
    drag(cx, (hit.x + 10.0, hit.y + 10.0), win((500.0, 420.0)));
    let g = graph(cx);
    assert_eq!(g.strands.len(), 2);
    assert_eq!(
        g.strands[1].instructions[0].kind,
        Block::Say {
            text: Value::text("Hello!")
        }
    );
    cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    frame(cx);
    assert_eq!(graph(cx).strands.len(), 1);

    // The palette removes the dragged tail in one undo step.
    let repeat = find(cx, &|c, at| {
        c.pick_block(at)
            .is_some_and(|p| p.path.len() == 1 && p.path[0].index == 1)
    });
    drag(cx, win(repeat), (100.0, 250.0));
    assert_eq!(kinds(&graph(cx).strands[0].instructions), ["Start"]);
    cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    frame(cx);
    assert_eq!(
        kinds(&graph(cx).strands[0].instructions),
        ["Start", "Repeat[Say]"]
    );
}
