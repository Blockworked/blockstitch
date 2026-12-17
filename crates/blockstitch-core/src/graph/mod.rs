//! The document model: what a canvas holds, and the block vocabulary hook
//! a host app fills in.

mod block;
mod body;
mod canvas;
mod dicts;
mod document;
mod fragment;
mod instruction;
mod lists;
mod wire;

pub use block::{
    BlockDef, BlockPiece, BlockShape, InputChoice, InputUi, InputValueType, default_block_color,
    normalize_block_color, normalize_block_icon,
};
pub use body::Body;
pub use canvas::{Comment, FloatingValue, Strand, VariableDef};
pub use dicts::{
    DictDef, DictEntry, DictItem, DictStore, dict_lookup, dict_remove, dict_reporter_name_index,
    dict_set, dict_to_json, is_dict_reporter, parse_json_object, rename_dict_in_value,
    resolve_dict_reporter, resolve_dict_reporters,
};
pub use document::BlockGraph;
pub use fragment::{Fragment, IdMap};
pub use instruction::{BlockKind, Connector, Instruction, RefKind};
pub use lists::{
    ListDef, ListItem, ListStore, is_list_reporter, list_index, list_reporter_name_index,
    list_to_json, parse_json_array, rename_list_in_value, resolve_list_reporter,
    resolve_list_reporters,
};
pub use wire::{from_frontend, to_frontend};

/// Ids for everything on the canvas - a bare uuid by default, since they only
/// have to be unique within one document. See [`crate::sources`].
pub fn new_id() -> String {
    crate::sources::new_id()
}
