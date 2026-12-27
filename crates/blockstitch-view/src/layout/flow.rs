//! Lay out long headers, actions and values on multiple lines before
//! positioning the stack. A field and its suggestion button stay together.
use super::{Anchor, Context, HEAD_HEIGHT, Kind, Node, Out, TextMeasure, Value, row, str_of};

pub(super) fn control(ty: &str) -> bool {
    matches!(ty, "If" | "IfElse" | "Repeat" | "Forever" | "While")
}

// Snap positions must use the same header as paint. Measure just the test,
// so a deeply nested script does not lay out all its bodies again here.
impl Context<'_> {
    pub(crate) fn wrap_head_height(&self, ins: &Value) -> Out<f64> {
        let ty = str_of(ins, "type");
        let Some(width) = self
            .registry
            .row_width
            .filter(|w| *w >= 132. && control(ty))
        else {
            return Ok(HEAD_HEIGHT);
        };
        let icon = self.icon(self.registry.icon_for(ty), 16.);
        let head = row(
            7.,
            vec![
                (icon, Anchor::Centre),
                (self.control_head(ins, ty)?, Anchor::Centre),
            ],
        );
        Ok(fit_control(&head, width, self.measure).map_or(HEAD_HEIGHT, |(_, h)| h))
    }
}

pub(super) fn fit_control(
    fields: &Node,
    width: f64,
    measure: &dyn TextMeasure,
) -> Option<(Node, f64)> {
    let [icon, test] = fields.children.as_slice() else {
        return None;
    };
    if fields.w + 28. <= width || !matches!(test.kind, Kind::Group) {
        return None;
    }
    let mut parts = Node::new(Kind::Group, 0., 0.);
    parts.children.push(icon.clone());
    parts.children.extend_from_slice(&test.children);
    let head = flow(&parts, width - 28., measure)?;
    let height = HEAD_HEIGHT.max(head.h + 16.);
    Some((head, height))
}

impl Node {
    pub(crate) fn fit_row(&mut self, width: f64, measure: &dyn TextMeasure) {
        if self.w <= width
            || width < 96.
            || (width < 132. && matches!(self.kind, Kind::Block { .. }))
        {
            return;
        }
        match (&mut self.kind, self.children.as_mut_slice()) {
            (Kind::Block { surface, .. }, [face, fields])
                if matches!(surface.shape.as_str(), "header" | "stack" | "cap") =>
            {
                let Kind::Surface { surface: paint, .. } = &mut face.kind else {
                    return;
                };
                let Some(mut next) = flow(fields, width - 22., measure) else {
                    return;
                };
                self.h += next.h - fields.h;
                self.w = (next.w + 22.).max(108.);
                next.x = 11.;
                next.y = fields.y;
                *fields = next;
                surface.width = self.w;
                surface.height = self.h;
                *paint = surface.clone();
                face.w = self.w;
                face.h = self.h;
            }
            (
                Kind::Chip {
                    boolean,
                    wrapped,
                    branches: false,
                    ..
                },
                [fields],
            ) => {
                let pad = if *boolean { 26. } else { 16. };
                let Some(mut next) = flow(fields, width - pad, measure) else {
                    return;
                };
                *wrapped = true;
                self.w = next.w + pad;
                self.h = next.h + 10.;
                next.x = pad / 2.;
                next.y = 5.;
                *fields = next;
            }
            _ => {}
        }
    }
}

fn flow(fields: &Node, max: f64, measure: &dyn TextMeasure) -> Option<Node> {
    if !matches!(fields.kind, Kind::Group) || fields.children.is_empty() {
        return None;
    }
    let gap = 5.;
    let mut parts = vec![];
    for (index, field) in fields.children.iter().enumerate() {
        // A long sentence next to the leading icon can itself need two lines.
        let icon = if index == 1 && matches!(fields.children[0].kind, Kind::Icon { .. }) {
            fields.children[0].w + gap
        } else {
            0.
        };
        if let Kind::Text {
            text, size, weight, ..
        } = &field.kind
            && field.w + icon > max
        {
            let mut words = text.split_whitespace().peekable();
            let mut available = max - icon;
            while let Some(word) = words.next() {
                let mut line = word.to_owned();
                while let Some(more) = words.peek() {
                    let proposed = format!("{line} {more}");
                    if measure.advance(&proposed, *size, *weight) > available {
                        break;
                    }
                    line = proposed;
                    words.next();
                }
                let mut part = field.clone();
                part.w = measure.advance(&line, *size, *weight);
                if let Kind::Text { text, .. } = &mut part.kind {
                    *text = line;
                }
                parts.push(part);
                available = max;
            }
        } else {
            let mut part = field.clone();
            if part.w > max {
                // Each operator argument is a row of its own. Reflow a test
                // inside that row but never separate a leaf from its menu.
                if matches!(part.kind, Kind::Group)
                    && part
                        .children
                        .iter()
                        .any(|n| matches!(n.kind, Kind::Chip { .. }))
                {
                    let inner = flow(&part, max, measure)?;
                    part.w = inner.w;
                    part.h = inner.h;
                    part.children = inner.children;
                } else if matches!(part.kind, Kind::Chip { .. }) {
                    part.fit_row(max, measure);
                }
            }
            parts.push(part);
        }
    }
    let mut lines = vec![];
    let mut line = vec![];
    let mut used = 0.;
    let mut parts = parts.into_iter().peekable();
    while let Some(field) = parts.next() {
        if field.w > max {
            return None;
        }
        let mut needed = field.w;
        // Prefer "x [10]" together, even if the label alone still fits.
        if let Some(next) = parts.peek()
            && matches!(field.kind, Kind::Text { .. })
            && !matches!(next.kind, Kind::Text { .. })
            && field.w + gap + next.w <= max
            && !matches!(line.first(), Some((Node {kind: Kind::Icon { .. }, ..}, _)) if line.len() == 1)
        {
            needed += gap + next.w;
        }
        if used + needed > max {
            lines.push(row(gap, std::mem::take(&mut line)));
            used = 0.;
        }
        used += field.w + gap;
        line.push((field, Anchor::Centre));
    }
    if line.is_empty() {
        return None;
    }
    lines.push(row(gap, line));
    let width = lines.iter().map(|l| l.w).fold(0., f64::max);
    let mut out = Node::new(Kind::Group, width, 0.);
    for mut line in lines {
        let pad = if out.h == 0. { 0. } else { 4. };
        for mut child in line.children.drain(..) {
            child.y += out.h + pad;
            out.children.push(child);
        }
        out.h += line.h + pad;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{layout::Slot, measure::Table};

    #[test]
    fn wrap_keeps_editable_slots_in_bounds_and_draft_unchanged() {
        let fields = row(
            5.,
            (0..5)
                .map(|i| {
                    let field = Node::new(Kind::Group, 60., 24.).slot(Slot::Arg(i));
                    (field, Anchor::Centre)
                })
                .collect(),
        );
        let measure = Table::new(&[]);
        let wrapped = flow(&fields, 130., &measure).unwrap();
        assert_eq!((wrapped.w, wrapped.h), (125., 80.));
        assert_eq!(wrapped.children.len(), 5);
        for (i, field) in wrapped.children.iter().enumerate() {
            assert_eq!(field.slot, Some(Slot::Arg(i)));
            assert_eq!(
                (field.x, field.y),
                ((i % 2) as f64 * 65., (i / 2) as f64 * 28.)
            );
            assert!(field.x + field.w <= wrapped.w && field.y + field.h <= wrapped.h);
        }
        assert_eq!((fields.w, fields.h), (320., 24.));
        assert!(flow(&fields, 55., &measure).is_none());
    }
}
