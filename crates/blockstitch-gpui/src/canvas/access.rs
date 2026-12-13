//! The canvas in the accessibility tree: each strand a list, each block a
//! row named by its text with its value slots inside, and a current block
//! the arrow keys move.

use blockstitch_view::comments::NoteEdit;
use blockstitch_view::layout::{Kind, Node};
use blockstitch_view::scene::Item;
use gpui::{AccessibleAction, Context, Div, Role, SharedString, Stateful, Window, div, prelude::*};

use super::{Rect, StitchCanvas, Writes};
use crate::access::{AccessNode, block_label, spot};
use crate::popups::Pointer;

/// The prefix that marks a comment as the keyboard's current item.
const COMMENT: &str = "@comment:";

/// One block as a reader meets it.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEntry {
    pub id: String,
    pub label: String,
    /// 1 for a strand's own blocks, 2 inside their mouths, and so on.
    pub level: usize,
    /// Which strand (or floating value) it is in, in document order.
    pub strand: usize,
    /// (x, y, w, h) in world pixels.
    pub world: (f64, f64, f64, f64),
    /// Its own value slots, in reading order; not those of blocks in its mouths.
    pub slots: Vec<SlotEntry>,
}

/// A value slot a reader can reach: a text box, a field or a choice.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotEntry {
    /// TextInput or ComboBox.
    pub role: Role,
    /// The label just left of it on its row, else its block's label.
    pub name: String,
    pub value: String,
    pub world: (f64, f64, f64, f64),
}

/// A block's slots and labels as found, before the slots are named.
#[derive(Default)]
struct Pieces {
    slots: Vec<(Role, String, Rect)>,
    texts: Vec<(String, Rect)>,
}

fn collect(n: &Node, (ox, oy): (f64, f64), level: usize, strand: usize, out: &mut Vec<BlockEntry>) {
    let (x, y) = (ox + n.x, oy + n.y);
    match &n.kind {
        Kind::Block { id, .. } => {
            let mut pieces = Pieces::default();
            for c in &n.children {
                gather(c, (x, y), &mut pieces);
            }
            let label = block_label(n);
            let slots = name_slots(pieces, &label);
            out.push(BlockEntry {
                id: id.clone(),
                label,
                level: level + 1,
                strand,
                world: (x, y, n.w, n.h),
                slots,
            });
            for c in &n.children {
                collect(c, (x, y), level + 1, strand, out);
            }
        }
        Kind::Floating { id } => {
            let mut pieces = Pieces::default();
            for c in &n.children {
                gather(c, (x, y), &mut pieces);
            }
            let label = block_label(n);
            let slots = name_slots(pieces, &label);
            out.push(BlockEntry {
                id: format!("@floating:{id}"),
                label,
                level: 1,
                strand,
                world: (x, y, n.w, n.h),
                slots,
            });
        }
        _ => {
            for c in &n.children {
                collect(c, (x, y), level, strand, out);
            }
        }
    }
}

/// A block's own slots and labels, stopping at blocks in its mouths.
fn gather(n: &Node, (ox, oy): (f64, f64), out: &mut Pieces) {
    let (x, y) = (ox + n.x, oy + n.y);
    let rect = (x, y, n.w, n.h);
    match &n.kind {
        Kind::Block { .. } | Kind::Mouth => return,
        Kind::Leaf { text, .. } => out.slots.push((Role::TextInput, text.clone(), rect)),
        Kind::TextField { text, .. } => out.slots.push((Role::TextInput, text.clone(), rect)),
        Kind::Combo { text, .. } | Kind::EnumLeaf { text, .. } => {
            out.slots.push((Role::ComboBox, text.clone(), rect))
        }
        Kind::Text { text, .. } if !text.trim().is_empty() => {
            out.texts.push((text.trim().to_owned(), rect))
        }
        _ => {}
    }
    for c in &n.children {
        gather(c, (x, y), out);
    }
}

/// Names each slot by the label ending nearest left of it on its row.
fn name_slots(p: Pieces, label: &str) -> Vec<SlotEntry> {
    let mut slots: Vec<SlotEntry> = p
        .slots
        .into_iter()
        .map(|(role, value, r)| {
            let mid = r.1 + r.3 / 2.0;
            let name = p
                .texts
                .iter()
                .filter(|(_, t)| t.0 + t.2 <= r.0 + 0.5 && (t.1 + t.3 / 2.0 - mid).abs() < 8.0)
                .max_by(|a, b| (a.1.0 + a.1.2).total_cmp(&(b.1.0 + b.1.2)))
                .map_or_else(|| label.to_owned(), |(t, _)| t.clone());
            SlotEntry {
                role,
                name,
                value,
                world: r,
            }
        })
        .collect();
    slots.sort_by(|a, b| {
        let row = |s: &SlotEntry| (s.world.1 / 8.0).floor();
        row(a)
            .total_cmp(&row(b))
            .then(a.world.0.total_cmp(&b.world.0))
    });
    slots
}

impl StitchCanvas {
    /// Every block in reading order: strand by strand, top to bottom, with
    /// the blocks in a mouth after the block that holds them.
    pub fn block_entries(&self) -> Vec<BlockEntry> {
        let mut out = vec![];
        for (i, s) in self.strands.iter().enumerate() {
            collect(&s.node, (0.0, 0.0), 0, i, &mut out);
        }
        out
    }

    /// The block a reader is on, if any.
    pub fn current_block(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Makes block `id` current, as a reader's focus or the arrow keys do.
    pub fn set_current_block(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        let id = id.filter(|id| self.block_entries().iter().any(|e| e.id == *id));
        if self.current.as_deref() != id {
            self.current = id.map(str::to_owned);
            self.repaint();
            cx.notify();
        }
    }

    fn view_rect(&self, (x, y, w, h): (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        let k = self.zoom.zoom;
        (
            x * k - self.view.content_x,
            y * k - self.view.content_y,
            w * k,
            h * k,
        )
    }

    /// Up, Down, Home and End move the current block; Enter edits its first
    /// slot, as a click there would. True when handled.
    pub(super) fn block_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if key == "space" {
            return self.pick_up(cx);
        }
        let order = self.key_order();
        if order.is_empty() {
            return false;
        }
        let at = self
            .current
            .as_ref()
            .and_then(|c| order.iter().position(|e| &e.0 == c));
        if key == "enter"
            && let Some(id) = at.and_then(|i| order[i].0.strip_prefix(COMMENT))
        {
            let id = id.to_owned();
            self.edit_comment(&id, window, cx);
            return true;
        }
        if key == "enter" {
            let Some(slot) = at.and_then(|i| order[i].2) else {
                return false;
            };
            self.scroll_to_block(slot);
            let (x, y, w, h) = self.view_rect(slot);
            let at = (x + w / 2.0, y + h / 2.0);
            let button = gpui::MouseButton::Left;
            let down = Pointer::Down {
                at,
                inside: true,
                count: 1,
                button,
            };
            self.pointer(&down, window, cx);
            self.pointer(
                &Pointer::Up {
                    at,
                    inside: true,
                    button,
                },
                window,
                cx,
            );
            return true;
        }
        let next = match (key, at) {
            ("down", None) | ("home", _) => 0,
            ("up", None) | ("end", _) => order.len() - 1,
            ("down", Some(i)) => (i + 1).min(order.len() - 1),
            ("up", Some(i)) => i.saturating_sub(1),
            _ => return false,
        };
        self.keyboard_current = true;
        let (id, world, _) = order[next].clone();
        if id.starts_with(COMMENT) {
            self.current = Some(id);
            self.repaint();
        } else {
            self.set_current_block(Some(&id), cx);
        }
        self.scroll_to_block(world);
        cx.notify();
        true
    }

    /// What the arrow keys walk: blocks in reading order, then comments.
    /// Each with its box and its first slot's, world pixels.
    fn key_order(&self) -> Vec<(String, Rect, Option<Rect>)> {
        let mut order: Vec<(String, Rect, Option<Rect>)> = self
            .block_entries()
            .into_iter()
            .map(|e| (e.id, e.world, e.slots.first().map(|s| s.world)))
            .collect();
        order.extend(
            self.cards
                .iter()
                .map(|c| (format!("{COMMENT}{}", c.id), (c.x, c.y, c.w, c.h), None)),
        );
        order
    }

    /// Starts typing into comment `id` with the caret at the end; a
    /// collapsed one opens first.
    pub(super) fn edit_comment(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.doc.comments.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.keyboard_current = true;
        self.current = Some(format!("{COMMENT}{id}"));
        if c.collapsed {
            cx.emit(super::CanvasEvent::Note(NoteEdit::CommentCollapseChanged {
                comment: c.id,
                collapsed: false,
            }));
            cx.notify();
            return;
        }
        let Some(body) = self.cards.iter().find(|k| k.id == id).and_then(|k| k.body) else {
            return;
        };
        self.scroll_to_block(body);
        let (x, y, w, h) = self.view_rect(body);
        let target = Writes::Comment {
            id: c.id,
            text: c.text,
        };
        self.press_leaf(target, (x + w / 2.0, y + h / 2.0), 1, window, cx);
        if let Some(t) = &mut self.typing {
            let end = t.field.edit.len();
            t.field.edit.move_cursor(end, false);
        }
        self.typed(cx);
    }

    /// Scrolls just enough to show a block, without a flash.
    pub(super) fn scroll_to_block(&mut self, world: (f64, f64, f64, f64)) {
        let (x, y, w, h) = self.view_rect(world);
        let (vw, vh) = (self.view.width, self.view.height);
        if x >= 0.0 && y >= 0.0 && x + w.min(vw) <= vw && y + h.min(vh) <= vh {
            return;
        }
        let (left, top) = (
            self.view.content_x + x - 24.0,
            self.view.content_y + y - 24.0,
        );
        self.zoom.glide = None;
        self.scroll
            .scroll_to(&mut self.view, left, top, true, 0.0, 0.0);
        self.last_frame = None;
    }

    /// A press on a block makes the deepest block under it current.
    pub(super) fn press_current(&mut self, at: (f64, f64)) {
        let hit = self
            .block_entries()
            .into_iter()
            .filter(|e| {
                let (x, y, w, h) = self.view_rect(e.world);
                at.0 >= x && at.1 >= y && at.0 < x + w && at.1 < y + h
            })
            .max_by_key(|e| e.level);
        self.keyboard_current = false;
        self.current = hit.map(|e| e.id);
    }

    /// The keyboard's current block outline, in view pixels.
    pub(super) fn current_ring(&self) -> Option<Item> {
        if !self.keyboard_current || !self.ring || self.key_move.is_some() {
            return None;
        }
        let id = self.current.as_ref()?;
        let world = match id.strip_prefix(COMMENT) {
            Some(c) => self
                .cards
                .iter()
                .find(|k| k.id == c)
                .map(|k| (k.x, k.y, k.w, k.h))?,
            None => {
                self.block_entries()
                    .into_iter()
                    .find(|e| &e.id == id)?
                    .world
            }
        };
        let (x, y, w, h) = self.view_rect(world);
        Some(Item::Rect {
            x: x - 3.0,
            y: y - 3.0,
            w: w + 6.0,
            h: h + 6.0,
            color: "#00000000".into(),
            radius: 7.0,
            border: Some(blockstitch_view::paint::theme("accent", self.kit.dark).into()),
            border_width: 2.0,
            opacity: 1.0,
        })
    }

    /// Each comment as an editable text: its words as the value, opened
    /// for typing by a reader's click or set whole, plus its collapse button.
    pub(super) fn comment_spots(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let labels: std::collections::HashMap<String, String> = self
            .block_entries()
            .into_iter()
            .map(|e| (e.id, e.label))
            .collect();
        let typing = self.typing.as_ref().and_then(|t| match &t.target {
            Writes::Comment { id, .. } => Some((id.clone(), t.field.edit.text())),
            _ => None,
        });
        let mut out = vec![];
        for (i, card) in self.cards.iter().enumerate() {
            let Some(c) = self.doc.comments.iter().find(|c| c.id == card.id) else {
                continue;
            };
            let name = c
                .attached_to
                .as_ref()
                .and_then(|b| labels.get(b))
                .map_or_else(|| "Comment".to_owned(), |b| format!("Comment on {b}"));
            let mut n = AccessNode::new(Role::MultilineTextInput, name);
            let typed = typing.as_ref().filter(|(id, _)| *id == c.id);
            n.value = Some(typed.map_or_else(|| c.text.clone(), |(_, t)| t.clone()));
            n.expanded = Some(!c.collapsed);
            n.position = Some((i + 1, self.cards.len()));
            let key = format!("{COMMENT}{}", c.id);
            let on = typed.is_some() || self.current.as_deref() == Some(key.as_str());
            n.selected = Some(on);
            let r = self.view_rect((card.x, card.y, card.w, card.h));
            let (bx, by, bw, bh) = self.view_rect(card.button);
            let this = cx.entity().downgrade();
            let id = c.id.clone();
            let focus = {
                let (this, key) = (this.clone(), key.clone());
                move |_: Option<&accesskit::ActionData>, window: &mut Window, cx: &mut gpui::App| {
                    let _ = this.update(cx, |c, cx| {
                        c.keyboard_current = true;
                        c.current = Some(key.clone());
                        c.repaint();
                        if !c.focus.is_focused(window) {
                            window.focus(&c.focus, cx);
                        }
                        cx.notify();
                    });
                }
            };
            let click = {
                let (this, id) = (this.clone(), id.clone());
                move |_: Option<&accesskit::ActionData>, window: &mut Window, cx: &mut gpui::App| {
                    let _ = this.update(cx, |c, cx| c.edit_comment(&id, window, cx));
                }
            };
            let set = {
                let (this, id) = (this.clone(), id.clone());
                move |data: Option<&accesskit::ActionData>, _: &mut Window, cx: &mut gpui::App| {
                    let Some(accesskit::ActionData::Value(text)) = data else {
                        return;
                    };
                    let text = text.to_string();
                    let _ = this.update(cx, |c, cx| c.set_comment_text(&id, text, cx));
                }
            };
            let toggle = {
                let (this, id, collapsed) = (this.clone(), id.clone(), c.collapsed);
                move |_: Option<&accesskit::ActionData>, _: &mut Window, cx: &mut gpui::App| {
                    let _ = this.update(cx, |c, cx| {
                        c.commit(cx);
                        cx.emit(super::CanvasEvent::Note(NoteEdit::CommentCollapseChanged {
                            comment: id.clone(),
                            collapsed: !collapsed,
                        }));
                    });
                }
            };
            let mut button = AccessNode::new(
                Role::Button,
                if c.collapsed {
                    "Expand comment"
                } else {
                    "Collapse comment"
                },
            );
            button.expanded = Some(!c.collapsed);
            let button = button
                .apply(spot("collapse", (bx - r.0, by - r.1, bw, bh)))
                .on_a11y_action(AccessibleAction::Click, toggle);
            out.push(
                n.apply(spot(SharedString::from(format!("comment:{}", c.id)), r))
                    .child(button)
                    .when(on, |d| d.aria_active_descendant())
                    .on_a11y_action(AccessibleAction::Focus, focus)
                    .on_a11y_action(AccessibleAction::Click, click)
                    .on_a11y_action(AccessibleAction::SetValue, set),
            );
        }
        out
    }

    /// Replaces comment `id`'s text, as a reader's set value does. Typing
    /// in it stops without sending what was typed.
    pub fn set_comment_text(&mut self, id: &str, text: String, cx: &mut Context<Self>) {
        if self
            .typing
            .as_ref()
            .is_some_and(|t| matches!(&t.target, Writes::Comment { id: t, .. } if t == id))
        {
            self.typing = None;
            self.lay_out();
        }
        cx.emit(super::CanvasEvent::Note(NoteEdit::CommentEdited {
            comment: id.to_owned(),
            text,
        }));
        cx.notify();
    }

    /// What the canvas last said, as a polite live region.
    pub(super) fn status_spot(&self) -> Option<Stateful<Div>> {
        let text = self.announcement.clone()?;
        Some(
            AccessNode::new(Role::Status, text)
                .apply(div().id("canvas-status"))
                .absolute()
                .size_0()
                .a11y_synthetic_children(|b| b.parent_node().set_live(accesskit::Live::Polite)),
        )
    }

    /// The strands and blocks as nodes, placed where they paint.
    pub(super) fn access_spots(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let mut entries = self.block_entries();
        // GPUI drops a repeated node id (and asserts in debug): keep the first.
        let mut seen = std::collections::HashSet::new();
        entries.retain(|e| seen.insert(e.id.clone()));
        let mut keys = std::collections::HashSet::new();
        let mut out = vec![];
        for (i, s) in self.strands.iter().enumerate() {
            let blocks: Vec<&BlockEntry> = entries.iter().filter(|e| e.strand == i).collect();
            let Some(first) = blocks.first() else {
                continue;
            };
            let floating = matches!(s.node.kind, Kind::Floating { .. });
            let strand_rect = self.view_rect((s.node.x, s.node.y, s.node.w, s.node.h));
            let key = match &s.node.kind {
                Kind::Strand { id } | Kind::Floating { id } => id.clone(),
                _ => format!("strand-{i}"),
            };
            if !keys.insert(key.clone()) {
                continue;
            }
            let mut list = AccessNode::new(
                if floating { Role::Group } else { Role::List },
                first.label.clone(),
            );
            list.position = Some((i + 1, self.strands.len()));
            let rows = blocks.iter().enumerate().map(|(at, e)| {
                let r = self.view_rect(e.world);
                let mut n = AccessNode::new(Role::ListItem, e.label.clone());
                n.level = Some(e.level);
                n.position = Some((at + 1, blocks.len()));
                let on = self.current.as_deref() == Some(e.id.as_str());
                n.selected = Some(on);
                let id = e.id.clone();
                let this = cx.entity().downgrade();
                let pick = move |_: Option<&accesskit::ActionData>,
                                 window: &mut Window,
                                 cx: &mut gpui::App| {
                    let _ = this.update(cx, |c, cx| {
                        c.keyboard_current = true;
                        c.set_current_block(Some(&id), cx);
                        if !c.focus.is_focused(window) {
                            window.focus(&c.focus, cx);
                        }
                    });
                };
                // A reader's click on a slot presses it, as the pointer would.
                let slots = e.slots.iter().enumerate().map(|(si, slot)| {
                    let sr = self.view_rect(slot.world);
                    let mut sn = AccessNode::new(slot.role, slot.name.clone());
                    sn.value = Some(slot.value.clone());
                    sn.apply(spot(("slot", si), (sr.0 - r.0, sr.1 - r.1, sr.2, sr.3)))
                });
                n.apply(spot(
                    SharedString::from(format!("block:{}", e.id)),
                    (r.0 - strand_rect.0, r.1 - strand_rect.1, r.2, r.3),
                ))
                .children(slots.collect::<Vec<_>>())
                .when(on, |d| d.aria_active_descendant())
                .on_a11y_action(AccessibleAction::Focus, pick.clone())
                .on_a11y_action(AccessibleAction::Click, pick)
            });
            out.push(
                list.apply(spot(
                    SharedString::from(format!("strand:{key}")),
                    strand_rect,
                ))
                .children(rows.collect::<Vec<_>>()),
            );
        }
        out
    }
}
