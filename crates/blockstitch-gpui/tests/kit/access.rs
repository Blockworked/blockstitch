//! What the kit hands assistive technology: roles, names, values, states
//! and focus, read back from GPUI's accessibility tree.

use std::rc::Rc;

use blockstitch_gpui::controls::{ControlEvent, Kit, StitchControl};
use blockstitch_view::controls::Control;
use gpui::{
    AccessibleAction, AnyView, Context, Entity, Focusable, Render, Role, TestAppContext,
    VisualTestContext, Window, div, prelude::*,
};
use serde_json::{Value, json};

/// The last frame's tree, as GPUI's debug dump spells it.
pub fn tree(cx: &mut VisualTestContext) -> Value {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let text = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("a tree once a reader is on");
    serde_json::from_str(&text).unwrap()
}

/// Every node's `aria` part, with its dump key.
pub fn nodes(t: &Value) -> Vec<(String, Value)> {
    t["nodes"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v["aria"].clone()))
        .collect()
}

pub fn named<'a>(t: &'a Value, role: &str, label: &str) -> Option<&'a Value> {
    t["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|n| n["aria"]["role"] == role && n["aria"]["label"].as_str() == Some(label))
}

pub fn focused(t: &Value) -> Value {
    let key = t["active_descendant_focus"]
        .as_str()
        .or(t["gpui_focus"].as_str())
        .unwrap_or_default();
    t["nodes"][key]["aria"].clone()
}

fn actions(n: &Value) -> Vec<String> {
    n["aria"]["on_action"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

struct Row {
    controls: Vec<Entity<StitchControl>>,
}

impl Render for Row {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .children(self.controls.iter().map(|c| AnyView::from(c.clone())))
    }
}

fn open(
    cx: &mut TestAppContext,
    specs: Vec<Value>,
) -> (Vec<Entity<StitchControl>>, &mut VisualTestContext) {
    let (row, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let controls = specs
            .into_iter()
            .map(|s| {
                let c: Control = serde_json::from_value(s).unwrap();
                let kit = kit.clone();
                cx.new(|cx| StitchControl::new(c, kit, window, cx))
            })
            .collect();
        Row { controls }
    });
    cx.simulate_accessibility_activation();
    let controls = row.read_with(cx, |r, _| r.controls.clone());
    (controls, cx)
}

#[gpui::test]
fn buttons_name_themselves_and_say_when_they_are_off(cx: &mut TestAppContext) {
    let (c, cx) = open(
        cx,
        vec![
            json!({"type": "button", "props": {"text": "Save"}}),
            json!({"type": "button", "props": {"text": "Delete", "enabled": false}}),
            json!({"type": "button", "props": {"iconName": "x"}}),
        ],
    );
    cx.update(|_, cx| {
        c[2].update(cx, |b, cx| b.set_tooltip(Some("Close".into()), cx));
    });
    let t = tree(cx);
    let save = named(&t, "Button", "Save").expect("Save is exposed");
    assert!(actions(save).contains(&"Click".into()));
    let delete = named(&t, "Button", "Delete").expect("a disabled button is still read");
    assert!(
        !actions(delete).contains(&"Click".into()),
        "nothing offers to press a disabled button"
    );
    assert!(
        named(&t, "Button", "Close").is_some(),
        "an icon button takes its tooltip"
    );
    let node = c[1].read_with(cx, |b, _| b.access_node());
    assert!(node.disabled);
    assert!(c[1].read_with(cx, |b, _| b.reader_actions()).is_empty());
    assert!(!c[0].read_with(cx, |b, _| b.access_node()).disabled);
}

#[gpui::test]
fn a_host_name_wins_and_focus_moves_are_reported(cx: &mut TestAppContext) {
    let (c, cx) = open(
        cx,
        vec![
            json!({"type": "field", "props": {"text": "F8", "placeholderText": "Hotkey"}}),
            json!({"type": "switch", "props": {"name": "Grid", "checked": true}}),
        ],
    );
    cx.update(|window, cx| {
        c[1].update(cx, |s, cx| {
            s.set_accessible_name(Some("Show the grid".into()), cx);
            s.accessible_id = Some("grid-switch".into());
        });
        window.focus(&c[0].focus_handle(cx), cx);
    });
    let t = tree(cx);
    let f = focused(&t);
    assert_eq!(f["role"], "TextInput");
    assert_eq!(f["label"], "Hotkey");
    assert_eq!(f["value"], "F8");
    cx.update(|window, cx| window.focus(&c[1].focus_handle(cx), cx));
    let t = tree(cx);
    let f = focused(&t);
    assert_eq!(f["role"], "Switch");
    assert_eq!(f["label"], "Show the grid");
    assert_eq!(f["toggled"], "True");
    assert_eq!(
        c[1].read_with(cx, |s, _| s.access_node()).id.as_deref(),
        Some("grid-switch")
    );
}

#[gpui::test]
fn combos_sliders_and_secrets(cx: &mut TestAppContext) {
    let (c, cx) = open(
        cx,
        vec![
            json!({"type": "combo", "props": {"model": ["Left", "Right"], "currentIndex": 1}}),
            json!({"type": "slider", "props": {"value": 0.5, "stepSize": 0.25}}),
            json!({"type": "field", "props": {"text": "hunter2", "password": true, "placeholderText": "Token"}}),
            json!({"type": "check", "props": {"text": "Loop"}}),
        ],
    );
    let t = tree(cx);
    let combo = nodes(&t)
        .into_iter()
        .find(|(_, n)| n["role"] == "ComboBox")
        .unwrap()
        .1;
    assert_eq!(combo["value"], "Right");
    assert_eq!(combo["expanded"], false);
    let slider = nodes(&t)
        .into_iter()
        .find(|(_, n)| n["role"] == "Slider")
        .unwrap()
        .1;
    assert_eq!(slider["numeric_value"], 0.5);
    assert_eq!(slider["max_numeric_value"], 1.0);
    let secret = named(&t, "PasswordInput", "Token").unwrap();
    assert!(
        secret["aria"].get("value").is_none(),
        "a password never reaches the bus"
    );

    // The reader's actions do what the pointer does.
    let seen = Rc::new(std::cell::RefCell::new(vec![]));
    for control in &c {
        let s = seen.clone();
        cx.update(|_, cx| {
            cx.subscribe(control, move |_, ev: &ControlEvent, _| {
                s.borrow_mut().push(ev.clone())
            })
            .detach()
        });
    }
    cx.update(|window, cx| {
        c[1].update(cx, |s, cx| {
            s.accessible_action(AccessibleAction::Increment, None, window, cx)
        });
        c[3].update(cx, |s, cx| {
            s.accessible_action(AccessibleAction::Click, None, window, cx)
        });
        c[0].update(cx, |s, cx| {
            s.accessible_action(AccessibleAction::Expand, None, window, cx)
        });
    });
    assert_eq!(
        *seen.borrow(),
        [
            ControlEvent::Moved(0.75),
            ControlEvent::Toggled(true),
            ControlEvent::Open
        ]
    );
    let t = tree(cx);
    let combo = nodes(&t)
        .into_iter()
        .find(|(_, n)| n["role"] == "ComboBox")
        .unwrap()
        .1;
    assert_eq!(combo["expanded"], true);
    assert_eq!(
        c[0].read_with(cx, |s, _| s.access_node()).role,
        Role::ComboBox
    );
}

#[gpui::test]
fn a_reader_can_type_into_a_field(cx: &mut TestAppContext) {
    let (c, cx) = open(cx, vec![json!({"type": "field", "props": {"text": "old"}})]);
    let seen = Rc::new(std::cell::RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|window, cx| {
        cx.subscribe(&c[0], move |_, ev: &ControlEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
        let data = accesskit::ActionData::Value("new".into());
        c[0].update(cx, |f, cx| {
            f.accessible_action(AccessibleAction::SetValue, Some(&data), window, cx)
        });
    });
    assert_eq!(*seen.borrow(), [ControlEvent::Edited("new".into())]);
}
