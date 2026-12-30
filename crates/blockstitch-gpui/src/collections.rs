//! A list's or dict's editor card over the canvas, as `ListEditorCard` and
//! `DictEditorCard` are: the view crate lays it out and paints it, and each
//! item is a real text field. Edits reach the host as `CollectionEdit`s.

use std::rc::Rc;

use blockstitch_view::collections::{
    Card, CardDrag, CollectionEdit, DictData, Entry, ListData, Look, Part, item_from_text,
};
use blockstitch_view::controls::{Control, Field};
use blockstitch_view::scene::transform;
use gpui::{
    Context, Entity, EventEmitter, Focusable, MouseButton, Render, ScrollEvent, Subscription,
    Window, div, prelude::*, px,
};
use serde_json::Value;

use crate::controls::{ControlEvent, EditAction, Kit, StitchControl};
use crate::popups::{Pointer, surface};
use crate::scroll::{LINE_HEIGHT, LIST_TOUCHPAD_BASE, scroll_pixels_with_base};

/// What a card edits.
#[derive(Debug, Clone, PartialEq)]
pub enum Collection {
    List(ListData),
    Dict(DictData),
}

impl Collection {
    pub fn name(&self) -> &str {
        match self {
            Collection::List(l) => &l.name,
            Collection::Dict(d) => &d.name,
        }
    }
    fn visible(&self) -> bool {
        match self {
            Collection::List(l) => l.editor_visible,
            Collection::Dict(d) => d.editor_visible,
        }
    }
    fn at(&self) -> (Option<f64>, Option<f64>) {
        match self {
            Collection::List(l) => (l.editor_x, l.editor_y),
            Collection::Dict(d) => (d.editor_x, d.editor_y),
        }
    }
}

/// One row's fields and whether an add already took their text.
struct Row {
    fields: Vec<Entity<StitchControl>>,
    submitting: bool,
}

pub struct CollectionCard {
    kit: Rc<Kit>,
    pub data: Collection,
    overlay: (f64, f64),
    /// Where a header drag left the card, which a new place from the host
    /// doesn't move (the drag broke QML's binding).
    moved: Option<(f64, f64)>,
    scroll: f64,
    card: Card,
    rows: Vec<Row>,
    look: Look,
    drag: Option<CardDrag>,
    /// The row an add made, to focus once the host hands it back.
    pending: Option<usize>,
    _events: Vec<Subscription>,
}

impl EventEmitter<CollectionEdit> for CollectionCard {}

impl CollectionCard {
    pub fn new(
        kit: Rc<Kit>,
        data: Collection,
        overlay: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let card = Self::lay_out_card(&data, overlay, None, 0.0);
        let mut this = Self {
            kit,
            data,
            overlay,
            moved: None,
            scroll: 0.0,
            card,
            rows: vec![],
            look: Look::default(),
            drag: None,
            pending: None,
            _events: vec![],
        };
        this.build_rows(window, cx);
        this
    }

    fn lay_out_card(
        data: &Collection,
        overlay: (f64, f64),
        moved: Option<(f64, f64)>,
        scroll: f64,
    ) -> Card {
        let at = moved.map_or(data.at(), |(x, y)| (Some(x), Some(y)));
        match data {
            Collection::List(l) => Card::list(
                &ListData {
                    editor_x: at.0,
                    editor_y: at.1,
                    ..l.clone()
                },
                overlay,
                scroll,
            ),
            Collection::Dict(d) => Card::dict(
                &DictData {
                    editor_x: at.0,
                    editor_y: at.1,
                    ..d.clone()
                },
                overlay,
                scroll,
            ),
        }
    }

    fn lay_out(&mut self) {
        self.card = Self::lay_out_card(&self.data, self.overlay, self.moved, self.scroll);
        self.scroll = self.card.scroll;
    }

    /// The host's new copy: rows are made again, as the Repeater's are.
    pub fn set_data(&mut self, data: Collection, window: &mut Window, cx: &mut Context<Self>) {
        if data == self.data {
            return;
        }
        self.data = data;
        self.lay_out();
        self.build_rows(window, cx);
        cx.notify();
    }

    pub fn set_overlay(&mut self, overlay: (f64, f64), cx: &mut Context<Self>) {
        if overlay != self.overlay {
            self.overlay = overlay;
            self.lay_out();
            cx.notify();
        }
    }

    fn build_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._events.clear();
        self.rows = self
            .card
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let fields = r
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(j, f)| {
                        let control = Control::Field(Field {
                            text: f.text.clone(),
                            placeholder_text: f.placeholder.into(),
                            color: f.number.then(|| self.kit.painter().c("accent")),
                            enabled: true,
                            ..Default::default()
                        });
                        let kit = self.kit.clone();
                        let e = cx.new(|cx| {
                            let mut c = StitchControl::new(control, kit, window, cx);
                            c.size = Some((f.rect.2, f.rect.3));
                            c
                        });
                        let sub = cx.subscribe(&e, move |this, _, ev: &ControlEvent, cx| {
                            this.on_field(i, j, ev, cx)
                        });
                        self._events.push(sub);
                        e
                    })
                    .collect();
                Row {
                    fields,
                    submitting: false,
                }
            })
            .collect();
        if let Some(i) = self.pending.take() {
            if let Some(f) = self.rows.get(i).and_then(|r| r.fields.first()) {
                let h = f.read(cx).focus_handle(cx);
                window.focus(&h, cx);
                f.update(cx, |f, cx| f.edit(EditAction::SelectAll, cx));
                // Scrolled to show it, as the delegate's `onCompleted` does.
                let y = self.card.rows[i].fields[0].rect.1 - self.card.body.1 + self.scroll;
                self.scroll = y;
                self.lay_out();
            } else {
                self.pending = Some(i);
            }
        }
    }

    fn text(&self, i: usize, j: usize, cx: &Context<Self>) -> String {
        self.rows[i].fields[j].read(cx).text().unwrap_or_default()
    }

    fn on_field(&mut self, i: usize, j: usize, ev: &ControlEvent, cx: &mut Context<Self>) {
        match ev {
            ControlEvent::Accepted => match &self.data {
                Collection::List(_) => {
                    self.rows[i].submitting = true;
                    let text = self.text(i, 0, cx);
                    self.add(Some((i, text)), cx);
                }
                Collection::Dict(_) => self.add(None, cx),
            },
            ControlEvent::EditingFinished => {
                if self.rows[i].submitting {
                    return;
                }
                let text = self.text(i, j, cx);
                match &self.data {
                    Collection::List(l) => {
                        if text != shown(&l.items[i]) {
                            let mut items = l.items.clone();
                            items[i] = item_from_text(&text);
                            self.send_items(items, cx);
                        }
                    }
                    Collection::Dict(d) => {
                        let mut entries = d.entries.clone();
                        if j == 0 && text != d.entries[i].key {
                            entries[i].key = text;
                        } else if j == 1 && text != shown(&d.entries[i].value) {
                            entries[i].value = item_from_text(&text);
                        } else {
                            return;
                        }
                        cx.emit(CollectionEdit::DictEntriesEdited {
                            name: d.name.clone(),
                            entries,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    fn send_items(&self, items: Vec<Value>, cx: &mut Context<Self>) {
        cx.emit(CollectionEdit::ListItemsEdited {
            name: self.data.name().into(),
            items,
        });
    }

    /// `addItem` / `addEntry`: every row's text, and a new empty row.
    fn add(&mut self, typed: Option<(usize, String)>, cx: &mut Context<Self>) {
        let texts: Vec<Vec<String>> = (0..self.rows.len())
            .map(|i| {
                (0..self.rows[i].fields.len())
                    .map(|j| self.text(i, j, cx))
                    .collect()
            })
            .collect();
        for r in &mut self.rows {
            r.submitting = true;
        }
        match &self.data {
            Collection::List(l) => {
                let mut items = l.items.clone();
                for (i, t) in texts.iter().enumerate() {
                    if t[0] != shown(&items[i]) {
                        items[i] = item_from_text(&t[0]);
                    }
                }
                if let Some((i, text)) = typed {
                    items[i] = item_from_text(&text);
                }
                self.pending = Some(items.len());
                items.push(serde_json::json!({"kind": "Text", "value": ""}));
                self.send_items(items, cx);
            }
            Collection::Dict(d) => {
                let mut entries = d.entries.clone();
                for (i, t) in texts.iter().enumerate() {
                    entries[i].key = t[0].clone();
                    if t[1] != shown(&entries[i].value) {
                        entries[i].value = item_from_text(&t[1]);
                    }
                }
                self.pending = Some(entries.len());
                entries.push(Entry {
                    key: String::new(),
                    value: serde_json::json!({"kind": "Text", "value": ""}),
                });
                cx.emit(CollectionEdit::DictEntriesEdited {
                    name: d.name.clone(),
                    entries,
                });
            }
        }
    }

    fn state_changed(&self, visible: bool, cx: &mut Context<Self>) {
        let (name, x, y) = (
            self.data.name().to_string(),
            self.card.x.round(),
            self.card.y.round(),
        );
        cx.emit(match self.data {
            Collection::List(_) => CollectionEdit::ListEditorStateChanged {
                name,
                visible,
                x,
                y,
            },
            Collection::Dict(_) => CollectionEdit::DictEditorStateChanged {
                name,
                visible,
                x,
                y,
            },
        });
    }

    /// The pointer, in the card's own coordinates.
    fn pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        let painter = self.kit.painter();
        let at = |(x, y): (f64, f64)| (x + self.card.x, y + self.card.y);
        match *p {
            Pointer::Down {
                at: a,
                inside: true,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = at(a);
                let part = self.card.hit(&painter, x, y);
                if matches!(part, Some(Part::Close | Part::Trash(_) | Part::Add)) {
                    // A button takes the keyboard, so a field being typed in finishes.
                    window.blur(cx);
                    self.look.down = part;
                } else if part == Some(Part::Header) {
                    self.drag = Some(CardDrag::press(&self.card, x, y));
                }
                cx.notify();
            }
            Pointer::Move { at: a, inside } => {
                let (x, y) = at(a);
                if let Some(d) = &mut self.drag {
                    d.move_to(
                        x,
                        y,
                        (self.overlay.0 - self.card.w, self.overlay.1 - self.card.h),
                    );
                    if d.active {
                        self.moved = Some(d.at);
                        self.lay_out();
                    }
                    cx.notify();
                    return;
                }
                let hovered = inside.then(|| self.card.hit(&painter, x, y)).flatten();
                if hovered != self.look.hovered {
                    self.look.hovered = hovered;
                    cx.notify();
                }
            }
            Pointer::Up {
                at: a,
                button: MouseButton::Left,
                inside,
            } => {
                let (x, y) = at(a);
                if let Some(d) = self.drag.take() {
                    if d.active {
                        self.state_changed(true, cx);
                    }
                    cx.notify();
                    return;
                }
                let Some(down) = self.look.down.take() else {
                    return;
                };
                cx.notify();
                if !inside || self.card.hit(&painter, x, y) != Some(down) {
                    return;
                }
                match (down, &self.data) {
                    (Part::Close, _) => self.state_changed(false, cx),
                    (Part::Add, _) => self.add(None, cx),
                    (Part::Trash(i), Collection::List(l)) => {
                        let mut items = l.items.clone();
                        items.remove(i);
                        self.send_items(items, cx);
                    }
                    (Part::Trash(i), Collection::Dict(d)) => {
                        let mut entries = d.entries.clone();
                        entries.remove(i);
                        cx.emit(CollectionEdit::DictEntriesEdited {
                            name: d.name.clone(),
                            entries,
                        });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let dy = -f64::from(
            scroll_pixels_with_base(ev, LINE_HEIGHT, cx.compositor_name(), LIST_TOUCHPAD_BASE).y,
        );
        if dy == 0. {
            return;
        }
        let old = self.scroll;
        self.scroll += dy;
        self.lay_out();
        if self.scroll != old {
            cx.stop_propagation();
            cx.notify();
        }
    }
}

/// `String(value.value)`, as a field shows an item.
fn shown(v: &Value) -> String {
    match &v["value"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            let n = n.as_f64().unwrap_or(0.0);
            if n == 0.0 { "0".into() } else { format!("{n}") }
        }
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

impl Render for CollectionCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.data.visible() {
            return div();
        }
        let c = &self.card;
        let mut items = vec![];
        self.card
            .paint_with(&self.kit.painter(), self.look, false, &mut items);
        let items = transform(&items, 1.0, -c.x, -c.y);
        let (bx, by, bw, bh) = c.body;
        let mut body = div()
            .absolute()
            .left(px((bx - c.x) as f32))
            .top(px((by - c.y) as f32))
            .w(px(bw as f32))
            .h(px(bh as f32))
            .overflow_hidden();
        for (r, row) in c.rows.iter().zip(&self.rows) {
            for (f, e) in r.fields.iter().zip(&row.fields) {
                let (fx, fy, fw, fh) = f.rect;
                body = body.child(
                    div()
                        .absolute()
                        .left(px((fx - bx) as f32))
                        .top(px((fy - by) as f32))
                        .w(px(fw as f32))
                        .h(px(fh as f32))
                        .child(e.clone()),
                );
            }
        }
        let cursor = match (&self.drag, self.look.hovered) {
            (Some(_), _) => Some(gpui::CursorStyle::ClosedHand),
            (None, Some(Part::Header)) => Some(gpui::CursorStyle::OpenHand),
            _ => None,
        };
        div()
            .absolute()
            .left(px(c.x as f32))
            .top(px(c.y as f32))
            .w(px(c.w as f32))
            .h(px(c.h as f32))
            // Hides the canvas under it, and keeps the wheel for its rows.
            .occlude()
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.on_scroll(ev, cx)))
            .child(surface(items, cx.entity(), false, cursor, Self::pointer))
            .child(body)
    }
}
