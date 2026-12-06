//! Block layout, ported from the QML that does it (`InstructionBlock`,
//! `BlockPiece`, `BlockMouth`, `ValueChip`, `TextLeaf`, `StrandView`) with Qt
//! Quick's own positioning rules, so both canvases put every piece on the same
//! pixel. `tests/layout.rs` holds it to a geometry dump of the real QML.

use serde_json::Value;

use crate::measure::{DEMI_BOLD, NORMAL, TextMeasure};
use crate::rows::{Piece, Registry};
use crate::silhouette::Surface;
use crate::tokens::BLOCK_TEXT;

pub const ROW_HEIGHT: f64 = 58.0;
pub const TAB_DEPTH: f64 = 8.0;
pub const SPINE: f64 = 20.0;
pub const HEAD_HEIGHT: f64 = 50.0;
pub const MID_HEIGHT: f64 = 34.0;
pub const FOOT_HEIGHT: f64 = 26.0;
pub const EMPTY_MOUTH: f64 = 26.0;
/// Stacked blocks overlap by their connector tab.
pub const STACK_SPACING: f64 = -TAB_DEPTH;

/// What a laid-out node is. `Group` is a QML Row, Column or Loader: it places
/// its children and draws nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Group,
    Strand {
        id: String,
    },
    Block {
        id: String,
        ty: String,
        surface: Surface,
    },
    Mouth,
    Chip {
        boolean: bool,
        boxed: bool,
        flat: bool,
    },
    Leaf {
        text: String,
        flat: bool,
    },
    Combo {
        text: String,
    },
    /// A unit piece's box (`wait [ms 100]`).
    Field,
    Icon {
        name: String,
        size: f64,
    },
    Text {
        text: String,
        size: f64,
        weight: u16,
        dim: bool,
    },
}

/// A laid-out item; `x`/`y` are relative to its parent, as in QML.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub children: Vec<Node>,
}

impl Node {
    fn new(kind: Kind, w: f64, h: f64) -> Self {
        Self {
            kind,
            x: 0.0,
            y: 0.0,
            w,
            h,
            children: vec![],
        }
    }
    fn at(mut self, x: f64, y: f64) -> Self {
        self.x = x;
        self.y = y;
        self
    }
    fn with(mut self, children: Vec<Node>) -> Self {
        self.children = children;
        self
    }

    /// Every node with its scene position, parents before children.
    pub fn walk<'a>(&'a self, x: f64, y: f64, f: &mut impl FnMut(&'a Node, f64, f64)) {
        let (x, y) = (x + self.x, y + self.y);
        f(self, x, y);
        for c in &self.children {
            c.walk(x, y, f);
        }
    }
}

/// Something layout can't draw yet, rather than drawing it wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Unsupported(pub String);

type Out<T> = Result<T, Unsupported>;

fn unsupported<T>(what: impl Into<String>) -> Out<T> {
    Err(Unsupported(what.into()))
}

/// JavaScript's `Math.round`, and `qRound` for the positive values layout sees.
pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Where `anchors.verticalCenter`/`horizontalCenter` measure an item's
/// centre from: Qt nudges odd sizes half a pixel so centred items land on
/// whole pixels.
fn centre(size: f64) -> f64 {
    if (js_round(size) as i64) % 2 != 0 {
        (size + 1.0) / 2.0
    } else {
        size / 2.0
    }
}

/// The offset `anchors.verticalCenter: parent.verticalCenter` gives.
pub fn centred(parent: f64, child: f64) -> f64 {
    centre(parent) - centre(child)
}

#[derive(Clone, Copy, PartialEq)]
enum Anchor {
    Top,
    Centre,
}

/// A QML `Row`: children side by side, skipping any with no size.
fn row(spacing: f64, items: Vec<(Node, Anchor)>) -> Node {
    let items: Vec<_> = items
        .into_iter()
        .filter(|(n, _)| n.w > 0.0 && n.h > 0.0)
        .collect();
    let h = items.iter().fold(0.0_f64, |m, (n, _)| m.max(n.h));
    let mut x = 0.0;
    let mut children = Vec::with_capacity(items.len());
    for (i, (mut n, anchor)) in items.into_iter().enumerate() {
        if i > 0 {
            x += spacing;
        }
        n.x = x;
        if anchor == Anchor::Centre {
            n.y = centred(h, n.h);
        }
        x += n.w;
        children.push(n);
    }
    Node::new(Kind::Group, x, h).with(children)
}

/// A QML `Column`.
fn column(spacing: f64, items: Vec<Node>) -> Node {
    let items: Vec<_> = items
        .into_iter()
        .filter(|n| n.w > 0.0 && n.h > 0.0)
        .collect();
    let w = items.iter().fold(0.0_f64, |m, n| m.max(n.w));
    let mut y = 0.0;
    let mut children = Vec::with_capacity(items.len());
    for (i, mut n) in items.into_iter().enumerate() {
        if i > 0 {
            y += spacing;
        }
        n.y = y;
        y += n.h;
        children.push(n);
    }
    Node::new(Kind::Group, w, y).with(children)
}

/// What a canvas lays its blocks out against.
pub struct Context<'a> {
    pub registry: &'a Registry,
    pub measure: &'a dyn TextMeasure,
    pub variables: &'a [String],
    pub lists: &'a [String],
    pub dicts: &'a [String],
}

/// What a variable dropdown offers when there are none.
pub const DEFAULT_VARIABLE: &str = "my variable";

impl Context<'_> {
    fn text(&self, text: &str, size: f64, weight: u16) -> Node {
        let (w, h) = self.measure.text(text, size, weight);
        Node::new(
            Kind::Text {
                text: text.into(),
                size,
                weight,
                dim: false,
            },
            w,
            h,
        )
    }

    fn icon(&self, name: &str, size: f64) -> Node {
        Node::new(
            Kind::Icon {
                name: name.into(),
                size,
            },
            size,
            size,
        )
    }

    /// One strand at `(x, y)`: its blocks stacked, each tab over the next.
    pub fn strand(&self, id: &str, x: f64, y: f64, blocks: &[Value]) -> Out<Node> {
        let blocks = blocks
            .iter()
            .map(|b| self.block(b))
            .collect::<Out<Vec<_>>>()?;
        let mut col = column(STACK_SPACING, blocks);
        col.kind = Kind::Strand { id: id.into() };
        Ok(col.at(x, y))
    }

    pub fn block(&self, ins: &Value) -> Out<Node> {
        let ty = str_of(ins, "type");
        let reg = self.registry;
        if matches!(
            ty,
            "BlockHeader" | "CallBlock" | "BranchCallBlock" | "RunBranch"
        ) {
            return unsupported(format!("{ty} blocks"));
        }
        let header = reg.is_header(ty);
        let cap = reg.is_cap(ty);
        let row_spec = reg.row(ty);
        let pieces = row_spec.map(|r| r.head.as_slice()).unwrap_or_default();
        let icon = (self.icon(reg.icon_for(ty), 16.0), Anchor::Centre);
        let id = ins.get("id").map(value_text).unwrap_or_default();

        if !reg.is_wrap(ty) {
            if pieces
                .iter()
                .any(|p| matches!(p, Piece::Value { r#box: true, .. }))
            {
                return unsupported("text box pieces");
            }
            let mut items = vec![icon];
            for p in pieces {
                items.push((self.piece(ins, p, header)?, Anchor::Centre));
            }
            let fields = row(7.0, items);
            let min: f64 = if header { 108.0 } else { 132.0 };
            let w = min.max(fields.w + if header { 24.0 } else { 28.0 });
            let h = if cap {
                ROW_HEIGHT - TAB_DEPTH
            } else {
                ROW_HEIGHT
            };
            let fy = js_round((ROW_HEIGHT - fields.h - 8.0) / 2.0);
            let shape = if header {
                "header"
            } else if cap {
                "cap"
            } else {
                "stack"
            };
            let surface = surface(shape, w, h, vec![], vec![], true, self.parts(ty, 1));
            return Ok(Node::new(
                Kind::Block {
                    id,
                    ty: ty.into(),
                    surface,
                },
                w,
                h,
            )
            .with(vec![fields.at(14.0, fy)]));
        }

        // A wrap block: its head row, then one mouth per body.
        let mut head = vec![icon];
        if row_spec.is_none() {
            head.push((self.control_head(ins, ty)?, Anchor::Centre));
        } else {
            for p in pieces {
                head.push((self.piece(ins, p, header)?, Anchor::Centre));
            }
        }
        let head = row(7.0, head);
        let keys = reg.mouth_keys(ty);
        let slots = keys.len().max(1);
        let mut mouths = Vec::with_capacity(slots);
        for k in 0..slots {
            let body = keys
                .get(k)
                .and_then(|key| ins.get(key))
                .and_then(Value::as_array);
            let body = body.map(Vec::as_slice).unwrap_or_default();
            let blocks = body
                .iter()
                .map(|b| self.block(b))
                .collect::<Out<Vec<_>>>()?;
            let content = column(STACK_SPACING, blocks);
            let cap_end = body.last().is_some_and(|b| reg.is_cap(str_of(b, "type")));
            let height = EMPTY_MOUTH.max(
                content.h
                    - if cap_end || content.h == 0.0 {
                        0.0
                    } else {
                        TAB_DEPTH
                    },
            );
            mouths.push((content, height, cap_end));
        }
        let body_width = mouths.iter().fold(0.0_f64, |m, (c, _, _)| m.max(c.w));
        let w = 218.0_f64.max(head.w + 42.0).max(SPINE + body_width + 24.0);
        let eff: Vec<f64> = mouths.iter().map(|(_, h, _)| EMPTY_MOUTH.max(*h)).collect();
        let h = HEAD_HEIGHT
            + eff.iter().sum::<f64>()
            + (slots - 1) as f64 * MID_HEIGHT
            + FOOT_HEIGHT
            + if cap { 0.0 } else { TAB_DEPTH };
        let hy = js_round((HEAD_HEIGHT - head.h) / 2.0);
        let mut children = vec![head.at(14.0, hy)];
        let mut top = HEAD_HEIGHT;
        let flat: Vec<bool> = mouths.iter().map(|m| m.2).collect();
        for (k, (content, height, _)) in mouths.into_iter().enumerate() {
            let mut kids = vec![content.at(SPINE, 0.0)];
            if k < slots - 1 {
                let sep = reg.separator(ty, k);
                if !sep.is_empty() {
                    let t = self.text(&sep, BLOCK_TEXT, NORMAL);
                    let ty = eff[k] + js_round((MID_HEIGHT - t.h) / 2.0);
                    kids.push(t.at(SPINE + 8.0, ty));
                }
            }
            children.push(Node::new(Kind::Mouth, w, height).at(0.0, top).with(kids));
            top += eff[k] + MID_HEIGHT;
        }
        let surface = surface("wrap", w, h, eff, flat, !cap, self.parts(ty, slots));
        Ok(Node::new(
            Kind::Block {
                id,
                ty: ty.into(),
                surface,
            },
            w,
            h,
        )
        .with(children))
    }

    /// Whether the block, and each of its mouths, takes square part tabs.
    fn parts(&self, ty: &str, slots: usize) -> (bool, Vec<bool>) {
        let reg = self.registry;
        (
            reg.connector(ty) == "part",
            (0..slots)
                .map(|k| reg.mouth_connector(ty, k) == "part")
                .collect(),
        )
    }

    /// The words and slots of If, IfElse, Repeat, Forever and While, which
    /// `InstructionBlock` draws itself.
    fn control_head(&self, ins: &Value, ty: &str) -> Out<Node> {
        let word = |t: &str| (self.text(t, BLOCK_TEXT, NORMAL), Anchor::Centre);
        let mut items = vec![];
        let is_if = matches!(ty, "If" | "IfElse");
        if is_if {
            items.push(word("if"));
        }
        if is_if || ty == "While" {
            let cond = ins.get("condition").cloned().unwrap_or(Value::Null);
            items.push((
                self.chip(
                    &cond,
                    ChipOptions {
                        boxed: true,
                        ..Default::default()
                    },
                )?,
                Anchor::Top,
            ));
        }
        if is_if {
            items.push(word("then"));
        }
        match ty {
            "Repeat" => {
                items.push(word("repeat"));
                let count = ins.get("count").cloned().unwrap_or(Value::Null);
                items.push((self.chip(&count, ChipOptions::default())?, Anchor::Top));
            }
            "Forever" => items.push(word("forever")),
            "While" => items.push(word("while")),
            _ => {}
        }
        Ok(row(7.0, items))
    }

    fn piece(&self, ins: &Value, piece: &Piece, header: bool) -> Out<Node> {
        match piece {
            Piece::Label { text } => {
                let (size, weight) = if header {
                    (BLOCK_TEXT - 1.0, DEMI_BOLD)
                } else {
                    (BLOCK_TEXT, NORMAL)
                };
                let mut t = self.text(text, size, weight);
                t.h = 30.0;
                Ok(t)
            }
            Piece::Value {
                key, unit, bool, ..
            } => {
                let fallback = if *bool {
                    serde_json::json!({ "kind": "Bool" })
                } else {
                    serde_json::json!({ "kind": "Number", "value": 0 })
                };
                let value = ins
                    .get(key)
                    .filter(|v| truthy(v))
                    .cloned()
                    .unwrap_or(fallback);
                let force_boolean = *bool && str_of(&value, "kind") == "Bool";
                let opts = ChipOptions {
                    boxed: *bool,
                    force_boolean,
                    flat_leaf: unit.is_some(),
                };
                let chip = self.chip(&value, opts)?;
                let Some(unit) = unit else { return Ok(chip) };
                let mut label = self.text(unit, BLOCK_TEXT, NORMAL);
                if let Kind::Text { dim, .. } = &mut label.kind {
                    *dim = true;
                }
                let h = 27.0_f64.max(chip.h + 4.0);
                let w = label.w + chip.w + 21.0;
                let (lw, lh, cy) = (label.w, label.h, centred(h, chip.h));
                Ok(Node::new(Kind::Field, w, h)
                    .with(vec![label.at(7.0, centred(h, lh)), chip.at(lw + 14.0, cy)]))
            }
            Piece::Dropdown {
                key,
                options,
                placeholder,
            } => {
                let current = ins.get(key).map(value_text).unwrap_or_default();
                let choices = self.choices(options)?;
                let text = match choices.iter().find(|(v, _)| *v == current) {
                    Some((_, label)) => label.clone(),
                    None if !current.is_empty() => current,
                    None => placeholder.clone().unwrap_or_else(|| "choose".into()),
                };
                let adv = self.measure.advance(&text, BLOCK_TEXT, NORMAL);
                Ok(Node::new(
                    Kind::Combo { text },
                    190.0_f64.min(56.0_f64.max(adv + 36.0)),
                    28.0,
                ))
            }
        }
    }

    /// The `(value, label)` choices a dropdown offers (`BlockRegistry.choices`).
    fn choices(&self, options: &str) -> Out<Vec<(String, String)>> {
        let named = |names: &[String], fallback: &str| -> Vec<(String, String)> {
            if names.is_empty() {
                vec![(String::new(), fallback.to_string())]
            } else {
                names.iter().map(|n| (n.clone(), n.clone())).collect()
            }
        };
        Ok(match options {
            "variables" => {
                let mut names = self.variables.to_vec();
                names.sort_by_key(|n| n.to_lowercase());
                if names.is_empty() {
                    names.push(DEFAULT_VARIABLE.into());
                }
                names.into_iter().map(|n| (n.clone(), n)).collect()
            }
            "lists" => named(self.lists, "list"),
            "dicts" => named(self.dicts, "dict"),
            other => return unsupported(format!("{other} dropdowns")),
        })
    }

    /// A value slot: a typed leaf, a variable, or an operator around its arguments.
    pub fn chip(&self, value: &Value, opts: ChipOptions) -> Out<Node> {
        let kind = str_of(value, "kind");
        let reg = self.registry;
        let op = (kind == "Op")
            .then(|| reg.operator(str_of(value, "op")))
            .flatten();
        if kind == "Op" && op.is_none() {
            return unsupported(format!("operator {}", str_of(value, "op")));
        }
        let boolean = opts.force_boolean
            || kind == "Bool"
            || (kind == "Op" && reg.is_bool_op(str_of(value, "op")));
        let is_ref = matches!(kind, "Op" | "Var" | "Param" | "Call");
        let show_box = opts.boxed || is_ref || boolean;
        let word = |t: &str, weight| (self.text(t, BLOCK_TEXT, weight), Anchor::Centre);

        let mut items = vec![];
        match kind {
            "Number" | "Text" => {
                let text = value.get("value").map(value_text).unwrap_or_default();
                if text.contains('\n') {
                    return unsupported("text leaves with line breaks");
                }
                let cw = self.measure.input(&text, BLOCK_TEXT, NORMAL);
                let w = 36.0_f64.max(600.0_f64.min(cw + 18.0));
                items.push((
                    Node::new(
                        Kind::Leaf {
                            text,
                            flat: opts.flat_leaf,
                        },
                        w,
                        27.0,
                    ),
                    Anchor::Centre,
                ));
            }
            "Var" | "Param" => items.push(word(str_of(value, "name"), DEMI_BOLD)),
            "Bool" => {}
            "Op" => {
                let op = op.expect("checked above");
                if !op.prefix.is_empty() {
                    items.push(word(&op.prefix, DEMI_BOLD));
                }
                let args = value
                    .get("args")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                for (i, arg) in args.iter().enumerate() {
                    let mut parts = vec![];
                    if i > 0 && !op.infix_at(i).is_empty() {
                        parts.push(word(op.infix_at(i), NORMAL));
                    }
                    if op.enum_arg == Some(i) && str_of(arg, "kind") == "Text" {
                        return unsupported("operator dropdowns");
                    }
                    let nested = ChipOptions {
                        boxed: matches!(str_of(arg, "kind"), "Op" | "Var" | "Param" | "Call"),
                        ..Default::default()
                    };
                    parts.push((self.chip(arg, nested)?, Anchor::Centre));
                    items.push((row(3.0, parts), Anchor::Centre));
                }
                if op.prefix.is_empty() && op.suffix.is_empty() && args.is_empty() {
                    items.push((
                        self.text(&str_of(value, "op").to_lowercase(), BLOCK_TEXT, NORMAL),
                        Anchor::Top,
                    ));
                }
                if !op.suffix.is_empty() {
                    items.push(word(&op.suffix, NORMAL));
                }
            }
            other => return unsupported(format!("{other} values")),
        }
        let mut content = row(3.0, items);
        let w = (if boolean { 48.0 } else { 36.0_f64 }).max(
            content.w
                + if boolean {
                    22.0
                } else if show_box {
                    12.0
                } else {
                    0.0
                },
        );
        let h = 27.0_f64.max(content.h + if show_box { 4.0 } else { 0.0 });
        content.x = centred(w, content.w);
        content.y = centred(h, content.h);
        Ok(Node::new(
            Kind::Chip {
                boolean,
                boxed: show_box,
                flat: opts.flat_leaf,
            },
            w,
            h,
        )
        .with(vec![content]))
    }
}

/// How a slot's owner shows a chip (`ValueChip`'s `boxed`, `forceBoolean`, `flatLeaf`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ChipOptions {
    pub boxed: bool,
    pub force_boolean: bool,
    pub flat_leaf: bool,
}

fn surface(
    shape: &str,
    w: f64,
    h: f64,
    mouths: Vec<f64>,
    flat: Vec<bool>,
    foot_tab: bool,
    (part_tab, part_mouths): (bool, Vec<bool>),
) -> Surface {
    Surface {
        shape: shape.into(),
        width: w,
        height: h,
        head_height: HEAD_HEIGHT,
        mid_height: MID_HEIGHT,
        foot_height: FOOT_HEIGHT,
        spine: SPINE,
        mouth_heights: mouths,
        head_notch: true,
        foot_tab,
        flat_ends: flat,
        part_tab,
        part_mouths,
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// JavaScript's `String(v)` for the scalars a document holds.
pub fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{}", f as i64),
            Some(f) => format!("{f}"),
            None => n.to_string(),
        },
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        _ => String::new(),
    }
}

fn truthy(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false))
        && v.as_str() != Some("")
        && v.as_f64() != Some(0.0)
}
