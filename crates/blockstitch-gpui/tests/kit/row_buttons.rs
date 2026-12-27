//! A row's buttons light under the pointer, "+" stays lit under its menu, the
//! menu eases open, and pictures paint on their buttons.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use blockstitch_gpui::canvas::{Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::layout::Kind;
use blockstitch_view::paint::theme;
use blockstitch_view::rows::Registry;
use blockstitch_view::scene::Item;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;

// 64 by 32.
const ICON: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='64' height='32'%3E%3Crect width='64' height='32' fill='red'/%3E%3C/svg%3E";

fn open(cx: &mut TestAppContext, scale: f64) -> (Entity<StitchCanvas>, &mut VisualTestContext) {
    let mut registry = Registry::default();
    registry.register_rows(HashMap::from([(
        "Open".into(),
        serde_json::from_value(json!({
            "head": [
                {"kind": "label", "text": "open"},
                {"kind": "button", "text": "App", "icon": "app-window", "image": "icon",
                 "action": "apps"},
                {"kind": "button", "icon": "settings", "action": "options"},
            ],
            "components": [{"key": "pick", "label": "which match", "icon": "list-ordered",
                "fresh": "x", "pieces": [{"kind": "label", "text": "pick"}]}],
        }))
        .unwrap(),
    )]));
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![json!({"id": "strand", "x": 40, "y": 40, "instructions": [
                    {"id": "open", "type": "Open", "icon": ICON}
                ]})],
                ..Default::default()
            },
            (900.0, 560.0),
            (0.0, 0.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    view.update(cx, |canvas, _| canvas.set_duration_scale(scale));
    cx.run_until_parked();
    (view, cx)
}

fn middle(
    view: &Entity<StitchCanvas>,
    cx: &mut VisualTestContext,
    pred: impl Fn(&Kind) -> bool,
) -> ((f64, f64, f64, f64), gpui::Point<gpui::Pixels>) {
    let r = cx.update(|_, app| view.read(app).node_rect(pred).unwrap());
    let at = point(px((r.0 + r.2 / 2.0) as f32), px((r.1 + r.3 / 2.0) as f32));
    (r, at)
}

/// The fill and border of the box at `r`.
fn look(
    view: &Entity<StitchCanvas>,
    cx: &mut VisualTestContext,
    r: (f64, f64, f64, f64),
) -> (String, Option<String>) {
    let items = cx.update(|_, app| view.read(app).items());
    items
        .iter()
        .rev()
        .find_map(|item| match item {
            Item::Rect {
                x,
                y,
                w,
                h,
                color,
                border,
                ..
            } if (x - r.0).abs() < 0.01 && (y - r.1).abs() < 0.01 && *w == r.2 && *h == r.3 => {
                Some((color.clone(), border.clone()))
            }
            _ => None,
        })
        .expect("a box there")
}

#[gpui::test]
fn a_button_lights_under_the_pointer_and_through_a_press(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, 0.0);
    let none = Modifiers::none();
    let away = point(px(800.0), px(500.0));
    let gear = |k: &Kind| matches!(k, Kind::Button { action: Some(a), .. } if a == "options");
    let (r, at) = middle(&view, cx, gear);
    cx.simulate_mouse_move(away, None, none);
    let rest = look(&view, cx, r);
    let lit = (
        theme("panelRaised", false).to_string(),
        Some(theme("accent", false).to_string()),
    );
    assert_ne!(rest, lit);
    cx.simulate_mouse_move(at, None, none);
    assert_eq!(look(&view, cx, r), lit);
    cx.simulate_mouse_down(at, MouseButton::Left, none);
    assert_eq!(look(&view, cx, r), lit);
    cx.simulate_mouse_up(at, MouseButton::Left, none);
    assert_eq!(look(&view, cx, r), lit);
    cx.simulate_mouse_move(away, None, none);
    assert_eq!(look(&view, cx, r), rest);
}

#[gpui::test]
fn the_plus_stays_lit_under_its_menu(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, 0.0);
    let none = Modifiers::none();
    let (r, at) = middle(&view, cx, |k| matches!(k, Kind::AddComponent(_)));
    let rest = look(&view, cx, r);
    cx.simulate_mouse_move(at, None, none);
    let lit = look(&view, cx, r);
    assert_ne!(rest, lit);
    cx.simulate_click(at, none);
    cx.simulate_mouse_move(point(px(800.0), px(500.0)), None, none);
    assert!(cx.update(|_, app| view.read(app).open_choice_menu().is_some()));
    assert_eq!(look(&view, cx, r), lit);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_move(point(px(801.0), px(500.0)), None, none);
    assert!(!cx.update(|_, app| view.read(app).open_choice_menu().is_some()));
    assert_eq!(look(&view, cx, r), rest);
}

#[gpui::test]
fn an_app_icon_paints_at_its_own_shape(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, 0.0);
    let items = cx.update(|_, app| view.read(app).items());
    let picture = items.iter().find_map(|item| match item {
        Item::Image { w, h, source, .. } if source == ICON => Some((*w, *h)),
        _ => None,
    });
    assert_eq!(picture, Some((52.0, 26.0)));
    // Decoding and drawing it must not trip GPUI.
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.update(|window, app| {
        window.refresh();
        window.draw(app).clear(app);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_menu_eases_open_at_the_animation_speed(cx: &mut TestAppContext) {
    for scale in [1.0, 0.0] {
        let (view, cx) = open(cx, scale);
        let (_, at) = middle(&view, cx, |k| matches!(k, Kind::AddComponent(_)));
        cx.simulate_click(at, Modifiers::none());
        let entered = |cx: &mut VisualTestContext| {
            cx.update(|window, app| {
                window.refresh();
                window.draw(app).clear(app);
                view.read(app)
                    .open_choice_menu()
                    .unwrap()
                    .read(app)
                    .entered()
            })
        };
        let first = entered(cx);
        if scale > 0.0 {
            assert!(first < 1.0, "{first}");
            std::thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(entered(cx), 1.0);
    }
}

#[gpui::test]
fn typing_a_space_in_a_placed_key_menu_leaves_the_block_in_place(cx: &mut TestAppContext) {
    let mut registry = Registry::default();
    registry.key_menus.push("Key".into());
    registry.register_rows(HashMap::from([(
        "Key".into(),
        serde_json::from_value(json!({
            "head":[{"kind":"dropdown","key":"key","options":[
                {"value":"space","label":"Space"},{"value":"right arrow","label":"Right arrow"}
            ]}]
        }))
        .unwrap(),
    )]));
    let (view, cx) = cx.add_window_view(|_, cx| {
        StitchCanvas::new(
            Rc::new(Kit::new(cx, false, None, vec![])),
            Rc::new(registry),
            Document {
                strands: vec![json!({"id":"s","x":40,"y":40,
                    "instructions":[{"id":"key","type":"Key","key":"space"}]})],
                ..Default::default()
            },
            (900., 560.),
            (0., 0.),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.), px(560.)));
    cx.run_until_parked();
    let (_, at) = middle(&view, cx, |k| matches!(k, Kind::Combo { .. }));
    cx.simulate_click(at, Modifiers::none());
    view.update(cx, |canvas, cx| canvas.set_current_block(Some("key"), cx));
    cx.run_until_parked();
    cx.simulate_input("right");
    cx.simulate_keystrokes("space");
    cx.simulate_input("arrow");
    cx.run_until_parked();
    cx.update(|_, app| {
        let canvas = view.read(app);
        assert!(!canvas.moving_with_keys());
        let menu = canvas.open_choice_menu().unwrap();
        assert_eq!(menu.read(app).highlighted, Some(1));
    });
}
