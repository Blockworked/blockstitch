//! Canvas gestures whose payloads every host spells the same way, turned
//! into the typed [`EditCommand`] they run. Hosts run the command through
//! their own undo and save through [`CanvasEdit::run`].

use crate::editor::{
    EditCommand, EditError, EditOutcome, InstructionDestination, PathStep, ValueDestination,
    ValueLocation,
};
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

/// The commands [`canvas_edit`] translates.
pub const CANVAS_EDIT_COMMANDS: &[&str] = &[
    "remove_instruction",
    "duplicate_instruction",
    "edit_value_field",
    "move_value",
    "move_instructions",
];

/// The argument keys each of [`CANVAS_EDIT_COMMANDS`] reads, for a host's
/// check that its canvas sends nothing that goes unread.
pub const CANVAS_EDIT_ARGS: &[(&str, &[&str])] = &[
    ("remove_instruction", &["strandId", "path", "count"]),
    ("duplicate_instruction", &["strandId", "path"]),
    ("edit_value_field", &["location", "text"]),
    ("move_value", &["from", "to", "x", "y", "originBlockId"]),
    (
        "move_instructions",
        &[
            "strandId",
            "path",
            "targetId",
            "targetPath",
            "targetY",
            "x",
            "y",
        ],
    ),
];

/// One gesture as a typed edit, plus how a refusal is answered.
#[derive(Debug, Clone)]
pub struct CanvasEdit<K> {
    pub command: EditCommand<K>,
    /// A refusal answers `null`, not an error: a trash drop or keystroke
    /// aimed at a block that is already gone is not the user's mistake.
    pub quiet: bool,
}

impl<K> CanvasEdit<K> {
    /// Runs the command through `edit` (the host's undo-and-save path) and
    /// gives the canvas its answer.
    pub fn run(
        self,
        edit: impl FnOnce(EditCommand<K>) -> Result<EditOutcome, EditError>,
    ) -> Result<Json, String> {
        match edit(self.command) {
            Ok(_) => Ok(Json::Null),
            Err(_) if self.quiet => Ok(Json::Null),
            Err(e) => Err(e.into()),
        }
    }
}

fn arg<T: DeserializeOwned>(args: &Json, name: &str) -> Result<T, String> {
    let value = args.get(name).cloned().unwrap_or(Json::Null);
    serde_json::from_value(value).map_err(|e| format!("invalid argument '{name}': {e}"))
}

/// The typed edit for `cmd`, or `None` when `cmd` isn't one of
/// [`CANVAS_EDIT_COMMANDS`]. `Err` names an argument the canvas got wrong.
pub fn canvas_edit<K>(cmd: &str, args: &Json) -> Option<Result<CanvasEdit<K>, String>> {
    let edit = |command, quiet| Ok(CanvasEdit { command, quiet });
    Some(match cmd {
        "remove_instruction" => (|| {
            let count: Option<usize> = arg(args, "count")?;
            let command = EditCommand::RemoveInstructions {
                strand_id: arg(args, "strandId")?,
                path: arg::<Vec<PathStep>>(args, "path")?,
                count: count.unwrap_or(1),
            };
            edit(command, true)
        })(),
        "duplicate_instruction" => (|| {
            let command = EditCommand::DuplicateInstruction {
                strand_id: arg(args, "strandId")?,
                path: arg::<Vec<PathStep>>(args, "path")?,
            };
            edit(command, false)
        })(),
        "edit_value_field" => (|| {
            let command = EditCommand::EditFieldText {
                location: arg(args, "location")?,
                text: arg(args, "text")?,
            };
            edit(command, true)
        })(),
        "move_value" => (|| {
            let to = match arg::<Option<ValueLocation>>(args, "to")? {
                Some(to) => ValueDestination::Slot(to),
                None => ValueDestination::Canvas {
                    x: arg::<Option<i32>>(args, "x")?.unwrap_or(0),
                    y: arg::<Option<i32>>(args, "y")?.unwrap_or(0),
                    origin_block_id: arg(args, "originBlockId")?,
                },
            };
            let command = EditCommand::MoveValue {
                from: arg(args, "from")?,
                to,
            };
            edit(command, false)
        })(),
        "move_instructions" => (|| {
            let to = match arg::<Option<String>>(args, "targetId")? {
                Some(strand_id) => InstructionDestination::Stack {
                    strand_id,
                    path: arg::<Vec<PathStep>>(args, "targetPath")?,
                    y: arg(args, "targetY")?,
                },
                None => InstructionDestination::Canvas {
                    x: arg::<Option<i32>>(args, "x")?.unwrap_or(0),
                    y: arg::<Option<i32>>(args, "y")?.unwrap_or(0),
                },
            };
            let command = EditCommand::MoveInstructions {
                strand_id: arg(args, "strandId")?,
                path: arg::<Vec<PathStep>>(args, "path")?,
                to,
            };
            edit(command, false)
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key an arm reads is listed, and nothing else.
    #[test]
    fn listed_args_match_what_each_arm_reads() {
        let source = include_str!("canvas_edit.rs");
        let body = &source[source.find("    Some(match cmd {").unwrap()..];
        let body = &body[..body.find("        _ => return None,").unwrap()];
        let names: Vec<&str> = CANVAS_EDIT_ARGS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, CANVAS_EDIT_COMMANDS);
        for (name, keys) in CANVAS_EDIT_ARGS {
            let start = body.find(&format!("\"{name}\" =>")).unwrap();
            let arm = &body[start..];
            let arm = &arm[..arm[1..]
                .find("\n        \"")
                .map_or(arm.len(), |end| end + 1)];
            let mut read: Vec<&str> = arm
                .match_indices("(args, \"")
                .map(|(at, m)| {
                    let rest = &arm[at + m.len()..];
                    &rest[..rest.find('"').unwrap()]
                })
                .collect();
            read.sort();
            let mut listed = keys.to_vec();
            listed.sort();
            assert_eq!(read, listed, "{name}");
        }
    }
}
