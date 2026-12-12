//! A dock region with a tab strip, a folded rail, and a resizable inner edge.

use std::rc::Rc;

use blockstitch_view::scene::Item;
use gpui::{
    AnyView, Context, CursorStyle, EventEmitter, MouseButton, Render, Role, Window, canvas, div,
    prelude::*, px,
};

use crate::access::AccessNode;
use crate::controls::Kit;
use crate::popups::{Pointer, surface};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Bottom,
}

pub struct DockTab {
    pub title: String,
    pub icon: String,
    pub badge: Option<String>,
    pub panel: AnyView,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DockEvent {
    OpenRequested(bool),
    TabRequested(usize),
    ResizeRequested(f64),
}

pub struct StitchDock {
    kit: Rc<Kit>,
    pub edge: Edge,
    pub tabs: Vec<DockTab>,
    pub current_index: usize,
    pub open: bool,
    pub size: f64,
    pub min_size: f64,
    pub max_size: f64,
    pub hide_single_tab: bool,
    pub trailing: Option<AnyView>,
    resize: Option<(f64, f64)>,
    over_edge: bool,
}

impl EventEmitter<DockEvent> for StitchDock {}

impl StitchDock {
    pub fn new(kit: Rc<Kit>, edge: Edge, tabs: Vec<DockTab>) -> Self {
        Self {
            kit,
            edge,
            tabs,
            current_index: 0,
            open: true,
            size: 200.0,
            min_size: 120.0,
            max_size: 640.0,
            hide_single_tab: false,
            trailing: None,
            resize: None,
            over_edge: false,
        }
    }

    pub fn strip_size(&self) -> f64 {
        if self.edge == Edge::Bottom {
            30.0
        } else {
            34.0
        }
    }

    pub fn strip_shown(&self) -> bool {
        !(self.open && self.hide_single_tab && self.tabs.len() <= 1)
    }

    pub fn extent(&self) -> f64 {
        if self.open {
            self.size
        } else {
            self.strip_size()
        }
    }

    pub fn active_panel(&self) -> Option<&AnyView> {
        self.open
            .then(|| self.tabs.get(self.current_index))
            .flatten()
            .map(|tab| &tab.panel)
    }

    fn pick(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.open && index == self.current_index {
            self.open = false;
            self.resize = None;
            self.over_edge = false;
            cx.emit(DockEvent::OpenRequested(false));
        } else {
            self.current_index = index;
            cx.emit(DockEvent::TabRequested(index));
            if !self.open {
                self.open = true;
                cx.emit(DockEvent::OpenRequested(true));
            }
        }
        cx.notify();
    }

    fn resize_pointer(&mut self, pointer: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        let position = window.mouse_position();
        let along = f64::from(if self.edge == Edge::Bottom {
            position.y
        } else {
            position.x
        });
        match *pointer {
            Pointer::Down {
                inside,
                button: MouseButton::Left,
                ..
            } => {
                self.resize = inside.then_some((along, self.size));
                if inside {
                    cx.notify();
                }
            }
            Pointer::Move { inside, .. } => {
                if self.over_edge != inside {
                    self.over_edge = inside;
                    cx.notify();
                }
                if let Some((start, from)) = self.resize {
                    let direction = if self.edge == Edge::Left { 1.0 } else { -1.0 };
                    let size = (from + direction * (along - start))
                        .max(self.min_size)
                        .min(self.max_size);
                    if self.size != size {
                        self.size = size;
                        cx.emit(DockEvent::ResizeRequested(size));
                        cx.notify();
                    }
                }
            }
            Pointer::Up {
                button: MouseButton::Left,
                ..
            } => {
                if self.resize.take().is_some() {
                    cx.notify();
                }
            }
            _ => {}
        }
    }
}

impl Render for StitchDock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = &self.kit;
        let vertical = self.edge != Edge::Bottom;
        let rail = vertical && !self.open;
        let strip_size = px(self.strip_size() as f32);
        let strip_shown = self.strip_shown();
        let mut strip = AccessNode::new(Role::TabList, "")
            .apply(div().id("dock-tabs"))
            .flex_none()
            .flex()
            .gap(px(2.0))
            .px(px(4.0))
            .when(rail, |d| d.flex_col().h_full().pt(px(6.0)))
            .when(!rail, |d| d.h(strip_size).items_center())
            .when(self.open, |d| {
                d.border_b_1().border_color(kit.c("borderSoft"))
            });

        for (index, tab) in self.tabs.iter().enumerate() {
            let active = self.open && self.current_index == index;
            let tone = if active { "text" } else { "textDim" };
            let name = if tab.icon.is_empty() {
                "square"
            } else {
                &tab.icon
            };
            let icon = Item::Icon {
                x: 0.0,
                y: 0.0,
                w: 14.0,
                h: 14.0,
                name: name.into(),
                body: kit.icons.body(name).into(),
                color: kit.painter().c(tone),
                stroke_width: 2.0,
                filled: false,
                opacity: 1.0,
                rotation: 0.0,
            };
            let title = match &tab.badge {
                Some(badge) if !badge.is_empty() => format!("{}  {}", tab.title, badge),
                _ => tab.title.clone(),
            };
            let mut node = AccessNode::new(Role::Tab, title.clone());
            node.selected = Some(active);
            node.position = Some((index + 1, self.tabs.len()));
            strip = strip.child(
                node.apply(div().id(("dock-tab", index)))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .text_size(px(12.0))
                    .text_color(kit.c(tone))
                    .cursor_pointer()
                    .when(!active, |d| d.hover(|s| s.bg(kit.c("panelRaised"))))
                    .when(rail, |d| d.w(px(26.0)).h(px(26.0)).rounded(px(5.0)))
                    .when(!rail, |d| d.h_full().px(px(9.0)))
                    .when(active, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, cx| {
                                crate::paint_list(
                                    std::slice::from_ref(&icon),
                                    bounds.origin,
                                    window,
                                    cx,
                                );
                            },
                        )
                        .w(px(14.0))
                        .h(px(14.0)),
                    )
                    .when(!rail, |d| d.child(title))
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .w_full()
                                .h(px(2.0))
                                .bg(kit.c("accent")),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.pick(index, cx))),
            );
        }
        if self.open
            && let Some(trailing) = &self.trailing
        {
            strip = strip.child(div().ml_auto().child(trailing.clone()));
        }
        let resizer = div()
            .absolute()
            .when(vertical, |d| d.top_0().bottom_0().w(px(6.0)))
            .when(self.edge == Edge::Left, |d| d.right(px(-4.0)))
            .when(self.edge == Edge::Right, |d| d.left(px(-4.0)))
            .when(!vertical, |d| d.left_0().right_0().top(px(-4.0)).h(px(6.0)))
            .child(surface(
                vec![],
                cx.entity(),
                true,
                Some(if vertical {
                    CursorStyle::ResizeLeftRight
                } else {
                    CursorStyle::ResizeUpDown
                }),
                Self::resize_pointer,
            ))
            .when(self.over_edge || self.resize.is_some(), |d| {
                d.child(
                    div()
                        .absolute()
                        .bg(kit.c("accent"))
                        .when(vertical, |d| d.top_0().bottom_0().left(px(2.0)).w(px(2.0)))
                        .when(!vertical, |d| d.left_0().right_0().top(px(2.0)).h(px(2.0))),
                )
            });

        div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .font_family(crate::FONT_FAMILY)
            .when(vertical, |d| d.w(px(self.extent() as f32)).h_full())
            .when(!vertical, |d| d.h(px(self.extent() as f32)).w_full())
            .when(strip_shown, |d| d.child(strip))
            .children(self.active_panel().map(|panel| {
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(panel.clone())
            }))
            .when(self.open, |d| d.child(resizer))
    }
}
