//! Dragging a value (a reporter) out of its slot, ported from `ValueDrag.qml`
//! (the session) and `ValueDropTargets.qml` (which slot a drop lands in).
//! `tests/value_drag.rs` holds it to a trace of the real canvas. Points are in
//! view coordinates, with document (0, 0) at the board's `origin`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::drag::{Board, Look, list_for, takes_press};
use crate::layout::{
    ChipAt, ChipOptions, Context, FLOATING, Kind, Node, Out, Slot, js_round, str_of,
};
use crate::rows::Registry;
use crate::snap::Step;

/// How far from a slot the ghost may be and still drop into it.
pub const DROP_RADIUS: f64 = 12.0;

/// Where a value sits (`ValueChip.location`): a field of a block, or a
/// floating value, then argument steps into it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Location {
    Field {
        strand_id: String,
        index: Vec<Step>,
        field_id: String,
        #[serde(default)]
        path: Vec<usize>,
    },
    Floating {
        floating_id: String,
        #[serde(default)]
        path: Vec<usize>,
    },
}

impl Location {
    pub fn path(&self) -> &[usize] {
        match self {
            Location::Field { path, .. } | Location::Floating { path, .. } => path,
        }
    }

    /// `sameSlot`: the same field, and `self`'s path is `other`'s, or with
    /// `prefix` starts with it.
    fn same(&self, other: &Location, prefix: bool) -> bool {
        let base = match (self, other) {
            (
                Location::Field {
                    strand_id: a,
                    index: ai,
                    field_id: af,
                    ..
                },
                Location::Field {
                    strand_id: b,
                    index: bi,
                    field_id: bf,
                    ..
                },
            ) => a == b && af == bf && ai == bi,
            (
                Location::Floating { floating_id: a, .. },
                Location::Floating { floating_id: b, .. },
            ) => a == b,
            _ => false,
        };
        let (ap, bp) = (self.path(), other.path());
        base && if prefix { ap.starts_with(bp) } else { ap == bp }
    }

    /// Dropping here would put a value inside itself, branches included.
    pub fn within(&self, source: &Location) -> bool {
        self.same(source, true)
            || matches!(self, Location::Field { strand_id, .. }
                if crate::drag::branch_owner(strand_id).is_some_and(|at| at.within(source)))
    }

    fn floating_root(&self) -> bool {
        matches!(self, Location::Floating { path, .. } if path.is_empty())
    }
}

/// What a value drop sends, named after the canvas signal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ValueEdit {
    /// Into another slot (`to`), or onto the canvas at `(x, y)` from the
    /// origin as a new floating value.
    ValueMoveRequested {
        from: Location,
        to: Option<Location>,
        x: f64,
        y: f64,
        origin: String,
    },
    /// A floating value moved as a whole.
    FloatingValueMoved {
        floating: String,
        x: f64,
        y: f64,
    },
    /// Released off the canvas.
    ValueDragOutside {
        location: Location,
        value: Value,
    },
    /// A one-line field typed into: the text, for the host to parse.
    ValueEdited {
        location: Location,
        text: String,
    },
    ValueReplaced {
        location: Location,
        value: Value,
    },
}

/// One value slot on the canvas, in view coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotRect {
    pub at: ChipAt,
    pub location: Location,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// A press on it picks its value up.
    pub draggable: bool,
    pub value: Value,
}

impl SlotRect {
    /// Carry a field's committed text even while the host still has the old document.
    pub fn carry_edit(&mut self, location: &Location, text: &str) {
        use serde_json::json;
        if !location.within(&self.location) {
            return;
        }
        let suffix = &location.path()[self.location.path().len()..];
        let Some(leaf) = suffix.iter().try_fold(&mut self.value, |value, &index| {
            value.get_mut("args")?.get_mut(index)
        }) else {
            return;
        };
        let number = (leaf["kind"] == "Number")
            .then(|| text.trim().parse::<f64>().ok())
            .flatten()
            .filter(|value| value.is_finite());
        *leaf = match number {
            Some(value) => json!({"kind": "Number", "value": value}),
            None => json!({"kind": "Text", "value": text}),
        };
    }
}

/// Walks laid-out strands with the block and slot each node sits in.
pub(crate) fn walk<'n>(
    node: &'n Node,
    x: f64,
    y: f64,
    trail: &mut Vec<(Option<String>, Option<Slot>)>,
    f: &mut dyn FnMut(&'n Node, f64, f64, Option<ChipAt>),
) {
    let (x, y) = (x + node.x, y + node.y);
    let block = match &node.kind {
        Kind::Block { id, .. } => Some(id.clone()),
        Kind::Floating { id } => Some(format!("{FLOATING}{id}")),
        _ => None,
    };
    trail.push((block, node.slot.clone()));
    let at = chip_at(trail);
    f(node, x, y, at);
    let mut kids: Vec<&Node> = node.children.iter().collect();
    kids.sort_by(|a, b| crate::marks::z(a).total_cmp(&crate::marks::z(b)));
    for c in kids {
        walk(c, x, y, trail, f);
    }
    trail.pop();
}

/// `Context::here` over a walk's trail.
fn chip_at(trail: &[(Option<String>, Option<Slot>)]) -> Option<ChipAt> {
    let at = trail.iter().rposition(|(b, _)| b.is_some())?;
    let block = trail[at].0.clone()?;
    let mut slots = trail[at + 1..].iter().filter_map(|(_, s)| s.as_ref());
    let Some(Slot::Field(field)) = slots.next() else {
        return None;
    };
    let path = slots
        .map(|s| match s {
            Slot::Arg(i) => Some(*i),
            Slot::Field(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ChipAt {
        block,
        field: field.clone(),
        path,
    })
}

pub(crate) fn location(
    ids: &HashMap<String, (String, Vec<Step>)>,
    at: &ChipAt,
) -> Option<Location> {
    if let Some(id) = at.block.strip_prefix(FLOATING) {
        return Some(Location::Floating {
            floating_id: id.into(),
            path: at.path.clone(),
        });
    }
    let (strand, index) = ids.get(&at.block)?;
    Some(Location::Field {
        strand_id: strand.clone(),
        index: index.clone(),
        field_id: at.field.clone(),
        path: at.path.clone(),
    })
}

/// Every value slot on the board, children before the chip around them
/// (`collectSlots`).
pub fn slots(cx: &Context, board: &Board) -> Vec<SlotRect> {
    let ids = board.paths(cx);
    let mut out = vec![];
    for n in board.nodes {
        let mut post: Vec<(usize, SlotRect)> = vec![];
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, x, y, at| {
            let (Some(at), Some(value), Some(_)) = (at, node.held.as_deref(), &node.slot) else {
                return;
            };
            let Some(location) = location(&ids, &at) else {
                return;
            };
            let draggable = matches!(
                node.kind,
                Kind::Chip {
                    draggable: true,
                    ..
                }
            );
            post.push((
                0,
                SlotRect {
                    at,
                    location,
                    x,
                    y,
                    w: node.w,
                    h: node.h,
                    draggable,
                    value: value.clone(),
                },
            ));
        });
        // A chip's own slots come before it, as QML visits children first.
        out.extend(post_order(post));
    }
    out
}

/// Pre-order (visit number, slot) to post-order: a slot after every slot
/// inside it.
fn post_order(pre: Vec<(usize, SlotRect)>) -> Vec<SlotRect> {
    let inside = |outer: &SlotRect, inner: &SlotRect| {
        inner.at.block == outer.at.block
            && inner.at.field == outer.at.field
            && inner.at.path.len() > outer.at.path.len()
            && inner.at.path.starts_with(&outer.at.path)
    };
    let mut out: Vec<SlotRect> = vec![];
    let mut stack: Vec<SlotRect> = vec![];
    for (_, s) in pre {
        while let Some(top) = stack.last() {
            if inside(top, &s) {
                break;
            }
            out.push(stack.pop().unwrap());
        }
        stack.push(s);
    }
    while let Some(s) = stack.pop() {
        out.push(s);
    }
    out
}

/// The value a press at `(x, y)` picks up: the topmost thing taking the
/// press is a value block's chip, not its field or the block under it.
pub fn pick(cx: &Context, board: &Board, x: f64, y: f64) -> Option<SlotRect> {
    let ids = board.paths(cx);
    let mut top: Option<Option<SlotRect>> = None;
    for n in board.nodes {
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
            match &node.kind {
                Kind::Block { surface, .. } if crate::drag::hit_test(surface, x - nx, y - ny) => {
                    top = Some(None);
                }
                Kind::Chip { draggable, .. } if over => {
                    if !*draggable {
                        return;
                    }
                    top = Some(
                        at.filter(|_| node.slot.is_some())
                            .zip(node.held.as_deref())
                            .and_then(|(at, value)| {
                                Some(SlotRect {
                                    location: location(&ids, &at)?,
                                    at,
                                    x: nx,
                                    y: ny,
                                    w: node.w,
                                    h: node.h,
                                    draggable: true,
                                    value: value.clone(),
                                })
                            }),
                    );
                }
                k if over && takes_press(k) => top = Some(None),
                _ => {}
            }
        });
    }
    top.flatten()
}

/// The chip hovering at `(x, y)` outlines: the topmost draggable chip
/// there, unless a block or a control that takes hover sits over it. Text
/// fields and bare leaves let hover through to the chip around them.
pub fn hover_chip(board: &Board, x: f64, y: f64) -> Option<ChipAt> {
    let mut top: Option<ChipAt> = None;
    for n in board.nodes {
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
            match &node.kind {
                Kind::Block { surface, .. } if crate::drag::hit_test(surface, x - nx, y - ny) => {
                    top = None;
                }
                Kind::Chip {
                    draggable: true, ..
                } if over => top = at.filter(|_| node.slot.is_some()),
                k if crate::drag::takes_hover(k, x - nx, y - ny, node.w, node.h) => top = None,
                _ => {}
            }
        });
    }
    top
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstructionAt {
    pub strand: String,
    pub path: Vec<Step>,
    pub instruction: Value,
}

impl InstructionAt {
    pub fn set_text(&mut self, key: &str, index: Option<&crate::rows::PieceIndex>, text: String) {
        if let Some(index) = index {
            index.set(&mut self.instruction[key], text.into());
        } else {
            self.instruction[key] = text.into();
        }
    }
}

pub enum RowControl {
    TextField {
        at: InstructionAt,
        key: String,
        index: Option<crate::rows::PieceIndex>,
        text: String,
        placeholder: String,
    },
    Instruction {
        at: InstructionAt,
        key: String,
        index: Option<crate::rows::PieceIndex>,
    },
    Value(Location),
    /// Choose a full expression for an empty boolean slot.
    Condition {
        location: Location,
        expressions: Vec<Value>,
    },
    KeyCapture(Location),
    Screen {
        at: InstructionAt,
        button: String,
    },
    ReporterScreen {
        location: Location,
        button: String,
    },
    /// A button piece without a screen (`pieceActionRequested`).
    Action {
        at: InstructionAt,
        action: String,
    },
    Components {
        at: InstructionAt,
        options: Vec<crate::rows::Component>,
    },
    RemoveComponent {
        at: InstructionAt,
        component: crate::rows::Component,
    },
    /// A picker slot or button: the host fills `location` from `action`
    /// (`BlockRegistry.requestPick`). `value` is what the slot holds now.
    Pick {
        location: Location,
        action: String,
        value: Value,
        tip: Option<String>,
    },
}

pub struct RowControlAt {
    /// Index of the saved value, independent of keyboard focus or filtering.
    pub selected: Option<usize>,
    pub keycap: bool,
    pub target: RowControl,
    pub choices: Vec<crate::rows::Choice>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub bottom: f64,
}

/// Finds the field or component button under a press in paint order.
pub fn pick_row_control(cx: &Context, board: &Board, x: f64, y: f64) -> Option<RowControlAt> {
    let mut hit = None;
    // The value of the chip a pick sits in.
    let mut chip_value: Option<Value> = None;
    let mut picked: Option<Value> = None;
    for n in board.nodes {
        let mut block = None;
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
            if over && matches!(node.kind, Kind::Chip { .. }) {
                chip_value = node.held.as_deref().cloned();
            }
            match &node.kind {
                Kind::Block { surface, id, .. }
                    if crate::drag::hit_test(surface, x - nx, y - ny) =>
                {
                    block = Some(id.as_str());
                    hit = None;
                }
                Kind::Combo { .. }
                | Kind::TextField { .. }
                | Kind::EnumLeaf { .. }
                | Kind::Keycap
                | Kind::Button { .. }
                | Kind::ReporterSettings { .. }
                | Kind::AddComponent(_)
                | Kind::RemoveComponent(_)
                    if over =>
                {
                    hit = Some((&node.kind, block, at, nx, ny, node.w, ny + node.h));
                }
                Kind::Pick { .. } | Kind::PickButton { .. } if over => {
                    hit = Some((&node.kind, block, at, nx, ny, node.w, ny + node.h));
                    picked = chip_value.clone();
                }
                Kind::Chip {
                    boolean: true,
                    draggable: false,
                    ..
                } if over
                    && chip_value.as_ref().is_some_and(|v| v["kind"] == "Bool")
                    && !cx.registry.conditions.entries().is_empty() =>
                {
                    hit = Some((&node.kind, block, at, nx, ny, node.w, ny + node.h));
                }
                Kind::Chip { .. } if over => hit = None,
                kind if over && takes_press(kind) => hit = None,
                _ => {}
            }
        });
    }
    let (kind, block, at, x, y, width, bottom) = hit?;
    let ids = board.paths(cx);
    let instruction_at = || {
        let (strand, path) = ids.get(block?)?;
        let (last, base) = path.split_last()?;
        let list = list_for(cx.registry, board.blocks(cx, strand)?, base);
        Some(InstructionAt {
            strand: strand.clone(),
            path: path.clone(),
            instruction: list.get(last.index)?.clone(),
        })
    };
    let (target, choices) = match kind {
        Kind::TextField {
            key,
            index,
            text,
            placeholder,
            ..
        } => (
            RowControl::TextField {
                at: instruction_at()?,
                key: key.clone(),
                index: index.clone(),
                text: text.clone(),
                placeholder: placeholder.clone(),
            },
            vec![],
        ),
        Kind::AddComponent(options) => (
            RowControl::Components {
                at: instruction_at()?,
                options: options.clone(),
            },
            options
                .iter()
                .map(|component| crate::rows::Choice {
                    value: component.key.clone(),
                    label: component.label.clone(),
                })
                .collect(),
        ),
        Kind::RemoveComponent(component) => (
            RowControl::RemoveComponent {
                at: instruction_at()?,
                component: component.clone(),
            },
            vec![],
        ),
        Kind::Combo {
            key: Some(key),
            index,
            choices,
            ..
        } => (
            RowControl::Instruction {
                at: instruction_at()?,
                key: key.clone(),
                index: index.clone(),
            },
            choices.clone(),
        ),
        Kind::Combo { choices, .. } | Kind::EnumLeaf { choices, .. } => {
            (RowControl::Value(location(&ids, &at?)?), choices.clone())
        }
        Kind::Chip {
            boolean: true,
            draggable: false,
            ..
        } => {
            let (choices, expressions) = cx
                .registry
                .conditions
                .entries()
                .iter()
                .map(|(label, value)| {
                    (
                        crate::rows::Choice {
                            value: label.clone(),
                            label: label.clone(),
                        },
                        value.clone(),
                    )
                })
                .unzip();
            (
                RowControl::Condition {
                    location: location(&ids, &at?)?,
                    expressions,
                },
                choices,
            )
        }
        Kind::Keycap => (RowControl::KeyCapture(location(&ids, &at?)?), vec![]),
        Kind::ReporterSettings { screen, .. } => (
            RowControl::ReporterScreen {
                location: location(&ids, &at?)?,
                button: screen.clone(),
            },
            vec![],
        ),
        Kind::Button {
            screen: Some(button),
            ..
        } => (
            RowControl::Screen {
                at: instruction_at()?,
                button: button.clone(),
            },
            vec![],
        ),
        Kind::Button { action, .. } => (
            RowControl::Action {
                at: instruction_at()?,
                action: action.clone().unwrap_or_default(),
            },
            vec![],
        ),
        Kind::Pick { action, tip } => (
            RowControl::Pick {
                location: location(&ids, &at?)?,
                action: action.clone(),
                value: picked.unwrap_or(Value::Null),
                tip: tip.clone(),
            },
            vec![],
        ),
        Kind::PickButton { action, tip, arg } => {
            let mut location = location(&ids, &at?)?;
            let held = picked.unwrap_or(Value::Null);
            let value = match arg {
                Some(i) => {
                    match &mut location {
                        Location::Field { path, .. } | Location::Floating { path, .. } => {
                            path.push(*i)
                        }
                    }
                    held["args"][*i].clone()
                }
                None => held,
            };
            (
                RowControl::Pick {
                    location,
                    action: action.clone(),
                    value,
                    tip: tip.clone(),
                },
                vec![],
            )
        }
        _ => return None,
    };
    Some(RowControlAt {
        selected: match kind {
            Kind::Combo { selected, .. } | Kind::EnumLeaf { selected, .. } => *selected,
            _ => None,
        },
        keycap: matches!(kind, Kind::Combo { keycap: true, .. }),
        target,
        choices,
        x,
        y,
        width,
        bottom,
    })
}

/// A one-line field (`TextLeaf`) on the canvas, typed into in place.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafAt {
    pub at: ChipAt,
    pub location: Location,
    /// The text it shows now.
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// A text box (`BoxLeaf`), where Enter makes a new line.
    pub multiline: bool,
    pub monospace: bool,
}

impl LeafAt {
    /// What finishing an edit sends: nothing if the text is unchanged
    /// (`ValueChip.commitText`).
    pub fn commit(&self, text: &str) -> Option<ValueEdit> {
        (text != self.text).then(|| ValueEdit::ValueEdited {
            location: self.location.clone(),
            text: text.to_string(),
        })
    }
}

/// The one-line field a click at `(x, y)` lands in, if that is what takes it.
pub fn pick_leaf(cx: &Context, board: &Board, x: f64, y: f64) -> Option<LeafAt> {
    let ids = board.paths(cx);
    let mut top: Option<Option<LeafAt>> = None;
    for n in board.nodes {
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
            match &node.kind {
                Kind::Block { surface, .. } if crate::drag::hit_test(surface, x - nx, y - ny) => {
                    top = Some(None);
                }
                Kind::Leaf { text, .. } if over => {
                    top = Some(at.and_then(|at| {
                        Some(LeafAt {
                            location: location(&ids, &at)?,
                            at,
                            text: text.clone(),
                            x: nx,
                            y: ny,
                            w: node.w,
                            h: node.h,
                            multiline: false,
                            monospace: false,
                        })
                    }));
                }
                Kind::BoxLeaf {
                    text, monospace, ..
                } if over => {
                    top = Some(at.and_then(|at| {
                        Some(LeafAt {
                            location: location(&ids, &at)?,
                            at,
                            text: text.clone(),
                            x: nx,
                            y: ny,
                            w: node.w,
                            h: node.h,
                            multiline: true,
                            monospace: *monospace,
                        })
                    }));
                }
                k if over && takes_press(k) => top = Some(None),
                _ => {}
            }
        });
    }
    top.flatten()
}

/// A structured preview has no editable leaf.
pub enum Expand {
    Edit(LeafAt),
    Inspect(Location),
}

/// The text a click at `(x, y)` opens in the bigger editor
/// (`ValueChip.openTextEditor`): a typed text slot's expand button, a text
/// box's, a multi-line summary, or a structured chip.
pub fn pick_expand(cx: &Context, board: &Board, x: f64, y: f64) -> Option<Expand> {
    let ids = board.paths(cx);
    let mut top: Option<Option<Expand>> = None;
    let inside =
        |(bx, by, bw, bh): (f64, f64, f64, f64)| x >= bx && y >= by && x < bx + bw && y < by + bh;
    for n in board.nodes {
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let over = inside((nx, ny, node.w, node.h));
            let (text, button) = match &node.kind {
                Kind::Block { surface, .. } if crate::drag::hit_test(surface, x - nx, y - ny) => {
                    top = Some(None);
                    return;
                }
                Kind::Leaf {
                    text, expand: true, ..
                } => (
                    text,
                    Some((
                        nx + node.w - 24.0,
                        ny + crate::layout::centred(node.h, 21.0).round(),
                    )),
                ),
                Kind::BoxLeaf { text, .. } => (text, Some((nx + node.w - 24.0, ny + 3.0))),
                Kind::Structured { .. } if over => {
                    top = Some(at.and_then(|at| location(&ids, &at)).map(Expand::Inspect));
                    return;
                }
                Kind::Summary { text } => (text, None),
                k if over && takes_press(k) => {
                    top = Some(None);
                    return;
                }
                _ => return,
            };
            let hit = match button {
                Some((bx, by)) => inside((bx, by, 21.0, 21.0)),
                None => over,
            };
            if hit {
                top = Some(at.and_then(|at| {
                    Some(Expand::Edit(LeafAt {
                        location: location(&ids, &at)?,
                        at,
                        text: text.clone(),
                        x: nx,
                        y: ny,
                        w: node.w,
                        h: node.h,
                        multiline: true,
                        monospace: matches!(
                            node.kind,
                            Kind::BoxLeaf {
                                monospace: true,
                                ..
                            }
                        ),
                    }))
                }));
            } else if over {
                top = Some(None);
            }
        });
    }
    top.flatten()
}

fn gap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    let dx = (b.0 - (a.0 + a.2)).max(a.0 - (b.0 + b.2)).max(0.0);
    let dy = (b.1 - (a.1 + a.3)).max(a.1 - (b.1 + b.3)).max(0.0);
    dx.hypot(dy)
}

/// `ValueDropTargets.resolve`: the slot nearest the ghost rect `g` within
/// the drop radius; ties go to the one holding the pointer `(px, py)`,
/// then the smallest, then the one centred nearest the ghost.
pub fn resolve(slots: &[SlotRect], g: (f64, f64, f64, f64), px: f64, py: f64) -> Option<&SlotRect> {
    let (gcx, gcy) = (g.0 + g.2 / 2.0, g.1 + g.3 / 2.0);
    let mut best: Option<(&SlotRect, f64, bool, f64, f64)> = None;
    for s in slots.iter().filter(|s| !s.location.floating_root()) {
        let d = gap(g, (s.x, s.y, s.w, s.h));
        if d > DROP_RADIUS {
            continue;
        }
        let inside = px >= s.x && px <= s.x + s.w && py >= s.y && py <= s.y + s.h;
        let area = s.w.max(1.0) * s.h.max(1.0);
        let cd = (gcx - (s.x + s.w / 2.0)).hypot(gcy - (s.y + s.h / 2.0));
        let take = match best {
            None => true,
            Some((_, bg, bi, ba, bc)) => {
                d < bg - 1e-6
                    || ((d - bg).abs() <= 1e-6
                        && ((inside && !bi)
                            || (inside == bi
                                && (area < ba - 1e-6 || ((area - ba).abs() <= 1e-6 && cd < bc)))))
            }
        };
        if take {
            best = Some((s, d, inside, area, cd));
        }
    }
    best.map(|b| b.0)
}

/// `BlockCanvas.parameterOrigin`: the custom block whose definition heads
/// the source's strand.
fn parameter_origin(board: &Board, location: &Location) -> String {
    let Location::Field { strand_id, .. } = location else {
        return String::new();
    };
    board
        .strand(&crate::drag::root(strand_id))
        .and_then(|s| s.blocks.first())
        .filter(|b| str_of(b, "type") == "BlockHeader")
        .map(|b| str_of(b, "block_id").to_string())
        .unwrap_or_default()
}

/// A value being dragged.
#[derive(Debug, Clone)]
pub struct ValueDrag {
    pub source: SlotRect,
    pub origin: String,
    press: (f64, f64),
    pointer: (f64, f64),
    /// The slot it would drop into, lit meanwhile.
    pub target: Option<SlotRect>,
}

impl ValueDrag {
    /// Picks up `source` from a press at `(x, y)`.
    pub fn begin(board: &Board, source: SlotRect, x: f64, y: f64) -> Self {
        Self {
            origin: parameter_origin(board, &source.location),
            source,
            press: (x, y),
            pointer: (x, y),
            target: None,
        }
    }

    /// The ghost's top-left.
    pub fn ghost(&self) -> (f64, f64) {
        (
            self.source.x + self.pointer.0 - self.press.0,
            self.source.y + self.pointer.1 - self.press.1,
        )
    }

    /// How the canvas looks meanwhile: the source blank, the target lit.
    pub fn look(&self) -> Look {
        Look {
            vacated: Some(self.source.at.clone()),
            target: self.target.as_ref().map(|t| t.at.clone()),
            ..Default::default()
        }
    }

    /// The pointer moved to `(x, y)`; `slots` are the canvas's as laid out
    /// with `look()`, and `inside` says whether the pointer is over it.
    pub fn move_to(&mut self, slots: &[SlotRect], x: f64, y: f64, inside: bool) {
        self.pointer = (x, y);
        self.target = None;
        if !inside {
            return;
        }
        let (gx, gy) = self.ghost();
        let g = (gx, gy, self.source.w, self.source.h);
        let Some(found) = resolve(slots, g, x, y) else {
            return;
        };
        // Back onto the source is a no-op that stays lit; into itself is none.
        if found.location == self.source.location || !found.location.within(&self.source.location) {
            self.target = Some(found.clone());
        }
    }

    /// Keep the ghost over the landing slot while the edit is pending.
    pub fn settle(&mut self) {
        if let Some(target) = self.target.take() {
            self.pointer = (
                self.press.0 + target.x - self.source.x,
                self.press.1 + target.y - self.source.y,
            );
        }
    }

    /// The drop at `(x, y)`, or nothing for a put-back.
    pub fn end(
        mut self,
        slots: &[SlotRect],
        x: f64,
        y: f64,
        inside: bool,
        origin: (f64, f64),
    ) -> Option<ValueEdit> {
        self.move_to(slots, x, y, inside);
        let from = self.source.location.clone();
        if !inside {
            return Some(ValueEdit::ValueDragOutside {
                location: from,
                value: self.source.value,
            });
        }
        if let Some(t) = self.target {
            return (t.location != from).then_some(ValueEdit::ValueMoveRequested {
                from,
                to: Some(t.location),
                x: 0.0,
                y: 0.0,
                origin: String::new(),
            });
        }
        let (gx, gy) = self.ghost();
        let (fx, fy) = (js_round(gx - origin.0), js_round(gy - origin.1));
        Some(match from {
            Location::Floating { floating_id, path } if path.is_empty() => {
                ValueEdit::FloatingValueMoved {
                    floating: floating_id,
                    x: fx,
                    y: fy,
                }
            }
            from => ValueEdit::ValueMoveRequested {
                from,
                to: None,
                x: fx,
                y: fy,
                origin: self.origin,
            },
        })
    }

    /// The ghost under the pointer: the value boxed and lit, at least 40 by 27.
    pub fn ghost_node(&self, cx: &Context) -> Out<Node> {
        let outer = cx
            .origin
            .replace(Some(self.origin.clone()).filter(|o| !o.is_empty()));
        let chip = cx.chip(
            &self.source.value,
            &ChipOptions {
                boxed: true,
                preview: true,
                ..Default::default()
            },
        );
        cx.origin.replace(outer);
        let mut chip = chip?;
        let (w, h) = (self.source.w.max(40.0), self.source.h.max(27.0));
        // Filled to the ghost's size, its content stays centred.
        let (dx, dy) = ((w - chip.w) / 2.0, (h - chip.h) / 2.0);
        for c in &mut chip.children {
            c.x += dx;
            c.y += dy;
        }
        chip.w = w;
        chip.h = h;
        let (x, y) = self.ghost();
        chip.x = x;
        chip.y = y;
        chip.z = 95.0;
        Ok(chip)
    }
}

/// The canvas mid value drag: strands as `look()` lays them out, then the
/// ghost (drawn at 0.9 opacity).
#[derive(Debug, Clone)]
pub struct ValueFrame {
    pub strands: Vec<Node>,
    pub ghost: Node,
}

/// Lays strands out under `look`, in view coordinates.
pub fn lay_out(cx: &Context, board: &Board, look: &Look) -> Out<Vec<Node>> {
    let cx = Context {
        registry: cx.registry,
        measure: cx.measure,
        variables: cx.variables,
        lists: cx.lists,
        dicts: cx.dicts,
        definitions: cx.definitions,
        origin: Default::default(),
        look: Some(look),
        trail: Default::default(),
    };
    board
        .strands
        .iter()
        .map(|s| cx.strand(s.id, s.x + board.origin.0, s.y + board.origin.1, s.blocks))
        .collect()
}

/// Where a field's value sits in its block's JSON: the key, and an index
/// into it when the key holds a list.
fn field_key(
    registry: &Registry,
    ins: &Value,
    field: &str,
) -> Option<(String, Option<crate::rows::PieceIndex>)> {
    match field {
        "Condition" => return Some(("condition".into(), None)),
        "RepeatCount" => return Some(("count".into(), None)),
        _ => {}
    }
    if let Some(n) = field.strip_prefix("CallArg:") {
        return Some((
            "args".into(),
            Some(crate::rows::PieceIndex::List(n.parse().ok()?)),
        ));
    }
    let ty = str_of(ins, "type");
    let resolved = registry.resolve(ty, ins);
    let row = resolved.as_ref().or_else(|| registry.row(ty))?;
    let pieces = row
        .head
        .iter()
        .chain(row.components.iter().flat_map(|c| &c.pieces));
    pieces.into_iter().find_map(|p| match p {
        crate::rows::Piece::Value {
            field: f,
            key,
            index,
            ..
        } if f == field => Some((key.clone(), index.clone())),
        _ => None,
    })
}

/// The JSON a field location names, made if missing.
pub(crate) fn slot_mut<'v>(
    cx: &Context,
    strands: &'v mut [Value],
    at: &Location,
) -> Option<&'v mut Value> {
    let Location::Field {
        strand_id,
        index,
        field_id,
        path,
    } = at
    else {
        return None;
    };
    let strand = strands.iter_mut().find(|s| str_of(s, "id") == strand_id)?;
    let (base, last) = index.split_at(index.len().checked_sub(1)?);
    let blocks = strand.get_mut("instructions")?.as_array_mut()?;
    let ins = crate::drag::list_mut(cx, blocks, base)?.get_mut(last[0].index)?;
    let (key, i) = field_key(cx.registry, ins, field_id)?;
    let o = ins.as_object_mut()?;
    let mut v = match i {
        None => o.entry(key).or_insert(Value::Null),
        Some(crate::rows::PieceIndex::List(i)) => {
            let list = o.entry(key).or_insert_with(|| Value::Array(vec![]));
            let list = list.as_array_mut()?;
            if list.len() <= i {
                list.resize(i + 1, Value::Null);
            }
            &mut list[i]
        }
        Some(crate::rows::PieceIndex::Field(k)) => {
            let record = o
                .entry(key)
                .or_insert_with(|| Value::Object(Default::default()));
            record.as_object_mut()?.entry(k).or_insert(Value::Null)
        }
    };
    for &step in path {
        v = v.get_mut("args")?.as_array_mut()?.get_mut(step)?;
    }
    Some(v)
}

/// The value in block `ins`'s field `field`.
pub fn field_value<'v>(registry: &Registry, ins: &'v Value, field: &str) -> Option<&'v Value> {
    let (key, index) = field_key(registry, ins, field)?;
    let value = ins.get(&key)?;
    match index {
        Some(index) => index.get(value),
        None => Some(value),
    }
}

pub fn value_argument<'v>(value: &'v Value, path: &[usize]) -> Option<&'v Value> {
    path.iter()
        .try_fold(value, |value, index| value.get("args")?.get(*index))
}

/// Fill an empty condition in a reporter draft without changing any other
/// arguments. If it is dragged back out later, restore the empty slot.
pub fn fill_condition(value: &mut Value, path: &[usize], mut expression: Value) -> bool {
    let Some(slot) = path
        .iter()
        .try_fold(value, |v, i| v.get_mut("args")?.get_mut(*i))
    else {
        return false;
    };
    if str_of(slot, "kind") != "Bool" || !expression.is_object() {
        return false;
    }
    expression["saved"] = slot.take();
    *slot = expression;
    true
}

/// Commits text into an inline reporter argument.
pub fn edit_argument_text(value: &mut Value, path: &[usize], text: &str) -> bool {
    let Some(leaf) = path
        .iter()
        .try_fold(value, |value, index| value.get_mut("args")?.get_mut(*index))
    else {
        return false;
    };
    set_leaf_text(leaf, text)
}

/// Commits text into an inline instruction value.
pub fn edit_field_text(
    cx: &Context,
    strands: &mut [Value],
    location: &Location,
    text: &str,
) -> bool {
    slot_mut(cx, strands, location).is_some_and(|leaf| set_leaf_text(leaf, text))
}

fn set_leaf_text(leaf: &mut Value, text: &str) -> bool {
    if leaf
        .get("value")
        .is_some_and(|v| crate::layout::value_text(v) == text)
    {
        return false;
    }
    let number = (leaf["kind"] == "Number" && !text.trim().is_empty())
        .then(|| crate::collections::js_number(text))
        .flatten()
        .filter(|n| n.is_finite());
    *leaf = match number {
        Some(value) => {
            serde_json::json!({"kind":"Number","value":crate::property_form::num(value)})
        }
        None => serde_json::json!({"kind":"Text","value":text}),
    };
    true
}

/// What a slot shows once its value leaves: the value it displaced, or
/// Number 0 inside another value.
fn left_behind(value: &Value, nested: bool) -> Value {
    match value.get("saved") {
        Some(v) if !v.is_null() => v.clone(),
        _ if nested => serde_json::json!({"kind": "Number", "value": 0}),
        _ => Value::Null,
    }
}

/// Applies a value edit to strands as JSON, for hosts that keep JSON: a
/// move between slots, a value dropped off the canvas, or typed text. A value dropped on
/// the canvas becomes a floating value, which JSON strands don't hold, so
/// that is false, as is an edit that no longer fits.
pub fn apply(cx: &Context, strands: &mut [Value], edit: &ValueEdit) -> bool {
    match edit {
        ValueEdit::ValueMoveRequested {
            from, to: Some(to), ..
        } => {
            let Some(mut value) = slot_mut(cx, strands, from).map(|v| v.clone()) else {
                return false;
            };
            let Some(old) = slot_mut(cx, strands, to).map(|v| v.clone()) else {
                return false;
            };
            if let Some(v) = slot_mut(cx, strands, from) {
                *v = left_behind(&value, !from.path().is_empty());
            }
            if let Some(o) = value.as_object_mut() {
                // The target's own value comes back when this one leaves.
                o.remove("saved");
                if !old.is_null()
                    && !matches!(str_of(&old, "kind"), "Op" | "Var" | "Param" | "Call")
                {
                    o.insert("saved".into(), old);
                }
            }
            match slot_mut(cx, strands, to) {
                Some(v) => {
                    *v = value;
                    true
                }
                None => false,
            }
        }
        ValueEdit::ValueEdited { location, text } => match slot_mut(cx, strands, location) {
            Some(v) => {
                // A number slot keeps a number when the text reads as one.
                *v = match text.trim().parse::<f64>() {
                    Ok(n) if str_of(v, "kind") != "Text" => {
                        serde_json::json!({"kind": "Number", "value": n})
                    }
                    _ => serde_json::json!({"kind": "Text", "value": text}),
                };
                true
            }
            None => false,
        },
        ValueEdit::ValueDragOutside { location, .. } => match slot_mut(cx, strands, location) {
            Some(v) => {
                *v = left_behind(&v.clone(), !location.path().is_empty());
                true
            }
            None => false,
        },
        ValueEdit::ValueReplaced { location, value } => match slot_mut(cx, strands, location) {
            Some(target) => {
                *target = value.clone();
                true
            }
            None => false,
        },
        _ => false,
    }
}
