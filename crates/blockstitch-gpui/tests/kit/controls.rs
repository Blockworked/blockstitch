//! The controls' behaviour on GPUI's test platform: keys, clicks, typed and
//! composed text reach the right place and do what Qt Quick does.

use std::rc::Rc;

use blockstitch_gpui::controls::{ControlEvent, Kit, StitchControl};
use blockstitch_view::controls::Control;
use gpui::{
    Entity, EntityInputHandler, Focusable, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, point, px,
};

fn open(
    cx: &mut TestAppContext,
    spec: serde_json::Value,
) -> (Entity<StitchControl>, &mut VisualTestContext) {
    let control: Control = serde_json::from_value(spec).unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        StitchControl::new(control, kit, window, cx)
    });
    cx.update(|window, cx| {
        let handle = view.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    });
    (view, cx)
}

fn events(
    view: &Entity<StitchControl>,
    cx: &mut VisualTestContext,
) -> Rc<std::cell::RefCell<Vec<ControlEvent>>> {
    let seen = Rc::new(std::cell::RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, ev: &ControlEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    seen
}

#[gpui::test]
fn check_box_toggles_on_click_and_space(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "check", "props": {"text": "Grid"}}),
    );
    let seen = events(&view, cx);
    cx.simulate_click(point(px(5.0), px(5.0)), Modifiers::none());
    // Space presses on key down and toggles on key up, like AbstractButton.
    cx.simulate_keystrokes("space");
    assert_eq!(seen.borrow().len(), 1);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    cx.run_until_parked();
    assert_eq!(
        *seen.borrow(),
        [ControlEvent::Toggled(true), ControlEvent::Toggled(false)]
    );
}

#[gpui::test]
fn slider_steps_with_arrows(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "slider", "props": {"value": 0.5, "stepSize": 0.25}}),
    );
    cx.simulate_keystrokes("right right left");
    let Control::Slider(s) = &view.read_with(cx, |v, _| v.control.clone()) else {
        panic!()
    };
    assert_eq!(s.value, 0.75);
}

#[gpui::test]
fn combo_moves_with_arrows(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "combo", "props": {"model": ["a", "b", "c"]}}),
    );
    let seen = events(&view, cx);
    cx.simulate_keystrokes("down down down up");
    assert_eq!(
        *seen.borrow(),
        [
            ControlEvent::Selected(1),
            ControlEvent::Selected(2),
            ControlEvent::Selected(1)
        ]
    );
}

#[gpui::test]
fn field_types_edits_and_undoes(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "field", "props": {"text": ""}}),
    );
    cx.simulate_input("héllo world");
    cx.simulate_keystrokes(&crate::keys("ctrl-backspace"));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "héllo ");
    cx.simulate_keystrokes(&crate::keys("ctrl-a"));
    cx.simulate_input("x");
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "x");
    cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "héllo ");
    cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "héllo world");
    cx.simulate_keystrokes(&crate::keys("home shift-right shift-right ctrl-x end"));
    cx.simulate_keystrokes(&crate::keys("ctrl-v"));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "llo worldhé");
}

#[gpui::test]
fn field_composes_with_an_input_method(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "field", "props": {"text": "ab"}}),
    );
    cx.simulate_keystrokes("left");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "に", None, window, cx);
            assert_eq!(v.marked_text_range(window, cx), Some(1..2));
            v.replace_and_mark_text_in_range(None, "にほ", None, window, cx);
            assert_eq!(v.text().unwrap(), "ab", "a preedit isn't text yet");
            v.replace_text_in_range(None, "日本", window, cx);
        })
    });
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "a日本b");
    cx.simulate_keystrokes(&crate::keys("ctrl-z"));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "ab");
}

#[gpui::test]
fn combo_list_opens_and_picks(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "combo", "props": {"model": ["a", "b", "c"]}}),
    );
    let seen = events(&view, cx);
    // Space opens the list lit at the current row; arrows move the light.
    cx.simulate_keystrokes("space");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    cx.simulate_keystrokes("down down enter");
    assert_eq!(
        *seen.borrow(),
        [ControlEvent::Open, ControlEvent::Selected(2)]
    );
    // Escape closes without choosing.
    view.update(cx, |v, cx| v.open_list(cx));
    cx.simulate_keystrokes("up escape down");
    let Control::Combo(c) = &view.read_with(cx, |v, _| v.control.clone()) else {
        panic!()
    };
    assert_eq!(
        c.current_index, 2,
        "down after escape is ignored at the end"
    );
}

#[gpui::test]
fn menu_skips_disabled_rows(cx: &mut TestAppContext) {
    use blockstitch_gpui::popups::{MenuEvent, StitchMenu};
    use blockstitch_view::popups::MenuItem;
    let items: Vec<MenuItem> = serde_json::from_value(serde_json::json!([
        {"text": "Copy"}, {"text": "Paste", "enabled": false}, {"text": "Rename"}
    ]))
    .unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        StitchMenu::new(kit, items, point(px(10.0), px(10.0)), window, cx)
    });
    let seen = Rc::new(std::cell::RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &MenuEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.simulate_keystrokes("down down enter");
    assert_eq!(*seen.borrow(), [MenuEvent::Triggered(2), MenuEvent::Closed]);
}

#[gpui::test]
fn password_field_masks_and_keeps_the_value_off_the_clipboard(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "field", "props": {"text": "", "password": true}}),
    );
    cx.simulate_input("s3cret");
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "s3cret");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let mut actual = None;
            let shown = v.text_for_range(0..6, &mut actual, window, cx).unwrap();
            assert_eq!(shown, "\u{25cf}".repeat(6), "an input method sees the mask");
        })
    });
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into()));
    cx.simulate_keystrokes(&crate::keys("ctrl-a ctrl-c ctrl-x"));
    // macOS has no cut and copy on these keys.
    if !cfg!(target_os = "macos") {
        cx.simulate_keystrokes("shift-delete ctrl-insert");
    }
    assert!(!view.read_with(cx, |v, _| v.can_copy()));
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("before")
    );
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "s3cret");
    // Paste and typing still work, and a new text stays masked.
    cx.simulate_keystrokes(&crate::keys("ctrl-v"));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "before");
    view.update(cx, |v, cx| v.set_text("next", cx));
    cx.simulate_keystrokes(&crate::keys("end ctrl-shift-left ctrl-c"));
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("before")
    );
}

#[gpui::test]
fn text_menu_delete_removes_only_a_selection(cx: &mut TestAppContext) {
    use blockstitch_gpui::controls::EditAction;
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "field", "props": {"text": ""}}),
    );
    cx.simulate_input("hello");
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("kept".into()));
    view.update(cx, |v, cx| v.edit(EditAction::Delete, cx));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "hello");
    cx.simulate_keystrokes("shift-left shift-left");
    view.update(cx, |v, cx| v.edit(EditAction::Delete, cx));
    assert_eq!(view.read_with(cx, |v, _| v.text()).unwrap(), "hel");
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("kept")
    );
}

#[gpui::test]
fn menu_takes_a_host_width(cx: &mut TestAppContext) {
    use blockstitch_gpui::popups::{MenuEvent, StitchMenu};
    use blockstitch_view::popups::{MENU_WIDTH, MenuItem};
    let items: Vec<MenuItem> =
        serde_json::from_value(serde_json::json!([{"text": "Copy"}, {"text": "Rename"}])).unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let menu = StitchMenu::new(kit, items, point(px(10.0), px(10.0)), window, cx);
        assert_eq!(menu.width, MENU_WIDTH);
        menu
    });
    view.update(cx, |m, cx| {
        m.width = 170.0;
        cx.notify();
    });
    let seen = Rc::new(std::cell::RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &MenuEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    // Inside the default 220 but past 170: outside, so it closes.
    let past = point(px(10.0 + 175.0), px(10.0 + 5.0 + 17.0));
    cx.simulate_mouse_move(past, None, Modifiers::none());
    cx.simulate_click(past, Modifiers::none());
    assert_eq!(*seen.borrow(), [MenuEvent::Closed]);
}

#[gpui::test]
fn menu_rows_reach_a_host_width(cx: &mut TestAppContext) {
    use blockstitch_gpui::popups::{MenuEvent, StitchMenu};
    use blockstitch_view::popups::MenuItem;
    let items: Vec<MenuItem> =
        serde_json::from_value(serde_json::json!([{"text": "Copy"}, {"text": "Rename"}])).unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let mut menu = StitchMenu::new(kit, items, point(px(10.0), px(10.0)), window, cx);
        menu.width = 260.0;
        menu
    });
    let seen = Rc::new(std::cell::RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &MenuEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    let row = point(px(10.0 + 240.0), px(10.0 + 5.0 + 34.0 + 17.0));
    cx.simulate_mouse_move(row, None, Modifiers::none());
    cx.simulate_click(row, Modifiers::none());
    assert_eq!(*seen.borrow(), [MenuEvent::Triggered(1), MenuEvent::Closed]);
}

#[gpui::test]
fn a_combo_placeholder_row_is_never_chosen(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "combo", "props": {
            "model": ["Choose a window", "Kate", "Firefox"],
            "placeholderRows": [0],
        }}),
    );
    let seen = events(&view, cx);
    // Showing the hint: dim, as a field's placeholder.
    let combo = |cx: &mut VisualTestContext| match view.read_with(cx, |v, _| v.control.clone()) {
        Control::Combo(c) => c,
        _ => unreachable!(),
    };
    assert!(combo(cx).shows_placeholder());
    let kit = cx.update(|_, cx| Kit::new(cx, true, None, vec![]));
    let mut out = vec![];
    kit.painter()
        .paint_control(&Control::Combo(combo(cx)), 0.0, 0.0, 200.0, 34.0, &mut out);
    let dim = kit.painter().c("textDim");
    assert!(out.iter().any(
        |i| matches!(i, blockstitch_view::scene::Item::Text(t) if t.text == "Choose a window" && t.color == dim)
    ));
    cx.simulate_keystrokes("down down up up");
    assert_eq!(
        *seen.borrow(),
        [
            ControlEvent::Selected(1),
            ControlEvent::Selected(2),
            ControlEvent::Selected(1)
        ],
        "Up stops at the first real row"
    );
    // In the open list, the hint row neither lights nor chooses.
    view.update(cx, |v, cx| v.open_list(cx));
    cx.run_until_parked();
    let row0 = point(px(40.0), px(34.0 + 3.0 + 4.0 + 16.0));
    cx.simulate_mouse_move(row0, None, Modifiers::none());
    cx.simulate_click(row0, Modifiers::none());
    assert_eq!(combo(cx).current_index, 1);
    let mut out = vec![];
    let c = combo(cx);
    kit.painter()
        .paint_combo_list(&c, (0.0, 0.0, 200.0, 104.0), Some(0), 0.0, &mut out);
    let hover = kit.painter().c("hover");
    assert!(
        !out.iter().any(
            |i| matches!(i, blockstitch_view::scene::Item::Rect { color, .. } if *color == hover)
        ),
        "a hint row doesn't light"
    );
}

#[gpui::test]
fn an_empty_combo_shows_its_placeholder_text(cx: &mut TestAppContext) {
    let kit = cx.update(|cx| Kit::new(cx, true, None, vec![]));
    let combo: Control = serde_json::from_value(serde_json::json!({"type": "combo", "props": {
        "model": [], "placeholderText": "Choose a window"
    }}))
    .unwrap();
    let mut out = vec![];
    kit.painter()
        .paint_control(&combo, 0.0, 0.0, 200.0, 34.0, &mut out);
    let dim = kit.painter().c("textDim");
    assert!(out.iter().any(
        |i| matches!(i, blockstitch_view::scene::Item::Text(t) if t.text == "Choose a window" && t.color == dim)
    ));
}

#[gpui::test]
fn a_tooltip_shows_after_its_delay_and_hides_on_leave(cx: &mut TestAppContext) {
    let (view, cx) = open(
        cx,
        serde_json::json!({"type": "button", "props": {"iconName": "refresh-cw"}}),
    );
    view.update(cx, |v, cx| {
        v.set_tooltip(Some("Refresh windows".into()), cx)
    });
    cx.run_until_parked();
    let over = point(px(10.0), px(10.0));
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_tooltip().map(String::from)),
        None
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_tooltip().map(String::from)),
        Some("Refresh windows".into())
    );
    // A press hides it, as Qt's does.
    cx.simulate_mouse_down(over, gpui::MouseButton::Left, Modifiers::none());
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_tooltip().map(String::from)),
        None
    );
    cx.simulate_mouse_up(over, gpui::MouseButton::Left, Modifiers::none());
    // Leaving drops a waiting one.
    cx.simulate_mouse_move(point(px(300.0), px(300.0)), None, Modifiers::none());
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.simulate_mouse_move(point(px(300.0), px(300.0)), None, Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_tooltip().map(String::from)),
        None
    );
}

#[gpui::test]
fn styled_choices_scroll_to_the_selection_and_preserve_disabled_rows(cx: &mut TestAppContext) {
    let items: Vec<_> = (0..32).map(|i| format!("Layer {}", i + 1)).collect();
    let control = Control::Combo(blockstitch_view::controls::Combo {
        model: items,
        current_index: 1,
        placeholder_rows: vec![0],
        enabled: true,
        ..Default::default()
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut kit = Kit::new(cx, true, None, vec![]);
        kit.styled_choices = true;
        let mut view = StitchControl::new(control, Rc::new(kit), window, cx);
        view.size = Some((200., 30.));
        view
    });
    let seen = events(&view, cx);
    cx.update(|window, cx| window.focus(&view.read(cx).focus_handle(cx), cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter end");
    cx.run_until_parked();
    let bounds = cx.debug_bounds("combo-popup").unwrap();
    assert_eq!(bounds.origin.y, px(34.), "{bounds:?}");
    assert_eq!(bounds.size.height, px(300.));
    // The viewport holds nine rows. Clicking the last visible one must
    // activate the scrolled item, not the ninth item of the original list.
    cx.simulate_click(
        point(px(52.), px(30. + 4. + 6. + 8. * 32. + 16.)),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        *seen.borrow(),
        [ControlEvent::Open, ControlEvent::Selected(31)]
    );
    cx.simulate_keystrokes("enter home");
    cx.run_until_parked();
    let bar = cx.debug_bounds("dropdown-scrollbar").unwrap();
    assert_eq!(bar.size.height, px(288.));
    // Jump to the bottom with the scrollbar and use the mouse to
    // re-select the same item. There should be no new change event.
    cx.simulate_click(
        point(bar.center().x, bar.bottom() - px(2.)),
        Modifiers::none(),
    );
    cx.run_until_parked();
    cx.simulate_click(point(px(52.), px(312.)), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("combo-popup").is_none());
    cx.simulate_keystrokes("enter home enter");
    cx.run_until_parked();
    assert_eq!(
        *seen.borrow(),
        [
            ControlEvent::Open,
            ControlEvent::Selected(31),
            ControlEvent::Open,
            ControlEvent::Open,
            ControlEvent::Selected(1)
        ]
    );
}
