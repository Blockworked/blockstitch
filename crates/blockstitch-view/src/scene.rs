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
}

fn left() -> i32 {
    1
}
