//! The canvas in the accessibility tree: each strand a list, each block a
//! row named by its text, and a current block the arrow keys move.

use blockstitch_view::layout::{Kind, Node};
use blockstitch_view::scene::Item;
use gpui::{AccessibleAction, Context, Div, Role, SharedString, Stateful, Window, prelude::*};

use super::StitchCanvas;
use crate::access::{AccessNode, block_label, spot};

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
}

fn collect(n: &Node, (ox, oy): (f64, f64), level: usize, strand: usize, out: &mut Vec<BlockEntry>) {
    let (x, y) = (ox + n.x, oy + n.y);
    let mut inner = level;
    match &n.kind {
        Kind::Block { id, .. } => {
            inner = level + 1;
            out.push(BlockEntry {
                id: id.clone(),
                label: block_label(n),
                level: inner,
                strand,
                world: (x, y, n.w, n.h),
            });
        }
        Kind::Floating { id } => {
            out.push(BlockEntry {
                id: format!("@floating:{id}"),
                label: block_label(n),
                level: 1,
                strand,
                world: (x, y, n.w, n.h),
            });
            return;
        }
        _ => {}
    }
    for c in &n.children {
        collect(c, (x, y), inner, strand, out);
    }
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

    /// Up, Down, Home and End move the current block. True when handled.
    pub(super) fn block_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let order = self.block_entries();
        if order.is_empty() {
            return false;
        }
        let at = self
            .current
            .as_ref()
            .and_then(|c| order.iter().position(|e| &e.id == c));
        let next = match (key, at) {
            ("down", None) | ("home", _) => 0,
            ("up", None) | ("end", _) => order.len() - 1,
            ("down", Some(i)) => (i + 1).min(order.len() - 1),
            ("up", Some(i)) => i.saturating_sub(1),
            _ => return false,
        };
        self.keyboard_current = true;
        let id = order[next].id.clone();
        self.set_current_block(Some(&id), cx);
        self.scroll_to_block(order[next].world);
        cx.notify();
        true
    }

    /// Scrolls just enough to show a block, without a flash.
    fn scroll_to_block(&mut self, world: (f64, f64, f64, f64)) {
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
        if !self.keyboard_current || !self.ring {
            return None;
        }
        let id = self.current.as_ref()?;
        let e = self.block_entries().into_iter().find(|e| &e.id == id)?;
        let (x, y, w, h) = self.view_rect(e.world);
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
                n.apply(spot(
                    SharedString::from(format!("block:{}", e.id)),
                    (r.0 - strand_rect.0, r.1 - strand_rect.1, r.2, r.3),
                ))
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
