//! StitchList: a StitchListView of hairline rows that takes the keyboard
//! (a language list): arrows, Home/End and the page keys move the current
//! row, Enter or Space activates it. Placeholder rows only hold a hint.
//! A host can add a header row and a part at each row's end (`row_end`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, Render, Role, ScrollHandle, SharedString, Window, div, prelude::*,
    px,
};

use crate::access::AccessNode;
use crate::controls::Kit;

/// One row: its label, an optional dim note on the right, and whether it
/// is a hint ("Choose a window") that can't be chosen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListRow {
    pub text: String,
    pub detail: String,
    pub placeholder: bool,
}

impl ListRow {
    pub fn new(text: impl Into<String>) -> Self {
        ListRow {
            text: text.into(),
            ..Default::default()
        }
    }
    pub fn placeholder(text: impl Into<String>) -> Self {
        ListRow {
            text: text.into(),
            placeholder: true,
            ..Default::default()
        }
    }
}

/// The row above the list ("Language", "Completeness"): a column title
/// and a dim note over the detail column, then a hairline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListHeader {
    pub text: String,
    pub detail: String,
}

/// Draws the part between a row's text and its detail: the row's index,
/// the row, and whether it is current.
pub type RowEnd = Rc<dyn Fn(usize, &ListRow, bool) -> AnyElement>;

#[derive(Debug, Clone, PartialEq)]
pub enum ListEvent {
    /// The current row moved, by click or key (`currentIndex`).
    CurrentChanged(usize),
    /// Enter, Space or a double click on the current row.
    Activated(usize),
}

pub struct StitchList {
    kit: Rc<Kit>,
    rows: Vec<ListRow>,
    current: Option<usize>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    pub size: (f64, f64),
    pub row_height: f64,
    /// Focus came from a click, so no focus ring.
    mouse_focus: bool,
    /// Its name for assistive technology; else the header's text.
    pub accessible_name: Option<String>,
    pub header: Option<ListHeader>,
    pub row_end: Option<RowEnd>,
    /// A fixed width for the detail text, right-aligned, so details line up.
    pub detail_width: Option<f64>,
    /// The current row's text in DemiBold, as the language list has it.
    pub bold_current: bool,
    /// Takes its parent's width and the height left in a flex column,
    /// instead of `size`.
    pub fill: bool,
}

impl EventEmitter<ListEvent> for StitchList {}

impl Focusable for StitchList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StitchList {
    pub fn new(kit: Rc<Kit>, rows: Vec<ListRow>, size: (f64, f64), cx: &mut Context<Self>) -> Self {
        StitchList {
            kit,
            rows,
            current: None,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            size,
            row_height: 42.0,
            mouse_focus: false,
            accessible_name: None,
            header: None,
            row_end: None,
            detail_width: None,
            bold_current: false,
            fill: false,
        }
    }

    pub fn rows(&self) -> &[ListRow] {
        &self.rows
    }

    /// Replaces the rows, keeping the current row while it still exists.
    pub fn set_rows(&mut self, rows: Vec<ListRow>, cx: &mut Context<Self>) {
        self.rows = rows;
        if self.current.is_some_and(|i| !self.choosable(i)) {
            self.current = None;
        }
        cx.notify();
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// Sets the current row without an event, as binding `currentIndex` does.
    pub fn set_current(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let row = row.filter(|&i| self.choosable(i));
        if row != self.current {
            self.current = row;
            if let Some(i) = row {
                self.scroll.scroll_to_item(i);
            }
            cx.notify();
        }
    }

    /// Takes the keyboard, as `forceActiveFocus()` does, with a focus ring.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mouse_focus = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The header row with its hairline: 12 px around a 13 px DemiBold line.
    pub fn header_height(&self) -> f64 {
        self.header.as_ref().map_or(0.0, |_| {
            24.0 + self.kit.painter().measure.line_height(13.0, 600) + 1.0
        })
    }

    fn choosable(&self, i: usize) -> bool {
        self.rows.get(i).is_some_and(|r| !r.placeholder)
    }

    /// The nearest row that can be chosen from `i` going `down`, `i` included.
    fn settle(&self, i: usize, down: bool) -> Option<usize> {
        let n = self.rows.len();
        if n == 0 {
            return None;
        }
        let mut i = i.min(n - 1);
        loop {
            if self.choosable(i) {
                return Some(i);
            }
            if down {
                i += 1;
                if i >= n {
                    return None;
                }
            } else {
                i = i.checked_sub(1)?;
            }
        }
    }

    fn move_to(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        if let Some(i) = row
            && Some(i) != self.current
        {
            self.current = Some(i);
            self.scroll.scroll_to_item(i);
            cx.emit(ListEvent::CurrentChanged(i));
        }
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let n = self.rows.len();
        let shown = if self.fill {
            f64::from(self.scroll.bounds().size.height)
        } else {
            self.size.1 - self.header_height()
        };
        let page = ((shown / self.row_height).floor() as usize).max(1);
        let target = match (ev.keystroke.key.as_str(), self.current) {
            ("down", None) | ("home", _) => self.settle(0, true),
            ("up", None) | ("end", _) => self.settle(n.saturating_sub(1), false),
            ("down", Some(i)) => self.settle(i + 1, true).or(Some(i)),
            ("up", Some(i)) => i
                .checked_sub(1)
                .and_then(|j| self.settle(j, false))
                .or(Some(i)),
            ("pagedown", c) => self
                .settle(c.map_or(0, |i| i + page), true)
                .or_else(|| self.settle(n.saturating_sub(1), false)),
            ("pageup", c) => self
                .settle(c.map_or(0, |i| i.saturating_sub(page)), false)
                .or_else(|| self.settle(0, true)),
            ("enter" | "space", Some(i)) => {
                cx.emit(ListEvent::Activated(i));
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.mouse_focus = false;
        self.move_to(target, cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn click(&mut self, i: usize, ev: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            self.mouse_focus = true;
            window.focus(&self.focus, cx);
        }
        if !self.choosable(i) {
            return;
        }
        self.move_to(Some(i), cx);
        if ev.click_count() >= 2 {
            cx.emit(ListEvent::Activated(i));
        }
        cx.notify();
    }
}

impl Render for StitchList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.kit.clone();
        let ring = self.focus.is_focused(window) && !self.mouse_focus;
        let (w, h) = self.size;
        let count = self.rows.len();
        let bold = self.bold_current;
        let detail_width = self.detail_width;
        let row_end = self.row_end.clone();
        let rows = self.rows.iter().enumerate().map(|(i, row)| {
            let on = self.current == Some(i);
            let end = row_end.as_ref().map(|f| f(i, row, on));
            let text: SharedString = row.text.clone().into();
            let mut node = AccessNode::new(Role::ListBoxOption, row.text.clone());
            node.description = Some(row.detail.clone());
            node.selected = Some(on);
            node.disabled = row.placeholder;
            node.position = Some((i + 1, count));
            node.apply(div().id(("row", i)))
                .when(on, |d| d.aria_active_descendant())
                .flex_none()
                .h(px(self.row_height as f32))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .when(i > 0, |d| d.border_t_1().border_color(kit.c("borderSoft")))
                .when(on, |d| d.bg(kit.c("selection")))
                .when(!on && !row.placeholder, |d| {
                    d.cursor(CursorStyle::PointingHand)
                        .hover(|s| s.bg(kit.c("hover")))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.0))
                        .text_color(kit.c(if row.placeholder { "textDim" } else { "text" }))
                        .when(on && bold, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(text),
                )
                .children(end)
                .when(!row.detail.is_empty() || detail_width.is_some(), |d| {
                    d.child(
                        div()
                            .flex_none()
                            .when_some(detail_width, |d, w| d.w(px(w as f32)).flex().justify_end())
                            .text_size(px(12.0))
                            .text_color(kit.c("textDim"))
                            .child(row.detail.clone()),
                    )
                })
                .on_click(cx.listener(move |this, ev, window, cx| this.click(i, ev, window, cx)))
        });
        let header = self.header.clone();
        let head_h = self.header_height();
        let mut node = AccessNode::new(
            Role::ListBox,
            self.accessible_name
                .clone()
                .or_else(|| header.as_ref().map(|h| h.text.clone()))
                .unwrap_or_default(),
        );
        // The header's note says what the detail column holds.
        node.description = header.as_ref().map(|h| h.detail.clone());
        node.apply(div().id("stitch-list"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .when(self.fill, |d| d.flex_1().min_h_0().w_full())
            .when(!self.fill, |d| d.w(px(w as f32)).h(px(h as f32)))
            .rounded(px(6.0))
            .border_1()
            .border_color(kit.c(if ring { "accent" } else { "borderSoft" }))
            .bg(kit.c("field"))
            .font_family(crate::FONT_FAMILY)
            .flex()
            .flex_col()
            .when_some(header, |d, h| {
                d.child(
                    div()
                        .flex_none()
                        .h(px((head_h - 1.0) as f32))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(kit.c("text"))
                                .child(h.text),
                        )
                        .when(!h.detail.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.0))
                                    .text_color(kit.c("textDim"))
                                    .child(h.detail),
                            )
                        }),
                )
                .child(div().flex_none().h(px(1.0)).bg(kit.c("borderSoft")))
            })
            .child(
                div()
                    .id("stitch-list-rows")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }
}
