//! Picking up blocks on the canvas and where they land, ported from
//! `BlockDragArea.qml` (press, threshold) and `BlockDrag.qml` (the drag
//! session and the edit a drop sends). `tests/drag.rs` holds it to a trace of
//! the real canvas. Points are in view coordinates, with document (0, 0) at
//! `origin`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::layout::{Context, Kind, Node, Out, TAB_DEPTH, js_round, str_of};
use crate::silhouette::Surface;
use crate::snap::{self, Container, Snap, Source, Stack, Step, StrandRef};

/// How far a press moves before it becomes a drag.
pub const DRAG_THRESHOLD: f64 = 5.0;

/// The edit a drop asks the host for, named as the canvas signals are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Edit {
    StrandMoved {
        strand: String,
        x: f64,
        y: f64,
    },
    InstructionSplit {
        strand: String,
        path: Vec<Step>,
        x: f64,
        y: f64,
    },
    StrandsMerged {
        strand: String,
        target: String,
        path: Vec<Step>,
        #[serde(rename = "targetY")]
        target_y: Option<f64>,
    },
    TailMerged {
        strand: String,
        path: Vec<Step>,
        target: String,
        #[serde(rename = "targetPath")]
        target_path: Vec<Step>,
        #[serde(rename = "targetY")]
        target_y: Option<f64>,
    },
    /// Dropped outside the canvas: the host decides (a trash, another window).
    #[serde(rename = "blockDragOutside")]
    Outside {
        strand: String,
        path: Vec<Step>,
        tail: usize,
    },
}

/// A block under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub strand: String,
    pub path: Vec<Step>,
    /// The block's top-left in view coordinates.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The canvas's laid-out strands, with what a drag needs to know about them.
pub struct Board<'a> {
    pub strands: &'a [StrandRef<'a>],
    pub nodes: &'a [Node],
    pub origin: (f64, f64),
}

/// `InstructionBlock.hitTest`: the silhouette, without the notch cut out of
/// its top and with the tab hanging off its bottom.
pub fn hit_test(s: &Surface, x: f64, y: f64) -> bool {
    let inside = |x0: f64, y0: f64, w: f64, h: f64| x >= x0 && y >= y0 && x < x0 + w && y < y0 + h;
    let (w, t) = (s.width, TAB_DEPTH);
    if s.shape != "wrap" {
        let tab = s.shape != "cap";
        let body = if tab { s.height - t } else { s.height };
        if inside(0.0, 0.0, w, body) {
            return !(s.shape != "header" && inside(13.0, 0.0, 30.0, t));
        }
        return tab && inside(13.0, body, 30.0, t);
    }
    if inside(0.0, 0.0, w, s.head_height) {
        return !inside(13.0, 0.0, 30.0, t);
    }
    if inside(s.spine + 13.0, s.head_height, 30.0, t) {
        return true;
    }
    let n = s.mouth_heights.len().max(1);
    let mut top = s.head_height;
    for k in 0..n {
        let mh = s.mouth_heights.get(k).copied().unwrap_or(crate::layout::EMPTY_MOUTH);
        let bar = top + mh;
        let foot = k == n - 1;
        if inside(0.0, top, s.spine, mh) {
            return true;
        }
        let bar_h = if foot { s.foot_height } else { s.mid_height };
        if inside(0.0, bar, w, bar_h) {
            let flat = s.flat_ends.get(k).copied().unwrap_or(false);
            return !(inside(s.spine + 13.0, bar, 30.0, t) && !flat);
        }
        let tab_x = if foot { 13.0 } else { s.spine + 13.0 };
        if !(foot && !s.foot_tab) && inside(tab_x, bar + bar_h, 30.0, t) {
            return true;
        }
        top = bar + bar_h;
    }
    false
}

/// What takes a press before the block under it does.
fn takes_press(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Chip { .. }
            | Kind::Leaf { .. }
            | Kind::Combo { .. }
            | Kind::Field
            | Kind::TextField { .. }
            | Kind::Button
            | Kind::AddComponent
            | Kind::RemoveComponent
            | Kind::EnumLeaf { .. }
            | Kind::Keycap
            | Kind::Pick
            | Kind::BoxLeaf { .. }
    )
}

/// Every block's path in its strand, by id.
fn paths(cx: &Context, strands: &[StrandRef]) -> HashMap<String, (String, Vec<Step>)> {
    fn walk(
        cx: &Context,
        strand: &str,
        list: &[Value],
        base: &[Step],
        out: &mut HashMap<String, (String, Vec<Step>)>,
    ) {
        for (i, ins) in list.iter().enumerate() {
            let mut path = base.to_vec();
            path.push(Step {
                index: i,
                slot: None,
            });
            out.insert(str_of(ins, "id").to_string(), (strand.to_string(), path.clone()));
            for (k, body) in cx.bodies(ins).into_iter().enumerate() {
                if body.is_empty() {
                    continue;
                }
                let mut p = path.clone();
                p.last_mut().unwrap().slot = Some(k);
                walk(cx, strand, body, &p, out);
            }
        }
    }
    let mut out = HashMap::new();
    for s in strands {
        walk(cx, s.id, s.blocks, &[], &mut out);
    }
    out
}

impl Board<'_> {
    /// The block a press at `(x, y)` picks up: the topmost one whose
    /// silhouette holds it, unless a value or field on it takes the press.
    pub fn pick(&self, cx: &Context, x: f64, y: f64) -> Option<Picked> {
        let mut hit: Option<(&Node, f64, f64)> = None;
        let mut piece = false;
        for n in self.nodes {
            n.walk(0.0, 0.0, &mut |node, nx, ny| match &node.kind {
                Kind::Block { surface, .. } if hit_test(surface, x - nx, y - ny) => {
                    hit = Some((node, nx, ny));
                    piece = false;
                }
                k if takes_press(k)
                    && x >= nx
                    && y >= ny
                    && x < nx + node.w
                    && y < ny + node.h =>
                {
                    piece = true;
                }
                _ => {}
            });
        }
        let (node, nx, ny) = hit.filter(|_| !piece)?;
        let Kind::Block { id, .. } = &node.kind else {
            unreachable!()
        };
        let (strand, path) = paths(cx, self.strands).remove(id)?;
        Some(Picked {
            strand,
            path,
            x: nx,
            y: ny,
            w: node.w,
            h: node.h,
        })
    }

    fn strand(&self, id: &str) -> Option<&StrandRef<'_>> {
        self.strands.iter().find(|s| s.id == id)
    }
}

/// The list a path's last step indexes into.
pub fn list_for<'v>(cx: &Context, blocks: &'v [Value], base: &[Step]) -> &'v [Value] {
    let mut list = blocks;
    for step in base {
        let Some(ins) = list.get(step.index) else {
            return &[];
        };
        list = cx
            .bodies(ins)
            .get(step.slot.unwrap_or(0))
            .copied()
            .unwrap_or_default();
    }
    list
}

/// A left press on the canvas, until it moves far enough to drag.
#[derive(Debug, Clone)]
pub struct Press {
    pub picked: Picked,
    pub x: f64,
    pub y: f64,
}

impl Press {
    /// Whether the pointer at `(x, y)` has gone far enough to start a drag.
    pub fn past_threshold(&self, x: f64, y: f64) -> bool {
        (x - self.x).hypot(y - self.y) >= DRAG_THRESHOLD
    }
}

/// A tail of blocks being dragged: `BlockDrag.qml` between begin and end.
#[derive(Debug, Clone)]
pub struct BlockDrag {
    pub strand: String,
    pub path: Vec<Step>,
    pub tail: usize,
    pub whole: bool,
    /// Pointer and block top-left at pick-up.
    pub start: (f64, f64),
    pub origin: (f64, f64),
    pub d: (f64, f64),
    pub width: f64,
    pub height: f64,
    /// The whole tail's height, which is what snaps.
    pub tail_height: f64,
    pub ends_cap: bool,
    pub connector: String,
    /// Strands that start with a header block never attach.
    pub fixed: bool,
    pub snap: Option<Snap>,
    doc_origin: (f64, f64),
    strand_x: f64,
    strand_y: f64,
    containers: Vec<Container>,
}

impl BlockDrag {
    /// Picks `press` up, measuring every container with the tail gone.
    pub fn begin(cx: &Context, board: &Board, press: &Press) -> Out<Option<Self>> {
        let p = &press.picked;
        let Some(strand) = board.strand(&p.strand) else {
            return Ok(None);
        };
        let (base, last) = p.path.split_at(p.path.len() - 1);
        let list = list_for(cx, strand.blocks, base);
        let tail = &list[last[0].index.min(list.len())..];
        let Some(first) = tail.first() else {
            return Ok(None);
        };
        let whole = p.path.len() == 1 && p.path[0].index == 0;
        let mut heights = HashMap::new();
        let mut widths = HashMap::new();
        for n in board.nodes {
            n.walk(0.0, 0.0, &mut |node, _, _| {
                if let Kind::Block { id, .. } = &node.kind {
                    heights.insert(id.clone(), node.h);
                    widths.insert(id.clone(), node.w);
                }
            });
        }
        let mut width = p.w;
        let mut tail_height = 0.0;
        for ins in tail {
            let id = str_of(ins, "id");
            width = width.max(widths.get(id).copied().unwrap_or(0.0));
            tail_height += heights.get(id).copied().unwrap_or(58.0);
        }
        tail_height -= TAB_DEPTH * (tail.len() as f64 - 1.0);
        let source = Source {
            strand: &p.strand,
            path: &p.path,
            whole,
        };
        let containers = snap::containers(cx, board.strands, board.origin, Some(source))?;
        Ok(Some(Self {
            strand: p.strand.clone(),
            path: p.path.clone(),
            tail: tail.len(),
            whole,
            start: (press.x, press.y),
            origin: (p.x, p.y),
            d: (0.0, 0.0),
            width,
            height: p.h,
            tail_height,
            ends_cap: tail.last().is_some_and(|b| cx.is_cap(b)),
            connector: cx.registry.connector(str_of(first, "type")).to_string(),
            fixed: cx.registry.is_header(str_of(first, "type")),
            snap: None,
            doc_origin: board.origin,
            strand_x: strand.x,
            strand_y: strand.y,
            containers,
        }))
    }

    /// The dragged block's top-left now.
    pub fn ghost(&self) -> (f64, f64) {
        (self.origin.0 + self.d.0, self.origin.1 + self.d.1)
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        self.d = (x - self.start.0, y - self.start.1);
        if self.fixed {
            self.snap = None;
            return;
        }
        let prev = self.snap.as_ref().map(|s| (s.target.as_str(), s.path.as_slice()));
        let snap = snap::find_snap(
            &self.containers,
            self.ghost(),
            self.doc_origin.1,
            Some(Source {
                strand: &self.strand,
                path: &self.path,
                whole: self.whole,
            }),
            prev,
            Stack {
                height: self.tail_height,
                ends_cap: self.ends_cap,
                connector: &self.connector,
            },
        );
        self.snap = snap;
    }

    /// The drop at `(x, y)`; `inside` says whether that is still over the canvas.
    pub fn end(mut self, x: f64, y: f64, inside: bool) -> Edit {
        self.move_to(x, y);
        if !inside {
            return Edit::Outside {
                strand: self.strand,
                path: self.path,
                tail: self.tail,
            };
        }
        if let Some(s) = self.snap.take().filter(|s| !s.target.is_empty()) {
            return if self.whole {
                Edit::StrandsMerged {
                    strand: self.strand,
                    target: s.target,
                    path: s.path,
                    target_y: s.target_y,
                }
            } else {
                Edit::TailMerged {
                    strand: self.strand,
                    path: self.path,
                    target: s.target,
                    target_path: s.path,
                    target_y: s.target_y,
                }
            };
        }
        let (dx, dy) = self.d;
        if self.whole {
            Edit::StrandMoved {
                strand: self.strand,
                x: js_round(self.strand_x + dx),
                y: js_round(self.strand_y + dy),
            }
        } else {
            let (gx, gy) = self.ghost();
            Edit::InstructionSplit {
                strand: self.strand,
                path: self.path,
                x: js_round(gx - self.doc_origin.0),
                y: js_round(gy - self.doc_origin.1),
            }
        }
    }
}
