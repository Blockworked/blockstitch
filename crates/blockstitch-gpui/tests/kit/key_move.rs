//! Moving blocks with the keyboard, and comments as a reader meets them,
//! through the toy host so every drop lands in the core document.

use blockstitch_core::graph::Instruction;
use blockstitch_gpui::canvas::StitchCanvas;
use gpui::{Entity, Focusable, TestAppContext, VisualTestContext, px, size};

use crate::access::{focused, named, tree};
use crate::host::{Block, ToyHost};

fn kinds(list: &[Instruction<Block>]) -> Vec<String> {
    list.iter()
        .map(|i| match &i.kind {
            Block::Start => "Start".into(),
            Block::Say { .. } => "Say".into(),
            Block::SetVariable { .. } => "SetVariable".into(),
            Block::Repeat { body, .. } => format!("Repeat[{}]", kinds(body).join(",")),
        })
        .collect()
}

fn open(
    cx: &mut TestAppContext,
) -> (
    Entity<ToyHost>,
    Entity<StitchCanvas>,
    &mut VisualTestContext,
) {
    cx.update(|cx| blockstitch_gpui::load_fonts(cx).unwrap());
    let (root, cx) = cx.add_window_view(|window, cx| ToyHost::new(false, window, cx));
    cx.simulate_resize(size(px(1120.0), px(640.0)));
    cx.update(|window, _| window.activate_window());
    let canvas = cx.update(|_, cx| root.read(cx).editor.read(cx).canvas.clone());
    cx.update(|window, cx| window.focus(&canvas.focus_handle(cx), cx));
    cx.run_until_parked();
    (root, canvas, cx)
}

fn strands(root: &Entity<ToyHost>, cx: &mut VisualTestContext) -> Vec<Vec<String>> {
    cx.update(|_, cx| {
        root.read(cx)
            .host
            .graph
            .strands
            .iter()
            .map(|s| kinds(&s.instructions))
            .collect()
    })
}

fn said(canvas: &Entity<StitchCanvas>, cx: &mut VisualTestContext) -> String {
    canvas.read_with(cx, |c, _| c.announcement().unwrap_or_default().to_owned())
}

#[gpui::test]
fn space_lifts_a_block_and_enter_drops_it_in_one_step(cx: &mut TestAppContext) {
    let (root, canvas, cx) = open(cx);
    cx.simulate_keystrokes("down down down");
    cx.simulate_keystrokes("space");
    assert!(canvas.read_with(cx, |c, _| c.moving_with_keys()));
    let picked = said(&canvas, cx);
    assert!(picked.starts_with("Picked up say Hello!."), "{picked}");
    // It starts where it is: inside the repeat, the second of four spots.
    assert!(picked.ends_with("inside repeat 3, 2 of 4"), "{picked}");
    cx.simulate_keystrokes("down");
    assert_eq!(said(&canvas, cx), "after repeat 3, 3 of 4");
    cx.simulate_keystrokes("up up");
    assert_eq!(said(&canvas, cx), "after when started, 1 of 4");
    cx.simulate_keystrokes("down down");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!canvas.read_with(cx, |c, _| c.moving_with_keys()));
    assert_eq!(said(&canvas, cx), "Dropped say Hello! after repeat 3");
    assert_eq!(strands(&root, cx), [["Start", "Repeat[]", "Say"]]);
    // One gesture, one undo step.
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(strands(&root, cx), [["Start", "Repeat[Say]"]]);
}

#[gpui::test]
fn a_tail_goes_on_its_own_and_escape_puts_it_back(cx: &mut TestAppContext) {
    let (root, canvas, cx) = open(cx);
    // Escape cancels without an edit.
    cx.simulate_keystrokes("down down space down escape");
    assert!(!canvas.read_with(cx, |c, _| c.moving_with_keys()));
    let back = said(&canvas, cx);
    assert!(back.starts_with("Move canceled:"), "{back}");
    assert_eq!(strands(&root, cx), [["Start", "Repeat[Say]"]]);
    // The repeat and what it holds go to a stack of their own.
    cx.simulate_keystrokes("space end");
    assert!(said(&canvas, cx).starts_with("on its own"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(strands(&root, cx), [vec!["Start"], vec!["Repeat[Say]"]]);
    // Dropping where it started changes nothing.
    cx.simulate_keystrokes("space enter");
    assert!(said(&canvas, cx).ends_with("stays where it was"));
    assert_eq!(strands(&root, cx), [vec!["Start"], vec!["Repeat[Say]"]]);
}

#[gpui::test]
fn a_stacks_first_event_block_is_not_lifted(cx: &mut TestAppContext) {
    let (root, canvas, cx) = open(cx);
    cx.simulate_keystrokes("home space");
    assert!(!canvas.read_with(cx, |c, _| c.moving_with_keys()));
    let why = said(&canvas, cx);
    assert!(why.starts_with("Can't move when started:"), "{why}");
    assert_eq!(strands(&root, cx), [["Start", "Repeat[Say]"]]);
}

#[gpui::test]
fn a_press_ends_a_keyboard_move(cx: &mut TestAppContext) {
    let (root, canvas, cx) = open(cx);
    cx.simulate_keystrokes("down down space down");
    let none = gpui::Modifiers::none();
    let at = gpui::point(px(900.0), px(500.0));
    cx.simulate_mouse_down(at, gpui::MouseButton::Left, none);
    cx.simulate_mouse_up(at, gpui::MouseButton::Left, none);
    assert!(!canvas.read_with(cx, |c, _| c.moving_with_keys()));
    assert_eq!(strands(&root, cx), [["Start", "Repeat[Say]"]]);
}

#[gpui::test]
fn a_reader_hears_each_step(cx: &mut TestAppContext) {
    let (_root, canvas, cx) = open(cx);
    cx.simulate_accessibility_activation();
    cx.simulate_keystrokes("down down down space down");
    let t = tree(cx);
    assert!(named(&t, "Status", "after repeat 3, 3 of 4").is_some());
    assert!(canvas.read_with(cx, |c, _| c.moving_with_keys()));
}

#[gpui::test]
fn comments_are_editable_text_for_a_reader(cx: &mut TestAppContext) {
    let (root, canvas, cx) = open(cx);
    cx.simulate_accessibility_activation();
    let say = canvas.read_with(cx, |c, _| {
        c.block_entries()
            .into_iter()
            .find(|e| e.label == "say Hello!")
            .unwrap()
            .id
    });
    let id = root.update(cx, |r, cx| {
        let id = r
            .host
            .graph
            .add_comment(300, 40, "Greets once a loop".into(), Some(say));
        r.publish(cx);
        id
    });
    let t = tree(cx);
    let node = named(&t, "MultilineTextInput", "Comment on say Hello!").expect("the comment");
    assert_eq!(node["aria"]["value"], "Greets once a loop");
    assert_eq!(node["aria"]["expanded"], true);
    let actions = node["aria"]["on_action"].as_array().unwrap();
    for a in ["Focus", "Click", "SetValue"] {
        assert!(actions.contains(&serde_json::json!(a)), "{actions:?}");
    }
    assert!(named(&t, "Button", "Collapse comment").is_some());

    // The arrow keys reach it after the blocks; Enter types at its end.
    cx.simulate_keystrokes("end");
    assert_eq!(focused(&tree(cx))["label"], "Comment on say Hello!");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("!");
    let typing = canvas.read_with(cx, |c, _| c.typing_state());
    assert_eq!(typing.map(|t| t.2), Some("Greets once a loop!".to_owned()));
    let t = tree(cx);
    let node = named(&t, "MultilineTextInput", "Comment on say Hello!").unwrap();
    assert_eq!(node["aria"]["value"], "Greets once a loop!");

    // A reader's set value replaces the text in one edit.
    canvas.update(cx, |c, cx| c.set_comment_text(&id, "Loops".into(), cx));
    cx.run_until_parked();
    let text = cx.update(|_, cx| {
        root.read(cx)
            .host
            .graph
            .comments
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .text
            .clone()
    });
    assert_eq!(text, "Loops");
    assert!(canvas.read_with(cx, |c, _| c.typing_state()).is_none());
}
