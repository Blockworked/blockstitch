//! Only the lifted blocks or value follow the pointer between target changes.

use blockstitch_view::drag::Frame;
use blockstitch_view::layout::{Kind, Node};
use blockstitch_view::paint::Painter;
use blockstitch_view::scene::{Item, transform};
use blockstitch_view::value_drag::ValueFrame;

use super::Rect;

#[derive(Default)]
pub(super) struct DragPaint {
    below: Vec<(Rect, Vec<Item>)>,
    overlay: Vec<Item>,
    lifted: Vec<Item>,
    at: (f64, f64),
}

impl DragPaint {
    fn board(painter: &Painter, nodes: &[Node], at: (f64, f64)) -> Self {
        let below = nodes
            .iter()
            .map(|node| {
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
                ((node.x, node.y, right - node.x, bottom - node.y), items)
            })
            .collect();
        Self {
            below,
            at,
            ..Self::default()
        }
    }

    pub(super) fn blocks(
        painter: &Painter,
        mut frame: Frame,
        delta: (f64, f64),
        trash: bool,
    ) -> Self {
        let mut paint = Self::board(painter, &frame.below, delta);
        if let Some(preview) = &frame.preview {
            painter.paint_preview(preview, &mut paint.overlay);
        }
        if let Some(source) = &mut frame.above {
            take_lifted(painter, source, 0.0, 0.0, &mut paint.lifted);
            painter.paint(source, 0.0, 0.0, &mut paint.overlay);
            if trash {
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
        let mut paint = Self::board(painter, strands, at);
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

    pub(super) fn append(
        &self,
        items: &mut Vec<Item>,
        shown: impl Fn(Rect) -> bool,
        k: f64,
        (x, y): (f64, f64),
        at: Option<(f64, f64)>,
    ) {
        for (rect, drawn) in &self.below {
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
