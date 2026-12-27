//! What a laid-out canvas paints, item by item in QML's paint order, ported
//! from the QML that draws each piece. `tests/paint.rs` holds it to the
//! scene `tests/parity/dump.js` records from the real canvas.

use crate::icons::Icons;
use crate::layout::centred;
use crate::layout::{Edge, Kind, Node, Tone};
use crate::marks::Marks;
use crate::measure::{NORMAL, TextMeasure};
use crate::scene::{Item, Text};
use crate::silhouette;
use crate::tokens::{BLOCK_TEXT, COLORS};

/// A font's vertical metrics, as Qt's FontMetrics gives them.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
pub struct FontMetrics {
    pub size: f64,
    pub weight: u16,
    pub ascent: f64,
    pub height: f64,
    /// Measured in the monospace family rather than the theme's.
    #[serde(default, rename = "family", deserialize_with = "monospace")]
    pub mono: bool,
}

fn monospace<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let family: Option<String> = serde::Deserialize::deserialize(d)?;
    Ok(family.as_deref() == Some("monospace"))
}

pub struct Painter<'a> {
    pub dark: bool,
    /// For which blocks are parts; without it none are.
    pub registry: Option<&'a crate::rows::Registry>,
    pub measure: &'a dyn TextMeasure,
    pub fonts: &'a [FontMetrics],
    pub icons: &'a Icons,
}

/// A theme color by its `Theme.qml` name.
pub fn theme(name: &str, dark: bool) -> &'static str {
    COLORS
        .iter()
        .find(|c| c.name == name)
        .map_or("#ff00ff", |c| c.pair.pick(dark))
}

const CLEAR: &str = "#00000000";

/// The fill and outline of the block a surface belongs to.
struct Body {
    fill: &'static str,
    outline: String,
    /// The outline while lit (hovered, running, flashed...).
    lit: Option<String>,
    width: f64,
}

impl Edge {
    fn stroke_width(self) -> f64 {
        match self {
            Edge::Target => 2.4,
            Edge::Lit => 1.6,
            Edge::Plain => 1.0,
        }
    }
}

impl Painter<'_> {
    pub fn c(&self, name: &str) -> String {
        theme(name, self.dark).into()
    }
    fn tone(&self, t: &Tone) -> String {
        match t {
            Tone::Text => self.c("text"),
            Tone::Dim => self.c("textDim"),
            Tone::Accent => self.c("accent"),
            Tone::Color(c) => c.clone(),
        }
    }
    pub(crate) fn font(&self, size: f64, weight: u16) -> FontMetrics {
        self.font_in(false, size, weight)
    }
    /// The monospace family's metrics with `mono`.
    pub fn font_in(&self, mono: bool, size: f64, weight: u16) -> FontMetrics {
        self.fonts
            .iter()
            .find(|f| f.mono == mono && f.size == size && f.weight == weight)
            .or_else(|| self.fonts.iter().find(|f| f.mono == mono && f.size == size))
            .copied()
            .unwrap_or_else(|| panic!("no font metrics for {size}px weight {weight}"))
    }
    /// One line's height, as Qt lays text out (whole pixels).
    pub fn line(&self, size: f64, weight: u16) -> f64 {
        self.font(size, weight).height.ceil()
    }

    /// Light the root outline of a painted palette entry before closing the list clip.
    pub fn highlight_entry(&self, node: &Node, x: f64, y: f64, items: &mut Vec<Item>) {
        let (tone, wrap) = match &node.kind {
            Kind::Block { hover, surface, .. } => (hover, surface.shape == "wrap"),
            Kind::Chip { reference, .. } => (reference, false),
            _ => return,
        };
        // Skip the chip's transparent glow path and leave nested inputs alone.
        for item in items.iter_mut() {
            if let Item::Path {
                x: px,
                y: py,
                stroke,
                stroke_width,
                ..
            } = item
                && (*px, *py) == (x, y)
                && *stroke_width > 0.0
            {
                *stroke = Some(self.tone(tone));
                if matches!(node.kind, Kind::Chip { .. }) {
                    *stroke_width = Edge::Lit.stroke_width();
                }
                if wrap {
                    // Like a lit canvas wrap, raise the outline over the mouth contents.
                    let mut outline = item.clone();
                    if let Item::Path { fill, surface, .. } = &mut outline {
                        *fill = Some(CLEAR.into());
                        *surface = None;
                    }
                    items.push(outline);
                }
                break;
            }
        }
    }

    /// Everything `node` (at `(x, y)` in its parent) paints.
    pub fn paint(&self, node: &Node, x: f64, y: f64, out: &mut Vec<Item>) {
        self.paint_in(node, x, y, None, out);
    }

    /// `body`: the fill and outline of the block a surface belongs to.
    fn paint_in(&self, node: &Node, x: f64, y: f64, body: Option<&Body>, out: &mut Vec<Item>) {
        let (x, y) = (x + node.x, y + node.y);
        let (w, h) = (node.w, node.h);
        let rect = |color: String, radius: f64, border: Option<String>| Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border_width: if border.is_some() { 1.0 } else { 0.0 },
            border,
            opacity: 1.0,
        };
        let field = || rect(self.c("field"), 5.0, Some(self.c("border")));
        match &node.kind {
            Kind::Surface { surface, fill } => out.push(Item::Path {
                x,
                y,
                svg: silhouette::to_svg(&silhouette::outline(surface)),
                fill: Some(self.c(fill.unwrap_or(body.map_or("block", |b| b.fill)))),
                stroke: Some(match body {
                    Some(b) => b.lit.clone().unwrap_or_else(|| b.outline.clone()),
                    None => self.c("border"),
                }),
                stroke_width: body.map_or(1.3, |b| b.width),
                opacity: 1.0,
                scale: 1.0,
                surface: Some(surface.clone()),
            }),
            Kind::Icon { name, size, tone } => out.push(self.icon(name, x, y, *size, tone)),
            Kind::Text {
                text,
                size,
                weight,
                tone,
                top,
                centre,
                elide,
            } => {
                if !text.is_empty() {
                    let (cw, ch) = self.measure.text(text, *size, *weight);
                    let free = if *centre { (h - top - ch) / 2.0 } else { 0.0 };
                    out.push(Item::Text(Text {
                        x,
                        y,
                        w,
                        h,
                        text: text.clone(),
                        color: self.tone(tone),
                        opacity: 1.0,
                        size: *size,
                        weight: f64::from(*weight),
                        italic: false,
                        baseline: top + free + self.font(*size, *weight).ascent,
                        h_align: 1,
                        left_padding: 0.0,
                        content_width: cw,
                        elide: *elide,
                        line_height: 0.0,
                        breaks: vec![],
                        family: None,
                    }));
                }
            }
            Kind::Combo { keycap: true, .. } => out.push(field()),
            Kind::Combo { text, .. } | Kind::EnumLeaf { text, .. } => {
                out.push(rect(self.c("panelRaised"), 5.0, Some(self.c("border"))));
                out.push(self.icon(
                    "chevron-down",
                    x + w - if text.is_empty() { (w + 15.) / 2. } else { 24. },
                    y + (h - 15.0) / 2.0,
                    15.0,
                    &Tone::Text,
                ));
                let line = self.line(BLOCK_TEXT, NORMAL);
                out.push(Item::Text(Text {
                    x: x + 8.0,
                    y,
                    w: (w - 34.0).max(0.),
                    h,
                    text: text.clone(),
                    color: self.c("text"),
                    opacity: 1.0,
                    size: BLOCK_TEXT,
                    weight: f64::from(NORMAL),
                    italic: false,
                    baseline: (h - line) / 2.0 + self.font(BLOCK_TEXT, NORMAL).ascent,
                    h_align: 1,
                    left_padding: 0.0,
                    content_width: self.measure.text(text, BLOCK_TEXT, NORMAL).0,
                    elide: true,
                    line_height: 0.0,
                    breaks: vec![],
                    family: None,
                }));
            }
            Kind::Structured { text } => {
                out.push(rect(self.c("field"), 5.0, Some(self.c("border"))));
                let (tw, th) = self.measure.text(text, BLOCK_TEXT, NORMAL);
                out.push(Item::Text(Text {
                    x: x + centred(w, tw).round(),
                    y: y + centred(h, th).round(),
                    w: tw,
                    h: th,
                    text: text.clone(),
                    color: self.c("text"),
                    opacity: 1.0,
                    size: BLOCK_TEXT,
                    weight: f64::from(NORMAL),
                    italic: false,
                    baseline: self.font(BLOCK_TEXT, NORMAL).ascent,
                    h_align: 1,
                    left_padding: 0.0,
                    content_width: tw,
                    elide: false,
                    line_height: 0.0,
                    breaks: vec![],
                    family: None,
                }));
            }
            Kind::Leaf {
                text,
                label,
                swatch,
                flat,
                focused,
                expand,
            } => {
                if !flat {
                    let border = if *focused { "accent" } else { "border" };
                    out.push(rect(self.c("field"), 5.0, Some(self.c(border))));
                }
                if *swatch {
                    out.push(Item::Rect {
                        x: x + 7.,
                        y: y + 6.,
                        w: 15.,
                        h: 15.,
                        color: text.clone(),
                        radius: 3.,
                        border_width: 1.,
                        border: Some(self.c("border")),
                        opacity: 1.,
                    });
                }
                if !text.is_empty() {
                    let inset = if *swatch { 27. } else { 7. };
                    out.push(self.input(label.as_ref().unwrap_or(text), x, y, w, h, inset, 2.0));
                }
                if *expand {
                    // centerIn rounds its offset to whole pixels.
                    let (bx, by) = (x + w - 3.0 - 21.0, y + centred(h, 21.0).round());
                    out.push(self.icon("maximize", bx + 5.0, by + 5.0, 12.0, &Tone::Dim));
                }
            }
            Kind::TextField {
                text,
                placeholder,
                focused,
                ..
            } => {
                let mut frame = field();
                if *focused {
                    if let Item::Rect { border, .. } = &mut frame {
                        *border = Some(self.c("accent"));
                    }
                    out.push(frame);
                    return;
                }
                out.push(frame);
                if !text.is_empty() {
                    out.push(self.input(text, x, y, w, h, 7.0, 2.0));
                } else if !placeholder.is_empty() {
                    let line = self.line(BLOCK_TEXT, NORMAL);
                    out.push(Item::Text(Text {
                        x: x + 7.0,
                        y: y + 2.0,
                        w: w - 14.0,
                        h: h - 4.0,
                        text: placeholder.clone(),
                        color: self.c("textDim"),
                        opacity: 1.0,
                        size: BLOCK_TEXT,
                        weight: f64::from(NORMAL),
                        italic: false,
                        baseline: (h - 4.0 - line) / 2.0 + self.font(BLOCK_TEXT, NORMAL).ascent,
                        h_align: 1,
                        left_padding: 0.0,
                        content_width: self.measure.text(placeholder, BLOCK_TEXT, NORMAL).0,
                        elide: true,
                        line_height: 0.0,
                        breaks: vec![],
                        family: None,
                    }));
                }
            }
            Kind::Field | Kind::Keycap | Kind::Pick { .. } | Kind::Summary { .. } => {
                out.push(field())
            }
            Kind::PickButton { .. } => out.push(field()),
            Kind::Picture { source } => out.push(Item::Image {
                x,
                y,
                w,
                h,
                source: source.clone(),
                fill_mode: 1,
                opacity: 1.0,
                scale: 1.0,
            }),
            Kind::Button { .. } => out.push(rect(self.c("field"), 6.0, Some(self.c("border")))),
            Kind::ReporterSettings { text, .. } => self.paint_control(
                &crate::controls::Control::Button(crate::controls::Button {
                    text: text.clone(),
                    icon_name: "settings-2".into(),
                    enabled: true,
                    ..Default::default()
                }),
                x,
                y,
                w,
                h,
                out,
            ),
            Kind::Capsule => out.push(rect(self.c("panelRaised"), 7.0, Some(self.c("border")))),
            Kind::Badge => out.push(rect(self.c("panelRaised"), h / 2.0, Some(self.c("border")))),
            Kind::AddComponent(_) => out.push(rect(CLEAR.into(), 11.0, Some(self.c("border")))),
            Kind::RemoveComponent(_) => out.push(Item::Rect {
                x,
                y,
                w: 1.0,
                h,
                color: self.c("border"),
                radius: 0.0,
                border: None,
                border_width: 0.0,
                opacity: 1.0,
            }),
            Kind::BoxLeaf {
                text,
                focused,
                monospace,
            } => {
                out.push(if *focused {
                    rect(self.c("field"), 5.0, Some(self.c("accent")))
                } else {
                    field()
                });
                out.push(Item::Clip {
                    x: x + 1.0,
                    y: y + 1.0,
                    w: w - 25.0,
                    h: h - 2.0,
                });
                if !text.is_empty() && !focused {
                    // The TextEdit sits at (7, 6) in a Flickable inset by 1, 24 on the right.
                    let (cw, lines, _) =
                        self.measure.text_box(text, BLOCK_TEXT, NORMAL, *monospace);
                    let font = self.font_in(*monospace, BLOCK_TEXT, NORMAL);
                    let ch = lines * font.height.ceil();
                    out.push(Item::Text(Text {
                        x: x + 8.0,
                        y: y + 7.0,
                        w: cw.max(w - 25.0 - 14.0),
                        h: ch.max(h - 2.0 - 12.0),
                        text: text.clone(),
                        color: self.c("text"),
                        opacity: 1.0,
                        size: BLOCK_TEXT,
                        weight: f64::from(NORMAL),
                        italic: false,
                        baseline: font.ascent,
                        h_align: 1,
                        left_padding: 0.0,
                        content_width: cw,
                        elide: false,
                        line_height: font.height.ceil(),
                        breaks: vec![],
                        family: monospace.then(|| "monospace".into()),
                    }));
                }
                out.push(Item::Unclip);
                let c = centred(21.0, 12.0);
                out.push(self.icon("maximize", x + w - 24.0 + c, y + 3.0 + c, 12.0, &Tone::Dim));
            }
            Kind::Chip {
                boolean,
                wrapped,
                boxed,
                call,
                branches,
                edge: lit,
                reference,
                ..
            } => {
                // A drop target shows its box even as a bare leaf.
                if *boxed || *boolean || *lit == Edge::Target {
                    let svg = if *wrapped && *boolean {
                        chip_outline_n(w, h, 12.)
                    } else {
                        chip_outline(w, h, *boolean, *branches)
                    };
                    // A custom call's edge is its color, quietened toward the border.
                    let edge = match (lit, call) {
                        (Edge::Lit | Edge::Target, _) => self.tone(reference),
                        (_, Some(color)) => {
                            let own = color.clone().unwrap_or_else(|| self.c("accent"));
                            mix(&own, &self.c("border"), 0.3)
                        }
                        _ => self.c("border"),
                    };
                    let [mut glow, mut line] = self.shape(&svg, x, y, &self.c("field"), &edge);
                    if *lit == Edge::Target
                        && let Item::Path {
                            stroke,
                            stroke_width,
                            ..
                        } = &mut glow
                    {
                        *stroke = Some(alpha(&edge, 0.35));
                        *stroke_width = 6.0;
                    }
                    if let Item::Path { stroke_width, .. } = &mut line {
                        *stroke_width = lit.stroke_width();
                    }
                    out.extend([glow, line]);
                }
            }
            Kind::Pill { boolean, edge } => {
                let svg = if *boolean {
                    chip_outline_n(w, h, (w / 2.0).min(h / 2.0))
                } else {
                    rounded(w, h, 24f64.min(h / 2.0))
                };
                out.push(Item::Path {
                    x,
                    y,
                    svg,
                    fill: Some(self.c("block")),
                    stroke: Some(mix(&self.tone(edge), &self.c("border"), 0.3)),
                    stroke_width: 1.3,
                    opacity: 1.0,
                    scale: 1.0,
                    surface: None,
                });
            }
            _ => {}
        }
        // InstructionBlock.displayColor and its outline.
        let own;
        let body = match &node.kind {
            Kind::Block {
                ty,
                lit,
                hover,
                marks,
                ..
            } => {
                let (fill, stroke) = match ty.as_str() {
                    "RunBranch" => ("panelRaised", "border"),
                    "CallBlock" | "BranchCallBlock" | "BlockHeader" => ("block", "border"),
                    _ if self.part(ty) => ("partBlock", "partBlockOutline"),
                    _ => ("block", "border"),
                };
                // InstructionBlock's surface: hoverColor, outlineWidth and outline.
                let shown = *lit || marks.outlined();
                let lit = shown.then(|| {
                    if marks.misplaced {
                        self.c("danger")
                    } else if marks.paused {
                        self.c("warning")
                    } else if marks.running {
                        self.c("running")
                    } else if marks.flashing && marks.mark.is_some() {
                        self.c("danger")
                    } else {
                        self.tone(hover)
                    }
                });
                own = Body {
                    fill,
                    outline: self.c(if marks.misplaced { "danger" } else { stroke }),
                    lit,
                    width: if marks.running || marks.paused {
                        2.6
                    } else if marks.misplaced {
                        2.0
                    } else {
                        1.3
                    },
                };
                Some(&own)
            }
            // BranchHeaderPreview and a reporter's branches (ValueChip's
            // reporterBranchSurface): their own surfaces, outlined plainly.
            Kind::Preview | Kind::Chip { branches: true, .. } => {
                own = Body {
                    fill: body.map_or("block", |b| b.fill),
                    outline: self.c("border"),
                    lit: None,
                    width: 1.3,
                };
                Some(&own)
            }
            Kind::PreviewPiece { lit, hover } => {
                own = Body {
                    fill: body.map_or("block", |b| b.fill),
                    outline: self.c("border"),
                    lit: lit.then(|| self.tone(hover)),
                    width: 1.3,
                };
                Some(&own)
            }
            _ => body,
        };
        // Siblings paint in z order, then in order.
        let mut kids: Vec<&Node> = node.children.iter().collect();
        kids.sort_by(|a, b| crate::marks::z(a).total_cmp(&crate::marks::z(b)));
        for c in kids {
            self.paint_in(c, x, y, body, out);
        }
        if let Kind::Block { surface, marks, .. } = &node.kind {
            // A lit wrap block redraws its outline over what its mouths hold.
            if let Some(b) = body.filter(|_| surface.shape == "wrap")
                && let Some(lit) = &b.lit
            {
                out.push(Item::Path {
                    x,
                    y,
                    svg: silhouette::to_svg(&silhouette::outline(surface)),
                    fill: Some(CLEAR.into()),
                    stroke: Some(lit.clone()),
                    stroke_width: b.width,
                    opacity: 1.0,
                    scale: 1.0,
                    surface: None,
                });
            }
            self.paint_marks(marks, x, y, w, h, out);
            if let Some(color) = &marks.badge
                && let Some((ix, iy)) = crate::marks::row_icon(node)
            {
                let (bx, by, bw, bh) = crate::marks::badge(ix, iy);
                out.push(Item::Rect {
                    x: x + bx,
                    y: y + by,
                    w: bw,
                    h: bh,
                    color: if color.is_empty() {
                        self.c("danger")
                    } else {
                        color.clone()
                    },
                    radius: 5.0,
                    border: Some(self.c(body.map_or("block", |b| b.fill))),
                    border_width: 2.0,
                    opacity: 1.0,
                });
            }
        }
    }

    /// A block's breakpoint bar and marker, over everything in it (z 30).
    fn paint_marks(&self, marks: &Marks, x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Item>) {
        if marks.breakpoint {
            let (bx, by, bw, bh) = crate::marks::breakpoint_bar(h);
            out.push(Item::Rect {
                x: x + bx,
                y: y + by,
                w: bw,
                h: bh,
                color: self.c("danger"),
                radius: 2.0,
                border: None,
                border_width: 0.0,
                opacity: 1.0,
            });
        }
        if marks.mark.is_some() {
            let (mx, my, mw, mh) = crate::marks::marker(w);
            let (mx, my) = (x + mx, y + my);
            out.push(Item::Rect {
                x: mx,
                y: my,
                w: mw,
                h: mh,
                color: self.c("danger"),
                radius: 9.0,
                border: Some(self.c("canvas")),
                border_width: 2.0,
                opacity: 1.0,
            });
            let (tw, th) = self.measure.text("!", 11.0, 900);
            out.push(Item::Text(Text {
                x: mx + ((mw - tw) / 2.0).floor(),
                y: my + ((mh - th) / 2.0).floor(),
                w: tw,
                h: th,
                text: "!".into(),
                color: "#ffffff".into(),
                opacity: 1.0,
                size: 11.0,
                weight: 900.0,
                italic: false,
                baseline: self.font(11.0, 900).ascent,
                h_align: 1,
                left_padding: 0.0,
                content_width: tw,
                elide: false,
                line_height: 0.0,
                breaks: vec![],
                family: None,
            }));
        }
    }

    /// The attach preview: the dragged block's silhouette in the accent,
    /// at 0.55 opacity (`BlockCanvas` snapPreview).
    pub fn paint_preview(&self, p: &crate::drag::Preview, out: &mut Vec<Item>) {
        out.push(Item::Path {
            x: p.x,
            y: p.y,
            svg: silhouette::to_svg(&silhouette::outline(&p.surface)),
            fill: Some(self.c("accent")),
            stroke: Some(self.c("accent")),
            stroke_width: 1.3,
            opacity: 0.55,
            scale: 1.0,
            surface: Some(p.surface.clone()),
        });
    }

    /// A drag's frame, in paint order.
    pub fn paint_frame(&self, f: &crate::drag::Frame, out: &mut Vec<Item>) {
        for n in &f.below {
            self.paint(n, 0.0, 0.0, out);
        }
        if let Some(p) = &f.preview {
            self.paint_preview(p, out);
        }
        if let Some(n) = &f.above {
            self.paint(n, 0.0, 0.0, out);
        }
    }

    /// A value drag's frame, in paint order.
    pub fn paint_value_frame(&self, f: &crate::value_drag::ValueFrame, out: &mut Vec<Item>) {
        for n in &f.strands {
            self.paint(n, 0.0, 0.0, out);
        }
        let from = out.len();
        self.paint(&f.ghost, 0.0, 0.0, out);
        for i in &mut out[from..] {
            i.fade(0.9);
        }
    }

    fn part(&self, ty: &str) -> bool {
        self.registry.is_some_and(|r| r.connector(ty) == "part")
    }

    fn icon(&self, name: &str, x: f64, y: f64, size: f64, tone: &Tone) -> Item {
        Item::Icon {
            x,
            y,
            w: size,
            h: size,
            name: name.into(),
            body: self.icons.body(name).into(),
            color: self.tone(tone),
            stroke_width: 2.0,
            filled: false,
            opacity: 1.0,
            rotation: 0.0,
        }
    }

    /// A one-line text input: its text, padded and centred like a TextField.
    #[allow(clippy::too_many_arguments)]
    fn input(&self, text: &str, x: f64, y: f64, w: f64, h: f64, left: f64, top: f64) -> Item {
        let line = self.line(BLOCK_TEXT, NORMAL);
        Item::Text(Text {
            x,
            y,
            w,
            h,
            text: text.into(),
            color: self.c("text"),
            opacity: 1.0,
            size: BLOCK_TEXT,
            weight: f64::from(NORMAL),
            italic: false,
            baseline: top + (h - 2.0 * top - line) / 2.0 + self.font(BLOCK_TEXT, NORMAL).ascent,
            h_align: 1,
            left_padding: left,
            content_width: self.measure.input(text, BLOCK_TEXT, NORMAL),
            elide: false,
            line_height: 0.0,
            breaks: vec![],
            family: None,
        })
    }

    /// A QML Shape with its drop-glow path (unlit) under its outline.
    fn shape(&self, svg: &str, x: f64, y: f64, fill: &str, stroke: &str) -> [Item; 2] {
        let path = |fill: &str, stroke: &str, width: f64| Item::Path {
            x,
            y,
            svg: svg.into(),
            fill: Some(fill.into()),
            stroke: Some(stroke.into()),
            stroke_width: width,
            opacity: 1.0,
            scale: 1.0,
            surface: None,
        };
        [path(CLEAR, CLEAR, 0.0), path(fill, stroke, 1.0)]
    }
}

/// `Qt.rgba(a * k + b * (1 - k))` per channel, named the way Qt names it:
/// channels go through QColor's float and 16-bit storage.
pub fn mix(a: &str, b: &str, k: f64) -> String {
    let ch = |c: &str, i: usize| {
        let hex = c.trim_start_matches('#');
        let hex = if hex.len() == 8 { &hex[2..] } else { hex };
        let v = u32::from(u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0));
        f64::from((v * 257) as f32 / 65535.0)
    };
    let v: Vec<u32> = (0..3)
        .map(|i| {
            let f = (ch(a, i) * k + ch(b, i) * (1.0 - k)) as f32;
            let w = (f * 65535.0 + 0.5) as u32;
            (w - (w >> 8) + 0x80) >> 8
        })
        .collect();
    format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2])
}

/// `Qt.rgba(r, g, b, a)` of `color`, named as Qt names it (`#AArrggbb`).
pub fn alpha(color: &str, a: f64) -> String {
    let hex = color.trim_start_matches('#');
    let hex = if hex.len() == 8 { &hex[2..] } else { hex };
    let w = ((a as f32) * 65535.0 + 0.5) as u32;
    format!("#{:02x}{hex}", (w - (w >> 8) + 0x80) >> 8)
}

/// A number as JS writes it.
fn js(v: f64) -> String {
    format!("{v}")
}

/// `ValueChip`'s box: a rounded rectangle, or a hexagon for a boolean.
pub fn chip_outline(w: f64, h: f64, boolean: bool, branches: bool) -> String {
    if boolean {
        let n = (if branches { h / 2.0 } else { h * 0.32 }).min(w / 2.0);
        return chip_outline_n(w, h, n);
    }
    rounded(w, h, if branches { 24.0 } else { 5.0 })
}

/// A hexagon whose points are `n` in from each side.
fn chip_outline_n(w: f64, h: f64, n: f64) -> String {
    format!(
        "M{} .5 L{} .5 L{} {} L{} {} L{} {} L.5 {} Z",
        js(n),
        js(w - n),
        js(w - 0.5),
        js(h / 2.0),
        js(w - n),
        js(h - 0.5),
        js(n),
        js(h - 0.5),
        js(h / 2.0)
    )
}

/// A rectangle with corners of radius `r`, inset half a pixel.
fn rounded(w: f64, h: f64, r: f64) -> String {
    let (rr, b) = (w - 0.5, h - 0.5);
    format!(
        "M{} .5 L{} .5 Q{} .5 {} {} L{} {} Q{} {} {} {} L{} {} Q.5 {} .5 {} L.5 {} Q.5 .5 {} .5 Z",
        js(0.5 + r),
        js(rr - r),
        js(rr),
        js(rr),
        js(0.5 + r),
        js(rr),
        js(b - r),
        js(rr),
        js(b),
        js(rr - r),
        js(b),
        js(0.5 + r),
        js(b),
        js(b),
        js(b - r),
        js(0.5 + r),
        js(0.5 + r)
    )
}

/// The canvas's dot grid (`BlockCanvas`'s tiled image): a dot every 22 px
/// through the document origin at `origin`, covering `w` by `h`.
pub fn grid(origin: (f64, f64), w: f64, h: f64, dark: bool) -> Item {
    let left = origin.0.rem_euclid(22.0) - 22.0;
    let top = origin.1.rem_euclid(22.0) - 22.0;
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='44' height='44' id='blockstitch-grid'><g fill='{}'><circle cx='0' cy='0' r='2.3'/><circle cx='44' cy='0' r='2.3'/><circle cx='0' cy='44' r='2.3'/><circle cx='44' cy='44' r='2.3'/></g></svg>",
        theme("grid", dark)
    );
    Item::Image {
        x: left,
        y: top,
        w: 2.0 * (w - left + 44.0),
        h: 2.0 * (h - top + 44.0),
        source: format!("data:image/svg+xml;utf8,{svg}"),
        fill_mode: 3,
        opacity: 1.0,
        scale: 0.5,
    }
}

fn zoom_corner(w: f64, h: f64) -> (f64, f64) {
    (w - 18.0 - 40.0, h - 18.0 - 3.0 * 40.0 - 2.0 * 8.0)
}

/// Which zoom button (in, out, reset) a `w` by `h` canvas has at `(px, py)`.
pub fn zoom_button_at(w: f64, h: f64, px: f64, py: f64) -> Option<usize> {
    let (x, top) = zoom_corner(w, h);
    (0..3).find(|i| {
        let y = top + *i as f64 * 48.0;
        px >= x && py >= y && px < x + 40.0 && py < y + 40.0
    })
}

/// BlockCanvas's zoom in, zoom out and reset buttons, in the bottom right
/// corner of a `w` by `h` canvas: round 40 px StitchButtons, 18 px in.
pub fn zoom_buttons(w: f64, h: f64, dark: bool) -> Vec<Item> {
    let icons = Icons::default();
    let (x, top) = zoom_corner(w, h);
    let mut out = vec![];
    for (i, name) in ["zoom-in", "zoom-out", "rotate-ccw"]
        .into_iter()
        .enumerate()
    {
        let y = top + i as f64 * 48.0;
        out.push(Item::Rect {
            x,
            y,
            w: 40.0,
            h: 40.0,
            color: theme("panelRaised", dark).into(),
            radius: 20.0,
            border: Some(theme("border", dark).into()),
            border_width: 1.0,
            opacity: 1.0,
        });
        out.push(Item::Icon {
            x: x + 12.0,
            y: y + 12.0,
            w: 16.0,
            h: 16.0,
            name: name.into(),
            body: icons.body(name).into(),
            color: theme("text", dark).into(),
            stroke_width: 2.0,
            filled: false,
            opacity: 1.0,
            rotation: 0.0,
        });
    }
    out
}
