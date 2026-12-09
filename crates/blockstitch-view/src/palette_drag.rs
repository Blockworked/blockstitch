//! Dragging a palette entry onto the canvas, ported from
//! `PaletteDragController.qml`: a block snaps into strands as a canvas drag
//! does, a value targets the slot nearest its ghost, and the drop becomes one
//! edit for the host. `tests/palette_drag.rs` holds it to a trace of the real
//! controller. Points are in view coordinates, with document (0, 0) at the
//! board's `origin`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::drag::{BlockDrag, Board, Frame};
use crate::layout::{ChipAt, ChipOptions, Context, DEFAULT_VARIABLE, Node, Out, js_round, str_of};
use crate::snap::Step;
use crate::value_drag::{Location, SlotRect, resolve};

/// What a drop submits (`submit(edit)`), named and shaped as the controller's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PaletteEdit {
    InsertInstruction {
        #[serde(rename = "strandId")]
        strand_id: String,
        path: Vec<Step>,
        instruction: Value,
        #[serde(rename = "targetY")]
        target_y: Option<f64>,
        #[serde(
            rename = "variableToCreate",
            skip_serializing_if = "Option::is_none",
            default
        )]
        variable_to_create: Option<String>,
    },
    AddStrand {
        x: f64,
        y: f64,
        instruction: Value,
        #[serde(
            rename = "variableToCreate",
            skip_serializing_if = "Option::is_none",
            default
        )]
        variable_to_create: Option<String>,
    },
    PutValue {
        location: Location,
        value: Value,
    },
    CreateFloatingValue {
        x: f64,
        y: f64,
        value: Value,
        #[serde(rename = "originBlockId")]
        origin_block_id: Option<String>,
    },
}

impl PaletteEdit {
    /// Uses the host's registered variable fields when it overrides the defaults.
    pub fn resolve_variable_fields(
        &mut self,
        registry: &crate::rows::Registry,
        variables: &[String],
    ) {
        let (instruction, name) = match self {
            Self::InsertInstruction {
                instruction,
                variable_to_create,
                ..
            }
            | Self::AddStrand {
                instruction,
                variable_to_create,
                ..
            } => (instruction, variable_to_create),
            _ => return,
        };
        if let Some(fields) = registry.variable_fields.get(str_of(instruction, "type")) {
            *name = default_variable_for(instruction, fields.iter().map(String::as_str), variables);
        }
    }
}

/// What a palette spec drops (`entryFor`).
#[derive(Debug, Clone)]
pub enum Entry {
    Instruction(Value),
    Value {
        value: Value,
        origin: Option<String>,
    },
}

impl Entry {
    /// `spec.instruction` (a fresh copy, given `id`) or `spec.value`.
    pub fn of(spec: &Value, id: &str) -> Option<Self> {
        if str_of(spec, "kind") == "value" {
            let value = spec.get("value").filter(|v| !v.is_null())?.clone();
            let origin = spec
                .get("originBlockId")
                .and_then(Value::as_str)
                .filter(|o| !o.is_empty())
                .map(str::to_string);
            return Some(Entry::Value { value, origin });
        }
        let mut ins = spec.get("instruction").filter(|v| v.is_object())?.clone();
        ins["id"] = id.into();
        Some(Entry::Instruction(ins))
    }

    /// Put an activated entry on open canvas, as PaletteDragController.addAt.
    pub fn add_at(self, x: f64, y: f64, variables: &[String]) -> PaletteEdit {
        let (x, y) = (js_round(x), js_round(y));
        match self {
            Self::Instruction(instruction) => PaletteEdit::AddStrand {
                variable_to_create: variable_to_create(&instruction, variables),
                x,
                y,
                instruction,
            },
            Self::Value { value, origin } => PaletteEdit::CreateFloatingValue {
                x,
                y,
                value,
                origin_block_id: origin,
            },
        }
    }
}

/// `BlockRegistry.variableToCreate`: the default variable a dropped block
/// names, when the document doesn't have it yet.
pub fn variable_to_create(instruction: &Value, variables: &[String]) -> Option<String> {
    let fields: &[&str] = match str_of(instruction, "type") {
        "SetVariable" | "ChangeVariable" => &["name"],
        _ => &[],
    };
    default_variable_for(instruction, fields.iter().copied(), variables)
}

fn default_variable_for<'a>(
    instruction: &Value,
    mut fields: impl Iterator<Item = &'a str>,
    variables: &[String],
) -> Option<String> {
    (fields.any(|k| str_of(instruction, k) == DEFAULT_VARIABLE)
        && !variables.iter().any(|v| v == DEFAULT_VARIABLE))
    .then(|| DEFAULT_VARIABLE.to_string())
}

/// One palette drag, from `begin` to `end`.
#[derive(Debug, Clone)]
pub struct PaletteDrag {
    pub entry: Entry,
    /// Where in the ghost the pointer holds it.
    pub offset: (f64, f64),
    /// The ghost as laid out, and its top-left now.
    pub ghost: Node,
    pub at: (f64, f64),
    /// A block's snapping, as a canvas drag of it would.
    pub block: Option<BlockDrag>,
    /// The slot a value would drop into, and the chip that shows it.
    pub target: Option<Location>,
    pub target_at: Option<ChipAt>,
    doc_origin: (f64, f64),
}

impl PaletteDrag {
    /// `begin(spec, ...)`: nothing when the spec drops nothing.
    pub fn begin(
        cx: &Context,
        board: &Board,
        spec: &Value,
        offset: (f64, f64),
        id: &str,
    ) -> Out<Option<Self>> {
        let Some(entry) = Entry::of(spec, id) else {
            return Ok(None);
        };
        Self::begin_entry(cx, board, spec, offset, entry).map(Some)
    }

    /// Begins a drag using the entry supplied by the host.
    pub fn begin_entry(
        cx: &Context,
        board: &Board,
        spec: &Value,
        offset: (f64, f64),
        entry: Entry,
    ) -> Out<Self> {
        let ghost = match &entry {
            Entry::Instruction(instruction) => {
                // The ghost shows the palette's own block, before its new id.
                let shown = spec
                    .get("instruction")
                    .filter(|value| value.is_object())
                    .unwrap_or(instruction);
                cx.block(shown)?
            }
            Entry::Value { value, .. } => cx.chip(
                spec.get("value")
                    .filter(|value| !value.is_null())
                    .unwrap_or(value),
                &ChipOptions {
                    boxed: true,
                    force_boolean: spec
                        .get("forceBoolean")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    preview: true,
                    ..Default::default()
                },
            )?,
        };
        let block = match &entry {
            Entry::Instruction(ins) => Some(BlockDrag::palette(cx, board, ins, &ghost, offset)?),
            Entry::Value { .. } => None,
        };
        Ok(Self {
            entry,
            offset,
            ghost,
            at: (0.0, 0.0),
            block,
            target: None,
            target_at: None,
            doc_origin: board.origin,
        })
    }

    /// `move(sx, sy)`: `slots` are the canvas's value slots, and `inside`
    /// says whether the pointer is over the canvas.
    pub fn move_to(&mut self, slots: &[SlotRect], x: f64, y: f64, inside: bool) {
        self.at = (x - self.offset.0, y - self.offset.1);
        match &mut self.block {
            None => {
                let g = (self.at.0, self.at.1, self.ghost.w, self.ghost.h);
                let found = inside.then(|| resolve(slots, g, x, y)).flatten();
                self.target = found.map(|s| s.location.clone());
                self.target_at = found.map(|s| s.at.clone());
            }
            Some(b) => {
                if inside && !b.fixed {
                    b.move_to(x, y);
                } else {
                    b.snap = None;
                }
            }
        }
    }

    /// The canvas mid-drag for a block: the gap and its preview.
    pub fn frame(&self, cx: &Context, board: &Board) -> Option<Out<Frame>> {
        self.block.as_ref().map(|b| b.frame(cx, board))
    }

    /// `end(sx, sy)`: the edit the drop submits, if any.
    pub fn end(self, x: f64, y: f64, inside: bool, variables: &[String]) -> Option<PaletteEdit> {
        if let (Entry::Value { value, .. }, Some(location)) = (&self.entry, &self.target) {
            return Some(PaletteEdit::PutValue {
                location: location.clone(),
                value: value.clone(),
            });
        }
        if !inside {
            return None;
        }
        let gx = x - self.doc_origin.0 - self.offset.0;
        let gy = y - self.doc_origin.1 - self.offset.1;
        match (
            self.entry,
            self.block
                .and_then(|block| block.snap)
                .filter(|snap| !snap.target.is_empty()),
        ) {
            (Entry::Instruction(instruction), Some(snap)) => Some(PaletteEdit::InsertInstruction {
                variable_to_create: variable_to_create(&instruction, variables),
                strand_id: snap.target,
                path: snap.path,
                instruction,
                target_y: snap.target_y,
            }),
            (entry, _) => Some(entry.add_at(gx, gy, variables)),
        }
    }
}

/// Applies a palette drop to strands as JSON, for hosts that keep JSON. A
/// floating value isn't something JSON strands hold, so that is false, as
/// is an edit that no longer fits. `id` names a new strand.
pub fn apply(
    cx: &Context,
    strands: &mut Vec<Value>,
    variables: &mut Vec<String>,
    edit: &PaletteEdit,
    id: impl FnOnce() -> String,
) -> bool {
    let mut create = |name: &Option<String>| {
        if let Some(n) = name
            && !variables.contains(n)
        {
            variables.push(n.clone());
        }
    };
    match edit {
        PaletteEdit::InsertInstruction {
            strand_id,
            path,
            instruction,
            target_y,
            variable_to_create,
        } => {
            let Some((last, base)) = path.split_last() else {
                return false;
            };
            let list = match strand_id.strip_prefix("@reporter-branch:") {
                // A reporter's branch: the list in its value's `branches`.
                Some(json) => {
                    let Ok(b) = serde_json::from_str::<Branch>(json) else {
                        return false;
                    };
                    crate::value_drag::slot_mut(cx, strands, &b.location)
                        .and_then(|v| v.get_mut("branches")?.get_mut(b.slot)?.as_array_mut())
                }
                None => strands
                    .iter_mut()
                    .find(|s| str_of(s, "id") == strand_id)
                    .and_then(|s| {
                        if let Some(y) = target_y {
                            s["y"] = (*y).into();
                        }
                        s.get_mut("instructions")?.as_array_mut()
                    }),
            };
            let Some(list) = list.and_then(|l| crate::drag::list_mut(cx, l, base)) else {
                return false;
            };
            let at = last.index.min(list.len());
            list.insert(at, instruction.clone());
            create(variable_to_create);
            true
        }
        PaletteEdit::AddStrand {
            x,
            y,
            instruction,
            variable_to_create,
        } => {
            strands.push(
                serde_json::json!({"id": id(), "x": x, "y": y, "instructions": [instruction]}),
            );
            create(variable_to_create);
            true
        }
        PaletteEdit::PutValue { location, value } => {
            match crate::value_drag::slot_mut(cx, strands, location) {
                Some(v) => {
                    let old = v.clone();
                    let mut value = value.clone();
                    // The slot's own value comes back when this one leaves.
                    if let Some(o) = value.as_object_mut()
                        && !old.is_null()
                        && !matches!(str_of(&old, "kind"), "Op" | "Var" | "Param" | "Call")
                    {
                        o.insert("saved".into(), old);
                    }
                    *v = value;
                    true
                }
                None => false,
            }
        }
        PaletteEdit::CreateFloatingValue { .. } => false,
    }
}

/// `ValueChip.branchId`, read back.
#[derive(Deserialize)]
struct Branch {
    location: Location,
    slot: usize,
}
