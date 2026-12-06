//! The scene `tests/parity/dump.js` records from a running QML canvas.

use serde::Deserialize;

use crate::silhouette::Surface;

#[derive(Debug, Clone, Deserialize)]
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

#[derive(Debug, Clone, Deserialize)]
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
}

#[derive(Debug, Clone, Deserialize)]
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
}

fn left() -> i32 {
    1
}

/// The SVG text inside a `data:image/svg+xml;utf8,` URL.
pub fn svg_data_url(source: &str) -> Option<String> {
    let body = source.strip_prefix("data:image/svg+xml;utf8,")?;
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&body[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn attr<'a>(svg: &'a str, name: &str) -> Option<&'a str> {
    let at = svg
        .find(&format!("{name}='"))
        .or_else(|| svg.find(&format!("{name}=\"")))?
        + name.len()
        + 2;
    let end = svg[at..].find(['\'', '"'])?;
    Some(&svg[at..at + end])
}

/// An SVG's width and height attributes.
pub fn svg_size(svg: &str) -> Option<(f64, f64)> {
    Some((
        attr(svg, "width")?.parse().ok()?,
        attr(svg, "height")?.parse().ok()?,
    ))
}

/// The first fill color in an SVG.
pub fn svg_fill(svg: &str) -> Option<String> {
    attr(svg, "fill").map(str::to_owned)
}
