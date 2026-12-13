//! Moving blocks with the keyboard: Space picks the current block up with
//! the blocks under it, the arrow keys step through where it can go, Enter
//! or Space drops it and Escape puts it back. A reader hears each step.

use std::collections::HashMap;

use blockstitch_core::editor::{EditCommand, InstructionDestination, PathStep};
use blockstitch_view::drag::{BlockDrag, Board, Edit, Press, list_for};
use blockstitch_view::snap::{Snap, Step};
use gpui::Context;

use super::{StitchCanvas, WORLD_PAD};

/// Where the lifted tail sits off its target's gap, so the gap shows.
const LIFT: (f64, f64) = (14.0, 10.0);
/// Room between the rightmost stack and a tail put down on its own.
const FREE_GAP: f64 = 40.0;

fn str_of<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// A keyboard move in progress.
pub(super) struct KeyMove {
    targets: Vec<Target>,
    at: usize,
    /// Where the tail started, so dropping there changes nothing.
    start: usize,
    label: String,
}

struct Target {
    /// None: on its own, at `free`.
    snap: Option<Snap>,
    /// Ghost top-left, world pixels.
    free: (f64, f64),
    text: String,
}

/// The core edit a block drop asks for: one undo step whatever it does.
/// None for a drop outside the canvas, which the host routes itself.
pub fn move_command<K>(edit: &Edit) -> Option<EditCommand<K>> {
    fn path(steps: &[Step]) -> Vec<PathStep> {
        steps
            .iter()
            .map(|s| PathStep {
                index: s.index,
                slot: s.slot.map(|n| n as u8),
            })
            .collect()
    }
    let round = |v: f64| v.round() as i32;
    let (strand_id, from, to) = match edit {
        Edit::StrandMoved { strand, x, y } => (
            strand,
            vec![PathStep::at(0)],
            InstructionDestination::Canvas {
                x: round(*x),
                y: round(*y),
            },
        ),
        Edit::InstructionSplit {
            strand,
            path: p,
            x,
            y,
        } => (
            strand,
            path(p),
            InstructionDestination::Canvas {
                x: round(*x),
                y: round(*y),
            },
        ),
        Edit::StrandsMerged {
            strand,
            target,
            path: p,
            target_y,
        } => (
            strand,
            vec![PathStep::at(0)],
            InstructionDestination::Stack {
                strand_id: target.clone(),
                path: path(p),
                y: target_y.map(round),
            },
        ),
        Edit::TailMerged {
            strand,
            path: p,
            target,
            target_path,
            target_y,
        } => (
            strand,
            path(p),
            InstructionDestination::Stack {
                strand_id: target.clone(),
                path: path(target_path),
                y: target_y.map(round),
            },
        ),
        Edit::Outside { .. } => return None,
    };
    Some(EditCommand::MoveInstructions {
        strand_id: strand_id.clone(),
        path: from,
        to,
    })
}

impl StitchCanvas {
    /// What the canvas last told a reader, if anything.
    pub fn announcement(&self) -> Option<&str> {
        self.announcement.as_deref()
    }

    /// Whether a keyboard move is under way.
    pub fn moving_with_keys(&self) -> bool {
        self.key_move.is_some()
    }

    pub(super) fn announce(&mut self, text: impl Into<String>) {
        self.announcement = Some(text.into());
    }

    /// Space on the current block: lift it and the blocks under it.
    pub(super) fn pick_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.current.clone() else {
            return false;
        };
        if id.starts_with('@') {
            return false;
        }
        let labels: HashMap<String, String> = self
            .block_entries()
            .into_iter()
            .map(|e| (e.id, e.label))
            .collect();
        let label = labels.get(&id).cloned().unwrap_or_default();
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let layout = self.layout();
        let drag = board.picked(&layout, &id).and_then(|picked| {
            let press = Press {
                x: picked.x,
                y: picked.y,
                picked,
            };
            BlockDrag::begin(&layout, &board, &press).ok().flatten()
        });
        let Some(drag) = drag else {
            self.announce(format!("Can't move {label} with the keys: drag it instead"));
            cx.notify();
            return true;
        };
        if drag.fixed {
            self.announce(format!(
                "Can't move {label}: it starts its stack, so it stays on top"
            ));
            cx.notify();
            return true;
        }
        let order: HashMap<&str, usize> = refs.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let mut snaps = drag.drop_targets();
        snaps.sort_by(|a, b| {
            let rank = |s: &Snap| order.get(s.target.as_str()).copied().unwrap_or(usize::MAX);
            rank(a)
                .cmp(&rank(b))
                .then(a.y.total_cmp(&b.y))
                .then(a.x.total_cmp(&b.x))
        });
        let mut targets: Vec<Target> = snaps
            .into_iter()
            .map(|s| Target {
                text: self.describe(&drag, &s, &labels),
                free: (s.x + LIFT.0, s.y + LIFT.1),
                snap: Some(s),
            })
            .collect();
        let start = if drag.whole {
            targets.push(Target {
                snap: None,
                free: drag.origin,
                text: "on its own, where it was".into(),
            });
            targets.len() - 1
        } else {
            let right = self
                .strands
                .iter()
                .map(|s| s.node.x + s.node.w)
                .fold(WORLD_PAD, f64::max);
            targets.push(Target {
                snap: None,
                free: (right + FREE_GAP, drag.origin.1),
                text: "on its own".into(),
            });
            targets
                .iter()
                .position(|t| {
                    t.snap
                        .as_ref()
                        .is_some_and(|s| s.target == drag.strand && s.path == drag.path)
                })
                .unwrap_or(targets.len() - 1)
        };
        let below = drag.tail.saturating_sub(1);
        let what = match below {
            0 => label.clone(),
            1 => format!("{label} and the block under it"),
            n => format!("{label} and the {n} blocks under it"),
        };
        self.commit(cx);
        self.hovered = None;
        self.drag = Some(drag);
        self.key_move = Some(KeyMove {
            targets,
            at: start,
            start,
            label: what.clone(),
        });
        self.aim_key_move(cx);
        let here = self.target_text().unwrap_or_default();
        self.announce(format!(
            "Picked up {what}. Up and Down choose where it goes, Enter drops it, Escape puts it back. {here}"
        ));
        true
    }

    /// Where the target at the current step is, as a reader hears it.
    fn target_text(&self) -> Option<String> {
        let m = self.key_move.as_ref()?;
        let t = m.targets.get(m.at)?;
        Some(format!("{}, {} of {}", t.text, m.at + 1, m.targets.len()))
    }

    /// Words for a gap: which block it follows or leads, and whose mouth.
    fn describe(&self, drag: &BlockDrag, s: &Snap, labels: &HashMap<String, String>) -> String {
        let Some(strand) = self.doc.strands.iter().find(|v| v["id"] == s.target) else {
            return "in a reporter's branch".into();
        };
        let blocks = strand["instructions"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let layout = self.layout();
        let (base, last) = s.path.split_at(s.path.len() - 1);
        let mut list = list_for(&layout, blocks, base);
        // The tail's own list, as it is with the tail gone.
        if s.target == drag.strand && drag.path.split_last().is_some_and(|(_, b)| b == base) {
            list = &list[..drag.path[drag.path.len() - 1].index.min(list.len())];
        }
        let name = |b: &serde_json::Value| {
            labels
                .get(str_of(b, "id"))
                .cloned()
                .unwrap_or_else(|| str_of(b, "type").to_owned())
        };
        let idx = last[0].index;
        let near = if idx > 0 {
            list.get(idx - 1).map(|b| format!("after {}", name(b)))
        } else {
            list.first().map(|b| format!("before {}", name(b)))
        };
        let Some((owner_step, owner_base)) = base.split_last() else {
            return near.unwrap_or_else(|| "on its own".into());
        };
        let owner = list_for(&layout, blocks, owner_base)
            .get(owner_step.index)
            .map(name)
            .unwrap_or_default();
        let mouths = list_for(&layout, blocks, owner_base)
            .get(owner_step.index)
            .map_or(1, |b| layout.bodies(b).len());
        let inside = if mouths > 1 {
            format!(
                "inside {owner}, part {} of {mouths}",
                owner_step.slot.unwrap_or(0) + 1
            )
        } else {
            format!("inside {owner}")
        };
        match near {
            Some(near) => format!("{inside}, {near}"),
            None => inside,
        }
    }

    /// Shows the tail at the current target and scrolls it into view.
    fn aim_key_move(&mut self, cx: &mut Context<Self>) {
        let Some(m) = &self.key_move else {
            return;
        };
        let Some(t) = m.targets.get(m.at) else {
            return;
        };
        let (snap, ghost) = (t.snap.clone(), t.free);
        let Some(d) = self.drag.as_mut() else {
            return;
        };
        d.aim(snap, ghost);
        let rect = (ghost.0, ghost.1, d.width, d.tail_height);
        self.refresh_frame();
        self.scroll_to_block(rect);
        cx.notify();
    }

    /// A key while a block is lifted. Every key but Tab is the move's.
    pub(super) fn key_move_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(m) = &self.key_move else {
            return false;
        };
        let (n, at) = (m.targets.len(), m.at);
        let group = |i: usize| {
            m.targets[i]
                .snap
                .as_ref()
                .map(|s| s.target.clone())
                .unwrap_or_default()
        };
        let next = match key {
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(n - 1),
            "home" => 0,
            "end" => n - 1,
            // Left and Right jump to the stack before or after.
            "left" => {
                let here = group(at);
                let prev = (0..at).rev().find(|&i| group(i) != here);
                prev.map_or(0, |p| {
                    let g = group(p);
                    (0..=p)
                        .rev()
                        .take_while(|&i| group(i) == g)
                        .last()
                        .unwrap_or(p)
                })
            }
            "right" => {
                let here = group(at);
                (at..n).find(|&i| group(i) != here).unwrap_or(n - 1)
            }
            "enter" | "space" => {
                self.drop_key_move(cx);
                return true;
            }
            "escape" => {
                self.cancel_key_move(cx);
                return true;
            }
            "tab" => return false,
            _ => return true,
        };
        if let Some(m) = &mut self.key_move {
            m.at = next;
        }
        self.aim_key_move(cx);
        if let Some(text) = self.target_text() {
            self.announce(text);
        }
        true
    }

    /// Puts the tail down at the current target, as a pointer drop would.
    fn drop_key_move(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.key_move.take() else {
            return;
        };
        let Some(mut d) = self.drag.take() else {
            return;
        };
        let t = &m.targets[m.at];
        if m.at == m.start {
            self.frame = None;
            self.motion = super::Motion::new(self.duration_scale);
            self.announce(format!("{} stays where it was", m.label));
            cx.notify();
            return;
        }
        let edit = d.clone().finish();
        if let Some(s) = &d.snap {
            d.d = (s.x - d.origin.0, s.y - d.origin.1);
        }
        self.settled_block = Some(d);
        self.refresh_frame();
        self.arm_settle(cx);
        self.announce(format!("Dropped {} {}", m.label, t.text));
        cx.emit(super::CanvasEvent::Edit(edit));
        cx.notify();
    }

    /// Puts the tail back without an edit.
    pub(super) fn cancel_key_move(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.key_move.take() else {
            return;
        };
        self.drag = None;
        self.frame = None;
        self.frame_easing = false;
        self.motion = super::Motion::new(self.duration_scale);
        self.announce(format!("Move canceled: {} is back where it was", m.label));
        cx.notify();
    }

    /// The document changed under a keyboard move: drop the move unless
    /// the blocks are the same.
    pub(super) fn key_move_document(&mut self, same_blocks: bool) -> bool {
        if self.key_move.is_none() || same_blocks {
            return self.key_move.is_some();
        }
        if let Some(m) = self.key_move.take() {
            self.drag = None;
            self.frame = None;
            self.announce(format!(
                "Move canceled: the blocks changed, so pick up {} again",
                m.label
            ));
        }
        false
    }
}
