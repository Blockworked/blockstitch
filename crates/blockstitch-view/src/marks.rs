//! Run and debug marks on canvas blocks (`CanvasState`): running, paused,
//! breakpoints, markers and the reveal flash, and where a click on a
//! breakpoint bar or a marker lands.

use std::collections::{BTreeMap, HashSet};

use crate::drag::hit_test;
use crate::layout::{Kind, Node};

/// What one block shows beyond its document (`InstructionBlock`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// Its connector doesn't fit its list (an older file): outlined in red.
    pub misplaced: bool,
    pub running: bool,
    pub paused: bool,
    pub flashing: bool,
    pub breakpoint: bool,
    /// A marker's message, such as the last run's error there.
    pub mark: Option<String>,
}

impl Marks {
    /// Outlined even when not hovered.
    pub fn outlined(&self) -> bool {
        self.running || self.paused || self.flashing
    }
}

/// Where `node` paints among its siblings: a running, paused or flashed
/// block sits over its neighbours (z 3) so its outline isn't covered.
pub fn z(node: &Node) -> f64 {
    match &node.kind {
        Kind::Block { marks, .. } if marks.outlined() => node.z.max(3.0),
        _ => node.z,
    }
}

/// The canvas's marks by instruction id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunState {
    pub running: HashSet<String>,
    pub paused: HashSet<String>,
    pub breakpoints: HashSet<String>,
    pub marks: BTreeMap<String, String>,
    pub flash: Option<String>,
}

impl RunState {
    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
            && self.paused.is_empty()
            && self.breakpoints.is_empty()
            && self.marks.is_empty()
            && self.flash.is_none()
    }

    /// Sets every block's marks under `node`.
    pub fn apply(&self, node: &mut Node) {
        if let Kind::Block { id, marks, .. } = &mut node.kind {
            marks.running = self.running.contains(id);
            marks.paused = self.paused.contains(id);
            marks.flashing = self.flash.as_ref() == Some(id);
            marks.breakpoint = self.breakpoints.contains(id);
            marks.mark = self.marks.get(id).cloned();
        }
        for c in &mut node.children {
            self.apply(c);
        }
    }
}

/// The breakpoint bar of a block `h` high, relative to it (x, y, w, h).
pub fn breakpoint_bar(h: f64) -> (f64, f64, f64, f64) {
    let y = (50f64.min(h - crate::layout::TAB_DEPTH) / 2.0 - 11.0).round();
    (5.0, y, 4.0, 22.0)
}

/// The marker of a block `w` wide, relative to it.
pub fn marker(w: f64) -> (f64, f64, f64, f64) {
    (w - 12.0, -6.0, 18.0, 18.0)
}

/// A click on a block's mark.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkHit {
    Breakpoint(String),
    Marker(String),
}

/// What a click at (`x`, `y`) on `nodes` (painted in order) lands on, if a
/// breakpoint bar (4 px of slack) or a marker sits on top there: a later
/// block or value chip under the point covers it.
pub fn mark_at<'a>(nodes: impl IntoIterator<Item = &'a Node>, x: f64, y: f64) -> Option<MarkHit> {
    fn visit(node: &Node, ox: f64, oy: f64, x: f64, y: f64, top: &mut Option<MarkHit>) {
        let (nx, ny) = (ox + node.x, oy + node.y);
        let inside = |(l, t, w, h): (f64, f64, f64, f64), m: f64| {
            x >= nx + l - m && y >= ny + t - m && x < nx + l + w + m && y < ny + t + h + m
        };
        match &node.kind {
            Kind::Block { surface, .. } if hit_test(surface, x - nx, y - ny) => *top = None,
            Kind::Chip { .. } if inside((0.0, 0.0, node.w, node.h), 0.0) => *top = None,
            _ => {}
        }
        let mut kids: Vec<&Node> = node.children.iter().collect();
        kids.sort_by(|a, b| z(a).total_cmp(&z(b)));
        for c in kids {
            visit(c, nx, ny, x, y, top);
        }
        if let Kind::Block { id, marks, .. } = &node.kind {
            if marks.breakpoint && inside(breakpoint_bar(node.h), 4.0) {
                *top = Some(MarkHit::Breakpoint(id.clone()));
            }
            if marks.mark.is_some() && inside(marker(node.w), 0.0) {
                *top = Some(MarkHit::Marker(id.clone()));
            }
        }
    }
    let mut top = None;
    for n in nodes {
        visit(n, 0.0, 0.0, x, y, &mut top);
    }
    top
}
