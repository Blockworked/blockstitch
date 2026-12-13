//! The editing layer: addressing, undo history, and every mutation a
//! canvas gesture performs on a [`crate::graph::BlockGraph`].

mod branch_edit;
mod canvas_edit;
mod command;
mod history;
mod location;
mod ops;
mod path;
mod reporter_branch;

pub use branch_edit::{BRANCH_COMMANDS, BranchCodec, CANVAS_ARG_KEYS};
pub use canvas_edit::{CANVAS_EDIT_ARGS, CANVAS_EDIT_COMMANDS, CanvasEdit, canvas_edit};
pub use command::{
    BufferEffect, Created, EditCommand, EditContext, EditError, EditOutcome,
    InstructionDestination, NumberSpelling, PreparedEdit, ValueDestination, apply_buffer_effects,
};
pub use history::{EditSession, History};
pub use location::{
    ValueBuffers, ValueLocation, drop_strand_buffers, prune_value_buffers, retain_live_buffers,
};
pub use ops::{ValueEdit, apply_value_kind, connector_error, misplaced_connector};
pub use path::{InstrPath, PathStep, resolve_body, resolve_body_mut};
pub use reporter_branch::{
    BranchArgKeys, BranchReader, OpenBranches, REPORTER_BRANCH_PREFIX, reporter_branch_ids,
    targets_reporter_branch,
};
