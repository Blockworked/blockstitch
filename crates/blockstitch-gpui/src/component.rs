//! The + and × controls share their block's layout in both editor surfaces.
use crate::controls::Kit;
use blockstitch_view::{
    layout::Kind,
    popups::MenuItem,
    scene::Item,
    tips::{TipHit, TipTarget},
    value_drag::{RowControl, RowControlAt},
};
use gpui::{Pixels, Point, point, px};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Button {
    pub rect: (f64, f64, f64, f64),
    remove: bool,
}

impl Button {
    pub fn from_hit(hit: &TipHit) -> Option<Self> {
        let remove = match hit.target {
            TipTarget::AddComponent => false,
            TipTarget::RemoveComponent { .. } => true,
            _ => return None,
        };
        Some(Self {
            rect: hit.rect,
            remove,
        })
    }

    pub fn from_node(node: &blockstitch_view::layout::Node, x: f64, y: f64) -> Option<Self> {
        let remove = match node.kind {
            Kind::AddComponent(_) => false,
            Kind::RemoveComponent(_) => true,
            _ => return None,
        };
        Some(Self {
            rect: (x, y, node.w, node.h),
            remove,
        })
    }

    pub fn transform(self, k: f64, dx: f64, dy: f64) -> Self {
        let (x, y, w, h) = self.rect;
        Self {
            rect: (x * k + dx, y * k + dy, w * k, h * k),
            ..self
        }
    }

    // Align the tooltip above the whole row, independent of which edge
    // of the button the pointer entered from.
    pub fn anchor(self, origin: Point<Pixels>) -> Point<Pixels> {
        let (x, y, w, h) = self.rect;
        origin + point(px((x + w / 2.) as f32), px((y - h * 0.75) as f32))
    }

    pub fn highlight(self, items: &mut [Item], kit: &Kit) {
        let (left, top, width, height) = self.rect;
        let painter = kit.painter();
        // Work on the visible copy. The cached row stays in its resting state.
        for item in items.iter_mut().rev() {
            match item {
                Item::Icon {
                    x, y, name, color, ..
                } if name == if self.remove { "x" } else { "plus" }
                    && (left..left + width).contains(&*x)
                    && (top..top + height).contains(&*y) =>
                {
                    *color = painter.c(if self.remove { "danger" } else { "accent" });
                    if self.remove {
                        break;
                    }
                }
                Item::Rect {
                    x,
                    y,
                    w,
                    h,
                    color,
                    border,
                    ..
                } if !self.remove
                    && (*x - left).abs() < 0.01
                    && (*y - top).abs() < 0.01
                    && *w == width
                    && *h == height =>
                {
                    *color = painter.c("panelRaised");
                    *border = Some(painter.c("accent"));
                    break;
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn choices(control: &RowControlAt) -> Vec<MenuItem> {
    control
        .choices
        .iter()
        .enumerate()
        .map(|(i, choice)| {
            let mut item = MenuItem {
                text: choice.label.clone(),
                enabled: true,
                ..Default::default()
            };
            if let RowControl::Components { options, .. } = &control.target {
                if item.text.is_empty() {
                    item.text = choice.value.clone();
                }
                item.icon_name = options[i]
                    .icon
                    .as_deref()
                    .filter(|icon| !icon.is_empty())
                    .unwrap_or("plus")
                    .to_owned();
            }
            item
        })
        .collect()
}
