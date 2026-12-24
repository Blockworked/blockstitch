//! Only the lifted blocks or value follow the pointer between target changes.

use std::rc::Rc;

use blockstitch_view::drag::Frame;
use blockstitch_view::layout::{Kind, Node};
use blockstitch_view::paint::Painter;
use blockstitch_view::scene::{Item, transform};
use blockstitch_view::value_drag::ValueFrame;

use super::{Rect, StitchCanvas};

#[derive(Default)]
pub(super) struct DragPaint {
    below: Vec<(Rect, Rc<Vec<Item>>)>,
    /// Floating values, which paint over the comment cards.
    floating: Vec<(Rect, Rc<Vec<Item>>)>,
    overlay: Vec<Item>,
    lifted: Vec<Item>,
    at: (f64, f64),
}

impl DragPaint {
    fn strand(painter: &Painter, node: &Node) -> (Rect, Rc<Vec<Item>>) {
        // An opening gap can push blocks past their strand's layout box.
        let mut right = node.x + node.w;
        let mut bottom = node.y + node.h;
        node.walk(0.0, 0.0, &mut |n, x, y| {
            if matches!(n.kind, Kind::Block { .. }) {
                right = right.max(x + n.w);
                bottom = bottom.max(y + n.h);
            }
        });
        let mut items = vec![];
        painter.paint(node, 0.0, 0.0, &mut items);
        (
            (node.x, node.y, right - node.x, bottom - node.y),
            Rc::new(items),
        )
    }

    pub(super) fn blocks(
        canvas: &StitchCanvas,
        painter: &Painter,
        mut frame: Frame,
        delta: (f64, f64),
    ) -> Self {
        if !canvas.run.is_empty() {
            for node in frame.below.iter_mut().chain(&mut frame.above) {
                canvas.run.apply(node);
            }
        }
        // Splice the animated targets into the cached board in document order.
        let mut targets = frame.below.iter().peekable();
        let mut paint = Self {
            below: Vec::with_capacity(canvas.strands.len()),
            at: delta,
            ..Self::default()
        };
        for (node, items) in canvas.strands.iter().zip(&canvas.strand_items) {
            let same = |n: &Node| match (&n.kind, &node.kind) {
                (Kind::Strand { id }, Kind::Strand { id: other })
                | (Kind::Floating { id }, Kind::Floating { id: other }) => id == other,
                _ => false,
            };
            let list = match node.kind {
                Kind::Floating { .. } => &mut paint.floating,
                _ => &mut paint.below,
            };
            if frame.above.as_ref().is_some_and(same) {
                continue;
            }
            if let Some(target) = targets.next_if(|target| same(target)) {
                list.push(Self::strand(painter, target));
            } else {
                list.push(((node.x, node.y, node.w, node.h), items.clone()));
            }
        }
        if let Some(preview) = &frame.preview {
            painter.paint_preview(preview, &mut paint.overlay);
        }
        if let Some(source) = &mut frame.above {
            take_lifted(painter, source, 0.0, 0.0, &mut paint.lifted);
            painter.paint(source, 0.0, 0.0, &mut paint.overlay);
            if canvas.settled_trash {
                paint.lifted.clear();
            }
        }
        paint
    }

    pub(super) fn value(
        painter: &Painter,
        strands: &[Node],
        ghost: Option<Node>,
        at: (f64, f64),
    ) -> Self {
        let mut paint = Self {
            below: strands
                .iter()
                .map(|node| Self::strand(painter, node))
                .collect(),
            at,
            ..Self::default()
        };
        if let Some(ghost) = ghost {
            painter.paint_value_frame(
                &ValueFrame {
                    strands: vec![],
                    ghost,
                },
                &mut paint.lifted,
            );
        }
        paint
    }

    pub(super) fn append_below(
        &self,
        items: &mut Vec<Item>,
        shown: impl Fn(Rect) -> bool,
        k: f64,
        (x, y): (f64, f64),
    ) {
        for (rect, drawn) in &self.below {
            if shown(*rect) {
                items.extend(transform(drawn, k, -x, -y));
            }
        }
    }

    /// What goes over the comment cards: floating values, the preview and
    /// what the pointer holds.
    pub(super) fn append_above(
        &self,
        items: &mut Vec<Item>,
        shown: impl Fn(Rect) -> bool,
        k: f64,
        (x, y): (f64, f64),
        at: Option<(f64, f64)>,
    ) {
        for (rect, drawn) in &self.floating {
            if shown(*rect) {
                items.extend(transform(drawn, k, -x, -y));
            }
        }
        items.extend(transform(&self.overlay, k, -x, -y));
        let (dx, dy) = at.unwrap_or(self.at);
        items.extend(transform(
            &self.lifted,
            k,
            (dx - self.at.0) * k - x,
            (dy - self.at.1) * k - y,
        ));
    }
}

// BlockDrag lights the roots of the lifted tail and raises them above their siblings.
// Keep each root's children together, including the bodies of a lifted wrap.
fn take_lifted(painter: &Painter, node: &mut Node, x: f64, y: f64, out: &mut Vec<Item>) {
    let (x, y) = (x + node.x, y + node.y);
    node.children.retain_mut(|child| {
        if matches!(child.kind, Kind::Block { lit: true, .. }) {
            painter.paint(child, x, y, out);
            false
        } else {
            take_lifted(painter, child, x, y, out);
            true
        }
    });
}
