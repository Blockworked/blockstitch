//! StitchDialog's host hooks on GPUI's test platform: footer buttons a host
//! disables, a close button it hides while busy, and the field it focuses
//! as the dialog opens.

use std::cell::RefCell;
use std::rc::Rc;

use blockstitch_gpui::controls::{Kit, StitchControl};
use blockstitch_gpui::popups::{DialogEvent, StitchDialog};
use blockstitch_view::controls::Control;
use blockstitch_view::popups::{Dialog, Rect};
use gpui::{
    Entity, Focusable, Modifiers, TestAppContext, VisualTestContext, point, prelude::*, px,
};

fn spec() -> Dialog {
    Dialog {
        title: "New macro".into(),
        show_close: true,
        width: 380.0,
        content_height: 34.0,
        buttons: vec![("Create".into(), true), ("Cancel".into(), false)],
    }
}

struct Opened<'a> {
    dialog: Entity<StitchDialog>,
    field: Entity<StitchControl>,
    seen: Rc<RefCell<Vec<DialogEvent>>>,
    cx: &'a mut VisualTestContext,
}

fn open(cx: &mut TestAppContext) -> Opened<'_> {
    let field = Rc::new(RefCell::new(None));
    let f = field.clone();
    let (dialog, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let control: Control =
            serde_json::from_value(serde_json::json!({"type": "field", "props": {"text": ""}}))
                .unwrap();
        let k = kit.clone();
        let c = cx.new(|cx| {
            let mut c = StitchControl::new(control, k, window, cx);
            c.size = Some((336.0, 34.0));
            c
        });
        *f.borrow_mut() = Some(c.clone());
        StitchDialog::new(kit, spec(), c.into(), window, cx)
    });
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&dialog, move |_, ev: &DialogEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    let field = field.borrow_mut().take().unwrap();
    Opened {
        dialog,
        field,
        seen,
        cx,
    }
}

impl Opened<'_> {
    /// The footer buttons' and close button's boxes in this window.
    fn boxes(&mut self) -> (Vec<Rect>, Option<Rect>) {
        let dialog = self.dialog.clone();
        self.cx.update(|window, cx| {
            let vp = window.viewport_size();
            let (ww, wh) = (f64::from(vp.width), f64::from(vp.height));
            let kit = Kit::new(cx, true, None, vec![]);
            let p = kit.painter();
            let d = dialog.read(cx);
            (
                p.dialog_button_boxes(&d.spec, ww, wh),
                p.dialog_close_box(&d.spec, ww, wh),
            )
        })
    }

    fn click(&mut self, r: Rect) {
        let at = point(px((r.0 + r.2 / 2.0) as f32), px((r.1 + r.3 / 2.0) as f32));
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_click(at, Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn a_disabled_footer_button_ignores_clicks(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.dialog
        .update(o.cx, |d, cx| d.set_button_enabled(0, false, cx));
    let (buttons, _) = o.boxes();
    o.click(buttons[0]);
    assert!(
        o.seen.borrow().is_empty(),
        "Create stays off without a title"
    );
    o.dialog
        .update(o.cx, |d, cx| d.set_button_enabled(0, true, cx));
    o.click(buttons[0]);
    assert_eq!(*o.seen.borrow(), [DialogEvent::Button(0)]);
}

#[gpui::test]
fn the_close_button_hides_while_busy(cx: &mut TestAppContext) {
    let mut o = open(cx);
    let (_, close) = o.boxes();
    let close = close.unwrap();
    o.cx.update(|window, cx| {
        o.dialog
            .update(cx, |d, cx| d.set_show_close(false, window, cx))
    });
    assert_eq!(o.boxes().1, None);
    // Where it was is now the panel, which takes the press.
    o.click(close);
    assert!(o.seen.borrow().is_empty());
    o.cx.update(|window, cx| {
        o.dialog
            .update(cx, |d, cx| d.set_show_close(true, window, cx))
    });
    o.click(close);
    assert_eq!(*o.seen.borrow(), [DialogEvent::Rejected]);
}

#[gpui::test]
fn a_host_field_takes_the_keyboard_on_open(cx: &mut TestAppContext) {
    let field = Rc::new(RefCell::new(None));
    let f = field.clone();
    let (dialog, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let control: Control =
            serde_json::from_value(serde_json::json!({"type": "field", "props": {"text": ""}}))
                .unwrap();
        let k = kit.clone();
        let c = cx.new(|cx| StitchControl::new(control, k, window, cx));
        *f.borrow_mut() = Some(c.clone());
        let mut d = StitchDialog::new(kit, spec(), c.clone().into(), window, cx);
        d.focus_on_open(c.focus_handle(cx));
        d
    });
    cx.run_until_parked();
    let field = field.borrow_mut().take().unwrap();
    let focused = cx.update(|window, cx| field.focus_handle(cx).is_focused(window));
    assert!(focused, "the field has the keyboard, not the dialog");
    cx.simulate_input("Farm");
    assert_eq!(field.read_with(cx, |c, _| c.text()).unwrap(), "Farm");
    // Escape still reaches the dialog from the field.
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&dialog, move |_, ev: &DialogEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(*seen.borrow(), [DialogEvent::Rejected]);
}

#[gpui::test]
fn without_focus_on_open_the_dialog_keeps_the_keyboard(cx: &mut TestAppContext) {
    let o = open(cx);
    let (dialog, field) = (o.dialog.clone(), o.field.clone());
    let (d, f) = o.cx.update(|window, cx| {
        (
            dialog.focus_handle(cx).is_focused(window),
            field.focus_handle(cx).is_focused(window),
        )
    });
    assert!(d && !f);
}

#[gpui::test]
fn a_danger_footer_button_draws_red_and_still_clicks(cx: &mut TestAppContext) {
    use blockstitch_gpui::popups::DialogEvent;
    let mut o = open(cx);
    o.dialog
        .update(o.cx, |d, cx| d.set_button_danger(0, true, cx));
    let button = o.dialog.read_with(o.cx, |d, _| d.footer_button(0).unwrap());
    let Control::Button(b) = button.read_with(o.cx, |c, _| c.control.clone()) else {
        panic!()
    };
    assert!(
        b.danger && !b.primary,
        "red outline and label, no accent fill"
    );
    let (buttons, _) = o.boxes();
    o.click(buttons[0]);
    assert_eq!(*o.seen.borrow(), [DialogEvent::Button(0)]);
    // Back to the accept role's primary look.
    o.dialog
        .update(o.cx, |d, cx| d.set_button_danger(0, false, cx));
    let Control::Button(b) = button.read_with(o.cx, |c, _| c.control.clone()) else {
        panic!()
    };
    assert!(!b.danger && b.primary);
}
