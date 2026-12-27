//! Block layout, ported from the QML that does it (`InstructionBlock`,
//! `BlockPiece`, `BlockMouth`, `ValueChip`, `TextLeaf`, `StrandView`) with Qt
//! Quick's own positioning rules, so both canvases put every piece on the same
//! pixel. `tests/layout.rs` holds it to a geometry dump of the real QML.

mod flow;

use serde_json::Value;

use crate::measure::{DEMI_BOLD, NORMAL, TextMeasure};
use crate::rows::{Choice, Component, Input, Options, Piece, PieceIndex, Registry, Row};
use crate::silhouette::Surface;
use crate::tokens::BLOCK_TEXT;

pub const ROW_HEIGHT: f64 = 58.0;
pub const TAB_DEPTH: f64 = 8.0;
pub const SPINE: f64 = 20.0;
pub const HEAD_HEIGHT: f64 = 50.0;
pub const MID_HEIGHT: f64 = 34.0;
pub const FOOT_HEIGHT: f64 = 26.0;
pub const EMPTY_MOUTH: f64 = 26.0;
/// A definition header's call-site preview (`pvTop`, `pvHead`, `pvMouth`).
pub const PV_TOP: f64 = 10.0;
pub const PV_HEAD: f64 = 50.0;
pub const PV_MOUTH: f64 = 50.0;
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
    /// A value left on the canvas, addressed as block `@floating:{id}`.
    Floating {
        id: String,
    },
    Block {
        id: String,
        ty: String,
        surface: Surface,
        /// Outlined in `hover`, as a hovered or dragged block is.
        lit: bool,
        hover: Tone,
        /// Run and debug marks, and whether it sits where it doesn't fit.
        marks: crate::marks::Marks,
    },
    Mouth,
    Chip {
        boolean: bool,
        boxed: bool,
        flat: bool,
        /// A custom reporter call: its color (or None for the accent).
        call: Option<Option<String>>,
        /// It holds branches, so it draws as a big rounded box.
        branches: bool,
        /// Keep the points of a multi-line test clear of its inputs.
        wrapped: bool,
        /// A press on it drags its value: a box, but not an empty boolean.
        draggable: bool,
        /// How its edge is lit (hover, drag ghost, drop target).
        edge: Edge,
        /// The color a lit edge takes (`ValueChip.refColor`).
        reference: Tone,
    },
    Leaf {
        text: String,
        /// Display a friendly name until the user edits the original literal.
        label: Option<String>,
        swatch: bool,
        flat: bool,
        /// It has the keyboard: an accent border.
        focused: bool,
        /// A focused text slot's button to the bigger editor.
        expand: bool,
    },
    Combo {
        selected: Option<usize>,
        keycap: bool,
        text: String,
        key: Option<String>,
        index: Option<PieceIndex>,
        choices: Vec<Choice>,
    },
    /// A structured literal's inspect button: "Record (2)", "List (3)".
    Structured {
        text: String,
    },
    /// A unit piece's box (`wait [ms 100]`).
    Field,
    /// A text piece's field.
    TextField {
        text: String,
        placeholder: String,
        key: String,
        index: Option<PieceIndex>,
        focused: bool,
    },
    /// A row's button piece: opens `screen`, else sends `action`.
    Button {
        screen: Option<String>,
        action: Option<String>,
    },
    ReporterSettings {
        screen: String,
        text: String,
    },
    /// A component's pieces, in a capsule ending with its "x".
    Capsule,
    AddComponent(Vec<Component>),
    RemoveComponent(Component),
    /// A value slot with fixed choices.
    EnumLeaf {
        selected: Option<usize>,
        text: String,
        choices: Vec<Choice>,
    },
    /// A key shortcut drawn as keycaps.
    Keycap,
    /// A value slot the host fills from a picker: a click asks for `action`.
    Pick {
        action: String,
        tip: Option<String>,
    },
    /// An operator's picker button, after its argument `arg` (`pickArg`)
    /// or after it all (`pickOp`).
    PickButton {
        action: String,
        tip: Option<String>,
        arg: Option<usize>,
    },
    /// The first line of a multi-line text, with a "+N lines" badge; a
    /// click opens the whole text in the bigger editor.
    Summary {
        text: String,
    },
    Badge,
    /// Every line of a multi-line text, typed in place.
    BoxLeaf {
        text: String,
        monospace: bool,
        /// Being typed into: the live text paints over it.
        focused: bool,
    },
    /// The text boxes under a block's row.
    Boxes,
    /// A `BlockSurface`: a block's silhouette, or a preview's. `fill` names
    /// the theme color when it isn't its block's.
    Surface {
        surface: Surface,
        fill: Option<&'static str>,
    },
    /// A definition header's call-site preview: its surfaces light on
    /// their own, not with the header (`BranchHeaderPreview`).
    Preview,
    /// One branch piece of that preview, lit while hovered.
    PreviewPiece {
        lit: bool,
        hover: Tone,
    },
    /// One group of a definition header's pieces; a component's is boxed.
    DefinitionGroup {
        component: bool,
    },
    Icon {
        name: String,
        size: f64,
        tone: Tone,
    },
    /// A button's picture, a `data:` URI.
    Picture {
        source: String,
    },
    /// A reporter definition's preview shell: a pill, or a hexagon for a
    /// boolean, edged in the definition's color.
    Pill {
        boolean: bool,
        edge: Tone,
    },
    /// A QML Text: `top` is its top padding, and `centre` centres its line
    /// in a height set from outside.
    Text {
        text: String,
        size: f64,
        weight: u16,
        tone: Tone,
        top: f64,
        centre: bool,
        /// Elided on the right when the box is narrower than the text.
        elide: bool,
    },
}

/// A value chip's edge: plain, lit (hovered, or the ghost a drag carries),
/// or the slot a dragged value would drop into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edge {
    #[default]
    Plain,
    Lit,
    Target,
}

/// Which theme color text or an icon takes.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Tone {
    #[default]
    Text,
    Dim,
    Accent,
    /// A color given as text (a custom block's own).
    Color(String),
}

/// A laid-out item; `x`/`y` are relative to its parent, as in QML.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Paint order among siblings, as QML's z (a dragged block's is 50).
    pub z: f64,
    /// The value slot this node is the chip of, if any.
    pub slot: Option<Slot>,
    /// The value a slot's chip shows, which a value drag carries.
    pub held: Option<Box<Value>>,
    pub children: Vec<Node>,
}

/// Where a chip sits: a block field, or an argument of the chip around it
/// (`ValueChip.location`, named one step at a time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Field(String),
    Arg(usize),
}

impl Node {
    fn new(kind: Kind, w: f64, h: f64) -> Self {
        Self {
            kind,
            x: 0.0,
            y: 0.0,
            w,
            h,
            z: 0.0,
            slot: None,
            held: None,
            children: vec![],
        }
    }
    fn slot(mut self, slot: Slot) -> Self {
        self.slot = Some(slot);
        self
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
        // In paint order, so the last hit is the top one.
        let z = crate::marks::z;
        if self.children.windows(2).all(|p| z(&p[0]) <= z(&p[1])) {
            for c in &self.children {
                c.walk(x, y, f);
            }
            return;
        }
        let mut kids: Vec<&Node> = self.children.iter().collect();
        kids.sort_by(|a, b| z(a).total_cmp(&z(b)));
        for c in kids {
            c.walk(x, y, f);
        }
    }
}

/// Something layout can't draw yet, rather than drawing it wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Unsupported(pub String);

pub type Out<T> = Result<T, Unsupported>;

fn unsupported<T>(what: impl Into<String>) -> Out<T> {
    Err(Unsupported(what.into()))
}

/// JavaScript's `Math.round`, and `qRound` for the positive values layout sees.
pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The offset `anchors.centerIn` or a centre anchor gives a child: Qt rounds
/// both halves to whole pixels first, so centred items land on them.
pub fn centred(parent: f64, child: f64) -> f64 {
    js_round(parent / 2.0) - js_round(child / 2.0)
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
    /// The custom block definitions, as the canvas gets them.
    pub definitions: &'a [Value],
    /// The definition whose parameters the strand being laid out reads
    /// (`BlockCanvas.parameterOrigin`): its header's.
    pub origin: std::cell::RefCell<Option<String>>,
    /// How a drag in progress changes mouths and chips.
    pub look: Option<&'a crate::drag::Look>,
    /// The blocks and slots being laid out, outermost first.
    pub trail: std::cell::RefCell<Vec<Trail>>,
}

/// One step of where layout is: a block, or a slot in it.
#[derive(Debug, Clone, PartialEq)]
pub enum Trail {
    Block(String),
    Slot(Slot),
}

/// How a floating value's id shows where a block's would.
pub const FLOATING: &str = "@floating:";

/// A chip on the canvas: its block's id, the field, and argument steps.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChipAt {
    pub block: String,
    pub field: String,
    pub path: Vec<usize>,
}

/// What a variable dropdown offers when there are none.
pub const DEFAULT_VARIABLE: &str = "my variable";

/// How `Look::mouths` names a reporter with branches, where a block's id would be.
pub(crate) fn chip_key(block: &str, field: &str, path: &[usize]) -> String {
    format!("{block}/{field}/{path:?}")
}

impl Context<'_> {
    fn text(&self, text: &str, size: f64, weight: u16) -> Node {
        let (w, h) = self.measure.text(text, size, weight);
        Node::new(
            Kind::Text {
                text: text.into(),
                size,
                weight,
                tone: Tone::Text,
                top: 0.0,
                centre: false,
                elide: false,
            },
            w,
            h,
        )
    }

    /// A 27 px picker button with its icon (`ValueChip`'s pick buttons).
    fn pick_button(&self, p: &crate::rows::OpPick, arg: Option<usize>, icon: &str) -> Node {
        let mut glyph = self.icon(p.icon.as_deref().unwrap_or(icon), 14.0);
        glyph.x = centred(27.0, 14.0);
        glyph.y = centred(27.0, 14.0);
        Node::new(
            Kind::PickButton {
                action: p.action.clone(),
                tip: p.tip.clone(),
                arg,
            },
            27.0,
            27.0,
        )
        .with(vec![glyph])
    }

    fn icon(&self, name: &str, size: f64) -> Node {
        Node::new(
            Kind::Icon {
                name: name.into(),
                size,
                tone: Tone::Text,
            },
            size,
            size,
        )
    }

    /// One strand at `(x, y)`: its blocks stacked, each tab over the next.
    pub fn strand(&self, id: &str, x: f64, y: f64, blocks: &[Value]) -> Out<Node> {
        let header = blocks
            .first()
            .filter(|b| str_of(b, "type") == "BlockHeader")
            .map(|b| str_of(b, "block_id").to_string());
        let outer = self.origin.replace(header);
        let blocks = blocks
            .iter()
            .map(|b| self.block(b))
            .collect::<Out<Vec<_>>>();
        self.origin.replace(outer);
        let mut blocks = blocks?;
        // StrandView: the list takes its first block's connector.
        let place = blocks.first().and_then(|b| match &b.kind {
            Kind::Block { ty, .. } => Some(self.registry.connector(ty).to_string()),
            _ => None,
        });
        if let Some(place) = place {
            self.place(&mut blocks, &place);
        }
        let mut col = column(STACK_SPACING, blocks);
        col.kind = Kind::Strand { id: id.into() };
        Ok(col.at(x, y))
    }

    pub fn block(&self, ins: &Value) -> Out<Node> {
        self.block_at_width(ins, self.registry.row_width)
    }

    pub(crate) fn block_at_width(&self, ins: &Value, width: Option<f64>) -> Out<Node> {
        let id = ins.get("id").map(value_text).unwrap_or_default();
        self.trail.borrow_mut().push(Trail::Block(id));
        let node = self.block_in(ins, width);
        self.trail.borrow_mut().pop();
        let mut node = node?;
        if let Some(width) = width {
            node.fit_row(width, self.measure);
        }
        Ok(node)
    }

    /// `FloatingValue`: a boxed chip at `(x, y)`, its slots addressed from
    /// the floating value rather than a block.
    pub fn floating(&self, id: &str, value: &Value, x: f64, y: f64) -> Out<Node> {
        self.trail
            .borrow_mut()
            .push(Trail::Block(format!("{FLOATING}{id}")));
        let chip = self.slot_chip(
            Slot::Field(String::new()),
            value,
            &ChipOptions {
                boxed: true,
                ..Default::default()
            },
        );
        self.trail.borrow_mut().pop();
        let mut chip = chip?;
        if let Some(width) = self.registry.row_width {
            chip.fit_row(width, self.measure);
        }
        Ok(Node::new(Kind::Floating { id: id.into() }, chip.w, chip.h)
            .at(x, y)
            .with(vec![chip]))
    }

    /// Where layout is now, if inside a block's slot.
    pub fn here(&self) -> Option<ChipAt> {
        let trail = self.trail.borrow();
        let at = trail.iter().rposition(|t| matches!(t, Trail::Block(_)))?;
        let Trail::Block(block) = &trail[at] else {
            unreachable!()
        };
        let mut steps = trail[at + 1..].iter();
        let Some(Trail::Slot(Slot::Field(field))) = steps.next() else {
            return None;
        };
        let path = steps
            .map(|t| match t {
                Trail::Slot(Slot::Arg(i)) => Some(*i),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(ChipAt {
            block: block.clone(),
            field: field.clone(),
            path,
        })
    }

    /// The chip for one slot, tagged with it.
    fn slot_chip(&self, slot: Slot, value: &Value, opts: &ChipOptions) -> Out<Node> {
        self.trail.borrow_mut().push(Trail::Slot(slot.clone()));
        let chip = self.chip(value, opts);
        self.trail.borrow_mut().pop();
        let mut chip = chip?.slot(slot);
        chip.held = Some(Box::new(value.clone()));
        Ok(chip)
    }

    fn block_in(&self, ins: &Value, width: Option<f64>) -> Out<Node> {
        let ty = str_of(ins, "type");
        let reg = self.registry;
        let custom = matches!(ty, "CallBlock" | "BranchCallBlock" | "BlockHeader");
        let def = if custom {
            self.definition(str_of(ins, "block_id"))
        } else {
            None
        };
        let call_row = if matches!(ty, "CallBlock" | "BranchCallBlock") {
            def.and_then(custom_call_row)
        } else {
            None
        };
        let resolved = reg.resolve(ty, ins);
        let row_spec = call_row
            .as_ref()
            .or(resolved.as_ref())
            .or_else(|| reg.row(ty));
        let header = reg.is_header(ty);
        let cap = self.is_cap(ins);
        let wrap = reg.is_wrap(ty);
        let groups = row_spec
            .map(|r| self.head_groups(ins, r))
            .unwrap_or_default();
        let icon_name = def
            .and_then(|d| d.get("icon"))
            .and_then(Value::as_str)
            .filter(|i| !i.is_empty());
        let icon = self.icon(icon_name.unwrap_or_else(|| reg.icon_for(ty)), 16.0);
        // InstructionBlock: a custom block's own color, else the accent on headers.
        let custom_color = def
            .and_then(|d| d.get("color"))
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty());
        let tone = match (custom, custom_color) {
            (true, Some(c)) => Tone::Color(c.into()),
            (true, None) => Tone::Accent,
            _ if ty == "RunBranch" || (header && !wrap) => Tone::Accent,
            _ => Tone::Text,
        };
        let icon = (toned(icon, tone.clone()), Anchor::Centre);
        let id = ins.get("id").map(value_text).unwrap_or_default();
        // InstructionBlock.hoverColor: a custom block's own color.
        let hover = match def.map(|d| str_of(d, "color")) {
            Some(c) if !c.is_empty() => Tone::Color(c.into()),
            _ => Tone::Accent,
        };
        let blk = &BlockInfo {
            ins,
            header,
            part: reg.connector(ty) == "part",
        };

        if !wrap {
            // Text boxes get lines of their own under the row.
            let is_box = |i: &Item| matches!(i, Item::Piece(Piece::Value { r#box: true, .. }));
            let branch_header = if ty == "BlockHeader" {
                def.map(|d| self.branch_header(d))
            } else {
                None
            }
            .flatten();
            let boxed: Vec<&Piece> = if header || branch_header.is_some() {
                vec![]
            } else {
                groups
                    .iter()
                    .flat_map(Item::pieces)
                    .filter(|p| matches!(p, Piece::Value { r#box: true, .. }))
                    .collect()
            };
            let mut items = vec![icon];
            if row_spec.is_none() && matches!(ty, "CallBlock" | "BlockHeader" | "RunBranch") {
                items.push((self.custom_head(ins, ty, def)?, Anchor::Centre));
            }
            for g in groups.iter().filter(|g| header || !is_box(g)) {
                items.push((self.item(blk, g, false)?, Anchor::Centre));
            }
            let fields = row(if ty == "RunBranch" { 6.0 } else { 7.0 }, items);
            let min: f64 = if ty == "RunBranch" {
                150.0
            } else if header {
                108.0
            } else {
                132.0
            };
            let mut w = min.max(fields.w + if header { 24.0 } else { 28.0 });
            let mut h = if cap {
                ROW_HEIGHT - TAB_DEPTH
            } else {
                ROW_HEIGHT
            };
            let (mut fx, mut fy) = (14.0, js_round((ROW_HEIGHT - fields.h - 8.0) / 2.0));
            let mut children = vec![];
            if let Some(pv) = &branch_header {
                let (preview, outer_w, outer_h, pad_x, pad_y) =
                    self.branch_preview(pv, fields.w, &tone)?;
                w = w.max(outer_w + 28.0);
                h = PV_TOP + outer_h + 8.0 + TAB_DEPTH;
                fx = 32.0 + pad_x;
                fy += PV_TOP + pad_y;
                children.push(preview);
            }
            children.push(fields.at(fx, fy));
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
                        if let Kind::Text { tone, top, .. } = &mut caption.kind {
                            *tone = Tone::Dim;
                            *top = 6.0;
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
            children.insert(
                0,
                Node::new(
                    Kind::Surface {
                        surface: surface.clone(),
                        fill: None,
                    },
                    w,
                    h,
                ),
            );
            return Ok(Node::new(
                Kind::Block {
                    id,
                    ty: ty.into(),
                    surface,
                    lit: false,
                    hover,
                    marks: Default::default(),
                },
                w,
                h,
            )
            .with(children));
        }

        // A wrap block: its head row, then one mouth per body.
        let mut head = vec![icon];
        if row_spec.is_none() && ty != "BranchCallBlock" {
            head.push((self.control_head(ins, ty)?, Anchor::Centre));
        }
        for g in &groups {
            head.push((self.item(blk, g, false)?, Anchor::Centre));
        }
        if ty == "BranchCallBlock" && row_spec.is_none() {
            for p in self.call_head_pieces(ins, def)? {
                head.push((p, Anchor::Top));
            }
        }
        let mut head = row(7.0, head);
        let mut head_height = HEAD_HEIGHT;
        let mut minimum = 218.;
        let mut padding = 42.;
        if let Some(width) = width.filter(|w| *w >= 132. && flow::control(ty)) {
            if let Some((fitted, height)) = flow::fit_control(&head, width, self.measure) {
                head = fitted;
                head_height = height;
            }
            minimum = width.min(218.);
            padding = (width - head.w).clamp(28., 42.);
        }
        let bodies = self.bodies(ins);
        let slots = bodies.len();
        let mut mouths = Vec::with_capacity(slots);
        for (k, body) in bodies.iter().enumerate() {
            let (mut content, height, cap_end) = self.mouth(body)?;
            // BlockMouth: a branch call's mouths take any block.
            if ty != "BranchCallBlock" {
                self.place(&mut content.children, reg.mouth_connector(ty, k));
            }
            mouths.push((content, height, cap_end));
        }
        let look = |k: usize| {
            self.look
                .and_then(|l| l.mouths.get(&(id.clone(), k)))
                .copied()
                .unwrap_or_default()
        };
        // A mouth is as wide as its blocks, less the dragged ones, and
        // wide enough for a preview snapping into it.
        let body_width = mouths
            .iter()
            .enumerate()
            .fold(0.0_f64, |m, (k, (c, _, _))| {
                let l = look(k);
                let rows = c.children.iter().take(l.keep.unwrap_or(usize::MAX));
                rows.fold(m.max(l.min_width), |m, r| m.max(r.w))
            });
        let mut w = minimum.max(head.w + padding).max(SPINE + body_width + 24.0);
        if let Some(shown) = self.look.and_then(|l| l.widths.get(&id)) {
            w = *shown;
        }
        let eff: Vec<f64> = (0..slots)
            .map(|k| EMPTY_MOUTH.max(mouths[k].1 + look(k).delta))
            .collect();
        // Empty mouths still take room when a branch call has none.
        let mouth_total = if slots == 0 {
            0.0
        } else {
            eff.iter().sum::<f64>()
        };
        let h = head_height
            + mouth_total
            + slots.saturating_sub(1) as f64 * MID_HEIGHT
            + FOOT_HEIGHT
            + if cap { 0.0 } else { TAB_DEPTH };
        let hy = js_round((head_height - head.h) / 2.0);
        let mut children = vec![head.at(14.0, hy)];
        let mut top = head_height;
        let flat: Vec<bool> = mouths.iter().map(|m| m.2).collect();
        for (k, (content, height, _)) in mouths.into_iter().enumerate() {
            let mut kids = vec![content.at(SPINE, 0.0)];
            if k + 1 < slots {
                let sep = if ty == "BranchCallBlock" {
                    def.map(|d| branch_separator(d, k)).unwrap_or_default()
                } else {
                    reg.separator(ty, k)
                };
                if !sep.is_empty() {
                    let t = self.text(&sep, BLOCK_TEXT, NORMAL);
                    let ty = eff[k] + js_round((MID_HEIGHT - t.h) / 2.0);
                    kids.push(t.at(SPINE + 8.0, ty));
                }
            }
            children.push(Node::new(Kind::Mouth, w, height).at(0.0, top).with(kids));
            top += eff[k] + MID_HEIGHT;
        }
        let mut surface = surface("wrap", w, h, eff, flat, !cap, self.parts(ty, slots));
        surface.head_height = head_height;
        children.insert(
            0,
            Node::new(
                Kind::Surface {
                    surface: surface.clone(),
                    fill: None,
                },
                w,
                h,
            ),
        );
        Ok(Node::new(
            Kind::Block {
                id,
                ty: ty.into(),
                surface,
                lit: false,
                hover,
                marks: Default::default(),
            },
            w,
            h,
        )
        .with(children))
    }

    /// A wrap block's bodies, one per mouth (`BlockRegistry.body`).
    pub fn bodies<'v>(&self, ins: &'v Value) -> Vec<&'v [Value]> {
        self.registry.bodies(ins)
    }

    /// The blocks in one mouth: their column, the mouth's height, and
    /// whether the last one ends the stack.
    fn mouth(&self, body: &[Value]) -> Out<(Node, f64, bool)> {
        let blocks = body
            .iter()
            .map(|b| self.block(b))
            .collect::<Out<Vec<_>>>()?;
        let content = column(STACK_SPACING, blocks);
        let cap_end = body.last().is_some_and(|b| self.is_cap(b));
        let trim = if cap_end || body.is_empty() {
            0.0
        } else {
            TAB_DEPTH
        };
        let height = EMPTY_MOUTH.max(content.h - trim);
        Ok((content, height, cap_end))
    }

    /// `BlockRegistry.isCap`: a cap row, or a call to an "Ending" custom block.
    pub fn is_cap(&self, ins: &Value) -> bool {
        let ty = str_of(ins, "type");
        // A shape that follows a field (`$conditional` in Blockwork's catalog).
        if let Some(shape) = self.registry.resolve(ty, ins).and_then(|r| r.shape) {
            return shape == crate::rows::Shape::Cap;
        }
        if self.registry.is_cap(ty) {
            return true;
        }
        matches!(ty, "CallBlock" | "BranchCallBlock")
            && self
                .definition(str_of(ins, "block_id"))
                .is_some_and(|d| str_of(d, "shape") == "Ending")
    }

    pub fn definition(&self, id: &str) -> Option<&Value> {
        self.definitions.iter().find(|d| str_of(d, "id") == id)
    }

    /// A custom block's own words: a call's labels and slots, a
    /// definition's pieces and parameters, or a branch slot's name.
    fn custom_head(&self, ins: &Value, ty: &str, def: Option<&Value>) -> Out<Node> {
        let mut items = vec![];
        match ty {
            "CallBlock" => {
                for p in self.call_head_pieces(ins, def)? {
                    items.push((p, Anchor::Top));
                }
            }
            "BlockHeader" => {
                for (component, pieces) in header_groups(def) {
                    let mut kids = vec![];
                    for p in pieces {
                        let inner = if str_of(p, "kind") == "Label" {
                            self.text(str_of(p, "text"), BLOCK_TEXT, DEMI_BOLD)
                        } else {
                            let param =
                                serde_json::json!({ "kind": "Param", "name": str_of(p, "name") });
                            let opts = ChipOptions {
                                boxed: true,
                                force_boolean: str_of(p, "value_type") == "Bool",
                                ..Default::default()
                            };
                            // The value its palette drag carries.
                            let mut chip = self.chip(&param, &opts)?;
                            chip.held = Some(Box::new(param));
                            chip
                        };
                        kids.push((centred_in(inner, None, 30.0), Anchor::Centre));
                    }
                    let mut inner = row(7.0, kids);
                    let (w, h) = (
                        inner.w + if component { 16.0 } else { 0.0 },
                        if component { 40.0 } else { 30.0 },
                    );
                    inner.x = centred(w, inner.w);
                    inner.y = centred(h, inner.h);
                    items.push((
                        Node::new(Kind::DefinitionGroup { component }, w, h).with(vec![inner]),
                        Anchor::Centre,
                    ));
                }
            }
            _ => items.push((
                self.text(str_of(ins, "name"), BLOCK_TEXT, DEMI_BOLD),
                Anchor::Centre,
            )),
        }
        Ok(row(7.0, items))
    }

    /// `callHeadPieces`: a call's labels before its first branch, and a slot
    /// per input, each 30 high with its text or chip centred.
    fn call_head_pieces(&self, ins: &Value, def: Option<&Value>) -> Out<Vec<Node>> {
        let Some(def) = def else {
            return Ok(vec![centred_in(
                self.text("(deleted block)", BLOCK_TEXT, DEMI_BOLD),
                None,
                30.0,
            )]);
        };
        let pieces = def_pieces(def);
        let first = pieces.iter().position(|p| str_of(p, "kind") == "Branch");
        let args = ins
            .get("args")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut out = vec![];
        let mut arg = 0;
        for (i, p) in pieces.iter().enumerate() {
            match str_of(p, "kind") {
                "Input" => {
                    let bool = str_of(p, "value_type") == "Bool";
                    let value = args
                        .get(arg)
                        .filter(|v| truthy(v))
                        .cloned()
                        .unwrap_or_else(|| default_slot(bool));
                    let chip = self.slot_chip(
                        Slot::Field(format!("CallArg:{arg}")),
                        &value,
                        &ChipOptions {
                            boxed: bool,
                            ..Default::default()
                        },
                    )?;
                    arg += 1;
                    out.push(centred_in(chip, None, 30.0));
                }
                "Label" if first.is_none_or(|f| i < f) => {
                    out.push(centred_in(
                        self.text(str_of(p, "text"), BLOCK_TEXT, DEMI_BOLD),
                        None,
                        30.0,
                    ));
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// The call-site preview a definition with branches carries.
    fn branch_header(&self, def: &Value) -> Option<BranchHeader> {
        let pieces = def_pieces(def);
        let branches: Vec<(String, String)> = pieces
            .iter()
            .filter(|p| str_of(p, "kind") == "Branch")
            .enumerate()
            .map(|(i, p)| (str_of(p, "name").to_string(), branch_separator(def, i)))
            .collect();
        if branches.is_empty() {
            return None;
        }
        let shape = def
            .get("shape")
            .and_then(Value::as_str)
            .unwrap_or("Normal")
            .to_string();
        Some(BranchHeader { branches, shape })
    }

    /// `BranchHeaderPreview`: the preview node, its outer size and padding.
    fn branch_preview(
        &self,
        pv: &BranchHeader,
        fields_w: f64,
        tone: &Tone,
    ) -> Out<(Node, f64, f64, f64, f64)> {
        let reporter = pv.shape == "ReturnsValue" || pv.shape == "ReturnsBool";
        let boolean = pv.shape == "ReturnsBool";
        let no_tab = reporter || pv.shape == "Ending";
        let n = pv.branches.len() as f64;
        let height = PV_HEAD
            + n * PV_MOUTH
            + (n - 1.0).max(0.0) * MID_HEIGHT
            + FOOT_HEIGHT
            + if no_tab { 0.0 } else { TAB_DEPTH };
        let pad_y = if reporter { 12.0 } else { 0.0 };
        let outer_h = height + 2.0 * pad_y;
        let pad_x = if reporter {
            if boolean { outer_h / 2.0 } else { 22.0 }
        } else {
            0.0
        };
        let mut pieces = vec![];
        let mut piece_max = 0.0_f64;
        for (i, (name, _)) in pv.branches.iter().enumerate() {
            let icon = (
                toned(self.icon("git-branch", 16.0), tone.clone()),
                Anchor::Centre,
            );
            let label = (self.text(name, BLOCK_TEXT, DEMI_BOLD), Anchor::Centre);
            let r = row(6.0, vec![icon, label]);
            let pw = 150.0_f64.max(r.w + 28.0);
            piece_max = piece_max.max(pw);
            let ry = js_round((PV_MOUTH - r.h) / 2.0);
            let surface = surface(
                "stack",
                pw,
                PV_MOUTH + TAB_DEPTH,
                vec![],
                vec![],
                true,
                (false, vec![]),
            );
            let y = PV_HEAD + i as f64 * (PV_MOUTH + MID_HEIGHT);
            pieces.push(
                Node::new(
                    Kind::PreviewPiece {
                        lit: false,
                        hover: tone.clone(),
                    },
                    pw,
                    PV_MOUTH + TAB_DEPTH,
                )
                .at(SPINE, y)
                .with(vec![
                    Node::new(
                        Kind::Surface {
                            surface,
                            fill: Some("panelRaised"),
                        },
                        pw,
                        PV_MOUTH + TAB_DEPTH,
                    ),
                    r.at(14.0, ry),
                ]),
            );
        }
        let width = 218.0_f64.max(fields_w + 42.0).max(SPINE + piece_max + 24.0);
        let outer_w = width + 2.0 * pad_x;
        let mut shell = surface(
            "wrap",
            width,
            height,
            vec![PV_MOUTH; pv.branches.len()],
            vec![],
            !no_tab,
            (false, vec![]),
        );
        shell.head_notch = !reporter;
        shell.head_height = PV_HEAD;
        let mut inner = vec![Node::new(
            Kind::Surface {
                surface: shell,
                fill: None,
            },
            width,
            height,
        )];
        for (i, (_, sep)) in pv.branches.iter().enumerate() {
            if i + 1 < pv.branches.len() && !sep.is_empty() {
                let t = self.text(sep, BLOCK_TEXT, NORMAL);
                let y = PV_HEAD
                    + i as f64 * (PV_MOUTH + MID_HEIGHT)
                    + PV_MOUTH
                    + js_round((MID_HEIGHT - t.h) / 2.0);
                inner.push(t.at(SPINE + 8.0, y));
            }
        }
        inner.extend(pieces);
        let outer = if reporter {
            Kind::Pill {
                boolean,
                edge: tone.clone(),
            }
        } else {
            Kind::Group
        };
        let node = Node::new(outer, outer_w, outer_h)
            .at(14.0, PV_TOP)
            .with(vec![
                Node::new(Kind::Preview, width, height)
                    .at(pad_x, pad_y)
                    .with(inner),
            ]);
        Ok((node, outer_w, outer_h, pad_x, pad_y))
    }

    /// Marks the blocks whose connector isn't `place`, the one their list takes.
    fn place(&self, blocks: &mut [Node], place: &str) {
        for b in blocks {
            if let Kind::Block { ty, marks, .. } = &mut b.kind {
                marks.misplaced = self.registry.connector(ty) != place;
            }
        }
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
                self.slot_chip(
                    Slot::Field("Condition".into()),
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
                let slot = Slot::Field("RepeatCount".into());
                let chip = self.slot_chip(slot, &count, &ChipOptions::default())?;
                items.push((chip, Anchor::Top));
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
        let present = |c: &Component| match c.index {
            Some(i) => component_enabled(ins.get("args").and_then(|a| a.get(i))),
            None => ins.get(&c.key).is_some_and(|v| !v.is_null()),
        };
        let mut extra = vec![];
        for c in spec.components.iter().filter(|c| present(c)) {
            let mut pieces: Vec<Item> = c.pieces.iter().map(Item::Piece).collect();
            pieces.push(Item::Remove(c));
            extra.push(Item::Capsule(pieces));
        }
        let missing: Vec<_> = spec
            .components
            .iter()
            .filter(|c| {
                !present(c)
                    && !c
                        .conflicts
                        .iter()
                        .any(|k| ins.get(k).is_some_and(|v| !v.is_null()))
            })
            .collect();
        if !missing.is_empty() {
            extra.push(Item::Add(missing));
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
            Item::Add(components) => {
                let icon = toned(self.icon("plus", 13.0), Tone::Dim);
                let c = centred(22.0, 13.0);
                Node::new(
                    Kind::AddComponent(components.iter().map(|c| (*c).clone()).collect()),
                    22.0,
                    22.0,
                )
                .with(vec![icon.at(c, c)])
            }
            Item::Remove(component) => {
                let icon = toned(self.icon("x", 12.0), Tone::Dim);
                Node::new(Kind::RemoveComponent((*component).clone()), 24.0, 22.0).with(vec![
                    icon.at(centred(24.0, 12.0) + 3.0, centred(22.0, 12.0)),
                ])
            }
        })
    }

    fn suggestions(&self, owner: &Value, field: Input<'_>) -> Vec<Choice> {
        self.registry
            .suggestions
            .as_ref()
            .map_or_else(Vec::new, |f| (f.0)(owner, field))
    }

    // Closed key lists use the same face as a captured shortcut.
    fn key_menu(&self, name: &str) -> bool {
        self.registry.key_menus.iter().any(|n| n == name)
    }

    fn combo(&self, kind: Kind, w: f64, h: f64) -> Node {
        if let Kind::Combo {
            keycap: true, text, ..
        } = &kind
        {
            let mut name = String::new();
            for word in text.split_whitespace() {
                let mut chars = word.chars();
                if let Some(c) = chars.next() {
                    name.extend(c.to_uppercase());
                    name.extend(chars);
                }
            }
            let cap = match name.as_str() {
                "UpArrow" => self.icon("arrow-up", 14.),
                "DownArrow" => self.icon("arrow-down", 14.),
                "LeftArrow" => self.icon("arrow-left", 14.),
                "RightArrow" => self.icon("arrow-right", 14.),
                _ => self.text(&key_label(&name), BLOCK_TEXT, NORMAL),
            };
            // A key menu accepts both a list choice and a recorded key.
            // Keep the key face and the disclosure arrow in one hit target.
            let arrow = toned(self.icon("chevron-down", 12.), Tone::Dim);
            let (w, h) = (38.0_f64.max(cap.w + 28.), 30.);
            let (x, y) = (centred(w - 12., cap.w), centred(h, cap.h));
            return Node::new(kind, w, h)
                .with(vec![cap.at(x, y), arrow.at(w - 17., centred(h, 12.))]);
        }
        Node::new(kind, w, h)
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
                Ok(tall(self.text(text, size, weight), 30.0))
            }
            Piece::Value {
                field,
                key,
                index,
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
                let slot = ins.get(key);
                let slot = match index {
                    Some(i) => slot.and_then(|a| i.get(a)),
                    None => slot,
                };
                let value = slot.filter(|v| truthy(v)).cloned().unwrap_or(fallback);
                let pick_on_click = expression
                    .as_ref()
                    .is_none_or(|e| !ins.get(e).is_some_and(truthy));
                let (active_pick, pick_spec) = match (pick, pick_action) {
                    (Some(p), _) => (
                        Some(p.icon.clone()),
                        Some((p.action.clone().unwrap_or_default(), p.tip.clone())),
                    ),
                    (None, Some(a)) if !a.is_empty() && pick_on_click => {
                        (Some(Some("chevron-down".into())), Some((a.clone(), None)))
                    }
                    _ => (None, None),
                };
                let opts = ChipOptions {
                    boxed: *bool,
                    force_boolean: *bool && str_of(&value, "kind") == "Bool",
                    flat_leaf: unit.is_some(),
                    suggestions: if options.is_none()
                        && matches!(str_of(&value, "kind"), "Text" | "Number")
                    {
                        self.suggestions(ins, Input::Slot(field))
                    } else {
                        vec![]
                    },
                    leaf_options: options.as_ref().map(|o| self.choices(o)).transpose()?,
                    leaf_placeholder: placeholder.clone().unwrap_or_else(|| "choose".into()),
                    text_hint: placeholder.clone(),
                    multiline: *r#box && in_box,
                    monospace: *monospace,
                    key_mode: *key_capture,
                    active_pick,
                    pick: pick_spec,
                    preview: false,
                };
                let chip = self.slot_chip(Slot::Field(field.clone()), &value, &opts)?;
                let Some(unit) = unit else { return Ok(chip) };
                let mut label = self.text(unit, BLOCK_TEXT, NORMAL);
                if let Kind::Text { tone, .. } = &mut label.kind {
                    *tone = Tone::Dim;
                }
                let h = 27.0_f64.max(chip.h + 4.0);
                let w = label.w + chip.w + 21.0;
                let (lw, lh, cy) = (label.w, label.h, centred(h, chip.h));
                Ok(Node::new(Kind::Field, w, h)
                    .with(vec![label.at(7.0, centred(h, lh)), chip.at(lw + 14.0, cy)]))
            }
            Piece::Dropdown {
                key,
                index,
                options,
                placeholder,
            } => {
                let current = indexed_piece_value(ins, key, index.as_ref());
                let choices = self.choices(options)?;
                let selected = choices.iter().position(|c| c.value == current);
                let text = match selected {
                    Some(i) => choices[i].label.clone(),
                    None if !current.is_empty() => current,
                    None => placeholder.clone().unwrap_or_else(|| "choose".into()),
                };
                let adv = self.measure.advance(&text, BLOCK_TEXT, NORMAL);
                Ok(self.combo(
                    Kind::Combo {
                        selected,
                        keycap: self.key_menu(str_of(ins, "type")),
                        text,
                        key: Some(key.clone()),
                        index: index.clone(),
                        choices,
                    },
                    190.0_f64.min(56.0_f64.max(adv + 36.0)),
                    28.0,
                ))
            }
            Piece::Text {
                key,
                index,
                placeholder,
                min_width,
                max_width,
            } => {
                let editing = self
                    .look
                    .and_then(|look| look.instruction_editing.as_ref())
                    .filter(|edit| {
                        edit.block == ins["id"] && edit.key == *key && edit.index == *index
                    });
                let text = editing.map_or_else(
                    || indexed_piece_value(ins, key, index.as_ref()),
                    |edit| edit.text.clone(),
                );
                let cw = self.measure.input(&text, BLOCK_TEXT, NORMAL);
                let w = max_width
                    .unwrap_or(200.0)
                    .min(min_width.unwrap_or(64.0).max(cw + 20.0));
                let placeholder = placeholder.clone().unwrap_or_default();
                let choices = self.suggestions(ins, Input::Text(key));
                let selected = choices.iter().position(|c| c.value == text);
                let input = Node::new(
                    Kind::TextField {
                        text,
                        placeholder,
                        key: key.clone(),
                        index: index.clone(),
                        focused: editing.is_some(),
                    },
                    w,
                    28.0,
                );
                if choices.is_empty() {
                    return Ok(input);
                }
                let menu = Node::new(
                    Kind::Combo {
                        selected,
                        keycap: false,
                        text: String::new(),
                        key: Some(key.clone()),
                        index: index.clone(),
                        choices,
                    },
                    30.,
                    28.,
                );
                Ok(row(
                    2.,
                    vec![(input, Anchor::Centre), (menu, Anchor::Centre)],
                ))
            }
            Piece::Button {
                text,
                icon,
                image,
                screen,
                action,
            } => {
                let picture = image
                    .as_ref()
                    .map(|k| piece_value(ins, k))
                    .filter(|source| !source.is_empty());
                let h = if picture.is_some() { 34.0 } else { 28.0 };
                let mut items = vec![];
                if let Some(source) = picture {
                    let w = (26.0 * crate::picture::aspect(&source)).clamp(14.0, 110.0);
                    items.push((Node::new(Kind::Picture { source }, w, 26.0), Anchor::Centre));
                } else if let Some(icon) = icon {
                    items.push((self.icon(icon, 14.0), Anchor::Centre));
                }
                let label = text.clone().unwrap_or_default();
                if !label.is_empty() {
                    items.push((self.text(&label, BLOCK_TEXT, NORMAL), Anchor::Centre));
                }
                let mut inner = row(6.0, items);
                let w = inner.w + 14.0;
                inner.x = centred(w, inner.w);
                inner.y = centred(h, inner.h);
                Ok(Node::new(
                    Kind::Button {
                        screen: screen.clone(),
                        action: action.clone(),
                    },
                    w,
                    h,
                )
                .with(vec![inner]))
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
        // An operator nobody registered shows its arguments and no words, as QML's does.
        let unknown = crate::rows::Operator {
            prefix: String::new(),
            infix: vec![],
            suffix: String::new(),
            result: crate::rows::Kind::Any,
            enum_arg: None,
            pick_arg: None,
            pick_op: None,
        };
        let op = (kind == "Op").then(|| {
            let name = str_of(value, "op");
            let tagged = reg.tagged_operators.get(name).and_then(|variants| {
                let tag = &value["args"][0];
                if str_of(tag, "kind") != "Text" {
                    return None;
                }
                variants.get(tag["value"].as_str()?)
            });
            match tagged {
                Some(layout) => (layout, 1),
                None => (reg.operator(name).unwrap_or(&unknown), 0),
            }
        });
        let call_def = (kind == "Call")
            .then(|| self.definition(str_of(value, "block_id")))
            .flatten();
        let boolean = opts.force_boolean
            || kind == "Bool"
            || op.is_some_and(|(layout, _)| layout.result == crate::rows::Kind::Bool)
            || call_def.is_some_and(|d| str_of(d, "shape") == "ReturnsBool");
        let is_ref = matches!(kind, "Op" | "Var" | "Param" | "Call");
        let call_color = call_def
            .and_then(|d| d.get("color"))
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .map(String::from);
        let show_box = opts.boxed || is_ref || boolean;
        let word = |t: &str, weight| (self.text(t, BLOCK_TEXT, weight), Anchor::Centre);
        let here = self.here();
        let looked = |f: fn(&crate::drag::Look) -> &Option<ChipAt>| {
            here.is_some() && self.look.is_some_and(|l| f(l) == &here)
        };
        let edge = if looked(|l| &l.target) {
            Edge::Target
        } else if looked(|l| &l.lit) || opts.preview {
            Edge::Lit
        } else {
            Edge::Plain
        };
        let reference = match (&call_color, kind) {
            (Some(c), _) => Tone::Color(c.clone()),
            (None, "Param") => self
                .origin
                .borrow()
                .as_deref()
                .and_then(|o| self.definition(o))
                .and_then(|d| d.get("color"))
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map_or(Tone::Accent, |c| Tone::Color(c.into())),
            _ => Tone::Accent,
        };
        if looked(|l| &l.vacated) {
            // What the slot shows while its value is away: the value it
            // displaced, Number 0 in a nested slot, or an empty box.
            let restored = value
                .get("saved")
                .filter(|v| truthy(v))
                .cloned()
                .or_else(|| {
                    (!here.as_ref().unwrap().path.is_empty())
                        .then(|| serde_json::json!({"kind": "Number", "value": 0}))
                });
            let blank = Kind::Chip {
                wrapped: false,
                boolean: false,
                boxed: restored.is_none(),
                flat: opts.flat_leaf,
                call: (kind == "Call").then(|| call_color.clone()),
                branches: false,
                draggable: false,
                edge,
                reference,
            };
            let Some(v) = restored else {
                return Ok(Node::new(blank, if boolean { 48.0 } else { 36.0 }, 27.0));
            };
            // Laid out one step deeper, so it isn't taken for the vacated chip.
            self.trail
                .borrow_mut()
                .push(Trail::Slot(Slot::Arg(usize::MAX)));
            let inner = self.chip(
                &v,
                &ChipOptions {
                    boxed: false,
                    flat_leaf: opts.flat_leaf,
                    leaf_options: opts.leaf_options.clone(),
                    leaf_placeholder: opts.leaf_placeholder.clone(),
                    key_mode: opts.key_mode,
                    active_pick: opts.active_pick.clone(),
                    pick: opts.pick.clone(),
                    ..Default::default()
                },
            );
            self.trail.borrow_mut().pop();
            let inner = inner?;
            let (w, h) = (inner.w, inner.h);
            // The real canvas draws nothing for a restored empty boolean
            // while the ghost is back over its own slot.
            if str_of(&v, "kind") == "Bool" && edge == Edge::Target {
                return Ok(Node::new(blank, w, h));
            }
            return Ok(Node::new(blank, w, h).with(vec![inner]));
        }

        let mut items = vec![];
        match kind {
            "" if value.is_null() => {}
            "Number" | "Text" => {
                items.push((self.leaf(value, opts)?, Anchor::Centre));
                if !opts.suggestions.is_empty() {
                    let current = value_text(&value["value"]);
                    items.push((
                        Node::new(
                            Kind::Combo {
                                selected: opts.suggestions.iter().position(|c| c.value == current),
                                keycap: false,
                                text: String::new(),
                                key: None,
                                index: None,
                                choices: opts.suggestions.clone(),
                            },
                            30.,
                            27.,
                        ),
                        Anchor::Centre,
                    ));
                }
            }
            "Var" | "Param" => {
                let mut name = self.text(str_of(value, "name"), BLOCK_TEXT, DEMI_BOLD);
                // ValueChip.referenceColor: a parameter takes its definition's color.
                let origin = self.origin.borrow();
                let color = (kind == "Param")
                    .then(|| origin.as_deref().and_then(|o| self.definition(o)))
                    .flatten()
                    .and_then(|d| d.get("color"))
                    .and_then(Value::as_str)
                    .filter(|c| !c.is_empty());
                if let Kind::Text { tone, .. } = &mut name.kind {
                    *tone = color.map_or(Tone::Accent, |c| Tone::Color(c.into()));
                }
                items.push((name, Anchor::Centre));
            }
            "Bool" if !reg.conditions.entries().is_empty() => {
                items.push((
                    toned(self.icon("chevron-down", 14.), Tone::Dim),
                    Anchor::Centre,
                ));
            }
            "Bool" => {}
            "Structured" => {
                let text = match value.get("value") {
                    Some(Value::Array(a)) => format!("List ({})", a.len()),
                    Some(Value::Object(o)) => format!("Record ({})", o.len()),
                    _ => "Record (0)".into(),
                };
                let w = self.measure.text(&text, BLOCK_TEXT, NORMAL).0 + 16.0;
                items.push((
                    Node::new(Kind::Structured { text }, w, 27.0),
                    Anchor::Centre,
                ));
            }
            "Call" => match call_def {
                Some(def) => {
                    let icon = def
                        .get("icon")
                        .and_then(Value::as_str)
                        .filter(|i| !i.is_empty())
                        .unwrap_or("blocks");
                    let tone = call_color.clone().map_or(Tone::Accent, Tone::Color);
                    items.push((toned(self.icon(icon, 14.0), tone), Anchor::Centre));
                    for piece in self.call_pieces(value, def)? {
                        items.push((piece, Anchor::Centre));
                    }
                }
                None => items.push(word("custom block", DEMI_BOLD)),
            },
            "Op" => {
                let (op, offset) = op.expect("checked above");
                if !op.prefix.is_empty() {
                    items.push(word(&op.prefix, DEMI_BOLD));
                }
                let args = value
                    .get("args")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                // The selector is not editable. Slots and events still use wire indices.
                for (position, arg) in args.iter().skip(offset).enumerate() {
                    let i = position + offset;
                    let ui = self
                        .registry
                        .arguments
                        .as_ref()
                        .map(|format| (format.0)(value, i))
                        .unwrap_or_default();
                    if ui.hidden {
                        continue;
                    }
                    let mut parts = vec![];
                    if position > 0 {
                        let infix = ui.infix.as_deref().unwrap_or_else(|| op.infix_at(position));
                        if !infix.is_empty() {
                            parts.push(word(infix, NORMAL));
                        }
                    }
                    let en = op
                        .enum_arg
                        .as_ref()
                        .filter(|e| e.index == position && str_of(arg, "kind") == "Text");
                    if let Some(en) = en {
                        let choices = match (ui.options, &en.source) {
                            (Some(options), _) => options,
                            (_, Some(source)) => self.choices(&Options::Named(source.clone()))?,
                            _ => en.options.clone(),
                        };
                        let v = arg
                            .get("value")
                            .filter(|v| truthy(v))
                            .map(value_text)
                            .unwrap_or_default();
                        let selected = choices.iter().position(|c| c.value == v);
                        let text = match selected {
                            Some(i) => choices[i].label.clone(),
                            None if !v.is_empty() => v,
                            None => "choose".into(),
                        };
                        let adv = self.measure.advance(&text, BLOCK_TEXT, NORMAL);
                        parts.push((
                            self.combo(
                                Kind::Combo {
                                    selected,
                                    keycap: self.key_menu(str_of(value, "op")),
                                    text,
                                    key: None,
                                    index: None,
                                    choices,
                                },
                                170.0_f64.min(56.0_f64.max(adv + 34.0)),
                                27.0,
                            )
                            .slot(Slot::Arg(i)),
                            Anchor::Centre,
                        ));
                    } else {
                        let nested = ChipOptions {
                            text_hint: ui.placeholder,
                            suggestions: if matches!(str_of(arg, "kind"), "Text" | "Number") {
                                self.suggestions(value, Input::Argument(i))
                            } else {
                                vec![]
                            },
                            boxed: matches!(str_of(arg, "kind"), "Op" | "Var" | "Param" | "Call"),
                            ..Default::default()
                        };
                        parts.push((self.slot_chip(Slot::Arg(i), arg, &nested)?, Anchor::Centre));
                    }
                    // The host's picker for this arg, while it holds typed text.
                    if let Some(p) = op
                        .pick_arg
                        .as_ref()
                        .filter(|p| p.index == Some(position) && str_of(arg, "kind") == "Text")
                    {
                        parts.push((self.pick_button(p, Some(i), "list"), Anchor::Centre));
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
                if let Some(p) = &op.pick_op {
                    items.push((self.pick_button(p, None, "crosshair"), Anchor::Centre));
                }
            }
            other => return unsupported(format!("{other} values")),
        }
        let mut content = row(3.0, items);
        let branches: Vec<(String, String)> = call_def
            .map(|d| {
                def_pieces(d)
                    .iter()
                    .filter(|p| str_of(p, "kind") == "Branch")
                    .enumerate()
                    .map(|(i, p)| (str_of(p, "name").to_string(), branch_separator(d, i)))
                    .collect()
            })
            .unwrap_or_default();
        let chip_kind = Kind::Chip {
            wrapped: false,
            boolean,
            boxed: show_box,
            flat: opts.flat_leaf,
            call: (kind == "Call").then(|| call_color.clone()),
            branches: !branches.is_empty(),
            draggable: show_box && kind != "Bool" && !value.is_null(),
            edge,
            reference,
        };
        if branches.is_empty() {
            let pad = if boolean {
                22.0
            } else if show_box {
                12.0
            } else {
                0.0
            };
            let w = (if boolean { 48.0 } else { 36.0_f64 }).max(content.w + pad);
            let h = 27.0_f64.max(content.h + if show_box { 4.0 } else { 0.0 });
            content.x = centred(w, content.w);
            content.y = centred(h, content.h);
            return Ok(Node::new(chip_kind, w, h).with(vec![content]));
        }

        // A reporter with branches carries a C-shaped body under its words.
        let head = 50.0_f64.max(content.h + 16.0);
        let lists = value
            .get("branches")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let key = self
            .here()
            .map(|at| chip_key(&at.block, &at.field, &at.path));
        let look = |k: usize| {
            self.look
                .zip(key.as_ref())
                .and_then(|(l, key)| l.mouths.get(&(key.clone(), k)))
                .copied()
                .unwrap_or_default()
        };
        let mut width = 218.0_f64.max(content.w + 42.0);
        let mut mouths = vec![];
        for k in 0..branches.len() {
            let body = lists
                .get(k)
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let (col, h, cap_end) = self.mouth(body)?;
            let l = look(k);
            let rows = col.children.iter().take(l.keep.unwrap_or(usize::MAX));
            let body = rows.fold(l.min_width, |m, r| m.max(r.w));
            width = width.max(body + 44.0);
            mouths.push((col, EMPTY_MOUTH.max(h + l.delta), cap_end));
        }
        let mut tops = vec![];
        let mut top = head;
        for (_, h, _) in &mouths {
            tops.push(top);
            top += h + MID_HEIGHT;
        }
        let height = top - MID_HEIGHT + FOOT_HEIGHT;
        let full_h = height + 24.0;
        let pad_x = if boolean { full_h / 2.0 } else { 22.0 };
        let full_w = width + 2.0 * pad_x;
        let mut shell = surface(
            "wrap",
            width,
            height,
            mouths.iter().map(|m| m.1).collect(),
            mouths.iter().map(|m| m.2).collect(),
            false,
            (false, vec![]),
        );
        shell.head_notch = false;
        shell.head_height = head;
        let mut body = vec![Node::new(
            Kind::Surface {
                surface: shell,
                fill: None,
            },
            width,
            height,
        )];
        let heights: Vec<f64> = mouths.iter().map(|m| m.1).collect();
        for (k, (col, h, _)) in mouths.into_iter().enumerate() {
            body.push(
                Node::new(Kind::Group, width - SPINE, h)
                    .at(SPINE, tops[k])
                    .with(vec![col]),
            );
        }
        for (k, (_, sep)) in branches.iter().enumerate() {
            if k + 1 < branches.len() && !sep.is_empty() {
                let t = self.text(sep, BLOCK_TEXT, NORMAL);
                let y = tops[k] + heights[k] + js_round((MID_HEIGHT - t.h) / 2.0);
                body.push(t.at(28.0, y));
            }
        }
        content.x = centred(full_w, content.w);
        content.y = centred(full_h, content.h) + 12.0 + head / 2.0 - full_h / 2.0;
        let body = Node::new(Kind::Group, width, height)
            .at(pad_x, 12.0)
            .with(body);
        Ok(Node::new(chip_kind, full_w, full_h).with(vec![body, content]))
    }

    /// `ValueChip.callPieces`: a call's labels and argument slots, from its
    /// custom row when it has one.
    fn call_pieces(&self, value: &Value, def: &Value) -> Out<Vec<Node>> {
        let args = value
            .get("args")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let arg_chip = |i: usize, bool: bool, choices: Option<Vec<Choice>>| -> Out<Node> {
            let v = args
                .get(i)
                .filter(|v| truthy(v))
                .cloned()
                .unwrap_or_else(|| default_slot(bool));
            let opts = ChipOptions {
                boxed: matches!(str_of(&v, "kind"), "Op" | "Var" | "Param" | "Call"),
                leaf_options: choices,
                leaf_placeholder: "choose".into(),
                ..Default::default()
            };
            self.slot_chip(Slot::Arg(i), &v, &opts)
        };
        let control = |name: &str| {
            let icon = self.icon(name, 13.0);
            let c = centred(24.0, 13.0);
            Node::new(Kind::Group, 24.0, 24.0).with(vec![icon.at(c, c)])
        };
        let mut out = vec![];
        if let Some(spec) = custom_call_row(def) {
            for item in self.head_groups(value, &spec) {
                let flat = match item {
                    Item::Capsule(items) => items,
                    other => vec![other],
                };
                for item in flat {
                    out.push(match item {
                        Item::Piece(Piece::Value {
                            index,
                            bool,
                            options,
                            ..
                        }) => {
                            let choices = options.as_ref().map(|o| self.choices(o)).transpose()?;
                            let i = match index {
                                Some(PieceIndex::List(i)) => *i,
                                _ => 0,
                            };
                            arg_chip(i, *bool, choices)?
                        }
                        Item::Piece(Piece::Label { text }) => {
                            self.text(text, BLOCK_TEXT, DEMI_BOLD)
                        }
                        Item::Piece(Piece::Button {
                            screen: Some(screen),
                            text,
                            ..
                        }) => {
                            let text = text.clone().unwrap_or_default();
                            let width = if text.is_empty() {
                                40.0
                            } else {
                                48.0 + self.measure.text(&text, BLOCK_TEXT, NORMAL).0
                            };
                            Node::new(
                                Kind::ReporterSettings {
                                    screen: screen.clone(),
                                    text,
                                },
                                width,
                                38.0,
                            )
                        }
                        Item::Add(_) => control("plus"),
                        Item::Remove(_) => control("x"),
                        _ => return unsupported("buttons on reporter calls"),
                    });
                }
            }
            return Ok(out);
        }
        let mut arg = 0;
        for p in def_pieces(def) {
            match str_of(p, "kind") {
                "Label" => out.push(self.text(str_of(p, "text"), BLOCK_TEXT, DEMI_BOLD)),
                "Input" => {
                    out.push(arg_chip(arg, str_of(p, "value_type") == "Bool", None)?);
                    arg += 1;
                }
                _ => {}
            }
        }
        Ok(out)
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
            let selected = choices.iter().position(|c| c.value == text);
            let shown = match selected {
                Some(i) => choices[i].label.clone(),
                None if !text.is_empty() => text,
                None => opts.leaf_placeholder.clone(),
            };
            let adv = self.measure.advance(&shown, BLOCK_TEXT, NORMAL);
            return Ok(Node::new(
                Kind::EnumLeaf {
                    selected,
                    text: shown,
                    choices: choices.clone(),
                },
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
            let (action, tip) = opts.pick.clone().unwrap_or_default();
            return Ok(Node::new(Kind::Pick { action, tip }, w, h).with(vec![inner]));
        }
        if opts.multiline {
            let here = self.here();
            let editing = self
                .look
                .and_then(|l| l.editing.as_ref())
                .filter(|e| here.as_ref() == Some(&e.at));
            let focused = editing.is_some();
            let text = editing.map_or(text, |e| e.text.clone());
            let (cw, lines, lh) = self
                .measure
                .text_box(&text, BLOCK_TEXT, NORMAL, opts.monospace);
            let w = 260.0_f64.max(600.0_f64.min(cw + 44.0));
            let h = lines.clamp(1.0, 10.0) * lh + 14.0;
            return Ok(Node::new(
                Kind::BoxLeaf {
                    text,
                    focused,
                    monospace: opts.monospace,
                },
                w,
                h,
            ));
        }
        let lines = text.split('\n').count();
        if lines > 1 {
            let first = text.split('\n').next().unwrap_or("");
            let mut line = self.text(first, BLOCK_TEXT, NORMAL);
            line.w = line.w.min(260.0);
            if let Kind::Text { elide, .. } = &mut line.kind {
                *elide = true;
            }
            let badge_text = if lines == 2 {
                "+1 line".to_string()
            } else {
                format!("+{} lines", lines - 1)
            };
            let mut label = self.text(&badge_text, 10.0, NORMAL);
            if let Kind::Text { tone, .. } = &mut label.kind {
                *tone = Tone::Dim;
            }
            let (bw, bh) = (label.w + 10.0, 17.0);
            let (lx, ly) = (centred(bw, label.w), centred(bh, label.h));
            let badge = Node::new(Kind::Badge, bw, bh).with(vec![label.at(lx, ly)]);
            let mut inner = row(6.0, vec![(line, Anchor::Centre), (badge, Anchor::Centre)]);
            let (w, h) = (inner.w + 16.0, 27.0);
            inner.x = centred(w, inner.w);
            inner.y = centred(h, inner.h);
            return Ok(Node::new(Kind::Summary { text }, w, h).with(vec![inner]));
        }
        let here = self.here();
        let editing = self
            .look
            .and_then(|l| l.editing.as_ref())
            .filter(|e| here.as_ref() == Some(&e.at));
        let text = editing.map_or(text, |e| e.text.clone());
        let focused = editing.is_some();
        // Room for the expand button while a text slot is typed into.
        let expand = focused && is_text;
        let hint = opts
            .text_hint
            .as_deref()
            .filter(|s| is_text && text.is_empty() && !s.is_empty() && !focused);
        let color = |v: &str| {
            v.len() == 7
                && v.starts_with('#')
                && v.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
        };
        let swatch = !focused && color(&text) && opts.suggestions.iter().any(|c| color(&c.value));
        let label = if focused || text.is_empty() || swatch {
            None
        } else {
            opts.suggestions
                .iter()
                .find(|c| c.value == text && c.label != text)
                .map(|c| c.label.clone())
        };
        let displayed = hint.or(label.as_deref()).unwrap_or(&text);
        let cw = self.measure.input(displayed, BLOCK_TEXT, NORMAL);
        let w = 36.0_f64.max(600.0_f64.min(cw + 18.0 + if expand || swatch { 20.0 } else { 0.0 }));
        let mut leaf = Node::new(
            Kind::Leaf {
                text,
                label,
                swatch,
                flat: opts.flat_leaf,
                focused,
                expand,
            },
            w,
            27.0,
        );
        if let Some(hint) = hint {
            let mut label = self.text(hint, BLOCK_TEXT, NORMAL);
            if let Kind::Text { tone, .. } = &mut label.kind {
                *tone = Tone::Dim;
            }
            let y = centred(27., label.h);
            leaf.children.push(label.at(8., y));
        }
        Ok(leaf)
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
    Add(Vec<&'r Component>),
    Remove(&'r Component),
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

/// What a definition header with branches previews.
struct BranchHeader {
    branches: Vec<(String, String)>,
    shape: String,
}

fn def_pieces(def: &Value) -> &[Value] {
    def.get("pieces")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// A node centred in an item of its own width (or `w`) and height `h`, as a
/// 30-high call piece holds its text or chip.
fn centred_in(inner: Node, w: Option<f64>, h: f64) -> Node {
    let w = w.unwrap_or(inner.w);
    let (x, y) = (centred(w, inner.w), centred(h, inner.h));
    Node::new(Kind::Group, w, h).with(vec![inner.at(x, y)])
}

/// What an empty slot holds: an empty boolean, or a zero.
fn default_slot(bool: bool) -> Value {
    if bool {
        serde_json::json!({ "kind": "Bool" })
    } else {
        serde_json::json!({ "kind": "Number", "value": 0 })
    }
}

/// `InstructionBlock.branchSeparator`: the first label after branch `slot`.
fn branch_separator(def: &Value, slot: usize) -> String {
    let pieces = def_pieces(def);
    let Some(at) = pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| str_of(p, "kind") == "Branch")
        .nth(slot)
        .map(|(i, _)| i)
    else {
        return String::new();
    };
    for p in &pieces[at + 1..] {
        match str_of(p, "kind") {
            "Branch" => break,
            "Label" => return str_of(p, "text").into(),
            _ => {}
        }
    }
    String::new()
}

/// `InstructionBlock.headerGroups`: a definition's pieces, each component
/// input starting a boxed group that runs to the next branch.
fn header_groups(def: Option<&Value>) -> Vec<(bool, Vec<&Value>)> {
    static DELETED: std::sync::LazyLock<Value> = std::sync::LazyLock::new(
        || serde_json::json!({ "kind": "Label", "text": "(deleted block)" }),
    );
    let Some(def) = def else {
        return vec![(false, vec![&*DELETED])];
    };
    let mut groups: Vec<(bool, Vec<&Value>)> = vec![];
    let mut open = false;
    for p in def_pieces(def) {
        match str_of(p, "kind") {
            "Button" => continue,
            "Branch" => {
                open = false;
                continue;
            }
            _ => {}
        }
        if p.get("component").and_then(Value::as_bool).unwrap_or(false) {
            groups.push((true, vec![p]));
            open = true;
        } else if open {
            groups.last_mut().expect("open group").1.push(p);
        } else {
            groups.push((false, vec![p]));
        }
    }
    groups
}

/// `BlockRegistry.customCallRow`: a row for a definition with components,
/// buttons or multi-line inputs; plain ones draw from their pieces.
pub fn custom_call_row(def: &Value) -> Option<Row> {
    let pieces = def_pieces(def);
    let special = |p: &Value| {
        p.get("component").and_then(Value::as_bool).unwrap_or(false)
            || str_of(p, "kind") == "Button"
            || (str_of(p, "kind") == "Input"
                && (p.get("multiline").and_then(Value::as_bool).unwrap_or(false)
                    || p.get("ui").is_some_and(|u| !u.is_null())))
    };
    if !pieces.iter().any(special) {
        return None;
    }
    let mut row = Row::default();
    let mut group: Option<usize> = None;
    let mut arg = 0;
    let mut branched = false;
    for p in pieces {
        let kind = str_of(p, "kind");
        if kind == "Branch" {
            group = None;
            branched = true;
            continue;
        }
        if kind == "Input" && p.get("component").and_then(Value::as_bool).unwrap_or(false) {
            let name = str_of(p, "name").to_string();
            row.components.push(Component {
                key: str_of(p, "id").into(),
                label: name.clone(),
                icon: None,
                pieces: vec![Piece::Label { text: name }],
                conflicts: vec![],
                index: Some(arg),
                fresh: Value::Null,
            });
            arg += 1;
            group = Some(row.components.len() - 1);
            continue;
        }
        let index = if kind == "Input" {
            arg += 1;
            arg - 1
        } else {
            0
        };
        let ui = p.get("ui").filter(|u| !u.is_null());
        if kind == "Input"
            && ui
                .and_then(|u| u.get("screen_only"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        {
            continue;
        }
        let piece = match kind {
            "Button" => Some(Piece::Button {
                action: None,
                text: Some(str_of(p, "text").into()),
                icon: Some("settings-2".into()),
                image: None,
                screen: Some(str_of(p, "id").into()),
            }),
            "Input" => {
                let options = ui
                    .and_then(|u| u.get("choices"))
                    .and_then(|c| serde_json::from_value::<Vec<Choice>>(c.clone()).ok())
                    .filter(|c| !c.is_empty())
                    .map(Options::List);
                let bool = str_of(p, "value_type") == "Bool";
                let multiline =
                    p.get("multiline").and_then(Value::as_bool).unwrap_or(false) && !bool;
                Some(Piece::Value {
                    field: format!("CallArg:{index}"),
                    key: "args".into(),
                    index: Some(PieceIndex::List(index)),
                    unit: None,
                    bool,
                    r#box: multiline,
                    box_label: multiline.then(|| str_of(p, "name").to_string()),
                    options,
                    placeholder: None,
                    key_capture: false,
                    pick: None,
                    pick_action: None,
                    expression: None,
                    monospace: false,
                })
            }
            "Label" if !branched => Some(Piece::Label {
                text: str_of(p, "text").into(),
            }),
            _ => None,
        };
        if let Some(piece) = piece {
            match group {
                Some(g) => row.components[g].pieces.push(piece),
                None => row.head.push(piece),
            }
        }
    }
    Some(row)
}

/// `BlockRegistry.componentEnabled`.
fn component_enabled(v: Option<&Value>) -> bool {
    v.is_some_and(|v| {
        (str_of(v, "kind") == "Op" && str_of(v, "op") == "True")
            || (str_of(v, "kind") == "Number"
                && v.get("value").and_then(Value::as_f64) != Some(0.0))
    })
}

/// A dropdown or text piece's current text (`InstructionBlock.pieceValue`).
fn indexed_piece_value(ins: &Value, key: &str, index: Option<&PieceIndex>) -> String {
    match index {
        Some(index) => ins
            .get(key)
            .and_then(|container| index.get(container))
            .filter(|value| !value.is_null())
            .map(value_text)
            .unwrap_or_default(),
        None => piece_value(ins, key),
    }
}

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
    pub suggestions: Vec<Choice>,
    pub leaf_placeholder: String,
    pub text_hint: Option<String>,
    pub multiline: bool,
    pub monospace: bool,
    pub key_mode: bool,
    /// The picker's icon, when the slot is filled from one.
    pub active_pick: Option<Option<String>>,
    /// That picker's action and tooltip.
    pub pick: Option<(String, Option<String>)>,
    /// The ghost a value drag carries (`dragPreview`): lit like a hover.
    pub preview: bool,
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

/// An icon or text in another theme color.
fn toned(mut n: Node, to: Tone) -> Node {
    if let Kind::Icon { tone, .. } | Kind::Text { tone, .. } = &mut n.kind {
        *tone = to;
    }
    n
}

/// A text given a height of its own, its line centred in it.
fn tall(mut t: Node, h: f64) -> Node {
    t.h = h;
    if let Kind::Text { centre, .. } = &mut t.kind {
        *centre = true;
    }
    t
}

pub(crate) fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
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

#[cfg(test)]
mod tests {
    use super::centred;

    /// Offsets Qt 6.12 gave centred items, probed with plain `Item`s.
    #[test]
    fn centring_rounds_like_qt() {
        let qt = [
            (36.0, 6.78125, 15.0),
            (262.0, 66.703125, 98.0),
            (30.0, 27.0, 1.0),
            (27.0, 16.0, 6.0),
            (27.0, 17.0, 5.0),
            (36.0, 7.5, 14.0),
            (37.0, 6.5, 16.0),
            (11.0, 3.25, 4.0),
            (36.4, 7.0, 14.0),
            (35.5, 7.0, 14.0),
        ];
        for (parent, child, want) in qt {
            assert_eq!(centred(parent, child), want, "{child} in {parent}");
        }
    }
}
