//! Dragging a palette entry onto the canvas, ported from
//! `PaletteDragController.qml`: a block snaps into strands as a canvas drag
//! does, a value targets the slot nearest its ghost, and the drop becomes one
//! edit for the host. `tests/palette_drag.rs` holds it to a trace of the real
//! controller. Points are in view coordinates, with document (0, 0) at the
//! board's `origin`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::drag::{BlockDrag, Board, Frame};
use crate::layout::{ChipOptions, Context, DEFAULT_VARIABLE, Node, Out, js_round, str_of};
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
}

/// `BlockRegistry.variableToCreate`: the default variable a dropped block
/// names, when the document doesn't have it yet.
pub fn variable_to_create(instruction: &Value, variables: &[String]) -> Option<String> {
    let fields: &[&str] = match str_of(instruction, "type") {
        "SetVariable" | "ChangeVariable" => &["name"],
        _ => &[],
    };
    (fields
        .iter()
        .any(|k| str_of(instruction, k) == DEFAULT_VARIABLE)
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
    /// The slot a value would drop into.
    pub target: Option<Location>,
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
        let ghost = match &entry {
            Entry::Instruction(_) => {
                // The ghost shows the palette's own block, before its new id.
                let shown = spec.get("instruction").cloned().unwrap_or(Value::Null);
                cx.block(&shown)?
            }
            Entry::Value { value, .. } => cx.chip(
                value,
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
        Ok(Some(Self {
            entry,
            offset,
            ghost,
            at: (0.0, 0.0),
            block,
            target: None,
            doc_origin: board.origin,
        }))
    }

    /// `move(sx, sy)`: `slots` are the canvas's value slots, and `inside`
    /// says whether the pointer is over the canvas.
    pub fn move_to(&mut self, slots: &[SlotRect], x: f64, y: f64, inside: bool) {
        self.at = (x - self.offset.0, y - self.offset.1);
        match &mut self.block {
            None => {
                let g = (self.at.0, self.at.1, self.ghost.w, self.ghost.h);
                self.target = inside
                    .then(|| resolve(slots, g, x, y))
                    .flatten()
                    .map(|s| s.location.clone());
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
        let gx = js_round(x - self.doc_origin.0 - self.offset.0);
        let gy = js_round(y - self.doc_origin.1 - self.offset.1);
        match self.entry {
            Entry::Value { value, origin } => Some(PaletteEdit::CreateFloatingValue {
                x: gx,
                y: gy,
                value,
                origin_block_id: origin,
            }),
            Entry::Instruction(instruction) => {
                let variable_to_create = variable_to_create(&instruction, variables);
                match self
                    .block
                    .and_then(|b| b.snap)
                    .filter(|s| !s.target.is_empty())
                {
                    Some(s) => Some(PaletteEdit::InsertInstruction {
                        strand_id: s.target,
                        path: s.path,
                        instruction,
                        target_y: s.target_y,
                        variable_to_create,
                    }),
                    None => Some(PaletteEdit::AddStrand {
                        x: gx,
                        y: gy,
                        instruction,
                        variable_to_create,
                    }),
                }
            }
        }
    }
}
