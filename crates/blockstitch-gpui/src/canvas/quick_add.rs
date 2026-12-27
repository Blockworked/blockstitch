//! Placement for keyboard, assistive technology and double-click activation.
//! Use the same snap targets and edits as dragging. Never displace a value.
use super::{Entry, Kind, PaletteDrag, PaletteEdit, StitchCanvas, Value, WORLD_PAD, value_drag};
use blockstitch_view::{collections::Card, layout::TAB_DEPTH};

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn touches(self, other: Self, gap: f64) -> bool {
        self.x < other.x + other.w + gap
            && other.x < self.x + self.w + gap
            && self.y < other.y + other.h + gap
            && other.y < self.y + self.h + gap
    }
}

// Sweep across existing edges. If the visible area is full the next free
// row is just below the view and the canvas scrolls to reveal the addition.
fn free_space(view: Rect, (w, h): (f64, f64), obstacles: &[Rect]) -> Rect {
    const GAP: f64 = 18.;
    let left = view.x + ((view.w - w) / 2.).clamp(8., 32.);
    let mut y = view.y + 32.;
    let mut sorted = obstacles.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
    loop {
        let mut row = Rect { x: left, y, w, h };
        let mut next = f64::INFINITY;
        for &obstacle in &sorted {
            if !row.touches(obstacle, GAP) {
                continue;
            }
            row.x = obstacle.x + obstacle.w + GAP;
            next = next.min(obstacle.y + obstacle.h + GAP);
        }
        if row.x == left || row.x + w < view.x + view.w - 8. || !next.is_finite() {
            return row;
        }
        y = next;
    }
}

impl StitchCanvas {
    pub(super) fn quick_add(&mut self, spec: &Value, entry: Entry) -> PaletteEdit {
        let k = self.zoom.zoom;
        let (x, y) = self.world((0., 0.));
        let view = Rect {
            x,
            y,
            w: self.view.width / k,
            h: self.view.height / k,
        };
        let refs = self.refs();
        let layout = self.layout();
        let board = self.board(&refs);
        let drag = PaletteDrag::begin_entry(&layout, &board, spec, (0., 0.), entry.clone()).ok();
        let size = drag
            .as_ref()
            .map(|drag| (drag.ghost.w, drag.ghost.h))
            .unwrap_or((180., 58.));
        let mut obstacles = vec![];
        let mut scripts = vec![];
        for node in &self.strands {
            let area = Rect {
                x: node.x,
                y: node.y,
                w: node.w,
                h: node.h,
            };
            if view.touches(area, 0.)
                && let Kind::Strand { id } = &node.kind
            {
                scripts.push((id, area, obstacles.len()));
            }
            obstacles.push(area);
        }
        obstacles.extend(self.cards.iter().map(|c| Rect {
            x: c.x,
            y: c.y,
            w: c.w,
            h: c.h,
        }));
        let overlay = self.view_size();
        let lists = self
            .doc
            .list_editors
            .iter()
            .filter(|l| l.editor_visible)
            .map(|l| Card::list(l, overlay, 0.));
        let dicts = self
            .doc
            .dict_editors
            .iter()
            .filter(|d| d.editor_visible)
            .map(|d| Card::dict(d, overlay, 0.));
        obstacles.extend(lists.chain(dicts).map(|c| Rect {
            x: x + c.x / k,
            y: y + c.y / k,
            w: c.w / k,
            h: c.h / k,
        }));

        if let Some(mut drag) = drag {
            // A single empty condition is unambiguous. A second one, or any
            // already filled input, requires an explicit drag.
            if let Entry::Value { value, .. } = &entry
                && matches!(drag.ghost.kind, Kind::Chip { boolean: true, .. })
            {
                let mut slots = value_drag::slots(&layout, &board).into_iter().filter(|s| {
                    s.value["kind"] == "Bool"
                        && s.value.get("value").is_none()
                        && view.touches(
                            Rect {
                                x: s.x,
                                y: s.y,
                                w: s.w,
                                h: s.h,
                            },
                            0.,
                        )
                });
                if let Some(slot) = slots.next()
                    && slots.next().is_none()
                {
                    return PaletteEdit::PutValue {
                        location: slot.location,
                        value: value.clone(),
                    };
                }
            }
            if let [(id, stack, skip)] = scripts.as_slice()
                && drag.block.as_ref().is_some_and(|b| !b.fixed)
            {
                let target = Rect {
                    x: stack.x,
                    y: stack.y + stack.h - TAB_DEPTH,
                    w: size.0,
                    h: size.1,
                };
                if target.y < view.y + view.h
                    && target.x >= view.x
                    && obstacles
                        .iter()
                        .enumerate()
                        .all(|(i, r)| i == *skip || !r.touches(target, 4.))
                {
                    drag.move_to(&[], target.x, target.y, true);
                    if drag
                        .block
                        .as_ref()
                        .and_then(|b| b.snap.as_ref())
                        .is_some_and(|snap| {
                            snap.at_end && snap.path.len() == 1 && &snap.target == *id
                        })
                        && let Some(edit @ PaletteEdit::InsertInstruction { .. }) =
                            drag.end(target.x, target.y, true, &self.doc.variables)
                    {
                        self.show_addition(view, target);
                        return edit;
                    }
                }
            }
        }
        let point = free_space(view, size, &obstacles);
        self.show_addition(view, point);
        entry.add_at(
            point.x - WORLD_PAD,
            point.y - WORLD_PAD,
            &self.doc.variables,
        )
    }

    fn show_addition(&mut self, view: Rect, rect: Rect) {
        let bottom = rect.y + rect.h.min((view.h - 32.).max(0.)) + 16.;
        if bottom > view.y + view.h {
            self.zoom.glide = None;
            let top = (bottom - view.h) * self.zoom.zoom;
            let left = self.view.content_x;
            self.scroll
                .scroll_to(&mut self.view, left, top, true, 0., 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_finds_a_free_column_then_a_free_row() {
        let view = Rect {
            x: 200.,
            y: 100.,
            w: 500.,
            h: 300.,
        };
        let left = free_space(view, (220., 58.), &[]);
        let right = free_space(view, (190., 58.), &[left]);
        assert!(right.x > left.x + left.w && right.y == left.y);
        let below = free_space(view, (220., 96.), &[right, left]);
        assert!(below.y > left.y + left.h && below.x == left.x);
        let wide = free_space(view, (560., 54.), &[below, right, left]);
        assert!(wide.y > below.y + below.h && wide.x >= view.x);
    }
}
