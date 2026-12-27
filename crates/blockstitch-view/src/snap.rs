//! Where a dragged stack attaches, ported from `SnapGeometry.qml`: the
//! containers a stack can join (strands and mouths), measured with the
//! dragged tail already gone, and the best insertion point near a ghost.
//! `tests/snap.rs` holds it to a sweep of the real `findSnap`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::layout::{Context, FOOT_HEIGHT, MID_HEIGHT, Out, SPINE, TAB_DEPTH, str_of};

pub const SNAP_THRESHOLD: f64 = 36.0;
/// How much closer another spot must be before the current snap lets go.
pub const SNAP_STICKY: f64 = 8.0;

/// One step of a block path: its index in a list, and for a wrap block the
/// mouth the next step goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
}

/// A list a stack can join: a strand's top level, or one mouth of a block.
#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    pub strand: String,
    pub base: Vec<Step>,
    pub x: f64,
    pub y: f64,
    pub heights: Vec<f64>,
    pub caps: Vec<bool>,
    pub header_first: bool,
    pub accepts: String,
    /// For a reporter's branch, the blocks the reporter sits in.
    pub owners: Vec<(String, Vec<Step>)>,
}

/// A reporter's branch on the canvas (`ValueChip`'s `branchItem`): a list
/// addressed as its own strand, at view `(x, y)`.
#[derive(Debug, Clone, PartialEq)]
pub struct BranchRef {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub list: Vec<Value>,
    pub owners: Vec<(String, Vec<Step>)>,
}

/// The blocks being dragged out of the document, if any.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub strand: &'a str,
    pub path: &'a [Step],
    /// A whole strand picked up by its first block.
    pub whole: bool,
}

/// The dragged stack's own shape.
#[derive(Debug, Clone, Copy)]
pub struct Stack<'a> {
    pub height: f64,
    pub ends_cap: bool,
    pub connector: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snap {
    pub target: String,
    pub path: Vec<Step>,
    pub x: f64,
    pub y: f64,
    /// Where the target strand moves to when the stack goes in front of it.
    pub target_y: Option<f64>,
    pub empty: bool,
    pub at_end: bool,
}

/// A strand as the canvas holds it: document position plus blocks.
pub struct StrandRef<'a> {
    pub id: &'a str,
    pub x: f64,
    pub y: f64,
    pub blocks: &'a [Value],
}

fn with_slot(path: &[Step], slot: usize) -> Vec<Step> {
    let mut p = path.to_vec();
    if let Some(last) = p.last_mut() {
        last.slot = Some(slot);
    }
    p
}

fn base_eq(a: &[Step], b: &[Step]) -> bool {
    a == b
}

/// Whether `base` lies inside what the source takes with it.
fn inside_tail(base: &[Step], parent: &[Step], index: usize) -> bool {
    if base == parent || base.len() <= parent.len() || base[..parent.len()] != *parent {
        return false;
    }
    base[parent.len()].index >= index
}

struct Measure<'a, 'c> {
    cx: &'c Context<'a>,
    source: Option<(&'c str, &'c [Step])>,
}

impl Measure<'_, '_> {
    /// `layoutList`: the dragged tail drops out of its own list.
    fn remaining<'v>(&self, list: &'v [Value], strand: &str, base: &[Step]) -> &'v [Value] {
        match self.source {
            Some((s, path)) if s == strand && base_eq(base, &path[..path.len() - 1]) => {
                &list[..path[path.len() - 1].index.min(list.len())]
            }
            _ => list,
        }
    }
    fn heights(&self, list: &[Value], strand: &str, base: &[Step]) -> Out<Vec<f64>> {
        list.iter()
            .enumerate()
            .map(|(i, ins)| {
                let mut path = base.to_vec();
                path.push(Step {
                    index: i,
                    slot: None,
                });
                self.block_height(ins, strand, &path)
            })
            .collect()
    }
    fn mouth_height(&self, list: &[Value], strand: &str, base: &[Step]) -> Out<f64> {
        let rest = self.remaining(list, strand, base);
        let h: f64 = self
            .heights(rest, strand, base)?
            .iter()
            .map(|h| h - TAB_DEPTH)
            .sum();
        let cap = rest.last().is_some_and(|b| self.cx.is_cap(b));
        Ok(26f64.max(h + if cap { TAB_DEPTH } else { 0.0 }))
    }
    fn block_height(&self, ins: &Value, strand: &str, path: &[Step]) -> Out<f64> {
        if !self.cx.registry.is_wrap(str_of(ins, "type")) {
            return Ok(self.cx.block(ins)?.h);
        }
        let bodies = self.cx.bodies(ins);
        let n = bodies.len();
        let mut h = self.cx.wrap_head_height(ins)?
            + FOOT_HEIGHT
            + n.saturating_sub(1) as f64 * MID_HEIGHT
            + if self.cx.is_cap(ins) { 0.0 } else { TAB_DEPTH };
        for (k, body) in bodies.iter().enumerate() {
            h += self.mouth_height(body, strand, &with_slot(path, k))?;
        }
        Ok(h)
    }
    #[allow(clippy::too_many_arguments)]
    fn container(
        &self,
        strand: &str,
        base: Vec<Step>,
        x: f64,
        y: f64,
        list: &[Value],
        accepts: &str,
        top: bool,
    ) -> Out<Container> {
        let reg = self.cx.registry;
        Ok(Container {
            strand: strand.into(),
            heights: self.heights(list, strand, &base)?,
            caps: list.iter().map(|b| self.cx.is_cap(b)).collect(),
            header_first: top
                && list
                    .first()
                    .is_some_and(|b| reg.is_header(str_of(b, "type"))),
            accepts: accepts.into(),
            owners: vec![],
            base,
            x,
            y,
        })
    }
    fn children(
        &self,
        strand: &str,
        ins: &Value,
        path: &[Step],
        x: f64,
        y: f64,
        out: &mut Vec<Container>,
    ) -> Out<()> {
        let ty = str_of(ins, "type");
        if !self.cx.registry.is_wrap(ty) {
            return Ok(());
        }
        let mut top = self.cx.wrap_head_height(ins)?;
        for (k, body) in self.cx.bodies(ins).into_iter().enumerate() {
            let (cx, cy) = (x + SPINE, y + top);
            let base = with_slot(path, k);
            let accepts = if ty == "BranchCallBlock" {
                ""
            } else {
                self.cx.registry.mouth_connector(ty, k)
            };
            let c = self.container(strand, base.clone(), cx, cy, body, accepts, false)?;
            let mut child_top = cy;
            let heights = c.heights.clone();
            out.push(c);
            for (i, child) in body.iter().enumerate() {
                let mut p = base.clone();
                p.push(Step {
                    index: i,
                    slot: None,
                });
                self.children(strand, child, &p, cx, child_top, out)?;
                child_top += heights[i] - TAB_DEPTH;
            }
            top += self.mouth_height(body, strand, &base)? + MID_HEIGHT;
        }
        Ok(())
    }
}

/// `collectContainers` for strands at canvas `origin`, then reporters'
/// `branches`, with `source`'s tail measured out.
pub fn containers(
    cx: &Context,
    strands: &[StrandRef],
    branches: &[BranchRef],
    origin: (f64, f64),
    source: Option<Source>,
) -> Out<Vec<Container>> {
    let m = Measure {
        cx,
        source: source
            .filter(|s| !s.path.is_empty())
            .map(|s| (s.strand, s.path)),
    };
    let mut out = vec![];
    for s in strands {
        let (x, y) = (s.x + origin.0, s.y + origin.1);
        let accepts = s
            .blocks
            .first()
            .map(|b| cx.registry.connector(str_of(b, "type")))
            .unwrap_or("");
        let c = m.container(s.id, vec![], x, y, s.blocks, accepts, true)?;
        let heights = c.heights.clone();
        out.push(c);
        let mut top = y;
        for (j, ins) in s.blocks.iter().enumerate() {
            m.children(
                s.id,
                ins,
                &[Step {
                    index: j,
                    slot: None,
                }],
                x,
                top,
                &mut out,
            )?;
            top += heights[j] - TAB_DEPTH;
        }
    }
    for b in branches {
        let mut c = m.container(&b.id, vec![], b.x, b.y, &b.list, "", true)?;
        c.owners = b.owners.clone();
        let heights = c.heights.clone();
        out.push(c);
        let mut top = b.y;
        for (i, ins) in b.list.iter().enumerate() {
            let path = [Step {
                index: i,
                slot: None,
            }];
            m.children(&b.id, ins, &path, b.x, top, &mut out)?;
            top += heights[i] - TAB_DEPTH;
        }
    }
    Ok(out)
}

/// One insertion point a stack may take, before distance is weighed.
struct Spot<'c> {
    c: &'c Container,
    idx: usize,
    /// The gap's y.
    at: f64,
    len: usize,
    /// A strand's own top level, not a mouth or a branch.
    top: bool,
}

/// Every insertion point `stack` may take, container by container: the
/// rules of `findSnap` without the distances.
fn spots<'c>(containers: &'c [Container], source: Option<Source>, stack: Stack) -> Vec<Spot<'c>> {
    let src = source.filter(|s| !s.path.is_empty());
    let parent = src.map(|s| &s.path[..s.path.len() - 1]);
    let src_idx = src.map(|s| s.path[s.path.len() - 1].index);
    let mut out = vec![];
    for c in containers {
        if source.is_some_and(|s| s.whole && c.strand == s.strand) {
            continue;
        }
        // A branch inside the dragged tail goes with it.
        if let Some(s) = source
            && c.owners.iter().any(|(strand, path)| {
                strand == s.strand
                    && match s.path.split_last() {
                        Some((last, parent)) => inside_tail(path, parent, last.index),
                        None => inside_tail(path, &[], 0),
                    }
            })
        {
            continue;
        }
        let mut len = c.heights.len();
        if let (Some(s), Some(parent), Some(idx)) = (src, parent, src_idx)
            && !s.whole
            && c.strand == s.strand
        {
            if c.base == parent {
                len = len.min(idx);
            } else if inside_tail(&c.base, parent, idx) {
                continue;
            }
        }
        if c.accepts != stack.connector {
            continue;
        }
        // A reporter's branch takes a header first but never prepends.
        let top = c.base.is_empty() && !crate::drag::is_branch(&c.strand);
        let header_first = c.header_first && len > 0;
        let mut y = c.y;
        for idx in 0..=len {
            let at = y;
            if idx < len {
                y += c.heights[idx] - TAB_DEPTH;
            }
            if idx == 0 && header_first {
                continue;
            }
            if idx > 0 && c.caps[idx - 1] {
                continue;
            }
            if stack.ends_cap && idx < len {
                continue;
            }
            out.push(Spot {
                c,
                idx,
                at,
                len,
                top,
            });
        }
    }
    out
}

impl Spot<'_> {
    /// Whether the stack goes in front of a strand's first block.
    fn prepends(&self, stack: &Stack) -> bool {
        self.top && self.idx == 0 && self.len > 0 && stack.height > 0.0
    }

    fn snap(&self, origin_y: f64, stack: &Stack) -> Snap {
        let prepend = self.prepends(stack);
        let shift = if prepend {
            stack.height - TAB_DEPTH
        } else {
            0.0
        };
        let mut path = self.c.base.clone();
        path.push(Step {
            index: self.idx,
            slot: None,
        });
        Snap {
            target: self.c.strand.clone(),
            path,
            x: self.c.x,
            y: self.at - shift,
            target_y: prepend.then(|| crate::layout::js_round(self.c.y - origin_y - shift)),
            empty: self.len == 0,
            at_end: self.idx == self.len,
        }
    }
}

/// Every snap `stack` could take, in container order: where a keyboard
/// move can put it.
pub fn drop_targets(
    containers: &[Container],
    origin_y: f64,
    source: Option<Source>,
    stack: Stack,
) -> Vec<Snap> {
    spots(containers, source, stack)
        .iter()
        .map(|s| s.snap(origin_y, &stack))
        .collect()
}

/// `findSnap`: the insertion point nearest a ghost whose top-left is
/// `ghost`, keeping `prev` unless another beats it by `SNAP_STICKY`.
pub fn find_snap(
    containers: &[Container],
    ghost: (f64, f64),
    origin_y: f64,
    source: Option<Source>,
    prev: Option<(&str, &[Step])>,
    stack: Stack,
) -> Option<Snap> {
    let (gx, gy) = ghost;
    let mut best: Option<Snap> = None;
    let mut best_eff = f64::INFINITY;
    for spot in spots(containers, source, stack) {
        let c = spot.c;
        if (gx - c.x).abs() > SNAP_THRESHOLD {
            continue;
        }
        let (idx, at, len) = (spot.idx, spot.at, spot.len);
        let aligned = spot.top || (gx - c.x).abs() < 10.0;
        let bottom = if aligned && idx == 0 && len > 0 && !stack.ends_cap && stack.height > 0.0 {
            (gy + stack.height - TAB_DEPTH - at).abs()
        } else {
            f64::INFINITY
        };
        let dist = if spot.prepends(&stack) {
            bottom
        } else {
            (gy - at).abs().min(bottom)
        };
        if dist > SNAP_THRESHOLD {
            continue;
        }
        let snap = spot.snap(origin_y, &stack);
        let current = prev.is_some_and(|(t, p)| t == c.strand && p == snap.path.as_slice());
        let distance = (gx - c.x).hypot(dist);
        let eff = if current {
            (distance - SNAP_STICKY).max(0.0)
        } else {
            distance
        };
        if best.is_none() || eff < best_eff {
            best = Some(snap);
            best_eff = eff;
        }
    }
    best
}
