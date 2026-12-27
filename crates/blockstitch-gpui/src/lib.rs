//! Experimental GPUI renderer for blockstitch.
//!
//! G0 is a spike: it paints a scene dumped from the real QML canvas
//! (`tests/parity/dump.js`) with GPUI, so text and outline rendering can be
//! compared pixel for pixel before any layout is ported.

pub mod access;
pub mod canvas;
pub mod collections;
mod component;
pub mod controls;
pub mod definition;
pub mod dialog;
pub mod dock;
pub mod dropdown;
pub mod editor;
pub mod label;
pub mod list;
pub mod list_scroll;
pub mod palette;
mod picture;
pub mod popups;
pub mod progress;
pub mod property_form;
pub mod resize;
pub mod scene;
pub mod scroll;
mod text_input;
pub mod tooltip;
pub use blockstitch_view::silhouette;

use gpui::{
    App, Bounds, Corners, Edges, Font, FontFeatures, FontStyle, FontWeight, Hsla, PathBuilder,
    Pixels, Point, Rgba, SharedString, TextAlign, TextRun, TransformationMatrix, Window, point, px,
    quad, size,
};
use scene::{Item, Scene};
use silhouette::Cmd;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// The family every QML Text resolves to through the app font.
pub const FONT_FAMILY: &str = "Atkinson Hyperlegible Next";

/// Registers the bundled Atkinson Hyperlegible Next faces with GPUI's text system.
pub fn load_fonts(cx: &App) -> anyhow::Result<()> {
    label::resolve_mono(cx);
    let fonts = [
        &include_bytes!("../../../tests/parity/fonts/AtkinsonHyperlegibleNext-Regular.ttf")[..],
        &include_bytes!("../../../tests/parity/fonts/AtkinsonHyperlegibleNext-Medium.ttf")[..],
        &include_bytes!("../../../tests/parity/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf")[..],
        &include_bytes!("../../../tests/parity/fonts/AtkinsonHyperlegibleNext-Bold.ttf")[..],
    ];
    cx.text_system().add_fonts(
        fonts
            .iter()
            .map(|b| std::borrow::Cow::Borrowed(*b))
            .collect(),
    )
}

/// Parses Qt's `#rrggbb` / `#aarrggbb` color text.
pub fn color(text: &str, opacity: f64) -> Hsla {
    let hex = text.trim_start_matches('#');
    let v = u32::from_str_radix(hex, 16).unwrap_or(0);
    let (a, r, g, b) = if hex.len() == 8 {
        (v >> 24, (v >> 16) & 255, (v >> 8) & 255, v & 255)
    } else {
        (255, (v >> 16) & 255, (v >> 8) & 255, v & 255)
    };
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0 * opacity as f32,
    }
    .into()
}

fn p(x: f64, y: f64) -> Point<Pixels> {
    point(px(x as f32), px(y as f32))
}

/// A path's local coordinates do not change when the user pans or zooms.
struct Outline {
    commands: Vec<Cmd>,
    top: f64,
    bottom: f64,
}

fn outline(svg: &str) -> Rc<Outline> {
    thread_local! {
        static CACHE: RefCell<HashMap<String, Rc<Outline>>> = RefCell::default();
    }
    CACHE.with_borrow_mut(|cache| {
        if let Some(hit) = cache.get(svg) {
            return hit.clone();
        }
        let commands = silhouette::parse_svg(svg);
        // The control points bound the whole curve, including negative offsets.
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for cmd in &commands {
            let (a, b) = match *cmd {
                Cmd::Move(_, y) | Cmd::Line(_, y) => (y, y),
                Cmd::Quad(_, cy, _, y) => (cy, y),
                Cmd::Close => continue,
            };
            top = top.min(a).min(b);
            bottom = bottom.max(a).max(b);
        }
        let path = Rc::new(Outline {
            commands,
            top,
            bottom,
        });
        // Bound retained data even with many unique or deeply nested shapes.
        if svg.len() <= 4096 {
            if cache.len() >= 256 {
                cache.clear();
            }
            cache.insert(svg.to_owned(), path.clone());
        }
        path
    })
}

fn build(cmds: &[Cmd], ox: f64, oy: f64, k: f64, mut b: PathBuilder) -> Option<gpui::Path> {
    for c in cmds {
        match *c {
            Cmd::Move(x, y) => b.move_to(p(ox + x * k, oy + y * k)),
            Cmd::Line(x, y) => b.line_to(p(ox + x * k, oy + y * k)),
            Cmd::Quad(cx, cy, x, y) => {
                b.curve_to(p(ox + x * k, oy + y * k), p(ox + cx * k, oy + cy * k))
            }
            Cmd::Close => b.close(),
        }
    }
    b.build().ok()
}

/// Paints a dumped scene, item by item, in the order QML stacked them.
pub fn paint_scene(scene: &Scene, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
    paint_list(&scene.items, origin, window, cx);
}

/// Paints a paint list with its (0, 0) at `origin`.
pub fn paint_list(items: &[Item], origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let ox = f64::from(origin.x);
    let oy = f64::from(origin.y);
    paint_items(items, &mut 0, ox, oy, window, cx);
}

fn paint_items(
    items: &[Item],
    at: &mut usize,
    ox: f64,
    oy: f64,
    window: &mut Window,
    cx: &mut App,
) {
    let clip = window.content_mask().bounds;
    let outside = |top: f64, bottom: f64| {
        oy + top > f64::from(clip.bottom()) || oy + bottom < f64::from(clip.top())
    };
    while *at < items.len() {
        let item = &items[*at];
        *at += 1;
        match item {
            Item::Clip { x, y, w, h } => {
                let bounds = Bounds::new(p(ox + x, oy + y), size(px(*w as f32), px(*h as f32)));
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    paint_items(items, at, ox, oy, window, cx)
                });
            }
            Item::Unclip => return,
            Item::Canvas { items, .. } => paint_items(items, &mut 0, ox, oy, window, cx),
            Item::Rect {
                x,
                y,
                w,
                h,
                color: fill,
                radius,
                border,
                border_width,
                opacity,
            } => {
                let bounds = Bounds::new(p(ox + x, oy + y), size(px(*w as f32), px(*h as f32)));
                window.paint_quad(quad(
                    bounds,
                    Corners::all(px(*radius as f32)),
                    color(fill, *opacity),
                    Edges::all(px(*border_width as f32)),
                    color(border.as_deref().unwrap_or("#00000000"), *opacity),
                    gpui::BorderStyle::Solid,
                ));
            }
            Item::Gradient {
                x,
                y,
                w,
                h,
                radius,
                border,
                border_width,
                opacity,
                horizontal,
                stops,
            } => paint_gradient(
                (ox + x, oy + y, *w, *h),
                *radius,
                stops,
                *horizontal,
                (border.as_deref(), *border_width),
                *opacity,
                window,
            ),
            Item::Path {
                x,
                y,
                svg,
                fill,
                stroke,
                stroke_width,
                opacity,
                scale,
                surface,
            } => {
                let k = if *scale > 0.0 { *scale } else { 1.0 };
                // One visible block can keep a very long strand in the scene.
                // Reject hidden silhouettes before parsing and binning curves.
                if let Some(surface) = surface {
                    let bleed = (16. + stroke_width) * k;
                    if ox + x - bleed > f64::from(clip.right())
                        || oy + y - bleed > f64::from(clip.bottom())
                        || ox + x + surface.width * k + bleed < f64::from(clip.left())
                        || oy + y + surface.height * k + bleed < f64::from(clip.top())
                    {
                        continue;
                    }
                }
                let path = outline(svg);
                let pad = stroke_width * k + 1.;
                if outside(y + path.top * k - pad, y + path.bottom * k + pad) {
                    continue;
                }
                let cmds = &path.commands;
                if let Some(fill) = fill.as_deref().filter(|f| color(f, 1.0).a > 0.0)
                    && let Some(path) = build(cmds, ox + x, oy + y, k, PathBuilder::fill())
                {
                    window.paint_path(path, color(fill, *opacity));
                }
                if let Some(stroke) = stroke
                    .as_deref()
                    .filter(|s| color(s, 1.0).a > 0.0 && *stroke_width > 0.0)
                {
                    let style = gpui::PathStyle::Stroke(gpui::StrokeOptions {
                        line_width: (*stroke_width * k) as f32,
                        line_join: gpui::LineJoin::Round,
                        ..Default::default()
                    });
                    if let Some(path) = build(
                        cmds,
                        ox + x,
                        oy + y,
                        k,
                        PathBuilder::stroke(px(1.0)).with_style(style),
                    ) {
                        window.paint_path(path, color(stroke, *opacity));
                    }
                }
            }
            Item::Text(t) => {
                if t.line_height <= 0. && outside(t.y - t.size, t.y + t.h + t.size) {
                    continue;
                }
                paint_text(t, ox, oy, window, cx);
            }
            Item::Icon {
                x,
                y,
                w,
                h,
                body,
                color: stroke,
                stroke_width,
                filled,
                opacity,
                name,
                rotation,
            } => {
                if outside(y - 1., y + h + 1.) {
                    continue;
                }
                // The same SVG LucideIcon builds, drawn as a monochrome mask.
                let svg = format!(
                    "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24' fill='{}' stroke='#000' stroke-width='{}' stroke-linecap='round' stroke-linejoin='round'>{}</svg>",
                    if *filled { "#000" } else { "none" },
                    stroke_width,
                    if *rotation == 0.0 {
                        body.clone()
                    } else {
                        format!("<g transform='rotate({rotation} 12 12)'>{body}</g>")
                    }
                );
                let bounds = Bounds::new(p(ox + x, oy + y), size(px(*w as f32), px(*h as f32)));
                let key: SharedString =
                    format!("icon:{name}:{stroke_width}:{filled}:{rotation}").into();
                let _ = window.paint_svg(
                    bounds,
                    key,
                    Some(svg.as_bytes()),
                    TransformationMatrix::unit(),
                    color(stroke, *opacity),
                    cx,
                );
            }
            Item::Image {
                x,
                y,
                w,
                h,
                source,
                fill_mode,
                opacity,
                scale,
            } => {
                paint_image(
                    *x, *y, *w, *h, source, *fill_mode, *opacity, *scale, ox, oy, window, cx,
                );
            }
        }
    }
}

/// A linear gradient as GPUI draws one: two stops a quad, so a strip of
/// several stops is a quad a span, rounded only at its ends.
fn mix_rgba(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    let m = |x: f32, y: f32| x + (y - x) * t;
    gpui::Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
}

fn paint_gradient(
    (x, y, w, h): (f64, f64, f64, f64),
    radius: f64,
    stops: &[scene::Stop],
    horizontal: bool,
    (border, border_width): (Option<&str>, f64),
    opacity: f64,
    window: &mut Window,
) {
    let angle = if horizontal { 90.0 } else { 180.0 };
    let r = px(radius as f32);
    let (start, len) = if horizontal { (x, w) } else { (y, h) };
    // GPUI mixes gradient stops through linear light, Qt in plain sRGB, so
    // each span is cut into short pieces whose ends are mixed here in sRGB.
    let mut cuts: Vec<(f64, gpui::Rgba)> = vec![];
    for pair in stops.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let (lo, hi) = (a.position.clamp(0.0, 1.0), b.position.clamp(0.0, 1.0));
        if hi <= lo {
            continue;
        }
        let (ca, cb) = (
            gpui::Rgba::from(color(&a.color, opacity)),
            gpui::Rgba::from(color(&b.color, opacity)),
        );
        let (e0, e1) = (start + lo * len, start + hi * len);
        let pieces = ((e1 - e0) / 4.0).ceil().max(1.0) as usize;
        for i in 0..=pieces {
            let t = i as f64 / pieces as f64;
            // Inner cuts land on whole pixels so pieces meet without a seam.
            let at = if i == 0 || i == pieces {
                e0 + t * (e1 - e0)
            } else {
                (e0 + t * (e1 - e0)).round()
            };
            let c = mix_rgba(ca, cb, t as f32);
            if i == 0 && cuts.last().is_some_and(|l| l.0 == at) {
                cuts.pop();
            }
            cuts.push((at, c));
        }
    }
    let n = cuts.len().saturating_sub(1);
    for (k, pair) in cuts.windows(2).enumerate() {
        let ((lo, ca), (hi, cb)) = (pair[0], pair[1]);
        if hi <= lo {
            continue;
        }
        let bounds = if horizontal {
            Bounds::new(p(lo, y), size(px((hi - lo) as f32), px(h as f32)))
        } else {
            Bounds::new(p(x, lo), size(px(w as f32), px((hi - lo) as f32)))
        };
        let (first, last) = (k == 0, k + 1 == n);
        let pick = |on: bool| if on { r } else { px(0.) };
        let corners = if horizontal {
            Corners {
                top_left: pick(first),
                bottom_left: pick(first),
                top_right: pick(last),
                bottom_right: pick(last),
            }
        } else {
            Corners {
                top_left: pick(first),
                top_right: pick(first),
                bottom_left: pick(last),
                bottom_right: pick(last),
            }
        };
        let fill = gpui::linear_gradient(
            angle,
            gpui::linear_color_stop(gpui::Hsla::from(ca), 0.0),
            gpui::linear_color_stop(gpui::Hsla::from(cb), 1.0),
        );
        window.paint_quad(quad(
            bounds,
            corners,
            fill,
            Edges::all(px(0.)),
            color("#00000000", 1.0),
            gpui::BorderStyle::Solid,
        ));
    }
    if let Some(border) = border.filter(|_| border_width > 0.0) {
        let bounds = Bounds::new(p(x, y), size(px(w as f32), px(h as f32)));
        window.paint_quad(quad(
            bounds,
            Corners::all(r),
            color("#00000000", 1.0),
            Edges::all(px(border_width as f32)),
            color(border, opacity),
            gpui::BorderStyle::Solid,
        ));
    }
}

pub fn paint_text(t: &scene::Text, ox: f64, oy: f64, window: &mut Window, cx: &mut App) {
    let font = Font {
        family: match t.family.as_deref() {
            Some("monospace") => label::mono_family(),
            Some(f) => f.to_string().into(),
            None => FONT_FAMILY.into(),
        },
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight(t.weight as f32),
        style: if t.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
    };
    let font_size = px(t.size as f32);
    let shape = |text: String, window: &mut Window| {
        let text: SharedString = text.into();
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: color(&t.color, t.opacity),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, font_size, &[run], None)
    };
    let lines = t.lines();
    for (i, text) in lines.iter().enumerate() {
        let mut line = shape(text.replace('\n', " "), window);
        // Qt's ElideRight: the longest prefix that fits with an ellipsis.
        let room = t.w - t.left_padding;
        // Qt's own width decides, since GPUI's run a little wider.
        if t.elide && t.content_width > room + 0.01 {
            let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
            let (mut lo, mut hi) = (0, ends.len());
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                let cut = shape(format!("{}\u{2026}", &text[..ends[mid]]), window);
                if f64::from(cut.width) <= room {
                    lo = mid
                } else {
                    hi = mid - 1
                }
            }
            line = shape(
                format!("{}\u{2026}", &text[..ends.get(lo).copied().unwrap_or(0)]),
                window,
            );
        }
        // Put GPUI's baseline where Qt's is: paint_line centres ascent+descent in
        // the line height, so pick the top that lands the baseline on Qt's.
        let line_height = line.ascent + line.descent;
        let width = f64::from(line.width);
        let x = match t.h_align {
            2 => t.x + t.w - width,
            4 => t.x + (t.w - width) / 2.0,
            _ => t.x + t.left_padding,
        };
        if std::env::var_os("PARITY_WIDTHS").is_some() {
            println!(
                "PARITY-WIDTH {:?} qml={:.3} gpui={:.3}",
                t.text, t.content_width, width
            );
        }
        let top = oy + t.y + t.baseline + i as f64 * t.line_height - f64::from(line.ascent);
        let _ = line.paint(
            p(ox + x, top),
            line_height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

/// Group 64 dots into one atlas mask. Centering dots inside the stamp avoids
/// stitching four separately rounded quadrants together on fractional zooms.
fn paint_grid(origin: (f64, f64), pitch: f64, tint: Hsla, window: &mut Window, cx: &App) {
    const COUNT: usize = 8;
    static MASK: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        use std::fmt::Write;
        let side = COUNT * 44;
        let mut svg =
            format!("<svg xmlns='http://www.w3.org/2000/svg' width='{side}' height='{side}'>");
        for y in 0..COUNT {
            for x in 0..COUNT {
                write!(
                    svg,
                    "<circle cx='{}' cy='{}' r='2.3'/>",
                    22 + 44 * x,
                    22 + 44 * y
                )
                .unwrap();
            }
        }
        svg.push_str("</svg>");
        svg
    });
    let viewport = window.content_mask().bounds;
    let side = pitch * COUNT as f64;
    let dpi = window.scale_factor();
    // GPUI caches by raster size. Bound the number of atlas entries even when
    // zooming continuously, and let the sprite transform handle exact placement.
    let physical = side as f32 * dpi;
    let raster = (physical / 176.).log2().round().clamp(-2., 2.).exp2() * 176.;
    let edge = px(raster / dpi);
    let bounds = Bounds::new(p(0., 0.), size(edge, edge));
    let k = physical / raster;
    let first = |start: Pixels, phase: f64| {
        let start = f64::from(start);
        start - (start - phase + pitch / 2.).rem_euclid(side)
    };
    let left = first(viewport.left(), origin.0);
    let mut y = first(viewport.top(), origin.1);
    while y < f64::from(viewport.bottom()) {
        let mut x = left;
        while x < f64::from(viewport.right()) {
            let transform = TransformationMatrix::unit()
                .translate(p(x, y).scale(dpi))
                .scale(size(k, k));
            let _ = window.paint_svg(
                bounds,
                "blockstitch:grid8".into(),
                Some(MASK.as_bytes()),
                transform,
                tint,
                cx,
            );
            x += side;
        }
        y += side;
    }
}

/// The canvas's dot grid, an SVG tile of one dot, or a picture on a block.
#[allow(clippy::too_many_arguments)]
fn paint_image(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    source: &str,
    fill_mode: i32,
    opacity: f64,
    scale: f64,
    ox: f64,
    oy: f64,
    window: &mut Window,
    cx: &mut App,
) {
    if fill_mode == 1 {
        let bounds = Bounds::new(p(ox + x, oy + y), size(px(w as f32), px(h as f32)));
        return picture::paint(source, bounds, window, cx);
    }
    let Some(svg) = scene::svg_data_url(source) else {
        return;
    };
    let tile = scene::svg_size(&svg)
        .map(|(tw, th)| (tw * scale, th * scale))
        .unwrap_or((w, h));
    let dot = scene::svg_fill(&svg).unwrap_or_else(|| "#ffffff".into());
    if fill_mode == 3 && scale > 0. && svg.contains("id='blockstitch-grid'") {
        return paint_grid((ox + x, oy + y), tile.0, color(&dot, opacity), window, cx);
    }
    let key: SharedString = format!("tile:{}", svg.len()).into();
    let viewport = window.content_mask().bounds;
    let (cols, rows) = if fill_mode == 3 {
        (
            (w * scale / tile.0).ceil() as i64,
            (h * scale / tile.1).ceil() as i64,
        )
    } else {
        (1, 1)
    };
    // Skip tiles hidden by the surrounding editor, even inside the window.
    let c0 = ((f64::from(viewport.left()) - ox - x) / tile.0)
        .floor()
        .max(0.0) as i64;
    let r0 = ((f64::from(viewport.top()) - oy - y) / tile.1)
        .floor()
        .max(0.0) as i64;
    let c1 = (((f64::from(viewport.right()) - ox - x) / tile.0).ceil() as i64).min(cols);
    let r1 = (((f64::from(viewport.bottom()) - oy - y) / tile.1).ceil() as i64).min(rows);
    for r in r0..r1 {
        for c in c0..c1 {
            let bounds = Bounds::new(
                p(ox + x + c as f64 * tile.0, oy + y + r as f64 * tile.1),
                size(px(tile.0 as f32), px(tile.1 as f32)),
            );
            let _ = window.paint_svg(
                bounds,
                key.clone(),
                Some(svg.as_bytes()),
                TransformationMatrix::unit(),
                color(&dot, opacity),
                cx,
            );
        }
    }
}
struct RowPress<T> {
    start: (f64, f64),
    target: Option<T>,
}

impl<T> RowPress<T> {
    fn new(start: (f64, f64), target: T) -> Self {
        Self {
            start,
            target: Some(target),
        }
    }

    fn moved(&mut self, at: (f64, f64)) {
        if (at.0 - self.start.0).hypot(at.1 - self.start.1)
            >= blockstitch_view::drag::DRAG_THRESHOLD
        {
            self.target = None;
        }
    }

    fn release(mut self, at: (f64, f64), inside: bool) -> Option<T> {
        self.moved(at);
        self.target.filter(|_| inside)
    }
}
