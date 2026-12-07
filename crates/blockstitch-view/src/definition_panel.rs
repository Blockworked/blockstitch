//! Make a Block's editor as `BlockDefinitionEditor.qml` paints it: the
//! preview block on its dotted canvas (pieces, their action bubbles, branch
//! rows and separator fields), the Appearance, Inputs and Details buttons,
//! the add buttons, the shape buttons and toggle, and Cancel and OK. Held to
//! the QML by `tests/parity/definition-paint.sh`.

use crate::controls::{Button, Check, Control, State};
use crate::definition::{Definition, Piece};
use crate::layout::centred;
use crate::measure::{DEMI_BOLD, NORMAL};
use crate::paint::Painter;
use crate::qlayout::{Cell, distribute};
use crate::scene::{Item, Text};
use crate::silhouette::{self, Surface};

pub type Rect = (f64, f64, f64, f64);

/// What the pointer can be over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The preview's empty canvas.
    Canvas,
    Piece(usize),
    /// A piece's bubble: 0 moves left, 1 removes, 2 moves right.
    PieceAction(usize, usize),
    /// A branch's bubble, by ordinal: 0 up, 1 remove, 2 down.
    BranchAction(usize, usize),
    Separator(usize),
    Appearance,
    Inputs,
    Details,
    /// An add button, by its place in `ADDS`.
    Add(usize),
    /// The first or second shape button.
    Shape(usize),
    Returns,
    Cancel,
    Submit,
}

/// The pointer and keyboard on the editor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub hovered: Option<Part>,
    pub down: Option<Part>,
    /// A separator field with the keyboard.
    pub focus: Option<usize>,
    /// The preview's scroll (`contentX`, `contentY`); None keeps it centred.
    pub scroll: Option<(f64, f64)>,
    /// The host draws the typed text of the piece editor and the separator
    /// fields itself, over the boxes painted here.
    pub bare: bool,
}

/// One add button: title, subtitle, sample, kind, value type.
pub struct Add {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub sample: &'static str,
    pub kind: &'static str,
    pub value_type: &'static str,
}

pub const ADDS: [Add; 6] = [
    Add {
        title: "Component",
        subtitle: "optional group",
        sample: "+",
        kind: "Component",
        value_type: "Bool",
    },
    Add {
        title: "Input",
        subtitle: "text or number",
        sample: "123",
        kind: "Input",
        value_type: "Any",
    },
    Add {
        title: "Boolean",
        subtitle: "true or false",
        sample: "◇",
        kind: "Input",
        value_type: "Bool",
    },
    Add {
        title: "Branch",
        subtitle: "nested blocks",
        sample: "⌞",
        kind: "Branch",
        value_type: "Any",
    },
    Add {
        title: "Button",
        subtitle: "settings screen",
        sample: "⚙",
        kind: "Button",
        value_type: "Any",
    },
    Add {
        title: "Label",
        subtitle: "",
        sample: "Abc",
        kind: "Label",
        value_type: "Any",
    },
];

/// The editor painted, with what each part covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub items: Vec<Item>,
    /// In paint order; the last one under the pointer wins.
    pub hits: Vec<(Rect, Part)>,
    /// The preview's viewport, which clips its parts.
    pub preview: Rect,
    /// The preview's scroll, and how far it can go.
    pub scroll: (f64, f64),
    pub content: (f64, f64),
    /// The in-place editor: the piece and its box.
    pub editor: Option<(usize, Rect)>,
    /// Each separator field's box, by branch ordinal.
    pub separators: Vec<Rect>,
}

impl Panel {
    pub fn hit(&self, x: f64, y: f64) -> Option<Part> {
        let inside = |(rx, ry, rw, rh): Rect| x >= rx && y >= ry && x < rx + rw && y < ry + rh;
        self.hits
            .iter()
            .rev()
            .find(|(r, part)| inside(*r) && (!in_preview(*part) || inside(self.preview)))
            .map(|(_, p)| *p)
    }
}

fn in_preview(p: Part) -> bool {
    matches!(
        p,
        Part::Canvas
            | Part::Piece(_)
            | Part::PieceAction(..)
            | Part::BranchAction(..)
            | Part::Separator(_)
    )
}

const PIECE_H: f64 = 29.0;
const MOUTH: f64 = 50.0;
const MID: f64 = 34.0;
const FOOT: f64 = 26.0;

/// JavaScript's `String(n)` for the numbers an outline string holds.
fn js(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e21 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn round(f: f64) -> f64 {
    (f + 0.5).floor()
}

struct Ctx<'a> {
    d: &'a Definition,
    p: &'a Painter<'a>,
    look: &'a Look,
    out: Vec<Item>,
    hits: Vec<(Rect, Part)>,
    editor: Option<(usize, Rect)>,
    separators: Vec<Rect>,
}

impl Ctx<'_> {
    fn text(&self, text: &str, size: f64, weight: u16, x: f64, y: f64, color: String) -> Text {
        let (w, h) = self.p.measure.text(text, size, weight);
        self.sized(text, size, weight, (x, y, w, h), color)
    }

    /// A text in a box of its own, as an input or a fixed label.
    fn sized(&self, text: &str, size: f64, weight: u16, (x, y, w, h): Rect, color: String) -> Text {
        Text {
            x,
            y,
            w,
            h,
            text: text.into(),
            color,
            opacity: 1.0,
            size,
            weight: f64::from(weight),
            italic: false,
            baseline: self.p.font(size, weight).ascent,
            h_align: 1,
            left_padding: 0.0,
            content_width: w,
            elide: false,
            line_height: 0.0,
            breaks: vec![],
            family: None,
        }
    }

    fn rect(
        &mut self,
        (x, y, w, h): Rect,
        color: String,
        radius: f64,
        border: Option<(String, f64)>,
    ) {
        let (border, border_width) = match border {
            Some((c, w)) => (Some(c), w),
            None => (None, 0.0),
        };
        self.out.push(Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border,
            border_width,
            opacity: 1.0,
        });
    }

    fn icon(&mut self, name: &str, (x, y, w, h): Rect, color: String, rotation: f64) {
        self.out.push(Item::Icon {
            x,
            y,
            w,
            h,
            name: name.into(),
            body: self.p.icons.body(name).into(),
            color,
            stroke_width: 2.0,
            filled: false,
            opacity: 1.0,
            rotation,
        });
    }

    fn piece(&self, i: usize) -> &Piece {
        &self.d.pieces[i]
    }

    fn is_input(&self, i: usize) -> bool {
        self.piece(i).kind == "Input"
    }

    fn is_bool(&self, i: usize) -> bool {
        let p = self.piece(i);
        p.kind == "Input" && p.value_type == "Bool" && !p.component
    }

    fn editing(&self, i: usize) -> bool {
        self.d.editing == i as i64 && self.d.editor_text.is_some()
    }

    /// The hidden label a piece sizes itself by.
    fn label_of(&self, i: usize) -> String {
        let p = self.piece(i);
        if self.editing(i) {
            let t = self.d.editor_text.clone().unwrap_or_default();
            if t.is_empty() { " ".into() } else { t }
        } else if !p.name.is_empty() {
            p.name.clone()
        } else if p.kind == "Input" {
            "value".into()
        } else {
            "Add label".into()
        }
    }

    fn weight(&self, i: usize) -> u16 {
        if self.is_input(i) { DEMI_BOLD } else { NORMAL }
    }

    fn piece_width(&self, i: usize) -> f64 {
        let (input, branch, bool) = (
            self.is_input(i),
            self.piece(i).kind == "Branch",
            self.is_bool(i),
        );
        let tw = self
            .p
            .measure
            .text(&self.label_of(i), 13.0, self.weight(i))
            .0;
        let min: f64 = if input {
            48.0
        } else if branch {
            42.0
        } else {
            30.0
        };
        let pad = if bool {
            24.0
        } else if input || branch {
            20.0
        } else {
            12.0
        };
        min.max(tw + pad)
    }

    /// `DefinitionPiece` at `(x, y)`.
    fn paint_piece(&mut self, i: usize, x: f64, y: f64) {
        let pw = self.piece_width(i);
        let selected = self.d.selected == i as i64;
        let (input, bool, branch) = (
            self.is_input(i),
            self.is_bool(i),
            self.piece(i).kind == "Branch",
        );
        self.hits.push(((x, y, pw, PIECE_H), Part::Piece(i)));
        if !bool {
            let color = if input {
                self.p.c("field")
            } else if selected {
                self.p.c("hover")
            } else {
                "#00000000".into()
            };
            let width = if selected {
                2.0
            } else if input {
                1.0
            } else {
                0.0
            };
            let border = self.p.c(if selected { "accent" } else { "border" });
            if !(color == "#00000000" && width == 0.0) {
                self.rect((x, y, pw, PIECE_H), color, 5.0, Some((border, width)));
            }
        } else {
            let (lw, stroke) = if selected {
                (2.0, self.p.c("accent"))
            } else {
                (1.0, self.p.c("border"))
            };
            let svg = hexagon(pw, PIECE_H, 0.5);
            let fill = self.p.c("field");
            self.canvas((x, y, pw, PIECE_H), svg, Some(fill), Some(stroke), lw);
        }
        let color = self.p.c(if input { "accent" } else { "text" });
        let label = self.label_of(i);
        let weight = self.weight(i);
        if self.editing(i) {
            let (tw, _) = self.p.measure.text(&label, 13.0, weight);
            let ew = (tw + 2.0).max(20.0);
            let ex = x + centred(pw, ew);
            let text = self.d.editor_text.clone().unwrap_or_default();
            self.editor = Some((i, (ex, y, ew, PIECE_H)));
            if !text.is_empty() && !self.look.bare {
                let line = self.p.line(13.0, weight);
                let mut t = self.sized(&text, 13.0, weight, (ex, y, ew, PIECE_H), color);
                t.h_align = 4;
                t.content_width = self.p.measure.input(&text, 13.0, weight);
                t.baseline = (PIECE_H - line) / 2.0 + self.p.font(13.0, weight).ascent;
                self.out.push(Item::Text(t));
            }
        } else {
            let (tw, th) = self.p.measure.text(&label, 13.0, weight);
            let t = self.text(
                &label,
                13.0,
                weight,
                x + centred(pw, tw),
                y + centred(PIECE_H, th),
                color,
            );
            self.out.push(Item::Text(t));
        }
        if selected && !branch && !self.d.pieces.is_empty() {
            let (bw, bh) = (76.0, 30.0);
            let bx = x + (pw - bw) / 2.0;
            let by = y - 39.0;
            let panel = self.p.c("panelRaised");
            let border = self.p.c("border");
            self.rect((bx, by, bw, bh), panel, 6.0, Some((border, 1.0)));
            let rotations = [90.0, 0.0, -90.0];
            self.actions(bx + 3.0, by + 4.0, |k| Part::PieceAction(i, k), rotations);
        }
    }

    /// Three 22 px action buttons from `(x, y)`: move, remove, move.
    fn actions(&mut self, x: f64, y: f64, part: impl Fn(usize) -> Part, rotations: [f64; 3]) {
        for (k, rotation) in rotations.into_iter().enumerate() {
            let bx = x + k as f64 * 24.0;
            let hovered = self.look.hovered == Some(part(k));
            let bg = if hovered {
                self.p.c("hover")
            } else {
                "#00000000".into()
            };
            self.rect((bx, y, 22.0, 22.0), bg, 4.0, None);
            let (name, color) = if k == 1 {
                ("x", self.p.c("danger"))
            } else {
                ("chevron-down", self.p.c("textDim"))
            };
            self.icon(name, (bx + 2.0, y, 18.0, 22.0), color, rotation);
            self.hits.push(((bx, y, 22.0, 22.0), part(k)));
        }
    }

    fn canvas(
        &mut self,
        (x, y, w, h): Rect,
        svg: String,
        fill: Option<String>,
        stroke: Option<String>,
        lw: f64,
    ) {
        self.out.push(Item::Canvas {
            x,
            y,
            w,
            h,
            opacity: 1.0,
            items: vec![Item::Path {
                x,
                y,
                svg,
                fill,
                stroke,
                stroke_width: lw,
                opacity: 1.0,
                scale: 1.0,
                surface: None,
            }],
        });
    }

    /// `DefinitionPrototype`'s size.
    fn proto_size(&self) -> (f64, f64) {
        let groups = self.d.groups();
        let mut w = 0.0;
        let mut h: f64 = 0.0;
        for (k, g) in groups.iter().enumerate() {
            w += self.group_size(&g.indices, g.component).0 + if k > 0 { 8.0 } else { 0.0 };
            h = h.max(if g.component { 41.0 } else { 29.0 });
        }
        (w, h)
    }

    fn group_size(&self, indices: &[usize], component: bool) -> (f64, f64) {
        let row: f64 = indices.iter().map(|&i| self.piece_width(i)).sum::<f64>()
            + 5.0 * indices.len().saturating_sub(1) as f64;
        (
            row + if component { 16.0 } else { 0.0 },
            if component { 41.0 } else { 29.0 },
        )
    }

    fn paint_proto(&mut self, x: f64, y: f64) {
        let (_, ph) = self.proto_size();
        let mut gx = x;
        for g in self.d.groups() {
            let (gw, gh) = self.group_size(&g.indices, g.component);
            let gy = y + centred(ph, gh);
            if g.component {
                let (panel, border) = (self.p.c("panelRaised"), self.p.c("border"));
                self.rect((gx, gy, gw, gh), panel, 7.0, Some((border, 1.0)));
            }
            let rw = gw - if g.component { 16.0 } else { 0.0 };
            let (rx, ry) = (gx + centred(gw, rw), gy + centred(gh, PIECE_H));
            let mut px = rx;
            let mut placed = vec![];
            for &i in &g.indices {
                placed.push((i, px));
                px += self.piece_width(i) + 5.0;
            }
            // The selected piece sits above the others (z 20).
            placed.sort_by_key(|&(i, _)| self.d.selected == i as i64);
            for (i, px) in placed {
                self.paint_piece(i, px, ry);
            }
            gx += gw + 8.0;
        }
    }

    fn surface(&mut self, (x, y): (f64, f64), s: Surface, fill: &str) {
        self.out.push(Item::Path {
            x,
            y,
            svg: silhouette::to_svg(&silhouette::outline(&s)),
            fill: Some(self.p.c(fill)),
            stroke: Some(self.p.c("border")),
            stroke_width: 1.3,
            opacity: 1.0,
            scale: 1.0,
            surface: Some(s),
        });
    }

    /// The block alone, with no branches: its size.
    fn plain_size(&self) -> (f64, f64, f64, f64) {
        let rv = self.d.returns_value();
        let (pw, ph) = self.proto_size();
        let (rw, rh) = (16.0 + 4.0 + pw, ph.max(16.0));
        let w = (if rv { 90.0_f64 } else { 132.0 }).max(rw + if rv { 36.0 } else { 28.0 });
        let h = if rv {
            55f64.max(rh + 14.0)
        } else {
            50f64.max(rh + 20.0) + if self.d.shape == "Ending" { 0.0 } else { 8.0 }
        };
        (w, h, rw, rh)
    }

    fn paint_plain(&mut self, x: f64, y: f64) {
        let rv = self.d.returns_value();
        let (w, h, _, rh) = self.plain_size();
        if !rv {
            let shape = if self.d.shape == "Ending" {
                "cap"
            } else {
                "stack"
            };
            self.surface((x, y), stock(shape, w, h), "block");
        } else {
            let svg = if self.d.shape == "ReturnsBool" {
                hexagon(w, h, 0.6)
            } else {
                rounded(0.6, 0.6, w - 1.2, h - 1.2, 20.0)
            };
            let (fill, stroke) = (self.p.c("block"), self.p.c("border"));
            self.canvas((x, y, w, h), svg, Some(fill), Some(stroke), 1.4);
        }
        let low = if rv || self.d.shape == "Ending" {
            0.0
        } else {
            8.0
        };
        let (rx, ry) = (
            x + if rv { 18.0 } else { 14.0 },
            y + round((h - low - rh) / 2.0),
        );
        let color = self.d.color.to_lowercase();
        let d = self.d;
        let icon = if d.icon.is_empty() { "blocks" } else { &d.icon };
        self.icon(icon, (rx, ry + centred(rh, 16.0), 16.0, 16.0), color, 0.0);
        self.paint_proto(rx + 20.0, ry);
    }

    fn header_height(&self) -> f64 {
        if self.d.groups().iter().any(|g| g.component) {
            66.0
        } else {
            50.0
        }
    }

    /// The wrap with its branches: the shell's size and the wrap's.
    fn wrap_size(&self) -> (f64, f64, f64, f64) {
        let rv = self.d.returns_value();
        let nb = self.d.branches().len() as f64;
        let head = 16.0 + 5.0 + self.proto_size().0;
        let w = 270f64.max(head + 70.0).max(self.d.branch_preview_width());
        let no_tab = rv || self.d.shape == "Ending";
        let h = self.header_height()
            + nb * MOUTH
            + (nb - 1.0).max(0.0) * MID
            + FOOT
            + if no_tab { 0.0 } else { 8.0 };
        let (px, py) = self.pads();
        (w + 2.0 * px, h + 2.0 * py, w, h)
    }

    fn pads(&self) -> (f64, f64) {
        if !self.d.returns_value() {
            (0.0, 0.0)
        } else if self.d.shape == "ReturnsBool" {
            (36.0, 12.0)
        } else {
            (22.0, 12.0)
        }
    }

    fn paint_wrap(&mut self, x: f64, y: f64) {
        let rv = self.d.returns_value();
        let (sw, sh, w, h) = self.wrap_size();
        if rv {
            let svg = shell_outline(sw, sh, self.d.shape == "ReturnsBool");
            let (fill, stroke) = (self.p.c("block"), self.p.c("border"));
            self.out.push(Item::Path {
                x,
                y,
                svg,
                fill: Some(fill),
                stroke: Some(stroke),
                stroke_width: 1.3,
                opacity: 1.0,
                scale: 1.0,
                surface: None,
            });
        }
        let (px, py) = self.pads();
        let (wx, wy) = (x + px, y + py);
        let branches = self.d.branches();
        let head = self.header_height();
        let no_tab = rv || self.d.shape == "Ending";
        let s = Surface {
            shape: "wrap".into(),
            width: w,
            height: h,
            head_height: head,
            mid_height: MID,
            foot_height: FOOT,
            spine: 20.0,
            mouth_heights: vec![MOUTH; branches.len()],
            head_notch: !rv,
            foot_tab: !no_tab,
            flat_ends: vec![],
            part_tab: false,
            part_mouths: vec![],
        };
        self.surface((wx, wy), s, "block");
        let (_, ph) = self.proto_size();
        let rh = ph.max(16.0);
        let (hx, hy) = (wx + 18.0, wy + 12.0);
        let color = self.d.color.to_lowercase();
        let icon = if self.d.icon.is_empty() {
            "blocks".to_string()
        } else {
            self.d.icon.clone()
        };
        self.icon(
            &icon,
            (hx, hy + centred(rh, 16.0), 16.0, 16.0),
            color.clone(),
            0.0,
        );
        self.paint_proto(hx + 21.0, hy);
        let n = branches.len();
        for (k, b) in branches.iter().enumerate() {
            let top = wy + head + k as f64 * (MOUTH + MID);
            let pw = self.piece_width(b.index);
            let selected = self.d.selected == b.index as i64;
            let cw = 16.0 + 6.0 + pw + if selected { 6.0 + 76.0 } else { 0.0 };
            let s = stock("stack", 150f64.max(cw + 28.0), MOUTH + 8.0);
            self.surface((wx + 20.0, top), s, "panelRaised");
            let (rx, ry) = (wx + 34.0, top + 8.0);
            self.icon(
                "git-branch",
                (rx, ry + centred(PIECE_H, 16.0), 16.0, 16.0),
                color.clone(),
                0.0,
            );
            if selected {
                let ax = rx + 22.0 + pw + 6.0;
                let (panel, border) = (self.p.c("panelRaised"), self.p.c("border"));
                self.rect((ax, ry, 76.0, 28.0), panel, 5.0, Some((border, 1.0)));
                self.actions(
                    ax + 3.0,
                    ry + 3.0,
                    |a| Part::BranchAction(k, a),
                    [180.0, 0.0, 0.0],
                );
            }
            self.paint_piece(b.index, rx + 22.0, ry);
            if k + 1 < n {
                self.separator(k, wx + 68.0, top + MOUTH + 5.0);
            }
        }
    }

    fn separator(&mut self, k: usize, x: f64, y: f64) {
        let text = self.d.separators.get(k).cloned().unwrap_or_default();
        let cw = self.p.measure.input(&text, 12.0, NORMAL);
        let (w, h) = (104f64.max(cw + 18.0), 24.0);
        let focus = self.look.focus == Some(k);
        let hovered = self.look.hovered == Some(Part::Separator(k));
        let (bg, border) = if focus {
            (self.p.c("field"), self.p.c("accent"))
        } else if hovered {
            (self.p.c("hover"), self.p.c("border"))
        } else {
            ("#00000000".into(), "#00000000".into())
        };
        if bg != "#00000000" {
            self.rect((x, y, w, h), bg, 4.0, Some((border, 1.0)));
        }
        let line = self.p.line(12.0, NORMAL);
        let ascent = self.p.font(12.0, NORMAL).ascent;
        if !text.is_empty() {
            if self.look.bare {
                self.hits.push(((x, y, w, h), Part::Separator(k)));
                self.separators.push((x, y, w, h));
                return;
            }
            let mut t = self.sized(&text, 12.0, NORMAL, (x, y, w, h), self.p.c("text"));
            t.left_padding = 7.0;
            t.content_width = cw;
            t.baseline = 2.0 + (h - 4.0 - line) / 2.0 + ascent;
            self.out.push(Item::Text(t));
        } else if !focus {
            let b = (x + 7.0, y + 2.0, w - 14.0, h - 4.0);
            let mut t = self.sized("Add label", 12.0, NORMAL, b, placeholder(self.p.dark));
            t.content_width = self.p.measure.text("Add label", 12.0, NORMAL).0;
            t.elide = true;
            t.baseline = (h - 4.0 - line) / 2.0 + ascent;
            self.out.push(Item::Text(t));
        }
        self.hits.push(((x, y, w, h), Part::Separator(k)));
        self.separators.push((x, y, w, h));
    }
}

/// The Basic style's placeholder color, the same in either theme.
fn placeholder(_dark: bool) -> String {
    "#88353637".into()
}

fn stock(shape: &str, w: f64, h: f64) -> Surface {
    Surface {
        shape: shape.into(),
        width: w,
        height: h,
        head_height: 50.0,
        mid_height: MID,
        foot_height: FOOT,
        spine: 20.0,
        mouth_heights: vec![],
        head_notch: true,
        foot_tab: true,
        flat_ends: vec![],
        part_tab: false,
        part_mouths: vec![],
    }
}

/// The Boolean hexagon a canvas strokes, `inset` in from its edges.
fn hexagon(w: f64, h: f64, inset: f64) -> String {
    let n = (h * 0.32).min(w / 2.0);
    format!(
        "M{} {} L{} {} L{} {} L{} {} L{} {} L{} {} Z",
        js(n),
        js(inset),
        js(w - n),
        js(inset),
        js(w - inset),
        js(h / 2.0),
        js(w - n),
        js(h - inset),
        js(n),
        js(h - inset),
        js(inset),
        js(h / 2.0)
    )
}

/// A canvas `roundedRect`, its corners as quadratic curves.
fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
    let (r, rb) = (r.min(w / 2.0).min(h / 2.0), (x + w, y + h));
    format!(
        "M{} {} L{} {} Q{} {} {} {} L{} {} Q{} {} {} {} L{} {} Q{} {} {} {} L{} {} Q{} {} {} {} Z",
        js(x + r),
        js(y),
        js(rb.0 - r),
        js(y),
        js(rb.0),
        js(y),
        js(rb.0),
        js(y + r),
        js(rb.0),
        js(rb.1 - r),
        js(rb.0),
        js(rb.1),
        js(rb.0 - r),
        js(rb.1),
        js(x + r),
        js(rb.1),
        js(x),
        js(rb.1),
        js(x),
        js(rb.1 - r),
        js(x),
        js(y + r),
        js(x),
        js(y),
        js(x + r),
        js(y)
    )
}

/// The reporter shell around a wrap (`wrapShape.outline`), spelled as the
/// QML spells it.
fn shell_outline(w: f64, h: f64, boolean: bool) -> String {
    if boolean {
        let n = 24f64.min(h / 2.0);
        return format!(
            "M{n} .5 L{} .5 L{} {} L{} {} L{n} {} L.5 {} Z",
            js(w - n),
            js(w - 0.5),
            js(h / 2.0),
            js(w - n),
            js(h - 0.5),
            js(h - 0.5),
            js(h / 2.0),
            n = js(n)
        );
    }
    let (r, rr, b) = (24f64.min(h / 2.0), w - 0.5, h - 0.5);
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

impl Definition {
    /// The editor `w` by `h`, as its QML paints it.
    pub fn paint(&self, p: &Painter, w: f64, h: f64, look: &Look) -> Panel {
        let mut c = Ctx {
            d: self,
            p,
            look,
            out: vec![],
            hits: vec![],
            editor: None,
            separators: vec![],
        };
        let state = |part: Part| State {
            hovered: look.hovered == Some(part),
            down: look.down == Some(part),
            ..Default::default()
        };
        let button = |text: &str, icon: &str, primary: bool, part: Part| Button {
            text: text.into(),
            icon_name: icon.into(),
            primary,
            enabled: true,
            state: state(part),
            ..Default::default()
        };
        // The add buttons that show, and the grid's columns.
        let adds: Vec<usize> = (0..ADDS.len())
            .filter(|&k| ADDS[k].kind != "Branch" || self.branches_offered())
            .collect();
        let columns = if w < 560.0 {
            3
        } else if self.branches_offered() {
            6
        } else {
            5
        };
        let grid_rows = adds.len().div_ceil(columns);
        let rv = self.returns_value();
        let shapes: Vec<(usize, Button)> = [
            (
                if rv { "ReturnsValue" } else { "Normal" },
                if rv {
                    "Return Text or Number"
                } else {
                    "Normal block"
                },
            ),
            (
                if rv { "ReturnsBool" } else { "Ending" },
                if rv {
                    "Return a Boolean"
                } else {
                    "Ending block"
                },
            ),
        ]
        .into_iter()
        .enumerate()
        .filter(|(_, (shape, _))| self.config.shapes.iter().any(|s| s == shape))
        .map(|(k, (shape, text))| (k, button(text, "", self.shape == shape, Part::Shape(k))))
        .collect();
        let toggle = (self.offers_commands() && self.offers_reporters()).then(|| Check {
            text: "Returns a value".into(),
            checked: rv,
            enabled: self.config.allow_reporter_branches || !self.has_branches(),
            state: state(Part::Returns),
        });
        let error = (!self.validation_error.is_empty()).then(|| self.validation_error.clone());
        // The column of rows.
        let mut cells = vec![
            Cell {
                implicit: 0.0,
                min: Some(170.0),
                preferred: Some(300.0),
                max: None,
                fill: true,
            },
            Cell::fixed(38.0),
            Cell::fixed(grid_rows as f64 * 52.0 + grid_rows.saturating_sub(1) as f64 * 5.0),
            Cell::fixed(if shapes.is_empty() { 0.0 } else { 38.0 }),
        ];
        let check_size = toggle
            .as_ref()
            .map(|t| p.implicit_size(&Control::Check(t.clone())));
        if let Some((_, ch)) = check_size {
            cells.push(Cell::fixed(ch));
        }
        let error_size = error.as_ref().map(|e| p.measure.text(e, 12.0, NORMAL));
        if let Some((_, eh)) = error_size {
            cells.push(Cell::fixed(eh));
        }
        cells.push(Cell {
            preferred: Some(1.0),
            ..Cell::fixed(0.0)
        });
        cells.push(Cell::fixed(38.0));
        let rows = distribute(&cells, h, 12.0);
        let mut row = rows.into_iter();

        // The preview.
        let (py, cell) = row.next().unwrap();
        let ph = cells[0].size_in(cell);
        let preview = (0.0, py, w, ph);
        let (canvas, border) = (p.c("canvas"), p.c("border"));
        c.rect(preview, canvas, 6.0, Some((border, 1.0)));
        c.out.push(Item::Clip {
            x: 0.0,
            y: py,
            w,
            h: ph,
        });
        let (bw, bh) = if self.has_branches() {
            let (sw, sh, _, _) = c.wrap_size();
            (sw, sh)
        } else {
            let (bw, bh, _, _) = c.plain_size();
            (bw, bh)
        };
        let content = (w.max(bw + 48.0) + 192.0, ph.max(bh + 80.0) + 192.0);
        let scroll = look
            .scroll
            .unwrap_or(((content.0 - w) / 2.0, (content.1 - ph) / 2.0));
        let dots = c.grid(w, ph, py, scroll);
        c.out.push(dots);
        c.hits.push((preview, Part::Canvas));
        let (bx, by) = (
            (content.0 - bw) / 2.0 - scroll.0,
            py + (content.1 - bh) / 2.0 - scroll.1,
        );
        if self.has_branches() {
            c.paint_wrap(bx, by);
        } else {
            c.paint_plain(bx, by);
        }
        c.out.push(Item::Unclip);

        // Appearance, Inputs and Details.
        let (y, _) = row.next().unwrap();
        let buttons = [
            button(
                "Appearance",
                if self.icon.is_empty() {
                    "palette"
                } else {
                    &self.icon
                },
                false,
                Part::Appearance,
            ),
            button("Inputs", "sliders-horizontal", false, Part::Inputs),
            button("Details", "info", false, Part::Details),
        ];
        let parts = [Part::Appearance, Part::Inputs, Part::Details];
        let fills: Vec<Cell> = buttons
            .iter()
            .map(|b| Cell::fill(p.implicit_size(&Control::Button(b.clone())).0))
            .collect();
        for ((b, (x, bw)), part) in buttons.iter().zip(distribute(&fills, w, 5.0)).zip(parts) {
            p.paint_control(&Control::Button(b.clone()), x, y, bw, 38.0, &mut c.out);
            c.hits.push(((x, y, bw, 38.0), part));
        }

        // The add buttons.
        let (y, _) = row.next().unwrap();
        let implicit: Vec<f64> = adds.iter().map(|&k| c.add_width(k)).collect();
        let cols: Vec<Cell> = (0..columns.min(adds.len()))
            .map(|col| {
                let widest = implicit
                    .iter()
                    .skip(col)
                    .step_by(columns)
                    .map(|w| w.ceil())
                    .fold(0.0, f64::max);
                Cell::fill(widest)
            })
            .collect();
        let spans = distribute(&cols, w, 8.0);
        for (n, &k) in adds.iter().enumerate() {
            let (x, aw) = spans[n % columns];
            let ay = y + (n / columns) as f64 * 57.0;
            c.paint_add(k, (x, ay, aw, 52.0));
        }

        // The shape buttons.
        let (y, _) = row.next().unwrap();
        let fills: Vec<Cell> = shapes
            .iter()
            .map(|(_, b)| Cell::fill(p.implicit_size(&Control::Button(b.clone())).0))
            .collect();
        for ((k, b), (x, bw)) in shapes.iter().zip(distribute(&fills, w, 8.0)) {
            p.paint_control(&Control::Button(b.clone()), x, y, bw, 38.0, &mut c.out);
            c.hits.push(((x, y, bw, 38.0), Part::Shape(*k)));
        }

        if let (Some(t), Some((cw, ch))) = (toggle, check_size) {
            let (y, _) = row.next().unwrap();
            let cw = cw.ceil();
            p.paint_control(&Control::Check(t), 0.0, y, cw, ch, &mut c.out);
            c.hits.push(((0.0, y, cw, ch), Part::Returns));
        }
        if let Some(e) = error {
            let (y, _) = row.next().unwrap();
            let mut t = c.text(&e, 12.0, NORMAL, 0.0, y, p.c("danger"));
            // A layout sizes an item to its ceiled implicit width.
            t.w = t.w.ceil();
            c.out.push(Item::Text(t));
        }
        let (y, _) = row.next().unwrap();
        let soft = p.c("borderSoft");
        c.rect((0.0, y, w, 1.0), soft, 0.0, None);

        // Cancel and OK.
        let (y, _) = row.next().unwrap();
        let end = [
            (button("Cancel", "", false, Part::Cancel), Part::Cancel),
            (button("OK", "", true, Part::Submit), Part::Submit),
        ];
        let mut fills = vec![Cell::fill(0.0)];
        fills.extend(
            end.iter()
                .map(|(b, _)| Cell::fixed(p.implicit_size(&Control::Button(b.clone())).0)),
        );
        let spans = distribute(&fills, w, 5.0);
        for ((b, part), (x, _)) in end.iter().zip(&spans[1..]) {
            let bw = p.implicit_size(&Control::Button(b.clone())).0.ceil();
            p.paint_control(&Control::Button(b.clone()), *x, y, bw, 38.0, &mut c.out);
            c.hits.push(((*x, y, bw, 38.0), *part));
        }
        Panel {
            items: c.out,
            hits: c.hits,
            preview,
            scroll,
            content,
            editor: c.editor,
            separators: c.separators,
        }
    }
}

impl Ctx<'_> {
    /// The dotted canvas behind the preview.
    fn grid(&self, w: f64, h: f64, top: f64, (sx, sy): (f64, f64)) -> Item {
        let fill = self.p.c("border");
        let mut items = vec![];
        let mut x = 11.0 - sx % 22.0;
        while x < w {
            let mut y = 11.0 - sy % 22.0;
            while y < h {
                items.push(Item::Rect {
                    x: x - 1.1,
                    y: top + y - 1.1,
                    w: 2.2,
                    h: 2.2,
                    color: fill.clone(),
                    radius: 1.1,
                    border: None,
                    border_width: 0.0,
                    opacity: 1.0,
                });
                y += 22.0;
            }
            x += 22.0;
        }
        Item::Canvas {
            x: 0.0,
            y: top,
            w,
            h,
            opacity: 1.0,
            items,
        }
    }

    fn add_texts(&self, k: usize) -> (f64, f64) {
        let a = &ADDS[k];
        let (tw, th) = self.p.measure.text(a.title, 12.0, DEMI_BOLD);
        if a.subtitle.is_empty() {
            return (tw, th);
        }
        let (sw, sh) = self.p.measure.text(a.subtitle, 10.0, NORMAL);
        (tw.max(sw), th + sh)
    }

    /// An add button's implicit width: its row and the Basic padding.
    fn add_width(&self, k: usize) -> f64 {
        22.0 + 8.0 + self.add_texts(k).0 + 16.0
    }

    fn paint_add(&mut self, k: usize, (x, y, w, h): Rect) {
        let a = &ADDS[k];
        let hovered = self.look.hovered == Some(Part::Add(k));
        let (bg, border) = if hovered {
            (self.p.c("hover"), self.p.c("accent"))
        } else {
            (self.p.c("panelRaised"), self.p.c("border"))
        };
        self.rect((x, y, w, h), bg, 6.0, Some((border, 1.0)));
        self.hits.push(((x, y, w, h), Part::Add(k)));
        // The content row fills the padded box, 40 tall.
        let (cx, cy, rh) = (x + 8.0, y + 6.0, h - 12.0);
        let (ix, iy) = (cx, cy + centred(rh, 30.0));
        if a.value_type != "Bool" || a.kind == "Component" {
            let size = if a.kind == "Branch" { 26.0 } else { 13.0 };
            let color = self.p.c(if a.kind == "Input" || a.kind == "Branch" {
                "accent"
            } else {
                "text"
            });
            let (tw, th) = self.p.measure.text(a.sample, size, DEMI_BOLD);
            let t = self.text(
                a.sample,
                size,
                DEMI_BOLD,
                ix + centred(22.0, tw),
                iy + centred(30.0, th),
                color,
            );
            self.out.push(Item::Text(t));
        } else {
            let (fill, stroke) = (self.p.c("field"), self.p.c("border"));
            let b = (
                ix + centred(22.0, 30.0),
                iy + centred(30.0, 20.0),
                30.0,
                20.0,
            );
            self.canvas(b, hexagon(30.0, 20.0, 0.5), Some(fill), Some(stroke), 1.0);
        }
        let (_, ch) = self.add_texts(k);
        let (tx, ty) = (cx + 30.0, cy + centred(rh, ch));
        let t = self.text(a.title, 12.0, DEMI_BOLD, tx, ty, self.p.c("text"));
        let th = t.h;
        self.out.push(Item::Text(t));
        if !a.subtitle.is_empty() {
            let t = self.text(a.subtitle, 10.0, NORMAL, tx, ty + th, self.p.c("textDim"));
            self.out.push(Item::Text(t));
        }
    }
}
