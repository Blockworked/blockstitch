//! Block layout, ported from the QML that does it (`InstructionBlock`,
//! `BlockPiece`, `BlockMouth`, `ValueChip`, `TextLeaf`, `StrandView`) with Qt
//! Quick's own positioning rules, so both canvases put every piece on the same
//! pixel. `tests/layout.rs` holds it to a geometry dump of the real QML.

use serde_json::Value;

use crate::measure::{DEMI_BOLD, NORMAL, TextMeasure};
use crate::rows::{Choice, Component, Options, Piece, Registry, Row};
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
    /// A text piece's field.
    TextField {
        text: String,
        placeholder: String,
    },
    /// A row's button piece.
    Button,
    /// A component's pieces, in a capsule ending with its "x".
    Capsule,
    AddComponent,
    RemoveComponent,
    /// A value slot with fixed choices.
    EnumLeaf {
        text: String,
    },
    /// A key shortcut drawn as keycaps.
    Keycap,
    /// A value slot the host fills from a picker.
    Pick,
    /// The first line of a multi-line text, with a "+N lines" badge.
    Summary,
    Badge,
    /// Every line of a multi-line text, typed in place.
    BoxLeaf {
        text: String,
    },
    /// The text boxes under a block's row.
    Boxes,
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

/// A QML `Row`: children side by side. One with no size isn't positioned
/// and takes no spacing, but its anchors still apply.
fn row(spacing: f64, items: Vec<(Node, Anchor)>) -> Node {
    let sized = |n: &Node| n.w > 0.0 && n.h > 0.0;
    let h = items
        .iter()
        .filter(|(n, _)| sized(n))
        .fold(0.0_f64, |m, (n, _)| m.max(n.h));
    let mut x = 0.0;
    let mut first = true;
    let mut children = Vec::with_capacity(items.len());
    for (mut n, anchor) in items {
        if anchor == Anchor::Centre {
            n.y = centred(h, n.h);
        }
        if sized(&n) {
            if !first {
                x += spacing;
            }
            first = false;
            n.x = x;
            x += n.w;
        }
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
        let wrap = reg.is_wrap(ty);
        let groups = row_spec
            .map(|r| self.head_groups(ins, r))
            .unwrap_or_default();
        let icon = (self.icon(reg.icon_for(ty), 16.0), Anchor::Centre);
        let id = ins.get("id").map(value_text).unwrap_or_default();
        let blk = &BlockInfo {
            ins,
            header,
            part: reg.connector(ty) == "part",
        };

        if !wrap {
            // Text boxes get lines of their own under the row.
            let is_box = |i: &Item| matches!(i, Item::Piece(Piece::Value { r#box: true, .. }));
            let boxed: Vec<&Piece> = groups
                .iter()
                .flat_map(Item::pieces)
                .filter(|p| matches!(p, Piece::Value { r#box: true, .. }))
                .collect();
            let boxed = if header { vec![] } else { boxed };
            let mut items = vec![icon];
            for g in groups.iter().filter(|g| header || !is_box(g)) {
                items.push((self.item(blk, g, false)?, Anchor::Centre));
            }
            let fields = row(7.0, items);
            let min: f64 = if header { 108.0 } else { 132.0 };
            let mut w = min.max(fields.w + if header { 24.0 } else { 28.0 });
            let mut h = if cap {
                ROW_HEIGHT - TAB_DEPTH
            } else {
                ROW_HEIGHT
            };
            let fy = js_round((ROW_HEIGHT - fields.h - 8.0) / 2.0);
            let mut children = vec![fields.at(14.0, fy)];
            if !boxed.is_empty() {
                let mut lines = vec![];
                for p in boxed {
                    let mut line = vec![];
                    if let Piece::Value {
                        box_label: Some(label),
                        ..
                    } = p
                    {
                        let mut caption = self.text(label, BLOCK_TEXT - 1.0, NORMAL);
                        if let Kind::Text { dim, .. } = &mut caption.kind {
                            *dim = true;
                        }
                        caption.w = self
                            .measure
                            .advance(label, BLOCK_TEXT - 1.0, NORMAL)
                            .max(46.0);
                        caption.h += 6.0;
                        line.push((caption, Anchor::Top));
                    }
                    line.push((self.piece(blk, p, true)?, Anchor::Centre));
                    lines.push(row(8.0, line));
                }
                let mut boxes = column(6.0, lines);
                boxes.kind = Kind::Boxes;
                w = w.max(37.0 + boxes.w + 16.0);
                h += boxes.h + 8.0;
                children.push(boxes.at(37.0, ROW_HEIGHT - TAB_DEPTH - 4.0));
            }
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
            .with(children));
        }

        // A wrap block: its head row, then one mouth per body.
        let mut head = vec![icon];
        if row_spec.is_none() {
            head.push((self.control_head(ins, ty)?, Anchor::Centre));
        } else {
            for g in &groups {
                head.push((self.item(blk, g, false)?, Anchor::Centre));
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
                    &ChipOptions {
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
                items.push((self.chip(&count, &ChipOptions::default())?, Anchor::Top));
            }
            "Forever" => items.push(word("forever")),
            "While" => items.push(word("while")),
            _ => {}
        }
        Ok(row(7.0, items))
    }

    /// A row's pieces with its components in place (`BlockRegistry.rowPieces`),
    /// each present component's pieces gathered in a capsule (`headGroups`).
    fn head_groups<'r>(&self, ins: &Value, spec: &'r Row) -> Vec<Item<'r>> {
        let present = |c: &Component| ins.get(&c.key).is_some_and(|v| !v.is_null());
        let mut extra = vec![];
        for c in spec.components.iter().filter(|c| present(c)) {
            let mut pieces: Vec<Item> = c.pieces.iter().map(Item::Piece).collect();
            pieces.push(Item::Remove);
            extra.push(Item::Capsule(pieces));
        }
        let missing = spec.components.iter().any(|c| {
            !present(c)
                && !c
                    .conflicts
                    .iter()
                    .any(|k| ins.get(k).is_some_and(|v| !v.is_null()))
        });
        if missing {
            extra.push(Item::Add);
        }
        let mut out = vec![];
        let mut placed = false;
        for p in &spec.head {
            if matches!(p, Piece::Components) {
                out.append(&mut extra);
                placed = true;
            } else {
                out.push(Item::Piece(p));
            }
        }
        if !placed {
            out.append(&mut extra);
        }
        out
    }

    fn item(&self, blk: &BlockInfo, item: &Item, in_box: bool) -> Out<Node> {
        Ok(match item {
            Item::Piece(p) => self.piece(blk, p, in_box)?,
            Item::Capsule(items) => {
                let kids = items
                    .iter()
                    .map(|i| Ok((self.item(blk, i, false)?, Anchor::Centre)))
                    .collect::<Out<Vec<_>>>()?;
                let mut inner = row(7.0, kids);
                let (w, h) = (inner.w + 16.0, inner.h + 8.0);
                inner.x = centred(w, inner.w);
                inner.y = centred(h, inner.h);
                Node::new(Kind::Capsule, w, h).with(vec![inner])
            }
            Item::Add => {
                let icon = self.icon("plus", 13.0);
                let c = centred(22.0, 13.0);
                Node::new(Kind::AddComponent, 22.0, 22.0).with(vec![icon.at(c, c)])
            }
            Item::Remove => {
                let icon = self.icon("x", 12.0);
                Node::new(Kind::RemoveComponent, 24.0, 22.0).with(vec![
                    icon.at(centred(24.0, 12.0) + 3.0, centred(22.0, 12.0)),
                ])
            }
        })
    }

    fn piece(&self, blk: &BlockInfo, piece: &Piece, in_box: bool) -> Out<Node> {
        let ins = blk.ins;
        match piece {
            Piece::Label { text } => {
                let (size, weight) = if blk.header {
                    (BLOCK_TEXT - 1.0, DEMI_BOLD)
                } else {
                    (BLOCK_TEXT, NORMAL)
                };
                let mut t = self.text(text, size, weight);
                t.h = 30.0;
                Ok(t)
            }
            Piece::Value {
                key,
                unit,
                bool,
                r#box,
                options,
                placeholder,
                key_capture,
                pick,
                pick_action,
                expression,
                monospace,
                ..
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
                let pick_on_click = expression
                    .as_ref()
                    .is_none_or(|e| !ins.get(e).is_some_and(truthy));
                let active_pick = match (pick, pick_action) {
                    (Some(p), _) => Some(p.icon.clone()),
                    (None, Some(a)) if !a.is_empty() && pick_on_click => {
                        Some(Some("chevron-down".into()))
                    }
                    _ => None,
                };
                let opts = ChipOptions {
                    boxed: *bool,
                    force_boolean: *bool && str_of(&value, "kind") == "Bool",
                    flat_leaf: unit.is_some(),
                    leaf_options: options.as_ref().map(|o| self.choices(o)).transpose()?,
                    leaf_placeholder: placeholder.clone().unwrap_or_else(|| "choose".into()),
                    multiline: *r#box && in_box,
                    monospace: *monospace,
                    key_mode: *key_capture,
                    active_pick,
                };
                let chip = self.chip(&value, &opts)?;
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
                let current = piece_value(ins, key);
                let choices = self.choices(options)?;
                let text = match choices.iter().find(|c| c.value == current) {
                    Some(c) => c.label.clone(),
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
            Piece::Text {
                key,
                placeholder,
                min_width,
                max_width,
            } => {
                let text = piece_value(ins, key);
                let cw = self.measure.input(&text, BLOCK_TEXT, NORMAL);
                let w = max_width
                    .unwrap_or(200.0)
                    .min(min_width.unwrap_or(64.0).max(cw + 20.0));
                let placeholder = placeholder.clone().unwrap_or_default();
                Ok(Node::new(Kind::TextField { text, placeholder }, w, 28.0))
            }
            Piece::Button {
                text, icon, image, ..
            } => {
                if image
                    .as_ref()
                    .is_some_and(|k| !piece_value(ins, k).is_empty())
                {
                    return unsupported("button pictures");
                }
                let mut items = vec![];
                if let Some(icon) = icon {
                    items.push((self.icon(icon, 14.0), Anchor::Centre));
                }
                let label = text.clone().unwrap_or_default();
                if !label.is_empty() {
                    items.push((self.text(&label, BLOCK_TEXT, NORMAL), Anchor::Centre));
                }
                let mut inner = row(6.0, items);
                let (w, h) = (inner.w + 14.0, 28.0);
                inner.x = centred(w, inner.w);
                inner.y = centred(h, inner.h);
                Ok(Node::new(Kind::Button, w, h).with(vec![inner]))
            }
            Piece::Components => unreachable!("expanded by head_groups"),
        }
    }

    /// The choices a dropdown offers (`BlockRegistry.choices`).
    fn choices(&self, options: &Options) -> Out<Vec<Choice>> {
        let choice = |v: &str, l: &str| Choice {
            value: v.into(),
            label: l.into(),
        };
        let named = |names: &[String], fallback: &str| -> Vec<Choice> {
            if names.is_empty() {
                vec![choice("", fallback)]
            } else {
                names.iter().map(|n| choice(n, n)).collect()
            }
        };
        Ok(match options {
            Options::List(list) => list.clone(),
            Options::Named(name) => match name.as_str() {
                "variables" => {
                    let mut names = self.variables.to_vec();
                    names.sort_by_key(|n| n.to_lowercase());
                    if names.is_empty() {
                        names.push(DEFAULT_VARIABLE.into());
                    }
                    names.iter().map(|n| choice(n, n)).collect()
                }
                "lists" => named(self.lists, "list"),
                "dicts" => named(self.dicts, "dict"),
                other => return unsupported(format!("{other} dropdowns")),
            },
        })
    }

    /// A value slot: a typed leaf, a variable, or an operator around its arguments.
    pub fn chip(&self, value: &Value, opts: &ChipOptions) -> Out<Node> {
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
            "Number" | "Text" => items.push((self.leaf(value, opts)?, Anchor::Centre)),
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
                    let en = op
                        .enum_arg
                        .as_ref()
                        .filter(|e| e.index == i && str_of(arg, "kind") == "Text");
                    if let Some(en) = en {
                        let choices = match &en.source {
                            Some(source) => self.choices(&Options::Named(source.clone()))?,
                            None => en.options.clone(),
                        };
                        let v = arg
                            .get("value")
                            .filter(|v| truthy(v))
                            .map(value_text)
                            .unwrap_or_default();
                        let text = match choices.iter().find(|c| c.value == v) {
                            Some(c) => c.label.clone(),
                            None if !v.is_empty() => v,
                            None => "choose".into(),
                        };
                        let adv = self.measure.advance(&text, BLOCK_TEXT, NORMAL);
                        parts.push((
                            Node::new(
                                Kind::Combo { text },
                                170.0_f64.min(56.0_f64.max(adv + 34.0)),
                                27.0,
                            ),
                            Anchor::Centre,
                        ));
                    } else {
                        let nested = ChipOptions {
                            boxed: matches!(str_of(arg, "kind"), "Op" | "Var" | "Param" | "Call"),
                            ..Default::default()
                        };
                        parts.push((self.chip(arg, &nested)?, Anchor::Centre));
                    }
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

    /// A number or text slot's leaf, in the order `ValueChip` picks one.
    fn leaf(&self, value: &Value, opts: &ChipOptions) -> Out<Node> {
        let text = value.get("value").map(value_text).unwrap_or_default();
        let is_text = str_of(value, "kind") == "Text";
        if opts.key_mode {
            let parts = key_parts(&text);
            let w;
            let inner = if parts.is_empty() {
                let hint = self.text("Click to set key", BLOCK_TEXT, NORMAL);
                w = 36.0_f64.max(hint.w + 24.0);
                hint
            } else {
                let mut caps = vec![];
                for (i, part) in parts.iter().enumerate() {
                    let mut cap = vec![];
                    if i > 0 {
                        cap.push((self.text("+", BLOCK_TEXT - 1.0, NORMAL), Anchor::Centre));
                    }
                    cap.push((
                        self.text(&key_label(part), BLOCK_TEXT, NORMAL),
                        Anchor::Centre,
                    ));
                    caps.push((row(4.0, cap), Anchor::Centre));
                }
                let caps = row(4.0, caps);
                w = 36.0_f64.max(caps.w + 24.0);
                caps
            };
            let h = 30.0;
            let (x, y) = (centred(w, inner.w), centred(h, inner.h));
            return Ok(Node::new(Kind::Keycap, w, h).with(vec![inner.at(x, y)]));
        }
        if let Some(choices) = opts.leaf_options.as_ref().filter(|_| is_text) {
            let shown = match choices.iter().find(|c| c.value == text) {
                Some(c) => c.label.clone(),
                None if !text.is_empty() => text,
                None => opts.leaf_placeholder.clone(),
            };
            let adv = self.measure.advance(&shown, BLOCK_TEXT, NORMAL);
            return Ok(Node::new(
                Kind::EnumLeaf { text: shown },
                190.0_f64.min(56.0_f64.max(adv + 36.0)),
                28.0,
            ));
        }
        if let Some(icon) = &opts.active_pick {
            let mut items = vec![];
            if let Some(icon) = icon.as_deref().filter(|i| !i.is_empty()) {
                items.push((self.icon(icon, 13.0), Anchor::Centre));
            }
            items.push((self.text(&text, BLOCK_TEXT, NORMAL), Anchor::Centre));
            let mut inner = row(6.0, items);
            let (w, h) = (36.0_f64.max(inner.w + 18.0), 27.0);
            inner.x = centred(w, inner.w);
            inner.y = centred(h, inner.h);
            return Ok(Node::new(Kind::Pick, w, h).with(vec![inner]));
        }
        if opts.multiline {
            if opts.monospace {
                return unsupported("monospace text boxes");
            }
            let (cw, lines) = self.measure.edit(&text, BLOCK_TEXT, NORMAL);
            let lh = self.measure.line_height(BLOCK_TEXT, NORMAL);
            let w = 260.0_f64.max(600.0_f64.min(cw + 44.0));
            let h = lines.clamp(1.0, 10.0) * lh + 14.0;
            return Ok(Node::new(Kind::BoxLeaf { text }, w, h));
        }
        let lines = text.split('\n').count();
        if lines > 1 {
            let first = text.split('\n').next().unwrap_or("");
            let mut line = self.text(first, BLOCK_TEXT, NORMAL);
            line.w = line.w.min(260.0);
            let badge_text = if lines == 2 {
                "+1 line".to_string()
            } else {
                format!("+{} lines", lines - 1)
            };
            let mut label = self.text(&badge_text, 10.0, NORMAL);
            if let Kind::Text { dim, .. } = &mut label.kind {
                *dim = true;
            }
            let (bw, bh) = (label.w + 10.0, 17.0);
            let (lx, ly) = (centred(bw, label.w), centred(bh, label.h));
            let badge = Node::new(Kind::Badge, bw, bh).with(vec![label.at(lx, ly)]);
            let mut inner = row(6.0, vec![(line, Anchor::Centre), (badge, Anchor::Centre)]);
            let (w, h) = (inner.w + 16.0, 27.0);
            inner.x = centred(w, inner.w);
            inner.y = centred(h, inner.h);
            return Ok(Node::new(Kind::Summary, w, h).with(vec![inner]));
        }
        let cw = self.measure.input(&text, BLOCK_TEXT, NORMAL);
        let w = 36.0_f64.max(600.0_f64.min(cw + 18.0));
        Ok(Node::new(
            Kind::Leaf {
                text,
                flat: opts.flat_leaf,
            },
            w,
            27.0,
        ))
    }
}

/// The block a piece sits on.
struct BlockInfo<'a> {
    ins: &'a Value,
    header: bool,
    #[allow(dead_code)]
    part: bool,
}

/// One entry of a row after components are placed (`headGroups`).
enum Item<'r> {
    Piece(&'r Piece),
    Capsule(Vec<Item<'r>>),
    Add,
    Remove,
}

impl<'r> Item<'r> {
    /// Every piece in this entry, capsules included.
    fn pieces(&self) -> Vec<&'r Piece> {
        match self {
            Item::Piece(p) => vec![p],
            Item::Capsule(items) => items.iter().flat_map(Item::pieces).collect(),
            _ => vec![],
        }
    }
}

/// "Control+Alt+o" -> ["Control", "Alt", "o"]; a bare "+" is the plus key.
pub fn key_parts(text: &str) -> Vec<String> {
    let mut parts = vec![];
    let mut cur = String::new();
    for c in text.chars() {
        if c == '+' && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

/// What a keycap shows for one key name (`ValueChip.keyPartLabel`).
pub fn key_label(k: &str) -> String {
    let named = match k {
        "Control" | "LeftControl" | "RightControl" => "Ctrl",
        "Shift" | "LeftShift" | "RightShift" => "Shift",
        "Meta" => "Super",
        "Escape" => "Esc",
        "Return" => "Enter",
        "Space" => "Space",
        "Delete" => "Del",
        "Insert" => "Ins",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        "UpArrow" => "\u{2191}",
        "DownArrow" => "\u{2193}",
        "LeftArrow" => "\u{2190}",
        "RightArrow" => "\u{2192}",
        "CapsLock" => "Caps",
        "PrintScr" => "PrtSc",
        "Option" => "Alt",
        "AltGr" => "AltGr",
        _ => "",
    };
    if !named.is_empty() {
        return named.into();
    }
    if let Some(rest) = k.strip_prefix("Other:") {
        return format!("Key {rest}");
    }
    if k.chars().count() == 1 {
        k.to_uppercase()
    } else {
        k.into()
    }
}

/// A dropdown or text piece's current text (`InstructionBlock.pieceValue`).
fn piece_value(ins: &Value, key: &str) -> String {
    match ins.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(v) => value_text(v),
    }
}

/// How a slot's owner shows a chip: `ValueChip`'s `boxed`, `forceBoolean`,
/// `flatLeaf`, `leafOptions`, `multiline`, `keyMode` and its picker.
#[derive(Debug, Clone, Default)]
pub struct ChipOptions {
    pub boxed: bool,
    pub force_boolean: bool,
    pub flat_leaf: bool,
    pub leaf_options: Option<Vec<Choice>>,
    pub leaf_placeholder: String,
    pub multiline: bool,
    pub monospace: bool,
    pub key_mode: bool,
    /// The picker's icon, when the slot is filled from one.
    pub active_pick: Option<Option<String>>,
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
