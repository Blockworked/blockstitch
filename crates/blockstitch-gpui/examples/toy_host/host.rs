//! The toy host from `docs/hosting.md`, behind the GPUI canvas: a four-block
//! vocabulary on `blockstitch-core`, and every canvas event turned into a
//! core edit, one undo step each.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_core::editor::{
    EditCommand, EditContext, History, PathStep, ValueDestination, ValueLocation,
};
use blockstitch_core::graph::{self, BlockGraph, BlockKind, InputValueType, Instruction, RefKind};
use blockstitch_core::value::Value;
use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas, TrashEdit};
use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::editor::StitchEditor;
use blockstitch_gpui::palette::StitchPalette;
use blockstitch_view::comments::NoteEdit;
use blockstitch_view::drag::Edit;
use blockstitch_view::menus::Sent;
use blockstitch_view::palette::Config;
use blockstitch_view::palette_drag::PaletteEdit;
use blockstitch_view::rows::{Registry, Row};
use blockstitch_view::snap::Step;
use blockstitch_view::value_drag::{Location, ValueEdit};
use gpui::{Context, Entity, KeyDownEvent, Render, Subscription, Window, div, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Hash, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Block {
    Start,
    Say {
        text: Value,
    },
    SetVariable {
        name: String,
        value: Value,
    },
    Repeat {
        count: Value,
        body: Vec<Instruction<Block>>,
    },
}

impl BlockKind for Block {
    fn visit_values_mut(&mut self, f: &mut dyn FnMut(&mut Value, InputValueType)) {
        match self {
            Block::Say { text } => f(text, InputValueType::Any),
            Block::SetVariable { value, .. } => f(value, InputValueType::Any),
            Block::Repeat { count, .. } => f(count, InputValueType::Any),
            Block::Start => {}
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, Block::Start)
    }
    fn body(&self, slot: u8) -> Option<&Vec<Instruction<Block>>> {
        match (self, slot) {
            (Block::Repeat { body, .. }, 0) => Some(body),
            _ => None,
        }
    }
    fn body_mut(&mut self, slot: u8) -> Option<&mut Vec<Instruction<Block>>> {
        match (self, slot) {
            (Block::Repeat { body, .. }, 0) => Some(body),
            _ => None,
        }
    }
    fn value_slot_mut(&mut self, field: &str) -> Option<&mut Value> {
        match (self, field) {
            (Block::Say { text }, "SayText") => Some(text),
            (Block::SetVariable { value, .. }, "SetVariableValue") => Some(value),
            (Block::Repeat { count, .. }, "RepeatCount") => Some(count),
            _ => None,
        }
    }
    fn visit_refs_mut(&mut self, f: &mut dyn FnMut(RefKind, &mut String)) {
        if let Block::SetVariable { name, .. } = self {
            f(RefKind::Variable, name);
        }
    }
}

/// The rows `registerRows` gets in hosting.md (SetVariable is built in).
pub fn rows() -> HashMap<String, Row> {
    serde_json::from_value(json!({
        "Start": { "shape": "header", "head": [{ "kind": "label", "text": "when started" }] },
        "Say": { "icon": "message-square", "head": [{ "kind": "label", "text": "say" }, { "kind": "value", "field": "SayText", "key": "text" }] },
        "Repeat": { "icon": "repeat", "head": [{ "kind": "label", "text": "repeat" }, { "kind": "value", "field": "RepeatCount", "key": "count" }], "mouths": ["body"] }
    }))
    .expect("rows")
}

pub type Graph = BlockGraph<Block>;

pub struct Host {
    pub graph: Graph,
    pub history: History<Graph>,
}

impl Default for Host {
    fn default() -> Self {
        let mut graph = Graph::new();
        graph.create_variable("score").unwrap();
        graph.add_strand(
            40,
            40,
            vec![
                Instruction::new(Block::Start),
                Instruction::new(Block::Repeat {
                    count: Value::number(3.0),
                    body: vec![Instruction::new(Block::Say {
                        text: Value::text("Hello!"),
                    })],
                }),
            ],
        );
        Self {
            graph,
            history: History::new(100),
        }
    }
}

fn path(steps: &[Step]) -> Vec<PathStep> {
    steps
        .iter()
        .map(|s| PathStep {
            index: s.index,
            slot: s.slot.map(|n| n as u8),
        })
        .collect()
}

fn location(l: &Location) -> Result<ValueLocation, String> {
    serde_json::from_value(serde_json::to_value(l).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

fn value(v: &serde_json::Value) -> Result<Value, String> {
    graph::from_frontend(v.clone()).map_err(|e| e.to_string())
}

fn at(x: f64, y: f64) -> (i32, i32) {
    (x.round() as i32, y.round() as i32)
}

impl Host {
    /// The palette's config: our four blocks and the document's variables.
    pub fn config(&self) -> Config {
        serde_json::from_value(json!({
            "instructionTypes": ["Start", "Say", "SetVariable", "Repeat"],
            "variables": self.document().variables,
            "prefabs": {
                "Say": { "text": { "kind": "Text", "value": "Hello!" } },
                "Repeat": { "count": { "kind": "Number", "value": 10 }, "body": [] }
            }
        }))
        .expect("config")
    }

    /// What the canvas shows, through `to_frontend`.
    pub fn document(&self) -> Document {
        let wire = graph::to_frontend(&self.graph).expect("wire");
        let list = |k: &str| wire[k].as_array().cloned().unwrap_or_default();
        Document {
            strands: list("strands"),
            comments: serde_json::from_value(wire["comments"].clone()).unwrap_or_default(),
            floating: serde_json::from_value(wire["floating_values"].clone()).unwrap_or_default(),
            variables: self
                .graph
                .variables
                .iter()
                .map(|v| v.name.clone())
                .collect(),
            lists: self.graph.lists.iter().map(|l| l.name.clone()).collect(),
            ..Default::default()
        }
    }

    /// One gesture through `EditCommand`, as hosting.md's `run`.
    fn run(&mut self, cmd: EditCommand<Block>) -> Result<bool, String> {
        let prepared = self
            .graph
            .prepare_edit(cmd, &EditContext::default())
            .map_err(String::from)?;
        if prepared.changes() {
            self.history
                .checkpoint(self.graph.clone(), prepared.coalesce().cloned());
        }
        Ok(self.graph.commit_edit(prepared).changed)
    }

    /// A structural edit with no command of its own: one undo step if it changed anything.
    fn step(&mut self, f: impl FnOnce(&mut Graph) -> Result<(), String>) -> Result<bool, String> {
        let before = self.graph.clone();
        let result = f(&mut self.graph);
        if result.is_err() {
            self.graph = before;
            return result.map(|_| false);
        }
        let changed = self.graph != before;
        if changed {
            self.history.push(before);
        }
        Ok(changed)
    }

    /// Applies what the canvas asked for. `Ok(true)` means the document changed.
    pub fn apply(&mut self, ev: &CanvasEvent) -> Result<bool, String> {
        match ev {
            CanvasEvent::Edit(edit) => self.edit(edit),
            CanvasEvent::Value(edit) => self.value_edit(edit),
            CanvasEvent::Palette(edit) => self.palette(edit),
            CanvasEvent::Trash(edit) => self.trash(edit),
            CanvasEvent::Note(edit) => self.step(|g| {
                match edit {
                    NoteEdit::CommentMoved { comment, x, y } => {
                        let (x, y) = at(*x, *y);
                        g.move_comment(comment, x, y);
                    }
                    NoteEdit::CommentCollapseChanged { comment, collapsed } => {
                        g.set_comment_collapsed(comment, *collapsed);
                    }
                    NoteEdit::CommentEdited { comment, text } => {
                        g.set_comment_text(comment, text.clone());
                    }
                }
                Ok(())
            }),
            CanvasEvent::Menu(sent) => self.menu(sent),
            CanvasEvent::InstructionEdited(edit) => self.step(|graph| {
                let instruction =
                    graph::from_frontend(edit.instruction.clone()).map_err(|e| e.to_string())?;
                graph.replace_instruction(&edit.strand, &path(&edit.path), instruction);
                Ok(())
            }),
            CanvasEvent::Collection(_)
            | CanvasEvent::KeyCaptureRequested(_)
            | CanvasEvent::BreakpointClicked(_)
            | CanvasEvent::MarkClicked(_)
            | CanvasEvent::PaletteDragStarted { .. }
            | CanvasEvent::PaletteDragMoved(_)
            | CanvasEvent::PaletteDragEnded(_)
            | CanvasEvent::PaletteDragCanceled
            | CanvasEvent::RunBranchRequested { .. }
            | CanvasEvent::PieceActionRequested { .. }
            | CanvasEvent::PickRequested(_) => Ok(false),
        }
    }

    fn trash(&mut self, edit: &TrashEdit) -> Result<bool, String> {
        match edit {
            TrashEdit::RemoveStrand { strand_id } => self.step(|g| {
                g.remove_strand(strand_id);
                Ok(())
            }),
            TrashEdit::RemoveInstructions {
                strand_id,
                path: p,
                count,
            } => self.run(EditCommand::RemoveInstructions {
                strand_id: strand_id.clone(),
                path: path(p),
                count: *count,
            }),
            TrashEdit::RemoveFloatingValue { floating_id } => self.step(|g| {
                g.remove_floating_value(floating_id);
                Ok(())
            }),
            TrashEdit::TakeValue { location: l } => {
                let l = location(l)?;
                self.step(|g| {
                    g.take_value(&l);
                    Ok(())
                })
            }
        }
    }

    fn edit(&mut self, edit: &Edit) -> Result<bool, String> {
        match edit {
            Edit::StrandMoved { strand, x, y } => self.step(|g| {
                let (x, y) = at(*x, *y);
                g.move_strand(strand, x, y);
                Ok(())
            }),
            Edit::InstructionSplit {
                strand,
                path: p,
                x,
                y,
            } => self.step(|g| {
                let (x, y) = at(*x, *y);
                g.split_strand(strand, &path(p), x, y).map(|_| ())
            }),
            Edit::StrandsMerged {
                strand,
                target,
                path: p,
                ..
            } => self.step(|g| g.merge_strand(strand, target, &path(p))),
            Edit::TailMerged {
                strand,
                path: p,
                target,
                target_path,
                ..
            } => self.step(|g| g.merge_tail(strand, &path(p), target, &path(target_path))),
            Edit::Outside { .. } => Ok(false),
        }
    }

    fn value_edit(&mut self, edit: &ValueEdit) -> Result<bool, String> {
        match edit {
            ValueEdit::ValueMoveRequested {
                from,
                to,
                x,
                y,
                origin,
            } => {
                let to = match to {
                    Some(to) => ValueDestination::Slot(location(to)?),
                    None => {
                        let (x, y) = at(*x, *y);
                        let origin_block_id = (!origin.is_empty()).then(|| origin.clone());
                        ValueDestination::Canvas {
                            x,
                            y,
                            origin_block_id,
                        }
                    }
                };
                self.run(EditCommand::MoveValue {
                    from: location(from)?,
                    to,
                })
            }
            ValueEdit::FloatingValueMoved { floating, x, y } => self.step(|g| {
                let (x, y) = at(*x, *y);
                g.move_floating_value(floating, x, y);
                Ok(())
            }),
            ValueEdit::ValueDragOutside { .. } => Ok(false),
            ValueEdit::ValueReplaced {
                location: l,
                value: replacement,
            } => {
                let (l, replacement) = (location(l)?, value(replacement)?);
                self.step(|g| {
                    let slot = g
                        .value_at_mut(&l)
                        .ok_or("The value changed. Reopen its settings.")?;
                    *slot = replacement;
                    Ok(())
                })
            }
            ValueEdit::ValueEdited { location: l, text } => self.run(EditCommand::EditFieldText {
                location: location(l)?,
                text: text.clone(),
            }),
        }
    }

    fn palette(&mut self, edit: &PaletteEdit) -> Result<bool, String> {
        let instruction = |v: &serde_json::Value| -> Result<Instruction<Block>, String> {
            let mut v = v.clone();
            // A palette entry's id is a placeholder: the core gives a fresh one.
            if let Some(o) = v.as_object_mut() {
                o.remove("id");
            }
            graph::from_frontend::<Instruction<Block>>(v).map_err(|e| e.to_string())
        };
        let create = |g: &mut Graph, name: &Option<String>| {
            if let Some(n) = name
                && !g.variables.iter().any(|v| &v.name == n)
            {
                let _ = g.create_variable(n);
            }
        };
        match edit {
            PaletteEdit::InsertInstruction {
                strand_id,
                path: p,
                instruction: i,
                variable_to_create,
                ..
            } => {
                let i = instruction(i)?;
                self.step(|g| {
                    create(g, variable_to_create);
                    g.insert_instruction(strand_id, &path(p), i).map(|_| ())
                })
            }
            PaletteEdit::AddStrand {
                x,
                y,
                instruction: i,
                variable_to_create,
            } => {
                let i = instruction(i)?;
                self.step(|g| {
                    create(g, variable_to_create);
                    let (x, y) = at(*x, *y);
                    g.add_strand(x, y, vec![i]);
                    Ok(())
                })
            }
            PaletteEdit::PutValue {
                location: l,
                value: v,
            } => {
                let (l, v) = (location(l)?, value(v)?);
                self.step(|g| {
                    g.put_value(&l, v);
                    Ok(())
                })
            }
            PaletteEdit::CreateFloatingValue {
                x,
                y,
                value: v,
                origin_block_id,
            } => {
                let v = value(v)?;
                self.step(|g| {
                    let (x, y) = at(*x, *y);
                    g.add_floating_value(x, y, v, origin_block_id.clone());
                    Ok(())
                })
            }
        }
    }

    fn menu(&mut self, sent: &Sent) -> Result<bool, String> {
        match sent {
            Sent::InstructionDuplicated {
                strand, path: p, ..
            } => self.run(EditCommand::DuplicateInstruction {
                strand_id: strand.clone(),
                path: path(p),
            }),
            Sent::InstructionRemoved { strand, path: p } => {
                self.run(EditCommand::RemoveInstructions {
                    strand_id: strand.clone(),
                    path: path(p),
                    count: 1,
                })
            }
            Sent::CommentRemoved { comment } => self.step(|g| {
                g.remove_comment(comment);
                Ok(())
            }),
            Sent::FloatingValueRemoved { floating } => self.step(|g| {
                g.remove_floating_value(floating);
                Ok(())
            }),
            Sent::CanvasNoteRequested { x, y } => self.step(|g| {
                g.add_comment(*x as i32, *y as i32, String::new(), None);
                Ok(())
            }),
            Sent::ClearRequested => self.step(|g| {
                g.clear_strands();
                Ok(())
            }),
            _ => Ok(false),
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo(self.graph.clone()) {
            Some(g) => {
                self.graph = g;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo(self.graph.clone()) {
            Some(g) => {
                self.graph = g;
                true
            }
            None => false,
        }
    }
}

/// The window's root: the editor, the host behind it, and undo keys.
pub struct ToyHost {
    pub host: Host,
    pub editor: Entity<StitchEditor>,
    _events: Subscription,
}

impl ToyHost {
    pub fn new(dark: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let host = Host::default();
        let mut registry = Registry::default();
        registry.register_rows(rows());
        let registry = Rc::new(registry);
        let kit = Rc::new(Kit::new(cx, dark, None, vec![]));
        let palette = cx
            .new(|cx| StitchPalette::new(kit.clone(), registry.clone(), host.config(), window, cx));
        let doc = host.document();
        let canvas = cx.new(|cx| {
            StitchCanvas::new(kit.clone(), registry, doc, (800.0, 640.0), (0.0, 0.0), cx)
        });
        let editor = cx.new(|cx| StitchEditor::new(kit, palette, canvas, cx));
        let events = cx.subscribe(&editor, |this, _, ev: &CanvasEvent, cx| {
            let result = this.host.apply(ev);
            if matches!(ev, CanvasEvent::Palette(_)) {
                let canvas = this.editor.read(cx).canvas.clone();
                canvas.update(cx, |canvas, cx| {
                    if let Some(id) = canvas.pending_palette_drop() {
                        canvas.reply_to_palette_drop(id, matches!(result, Ok(true)), cx);
                    }
                });
            }
            match result {
                Ok(true) => this.publish(cx),
                Ok(false) => {}
                // The canvas already settled back; say why in the log.
                Err(e) => eprintln!("refused: {e}"),
            }
        });
        Self {
            host,
            editor,
            _events: events,
        }
    }

    /// Hands the canvas and the palette the document as it is now.
    pub fn publish(&mut self, cx: &mut Context<Self>) {
        let doc = self.host.document();
        let config = self.host.config();
        let editor = self.editor.read(cx);
        let (canvas, palette) = (editor.canvas.clone(), editor.palette.clone());
        canvas.update(cx, |c, cx| {
            c.set_document(doc);
            cx.notify();
        });
        palette.update(cx, |p, cx| {
            p.config = config;
            cx.notify();
        });
    }

    fn key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if !k.modifiers.secondary(cx) {
            return;
        }
        let done = match (k.key.as_str(), k.modifiers.shift) {
            ("z", false) => self.host.undo(),
            ("z", true) | ("y", false) => self.host.redo(),
            _ => return,
        };
        if done {
            self.publish(cx);
        }
        cx.stop_propagation();
    }
}

impl Render for ToyHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_key_down(cx.listener(Self::key))
            .child(self.editor.clone())
    }
}
