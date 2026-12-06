//! The Stitch popups as GPUI views: StitchMenu, StitchDialog and StitchPage
//! (a combo box's list lives with its combo in `controls`). blockstitch-view
//! paints them; these run them like Qt Quick's Popup, Menu and Dialog.

use std::rc::Rc;

use blockstitch_view::popups::{Dialog, MenuItem, Page, Rect};
use blockstitch_view::scene::Item;
use gpui::{
    AnyView, App, Context, CursorStyle, DispatchPhase, Entity, EventEmitter, FocusHandle,
    Focusable, HitboxBehavior, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, Subscription, Window, anchored, canvas, deferred, div,
    point, prelude::*, px,
};

use crate::controls::{ControlEvent, Kit, StitchControl};
use crate::paint_list;

/// What the pointer did, in a surface's own coordinates.
#[derive(Debug, Clone, Copy)]
pub enum Pointer {
    Down {
        at: (f64, f64),
        inside: bool,
        count: usize,
        button: MouseButton,
    },
    Move {
        at: (f64, f64),
        inside: bool,
    },
    Up {
        at: (f64, f64),
        inside: bool,
        button: MouseButton,
    },
}

type Handler<V> = dyn Fn(&mut V, &Pointer, &mut Window, &mut Context<V>);

/// Paints `items` filling its box and reports the pointer to `on`, for every
/// press and move in the window, saying whether it was over the box. A
/// blocking surface hides what is under it from the pointer.
pub fn surface<V: 'static>(
    items: Vec<Item>,
    entity: Entity<V>,
    block: bool,
    cursor: Option<CursorStyle>,
    on: impl Fn(&mut V, &Pointer, &mut Window, &mut Context<V>) + 'static,
) -> impl IntoElement {
    let on: Rc<Handler<V>> = Rc::new(on);
    canvas(
        move |bounds, window, _| {
            let behavior = if block {
                HitboxBehavior::BlockMouse
            } else {
                HitboxBehavior::Normal
            };
            window.insert_hitbox(bounds, behavior)
        },
        move |bounds, hitbox, window, cx| {
            if let Some(c) = cursor {
                window.set_cursor_style(c, &hitbox);
            }
            paint_list(&items, bounds.origin, window, cx);
            let local = move |p: Point<Pixels>| {
                (
                    f64::from(p.x - bounds.origin.x),
                    f64::from(p.y - bounds.origin.y),
                )
            };
            let (e, f, hb) = (entity.clone(), on.clone(), hitbox.clone());
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let inside = hb.is_hovered(window);
                let p = Pointer::Down {
                    at: local(ev.position),
                    inside,
                    count: ev.click_count,
                    button: ev.button,
                };
                e.update(cx, |v, cx| f(v, &p, window, cx));
                if inside {
                    cx.stop_propagation();
                }
            });
            let (e, f, hb) = (entity.clone(), on.clone(), hitbox.clone());
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let p = Pointer::Move {
                        at: local(ev.position),
                        inside: hb.is_hovered(window),
                    };
                    e.update(cx, |v, cx| f(v, &p, window, cx));
                }
            });
            let (e, f, hb) = (entity.clone(), on.clone(), hitbox);
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let p = Pointer::Up {
                        at: local(ev.position),
                        inside: hb.is_hovered(window),
                        button: ev.button,
                    };
                    e.update(cx, |v, cx| f(v, &p, window, cx));
                }
            });
        },
    )
    .size_full()
}

/// What a menu tells its owner. It closes after `Triggered` too.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuEvent {
    Triggered(usize),
    Closed,
}

/// A StitchMenu open at a window point, until it emits `Closed`.
pub struct StitchMenu {
    kit: Rc<Kit>,
    pub items: Vec<MenuItem>,
    at: Point<Pixels>,
    pub highlighted: Option<usize>,
    focus: FocusHandle,
    open: bool,
}

impl EventEmitter<MenuEvent> for StitchMenu {}

impl Focusable for StitchMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StitchMenu {
    /// Opens at `at` and takes the keyboard, as Menu.popup() does.
    pub fn new(
        kit: Rc<Kit>,
        items: Vec<MenuItem>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        StitchMenu {
            kit,
            items,
            at,
            highlighted: None,
            focus,
            open: true,
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.open, false) {
            cx.emit(MenuEvent::Closed);
            cx.notify();
        }
    }

    fn trigger(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.items.get(i).is_some_and(|m| m.enabled) {
            cx.emit(MenuEvent::Triggered(i));
            self.close(cx);
        }
    }

    /// The next enabled row from `from`, wrapping like Menu's keys do.
    fn step(&self, down: bool) -> Option<usize> {
        let n = self.items.len();
        let mut i = self.highlighted;
        for _ in 0..n {
            let next = match (i, down) {
                (None, true) => 0,
                (None, false) => n - 1,
                (Some(j), true) => (j + 1) % n,
                (Some(j), false) => (j + n - 1) % n,
            };
            if self.items[next].enabled {
                return Some(next);
            }
            i = Some(next);
        }
        self.highlighted
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match ev.keystroke.key.as_str() {
            "down" | "up" if !self.items.is_empty() => {
                self.highlighted = self.step(ev.keystroke.key == "down");
            }
            "enter" | "space" => {
                if let Some(i) = self.highlighted {
                    self.trigger(i, cx);
                }
            }
            "escape" => self.close(cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn pointer(&mut self, p: &Pointer, b: Rect, cx: &mut Context<Self>) {
        let painter = self.kit.painter();
        match *p {
            Pointer::Move { at, inside } => {
                let row = inside
                    .then(|| painter.menu_row_at(&self.items, b, at.1))
                    .flatten()
                    .filter(|&i| self.items[i].enabled);
                if row != self.highlighted {
                    self.highlighted = row;
                    cx.notify();
                }
            }
            Pointer::Down { inside: false, .. } => self.close(cx),
            Pointer::Up {
                at,
                inside: true,
                button: MouseButton::Left,
            } => {
                if let Some(i) = painter.menu_row_at(&self.items, b, at.1) {
                    self.trigger(i, cx);
                }
            }
            _ => {}
        }
    }
}

impl Render for StitchMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let painter = self.kit.painter();
        let b = painter.menu_box(&self.items, 0.0, 0.0);
        let mut items = vec![];
        painter.paint_menu(&self.items, b, self.highlighted, &mut items);
        let entity = cx.entity();
        deferred(
            anchored().position(self.at).snap_to_window().child(
                div()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .w(px(b.2 as f32))
                    .h(px(b.3 as f32))
                    .child(surface(
                        items,
                        entity,
                        true,
                        Some(CursorStyle::PointingHand),
                        move |this: &mut Self, p, _, cx| this.pointer(p, b, cx),
                    )),
            ),
        )
        .with_priority(2)
        .into_any_element()
    }
}

/// What a dialog tells its owner: a footer button by index, or a reject
/// (Escape, the close button, a press outside).
#[derive(Debug, Clone, PartialEq)]
pub enum DialogEvent {
    Button(usize),
    Rejected,
}

/// A modal StitchDialog over the whole window, around host content.
pub struct StitchDialog {
    kit: Rc<Kit>,
    pub spec: Dialog,
    content: AnyView,
    buttons: Vec<Entity<StitchControl>>,
    close: Option<Entity<StitchControl>>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for StitchDialog {}

impl Focusable for StitchDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StitchDialog {
    pub fn new(
        kit: Rc<Kit>,
        spec: Dialog,
        content: AnyView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        use blockstitch_view::controls::Control;
        use blockstitch_view::paint::Painter;
        let mut subs = vec![];
        let mut button = |b, window: &mut Window, cx: &mut Context<Self>, ev: DialogEvent| {
            let k = kit.clone();
            let e = cx.new(|cx| StitchControl::new(Control::Button(b), k, window, cx));
            subs.push(cx.subscribe(&e, move |_, _, c: &ControlEvent, cx| {
                if *c == ControlEvent::Clicked {
                    cx.emit(ev.clone());
                }
            }));
            e
        };
        let buttons = spec
            .buttons
            .iter()
            .enumerate()
            .map(|(i, (t, primary))| {
                button(
                    Painter::dialog_button(t, *primary),
                    window,
                    cx,
                    DialogEvent::Button(i),
                )
            })
            .collect();
        let close = (spec.show_close && !spec.title.is_empty())
            .then(|| button(Painter::dialog_close(), window, cx, DialogEvent::Rejected));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        StitchDialog {
            kit,
            spec,
            content,
            buttons,
            close,
            focus,
            _subscriptions: subs,
        }
    }
}

fn place(r: Rect) -> gpui::Div {
    div()
        .absolute()
        .left(px(r.0 as f32))
        .top(px(r.1 as f32))
        .w(px(r.2 as f32))
        .h(px(r.3 as f32))
}

impl Render for StitchDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let (ww, wh) = (f64::from(vp.width), f64::from(vp.height));
        let painter = self.kit.painter();
        let mut back = vec![];
        let content = painter.paint_dialog_back(&self.spec, ww, wh, &mut back);
        let mut title = vec![];
        painter.paint_dialog_title(&self.spec, ww, wh, &mut title);
        let panel = painter.dialog_box(&self.spec, ww, wh);
        let boxes = painter.dialog_button_boxes(&self.spec, ww, wh);
        let close = painter.dialog_close_box(&self.spec, ww, wh);
        let entity = cx.entity();
        let inside_panel = move |(x, y): (f64, f64)| {
            x >= panel.0 && x < panel.0 + panel.2 && y >= panel.1 && y < panel.1 + panel.3
        };
        deferred(
            anchored().position(point(px(0.0), px(0.0))).child(
                div()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.emit(DialogEvent::Rejected);
                            cx.stop_propagation();
                        }
                    }))
                    .relative()
                    .w(px(ww as f32))
                    .h(px(wh as f32))
                    .child(place((0.0, 0.0, ww, wh)).child(surface(
                        back,
                        entity,
                        true,
                        None,
                        move |_: &mut Self, p, _, cx| {
                            // A modal popup closes on a press outside it.
                            if let Pointer::Down { at, .. } = *p
                                && !inside_panel(at)
                            {
                                cx.emit(DialogEvent::Rejected);
                            }
                        },
                    )))
                    .child(place(content).child(self.content.clone()))
                    .children(
                        self.buttons
                            .iter()
                            .zip(boxes)
                            .map(|(b, r)| place(r).child(b.clone())),
                    )
                    .child(
                        place((0.0, 0.0, ww, wh)).child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, cx| {
                                    paint_list(&title, bounds.origin, window, cx)
                                },
                            )
                            .size_full(),
                        ),
                    )
                    .children(
                        self.close
                            .clone()
                            .zip(close)
                            .map(|(c, r)| place(r).child(c)),
                    ),
            ),
        )
        .with_priority(1)
    }
}

/// A StitchPage: title, description and a column of host content.
pub struct StitchPage {
    kit: Rc<Kit>,
    pub page: Page,
    /// Its size; a page fills what its host gives it.
    pub size: (f64, f64),
    /// Each child, with its width (None fills the column) and height.
    pub children: Vec<(AnyView, Option<f64>, f64)>,
}

impl StitchPage {
    pub fn new(kit: Rc<Kit>, page: Page, size: (f64, f64)) -> Self {
        StitchPage {
            kit,
            page,
            size,
            children: vec![],
        }
    }
}

impl Render for StitchPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let painter = self.kit.painter();
        let b = (0.0, 0.0, self.size.0, self.size.1);
        let mut back = vec![];
        let content = painter.paint_page_back(&self.page, b, &mut back);
        let mut front = vec![];
        painter.paint_page_front(&self.page, b, &mut front);
        // GPUI clips the content div itself.
        back.retain(|i| !matches!(i, Item::Clip { .. }));
        front.retain(|i| !matches!(i, Item::Unclip));
        let mut y = 0.0;
        let column: Vec<_> = self
            .children
            .iter()
            .map(|(v, w, h)| {
                let r = (0.0, y, w.unwrap_or(content.2), *h);
                y += h + 12.0;
                place(r).child(v.clone())
            })
            .collect();
        let layer = |items: Vec<Item>| {
            place(b).child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| paint_list(&items, bounds.origin, window, cx),
                )
                .size_full(),
            )
        };
        div()
            .relative()
            .w(px(b.2 as f32))
            .h(px(b.3 as f32))
            .child(layer(back))
            .child(place(content).overflow_hidden().children(column))
            .child(layer(front))
    }
}
