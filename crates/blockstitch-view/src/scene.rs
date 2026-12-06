//! A painted canvas as a flat list: what `tests/parity/dump.js` records
//! from the QML, and what `paint` makes of a layout. Frontends paint it.

use serde::{Deserialize, Serialize};

use crate::silhouette::Surface;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    #[serde(default = "one")]
    pub dpr: f64,
    pub background: String,
    pub items: Vec<Item>,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Item {
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: String,
        #[serde(default)]
        radius: f64,
        border: Option<String>,
        #[serde(default, rename = "borderWidth")]
        border_width: f64,
        opacity: f64,
    },
    Path {
        x: f64,
        y: f64,
        svg: String,
        fill: Option<String>,
        stroke: Option<String>,
        #[serde(rename = "strokeWidth")]
        stroke_width: f64,
        opacity: f64,
        #[serde(default = "one")]
        scale: f64,
        /// Set when the path is a block silhouette.
        surface: Option<Surface>,
    },
    Text(Text),
    Icon {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        name: String,
        body: String,
        color: String,
        #[serde(rename = "strokeWidth")]
        stroke_width: f64,
        filled: bool,
        opacity: f64,
        /// Degrees clockwise about its centre.
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f64,
    },
    Image {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        source: String,
        #[serde(rename = "fillMode")]
        fill_mode: i32,
        opacity: f64,
        #[serde(default = "one")]
        scale: f64,
    },
    Clip {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    Unclip,
    /// A Rectangle filled with a linear gradient, top to bottom unless
    /// `horizontal`.
    Gradient {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radius: f64,
        border: Option<String>,
        #[serde(rename = "borderWidth")]
        border_width: f64,
        opacity: f64,
        horizontal: bool,
        stops: Vec<Stop>,
    },
    /// A QML `Canvas`: its box, and what its script draws, in scene
    /// coordinates. The dump only knows the box.
    Canvas {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        opacity: f64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<Item>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub position: f64,
    pub color: String,
}

impl Item {
    /// Drawn under a parent of opacity `a`, as QML multiplies it down.
    pub fn fade(&mut self, a: f64) {
        match self {
            Item::Rect { opacity, .. }
            | Item::Path { opacity, .. }
            | Item::Icon { opacity, .. }
            | Item::Image { opacity, .. }
            | Item::Gradient { opacity, .. } => *opacity *= a,
            Item::Text(t) => t.opacity *= a,
            Item::Canvas { opacity, items, .. } => {
                *opacity *= a;
                items.iter_mut().for_each(|i| i.fade(a));
            }
            Item::Clip { .. } | Item::Unclip => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Text {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub color: String,
    pub opacity: f64,
    pub size: f64,
    pub weight: f64,
    #[serde(default)]
    pub italic: bool,
    pub baseline: f64,
    #[serde(default = "left")]
    pub h_align: i32,
    #[serde(default)]
    pub left_padding: f64,
    #[serde(default)]
    pub content_width: f64,
    /// Elided on the right with an ellipsis when wider than the box.
    #[serde(default)]
    pub elide: bool,
    /// Spacing of the lines of a multi-line text; 0 for a single line.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub line_height: f64,
    /// Where a wrapping text area starts each line past the first, in chars.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<usize>,
    /// A font family of its own, such as "monospace".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
}

impl Text {
    /// The lines it shows: one, its newlines', or where it wrapped.
    pub fn lines(&self) -> Vec<String> {
        if self.line_height <= 0.0 {
            return vec![self.text.clone()];
        }
        if self.breaks.is_empty() {
            return self.text.split('\n').map(str::to_string).collect();
        }
        let chars: Vec<char> = self.text.chars().collect();
        let mut starts = vec![0];
        starts.extend(self.breaks.iter().map(|&b| b.min(chars.len())));
        starts.push(chars.len());
        starts
            .windows(2)
            .map(|w| {
                let line: String = chars[w[0]..w[1].max(w[0])].iter().collect();
                line.trim_end_matches('\n').to_string()
            })
            .collect()
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn left() -> i32 {
    1
}

impl Scene {
    /// The scene drawn at `zoom` and then moved by `(dx, dy)`, as a canvas
    /// shows it scrolled and zoomed.
    pub fn transformed(&self, zoom: f64, dx: f64, dy: f64) -> Vec<Item> {
        transform(&self.items, zoom, dx, dy)
    }
}

/// `items` scaled by `zoom` about the origin, then moved by (dx, dy).
pub fn transform(items: &[Item], zoom: f64, dx: f64, dy: f64) -> Vec<Item> {
    let p = |x: f64, y: f64| (x * zoom + dx, y * zoom + dy);
    items
        .iter()
        .map(|item| {
            let mut item = item.clone();
            match &mut item {
                Item::Rect {
                    x,
                    y,
                    w,
                    h,
                    radius,
                    border_width,
                    ..
                } => {
                    (*x, *y) = p(*x, *y);
                    *w *= zoom;
                    *h *= zoom;
                    *radius *= zoom;
                    *border_width *= zoom;
                }
                Item::Gradient {
                    x,
                    y,
                    w,
                    h,
                    radius,
                    border_width,
                    ..
                } => {
                    (*x, *y) = p(*x, *y);
                    *w *= zoom;
                    *h *= zoom;
                    *radius *= zoom;
                    *border_width *= zoom;
                }
                Item::Path { x, y, scale, .. } => {
                    (*x, *y) = p(*x, *y);
                    *scale *= zoom;
                }
                Item::Text(t) => {
                    (t.x, t.y) = p(t.x, t.y);
                    t.w *= zoom;
                    t.h *= zoom;
                    t.size *= zoom;
                    t.baseline *= zoom;
                    t.left_padding *= zoom;
                    t.content_width *= zoom;
                    t.line_height *= zoom;
                }
                Item::Icon { x, y, w, h, .. } | Item::Clip { x, y, w, h } => {
                    (*x, *y) = p(*x, *y);
                    *w *= zoom;
                    *h *= zoom;
                }
                Item::Image {
                    x, y, w, h, scale, ..
                } => {
                    (*x, *y) = p(*x, *y);
                    *w *= zoom;
                    *h *= zoom;
                    *scale *= zoom;
                }
                Item::Canvas {
                    x, y, w, h, items, ..
                } => {
                    (*x, *y) = p(*x, *y);
                    *w *= zoom;
                    *h *= zoom;
                    *items = transform(items, zoom, dx, dy);
                }
                Item::Unclip => {}
            }
            item
        })
        .collect()
}
