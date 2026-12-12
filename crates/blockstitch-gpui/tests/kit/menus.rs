//! StitchMenu's dividers (`MenuSeparator`): a short row that paints a line,
//! is skipped by the arrow keys and ignores the pointer.

use std::cell::RefCell;
use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::popups::{MenuEvent, StitchMenu};
use blockstitch_view::popups::{MENU_SEPARATOR, MenuItem};
use blockstitch_view::scene::Item;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px};

fn row(text: &str) -> MenuItem {
    MenuItem {
        text: text.into(),
        enabled: true,
        ..Default::default()
    }
}

fn items() -> Vec<MenuItem> {
    vec![
        row("Cut"),
        row("Copy"),
        MenuItem::separator(),
        row("Select all"),
    ]
}

fn open(
    cx: &mut TestAppContext,
) -> (
    Entity<StitchMenu>,
    Rc<RefCell<Vec<MenuEvent>>>,
    &mut VisualTestContext,
) {
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        StitchMenu::new(kit, items(), point(px(20.0), px(20.0)), window, cx)
    });
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&menu, move |_, ev: &MenuEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    (menu, seen, cx)
}

#[gpui::test]
fn a_separator_is_a_thin_line_between_rows(cx: &mut TestAppContext) {
    let kit = cx.update(|cx| Kit::new(cx, true, None, vec![]));
    let p = kit.painter();
    let b = p.menu_box(&items(), 0.0, 0.0, 220.0);
    assert_eq!(b.3, 3.0 * 34.0 + MENU_SEPARATOR + 10.0);
    // Select all sits below the divider, the divider is no row.
    assert_eq!(p.menu_row_at(&items(), b, 5.0 + 68.0 + 6.0), None);
    assert_eq!(p.menu_row_at(&items(), b, 5.0 + 68.0 + 13.0 + 1.0), Some(3));
    let mut out = vec![];
    p.paint_menu(&items(), b, None, &mut out);
    let lines: Vec<_> = out
        .iter()
        .filter(|i| matches!(i, Item::Rect { h, .. } if *h == 1.0))
        .collect();
    assert_eq!(lines.len(), 1, "one divider line");
    let Item::Rect { y, color, .. } = lines[0] else {
        unreachable!()
    };
    assert_eq!(
        (*y, color.as_str()),
        (5.0 + 68.0 + 6.0, p.c("border").as_str())
    );
    // No label for it.
    assert_eq!(out.iter().filter(|i| matches!(i, Item::Text(_))).count(), 3);
}

#[gpui::test]
fn the_keys_step_over_a_separator(cx: &mut TestAppContext) {
    let (menu, seen, cx) = open(cx);
    cx.simulate_keystrokes("down down down");
    assert_eq!(menu.read_with(cx, |m, _| m.highlighted), Some(3));
    cx.simulate_keystrokes("up");
    assert_eq!(menu.read_with(cx, |m, _| m.highlighted), Some(1));
    cx.simulate_keystrokes("down enter");
    assert_eq!(*seen.borrow(), [MenuEvent::Triggered(3), MenuEvent::Closed]);
}

#[gpui::test]
fn a_click_on_a_separator_does_nothing(cx: &mut TestAppContext) {
    let (_, seen, cx) = open(cx);
    let at = point(px(60.0), px(20.0 + 5.0 + 68.0 + 6.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    assert!(seen.borrow().is_empty());
    let at = point(px(60.0), px(20.0 + 5.0 + 68.0 + 13.0 + 17.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(*seen.borrow(), [MenuEvent::Triggered(3), MenuEvent::Closed]);
}
