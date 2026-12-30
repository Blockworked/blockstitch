//! The Stitch popups as GPUI views: StitchMenu, StitchDialog and StitchPage
//! (a combo box's list lives with its combo in `controls`). blockstitch-view
//! paints them; these run them like Qt Quick's Popup, Menu and Dialog.

mod choices;
pub(crate) use choices::Trigger;

use std::rc::Rc;
use web_time::Instant;

use blockstitch_view::popups::{Dialog, MENU_WIDTH, MenuItem, Page, Rect, scroll_handle};
use blockstitch_view::scene::{Item, transform};
use blockstitch_view::scroll::{SmoothScroll, View};
use gpui::{
    AccessibleAction, AnyView, App, Context, CursorStyle, DispatchPhase, Entity, EventEmitter,
    FocusHandle, Focusable, HitboxBehavior, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Role, ScrollEvent, Subscription, Window,
    anchored, canvas, deferred, div, point, prelude::*, px,
};

use crate::access::{AccessNode, spot};
use crate::controls::{ControlEvent, Kit, StitchControl};
use crate::paint_list;
use crate::scroll::{
    LINE_HEIGHT, LIST_TOUCHPAD_BASE, glide, pan, scroll_pixels_with_base,
};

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
    options: Option<choices::Options>,
    kit: Rc<Kit>,
    pub items: Vec<MenuItem>,
    at: Point<Pixels>,
    pub highlighted: Option<usize>,
    /// Its width: `MENU_WIDTH` unless the host sets one (Qt's `width`).
    pub width: f64,
    /// Its name for assistive technology ("Block menu"), if any.
    pub accessible_name: Option<String>,
    focus: FocusHandle,
    open: bool,
    /// When it first painted, for its enter transition.
    shown: Option<Instant>,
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
            options: None,
            kit,
            items,
            at,
            highlighted: None,
            width: MENU_WIDTH,
            accessible_name: None,
            focus,
            open: true,
            shown: None,
        }
    }

    /// How open it is, 0 to 1: `Motion.normal`, eased out from its first paint.
    pub fn entered(&self) -> f64 {
        let duration = blockstitch_view::tokens::motion::NORMAL * self.kit.duration_scale.get();
        if duration <= 0.0 {
            return 1.0;
        }
        let Some(start) = self.shown else {
            return 0.0;
        };
        blockstitch_view::motion::out_cubic(start.elapsed().as_secs_f64() * 1000.0 / duration)
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.open, false) {
            cx.emit(MenuEvent::Closed);
            cx.notify();
        }
    }

    fn trigger(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.items.get(i).is_some_and(MenuItem::selectable) {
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
            if self.items[next].selectable() {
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
                    .filter(|&i| self.items[i].selectable());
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        if self.options.is_some() {
            return self.render_options(window, cx);
        }
        self.shown.get_or_insert_with(Instant::now);
        let entered = self.entered();
        let painter = self.kit.painter();
        let b = painter.menu_box(&self.items, 0.0, 0.0, self.width);
        let mut items = vec![];
        painter.paint_menu(&self.items, b, self.highlighted, &mut items);
        if entered < 1.0 {
            // Grows out of the corner it opened from while fading in.
            items = transform(&items, 0.92 + 0.08 * entered, 0.0, 0.0);
            for item in &mut items {
                item.fade(entered);
            }
            window.request_animation_frame();
        }
        let rows = painter.menu_rows(&self.items, b);
        let entity = cx.entity();
        let menu = AccessNode::new(Role::Menu, self.accessible_name.clone().unwrap_or_default());
        let count = rows.iter().flatten().count();
        let spots = rows
            .into_iter()
            .enumerate()
            .filter_map(|(i, r)| Some((i, r?)))
            .enumerate()
            .map(|(at, (i, r))| {
                let item = &self.items[i];
                let mut n = AccessNode::new(Role::MenuItem, item.text.clone());
                n.disabled = !item.enabled;
                n.shortcut = Some(item.shortcut_text.clone());
                n.position = Some((at + 1, count));
                let lit = self.highlighted == Some(i);
                let mut el = n
                    .apply(spot(("menu-item", i), r))
                    .when(lit, |e| e.aria_active_descendant());
                if item.selectable() {
                    let this = cx.entity().downgrade();
                    el = el.on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                        let _ = this.update(cx, |m, cx| m.trigger(i, cx));
                    });
                }
                el
            })
            .collect::<Vec<_>>();
        deferred(
            anchored().position(self.at).snap_to_window().child(
                menu.apply(div().id("stitch-menu"))
                    .relative()
                    .children(spots)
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
    buttons: Vec<(Entity<StitchControl>, Subscription)>,
    close: Option<(Entity<StitchControl>, Subscription)>,
    focus: FocusHandle,
    /// What takes the keyboard once the dialog first paints (`onOpened`).
    open_focus: Option<FocusHandle>,
    /// How far the dim stays inside the window, and its corner radius: a
    /// frame's shadow margin and corners (Blockwork's AppDialog).
    pub dim_margin: f64,
    pub dim_radius: f64,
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
        use blockstitch_view::paint::Painter;
        let buttons = spec
            .buttons
            .iter()
            .enumerate()
            .map(|(i, (t, primary))| {
                Self::button(
                    &kit,
                    Painter::dialog_button(t, *primary),
                    DialogEvent::Button(i),
                    window,
                    cx,
                )
            })
            .collect();
        let close =
            (spec.show_close && !spec.title.is_empty()).then(|| Self::new_close(&kit, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        StitchDialog {
            kit,
            spec,
            content,
            buttons,
            close,
            focus,
            open_focus: None,
            dim_margin: 0.0,
            dim_radius: 0.0,
        }
    }

    fn button(
        kit: &Rc<Kit>,
        b: blockstitch_view::controls::Button,
        ev: DialogEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<StitchControl>, Subscription) {
        use blockstitch_view::controls::Control;
        let k = kit.clone();
        let e = cx.new(|cx| StitchControl::new(Control::Button(b), k, window, cx));
        let sub = cx.subscribe(&e, move |_, _, c: &ControlEvent, cx| {
            if *c == ControlEvent::Clicked {
                cx.emit(ev.clone());
            }
        });
        (e, sub)
    }

    fn new_close(
        kit: &Rc<Kit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<StitchControl>, Subscription) {
        use blockstitch_view::paint::Painter;
        let (e, sub) = Self::button(
            kit,
            Painter::dialog_close(),
            DialogEvent::Rejected,
            window,
            cx,
        );
        e.update(cx, |c, _| c.accessible_name = Some("Close".into()));
        (e, sub)
    }

    /// The close button, to rename it for a reader (it says "Close").
    pub fn close_button(&self) -> Option<Entity<StitchControl>> {
        self.close.as_ref().map(|(c, _)| c.clone())
    }

    /// Enables or disables footer button `index`, as binding a standard
    /// button's `enabled` does (OK off until a title is typed).
    pub fn set_button_enabled(&mut self, index: usize, enabled: bool, cx: &mut Context<Self>) {
        use blockstitch_view::controls::Control;
        let Some((button, _)) = self.buttons.get(index) else {
            return;
        };
        button.update(cx, |c, cx| {
            if let Control::Button(b) = &mut c.control
                && b.enabled != enabled
            {
                b.enabled = enabled;
                cx.notify();
            }
        });
    }

    /// Footer button `index`, left to right.
    pub fn footer_button(&self, index: usize) -> Option<Entity<StitchControl>> {
        self.buttons.get(index).map(|(b, _)| b.clone())
    }

    /// Draws footer button `index` as destructive (`StitchButton.danger`):
    /// a `danger` outline and label, never the accent fill.
    pub fn set_button_danger(&mut self, index: usize, danger: bool, cx: &mut Context<Self>) {
        use blockstitch_view::controls::Control;
        let primary = self.spec.buttons.get(index).is_some_and(|b| b.1);
        let Some((button, _)) = self.buttons.get(index) else {
            return;
        };
        button.update(cx, |c, cx| {
            if let Control::Button(b) = &mut c.control
                && b.danger != danger
            {
                b.danger = danger;
                b.primary = primary && !danger;
                cx.notify();
            }
        });
    }

    /// Shows or hides the close button (`showClose: !busy`).
    pub fn set_show_close(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.spec.show_close = show;
        let wanted = show && !self.spec.title.is_empty();
        if wanted && self.close.is_none() {
            self.close = Some(Self::new_close(&self.kit, window, cx));
        } else if !wanted {
            self.close = None;
        }
        cx.notify();
    }

    /// Gives `handle` the keyboard once the dialog opens, as a dialog's
    /// `onOpened: field.forceActiveFocus()` does.
    pub fn focus_on_open(&mut self, handle: FocusHandle) {
        self.open_focus = Some(handle);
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
        let content = painter.paint_dialog_back_inset(
            &self.spec,
            ww,
            wh,
            (self.dim_margin, self.dim_radius),
            &mut back,
        );
        if let Some(handle) = self.open_focus.take() {
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }
        let mut title = vec![];
        painter.paint_dialog_title(&self.spec, ww, wh, &mut title);
        let panel = painter.dialog_box(&self.spec, ww, wh);
        let boxes = painter.dialog_button_boxes(&self.spec, ww, wh);
        let close = painter.dialog_close_box(&self.spec, ww, wh);
        let entity = cx.entity();
        let inside_panel = move |(x, y): (f64, f64)| {
            x >= panel.0 && x < panel.0 + panel.2 && y >= panel.1 && y < panel.1 + panel.3
        };
        let mut node = AccessNode::new(Role::Dialog, self.spec.title.clone());
        node.modal = true;
        // The title is also a heading, where it paints.
        let heading = title.iter().find_map(|i| match i {
            Item::Text(t) => {
                let mut n = AccessNode::new(Role::Heading, t.text.clone());
                n.level = Some(1);
                Some(n.apply(spot("dialog-title", (t.x, t.y, t.w, t.h))))
            }
            _ => None,
        });
        deferred(
            anchored().position(point(px(0.0), px(0.0))).child(
                node.apply(div().id("stitch-dialog"))
                    .children(heading)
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
                            .map(|((b, _), r)| place(r).child(b.clone())),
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
                            .as_ref()
                            .map(|(c, _)| c.clone())
                            .zip(close)
                            .map(|(c, r)| place(r).child(c)),
                    ),
            ),
        )
        .with_priority(1)
    }
}

/// A StitchPage with fixed chrome around a scrolling column of host views.
pub struct StitchPage {
    kit: Rc<Kit>,
    pub page: Page,
    /// Its size; a page fills what its host gives it.
    pub size: (f64, f64),
    /// Each child, with its width (None fills the column) and height.
    pub children: Vec<(AnyView, Option<f64>, f64)>,
    pub footer: Option<(AnyView, f64)>,
    pub duration_scale: f64,
    viewport: Option<(Entity<PageColumn>, Entity<StitchScroll>)>,
    focus: std::collections::HashMap<gpui::EntityId, (FocusHandle, Subscription)>,
}

#[derive(Default)]
struct PageColumn {
    children: Vec<(AnyView, FocusHandle, Rect)>,
}

impl Render for PageColumn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().relative().w_full().children(
            self.children
                .iter()
                .map(|(view, focus, rect)| place(*rect).track_focus(focus).child(view.clone())),
        )
    }
}

impl StitchPage {
    pub fn new(kit: Rc<Kit>, page: Page, size: (f64, f64)) -> Self {
        StitchPage {
            kit,
            page,
            size,
            children: vec![],
            footer: None,
            duration_scale: 1.0,
            viewport: None,
            focus: Default::default(),
        }
    }

    pub fn scroll_offset(&self, cx: &App) -> f64 {
        self.viewport
            .as_ref()
            .map_or(0.0, |(_, scroll)| scroll.read(cx).offset())
    }

    fn reveal_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((column, scroll)) = &self.viewport else {
            return;
        };
        let Some((_, _, (_, top, _, height))) = column
            .read(cx)
            .children
            .iter()
            .find(|(_, focus, _)| focus.contains_focused(window, cx))
        else {
            return;
        };
        let (top, height) = (*top, *height);
        scroll.update(cx, |scroll, cx| {
            let offset = scroll.offset();
            let viewport = scroll.size.1;
            let bottom = top + height.min(viewport);
            let next = if top < offset {
                top
            } else {
                offset.max(bottom - viewport)
            };
            if next != offset {
                scroll.scroll_to(next, false, cx);
            }
        });
    }
}

impl Render for StitchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let painter = self.kit.painter();
        let b = (0.0, 0.0, self.size.0, self.size.1);
        let mut back = vec![];
        let mut content = painter.paint_page_back(&self.page, b, &mut back);
        let mut front = vec![];
        painter.paint_page_front(&self.page, b, &mut front);
        back.retain(|i| !matches!(i, Item::Clip { .. }));
        front.retain(|i| !matches!(i, Item::Unclip));
        let footer = self.footer.as_ref().map(|(view, height)| {
            content.3 = (content.3 - height).max(0.0);
            place((0.0, b.3 - height, b.2, *height)).child(view.clone())
        });
        self.focus
            .retain(|id, _| self.children.iter().any(|(v, _, _)| v.entity_id() == *id));
        let mut y = 0.0;
        let rows: Vec<_> = self
            .children
            .iter()
            .map(|(view, width, height)| {
                let (handle, _) = self.focus.entry(view.entity_id()).or_insert_with(|| {
                    let focus = cx.focus_handle();
                    let subscription = cx.on_focus_in(&focus, window, Self::reveal_focus);
                    (focus, subscription)
                });
                let rect = (0.0, y, width.unwrap_or(content.2).min(content.2), *height);
                y += height + 12.0;
                (view.clone(), handle.clone(), rect)
            })
            .collect();
        let height = (y - 12.0).max(0.0);
        let size = (content.2, content.3);
        let (column, scroll) = self
            .viewport
            .get_or_insert_with(|| {
                let column = cx.new(|_| PageColumn::default());
                let scroll = cx.new(|_| {
                    StitchScroll::new(self.kit.clone(), column.clone().into(), size, height)
                });
                (column, scroll)
            })
            .clone();
        let changed = column.read(cx).children != rows;
        if changed {
            column.update(cx, |column, cx| {
                column.children = rows;
                cx.notify();
            });
        }
        let viewport_changed = scroll.read(cx).size != size;
        if scroll.read(cx).scroll.speed != self.duration_scale {
            scroll.update(cx, |scroll, _| {
                scroll.set_duration_scale(self.duration_scale)
            });
        }
        if changed || viewport_changed {
            scroll.update(cx, |scroll, cx| {
                scroll.size = size;
                scroll.view.width = size.0;
                scroll.view.height = size.1;
                scroll.view.content_width = size.0;
                scroll.set_content_height(height, cx);
            });
            self.reveal_focus(window, cx);
        }
        // The title as a heading, the description as text.
        let page = &self.page;
        let text_at = |want: &str| {
            back.iter().chain(&front).find_map(|i| match i {
                Item::Text(t) if !want.is_empty() && t.text == want => Some((t.x, t.y, t.w, t.h)),
                _ => None,
            })
        };
        let title = text_at(&page.title).map(|r| {
            let mut n = AccessNode::new(Role::Heading, page.title.clone());
            n.level = Some(1);
            n.apply(spot("page-title", r))
        });
        let description = text_at(&page.description).map(|r| {
            AccessNode::new(Role::Label, page.description.clone())
                .apply(spot("page-description", r))
        });
        let texts = title.into_iter().chain(description);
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
            .child(place(content).child(scroll))
            .child(layer(front))
            .children(texts)
            .children(footer)
    }
}

/// How long a scroll bar stays after scrolling stops, then fades (Basic).
const BAR_HOLD: f64 = 0.45;
const BAR_FADE: f64 = 0.2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollAxis {
    Horizontal,
    Vertical,
}

impl ScrollAxis {
    fn along(self, x: f64, y: f64) -> f64 {
        match self {
            Self::Horizontal => x,
            Self::Vertical => y,
        }
    }
}

/// StitchScrollView / StitchListView: host content panned by WheelPan's
/// smooth wheel, with the Basic style's scroll bar.
pub struct StitchScroll {
    kit: Rc<Kit>,
    content: AnyView,
    pub size: (f64, f64),
    view: View,
    scroll: SmoothScroll,
    last_frame: Option<Instant>,
    /// When the bar last had a reason to show.
    active: Option<Instant>,
    over_bar: Option<ScrollAxis>,
    /// ScrollBar.AlwaysOn: the bar never fades.
    pub always_on: bool,
    /// A handle drag: where it started and the offset then.
    drag: Option<(ScrollAxis, f64, f64)>,
}

impl StitchScroll {
    pub fn new(kit: Rc<Kit>, content: AnyView, size: (f64, f64), content_height: f64) -> Self {
        StitchScroll {
            kit,
            content,
            size,
            view: View {
                content_height,
                content_width: size.0,
                width: size.0,
                height: size.1,
                ..View::default()
            },
            scroll: SmoothScroll::default(),
            last_frame: None,
            active: None,
            over_bar: None,
            always_on: false,
            drag: None,
        }
    }

    pub fn offset(&self) -> f64 {
        self.view.content_y
    }

    pub fn offsets(&self) -> (f64, f64) {
        (self.view.content_x, self.view.content_y)
    }

    pub fn set_content_width(&mut self, width: f64, cx: &mut Context<Self>) {
        self.view.content_width = width;
        let x = self.view.content_x;
        self.scroll
            .scroll_to(&mut self.view, x, f64::NAN, false, 0.0, 0.0);
        cx.notify();
    }

    pub fn set_duration_scale(&mut self, scale: f64) {
        self.scroll.speed = scale;
    }

    pub fn set_content_height(&mut self, h: f64, cx: &mut Context<Self>) {
        self.view.content_height = h;
        self.scroll_to(self.view.content_y, false, cx);
    }

    /// Jumps or glides to `y`, clamped.
    pub fn scroll_to(&mut self, y: f64, smooth: bool, cx: &mut Context<Self>) {
        self.scroll
            .scroll_to(&mut self.view, f64::NAN, y, smooth, 0.0, 0.0);
        self.active = Some(Instant::now());
        cx.notify();
    }

    fn wheel(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let d = scroll_pixels_with_base(
            ev,
            LINE_HEIGHT,
            cx.compositor_name(),
            LIST_TOUCHPAD_BASE,
        );
        let (dx, dy) = (f64::from(d.x), f64::from(d.y));
        if (dx != 0.0 && self.view.content_width > self.view.width)
            || (dy != 0.0 && self.view.content_height > self.view.height)
        {
            let compositor = cx.compositor_name();
            let animate = glide(ev, compositor);
            pan(
                &mut self.scroll,
                &mut self.view,
                dx,
                dy,
                ev,
                compositor,
                animate,
            );
            self.active = Some(Instant::now());
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Steps glides; true while anything moves or fades.
    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f64());
        self.last_frame = Some(now);
        if self.scroll.running() {
            self.scroll.tick(&mut self.view, dt);
            self.active = Some(now);
        } else {
            self.last_frame = None;
        }
        if self.over_bar.is_some() || self.drag.is_some() {
            self.active = Some(now);
        }
        self.scroll.running()
            || (!self.always_on
                && self.over_bar.is_none()
                && self.drag.is_none()
                && self.bar_opacity() > 0.0)
    }

    fn bar_opacity(&self) -> f64 {
        if self.always_on {
            return 0.75;
        }
        let Some(t) = self.active else { return 0.0 };
        let idle = t.elapsed().as_secs_f64() - BAR_HOLD;
        if idle <= 0.0 {
            0.75
        } else {
            0.75 * (1.0 - idle / BAR_FADE).max(0.0)
        }
    }

    fn axis_metrics(&self, axis: ScrollAxis) -> (f64, f64, f64) {
        (
            axis.along(self.view.width, self.view.height),
            axis.along(self.view.content_width, self.view.content_height),
            axis.along(self.view.content_x, self.view.content_y),
        )
    }

    fn bar_pointer(&mut self, axis: ScrollAxis, p: &Pointer, cx: &mut Context<Self>) {
        let (extent, content, offset) = self.axis_metrics(axis);
        let handle = scroll_handle((0.0, 0.0, 10.0, extent), content, offset);
        let scroll_to = |this: &mut Self, to, smooth| {
            let (x, y) = match axis {
                ScrollAxis::Horizontal => (to, f64::NAN),
                ScrollAxis::Vertical => (f64::NAN, to),
            };
            this.scroll
                .scroll_to(&mut this.view, x, y, smooth, 0.0, 0.0);
        };
        match *p {
            Pointer::Move { at, inside } => {
                if inside && self.over_bar != Some(axis) {
                    self.over_bar = Some(axis);
                    cx.notify();
                } else if !inside && self.over_bar == Some(axis) {
                    self.over_bar = None;
                    self.active = Some(Instant::now());
                    cx.notify();
                }
                if let (Some((held, start, from)), Some(h)) = (self.drag, handle)
                    && held == axis
                {
                    let room = extent - 4.0 - h.3;
                    if room > 0.0 {
                        let delta = axis.along(at.0, at.1) - start;
                        scroll_to(self, from + delta / room * (content - extent), false);
                        cx.notify();
                    }
                }
            }
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(h) = handle {
                    let pos = axis.along(at.0, at.1);
                    if pos >= h.1 && pos < h.1 + h.3 {
                        self.drag = Some((axis, pos, offset));
                    } else {
                        let page = extent * if pos < h.1 { -1.0 } else { 1.0 };
                        scroll_to(self, offset + page, true);
                    }
                    self.active = Some(Instant::now());
                    cx.notify();
                }
            }
            Pointer::Up {
                button: MouseButton::Left,
                ..
            } if self.drag.is_some_and(|(held, ..)| held == axis) => {
                self.drag = None;
                self.active = Some(Instant::now());
                cx.notify();
            }
            _ => {}
        }
    }
}

impl Render for StitchScroll {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (w, h) = self.size;
        if (self.view.width, self.view.height) != self.size {
            self.view.width = w;
            self.view.height = h;
            let (x, y) = self.offsets();
            self.scroll.scroll_to(&mut self.view, x, y, false, 0.0, 0.0);
        }
        if self.tick() {
            window.request_animation_frame();
        }
        let bars = [ScrollAxis::Horizontal, ScrollAxis::Vertical]
            .into_iter()
            .filter_map(|axis| {
                let (extent, content, offset) = self.axis_metrics(axis);
                if content <= extent {
                    return None;
                }
                let mut items = vec![];
                self.kit.painter().paint_scroll_bar(
                    (0.0, 0.0, 10.0, extent),
                    content,
                    offset,
                    self.drag.is_some_and(|(held, ..)| held == axis),
                    self.bar_opacity(),
                    &mut items,
                );
                let bounds = match axis {
                    ScrollAxis::Horizontal => {
                        for item in &mut items {
                            if let Item::Rect { x, y, w, h, .. } = item {
                                std::mem::swap(x, y);
                                std::mem::swap(w, h);
                            }
                        }
                        (0.0, h - 10.0, w, 10.0)
                    }
                    ScrollAxis::Vertical => (w - 10.0, 0.0, 10.0, h),
                };
                Some(place(bounds).child(surface(
                    items,
                    cx.entity(),
                    false,
                    None,
                    move |this: &mut Self, p, _, cx| this.bar_pointer(axis, p, cx),
                )))
            })
            .collect::<Vec<_>>();
        div()
            .relative()
            .w(px(w as f32))
            .h(px(h as f32))
            .overflow_hidden()
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.wheel(ev, cx)))
            .child(
                div()
                    .absolute()
                    .left(px(-self.view.content_x as f32))
                    .top(px(-self.view.content_y as f32))
                    .w(px(self.view.content_width.max(w) as f32))
                    .child(self.content.clone()),
            )
            .children(bars)
    }
}
