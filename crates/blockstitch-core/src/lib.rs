#![doc = include_str!("../README.md")]

pub mod diagnostics;
pub mod editor;
pub mod execution;
pub mod graph;
pub mod sources;
pub mod value;

pub use graph::{
    BlockGraph, BlockKind, Body, Connector, DictDef, DictEntry, DictItem, DictStore, Instruction,
    ListDef, ListItem, ListStore,
};
pub use value::{Evaluated, Op, Value};
