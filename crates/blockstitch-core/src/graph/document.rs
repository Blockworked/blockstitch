//! [`BlockGraph`] - everything one canvas holds, and the structural
//! operations over it.

use crate::graph::block::{BlockDef, BlockPiece, BlockShape, InputValueType};
use crate::graph::canvas::{Comment, FloatingValue, Strand, VariableDef};
use crate::graph::dicts::{DictDef, DictEntry, rename_dict_in_value};
use crate::graph::instruction::{BlockKind, Instruction};
use crate::graph::lists::{ListDef, ListItem, rename_list_in_value};
use crate::graph::new_id;
use crate::value::{Evaluated, Value};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One block-editor canvas: its instruction stacks, the value blocks and
/// notes parked around them, its variables, and its custom blocks. A host's
/// own document type owns one rather than re-declaring the five collections;
/// `#[serde(flatten)]` on that field keeps the wire format flat.
// Equality only adds a pointer shortcut, so the derived hash still agrees.
#[allow(clippy::derived_hash_with_manual_eq)]
#[derive(Debug, Clone, Hash, Serialize, Deserialize)]
#[serde(bound(
    serialize = "K: Serialize",
    deserialize = "K: Deserialize<'de> + Clone"
))]
pub struct BlockGraph<K> {
    /// Shared between copies: cloning the graph bumps one count per strand,
    /// and a write copies only the strand it touches (see [`Self::strand_mut`]).
    #[serde(default = "Vec::new")]
    pub strands: Vec<Arc<Strand<K>>>,
    /// Value blocks parked on open canvas - see [`FloatingValue`].
    #[serde(default)]
    pub floating_values: Vec<FloatingValue>,
    /// Floating/attached notes - see [`Comment`].
    #[serde(default)]
    pub comments: Vec<Comment>,
    /// User-declared document-wide variables - see [`VariableDef`].
    #[serde(default)]
    pub variables: Vec<VariableDef>,
    /// User-declared document-wide lists - see [`ListDef`].
    #[serde(default)]
    pub lists: Vec<ListDef>,
    /// User-declared document-wide dicts - see [`DictDef`].
    #[serde(default)]
    pub dicts: Vec<DictDef>,
    /// User-defined custom blocks - see [`BlockDef`]. Each def's body lives
    /// in its own header strand within `strands`.
    #[serde(default)]
    pub block_defs: Vec<BlockDef>,
}

// A strand two snapshots share is equal without a walk.
impl<K: PartialEq> PartialEq for BlockGraph<K> {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            strands,
            floating_values,
            comments,
            variables,
            lists,
            dicts,
            block_defs,
        } = self;
        strands.len() == other.strands.len()
            && strands
                .iter()
                .zip(&other.strands)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
            && *floating_values == other.floating_values
            && *comments == other.comments
            && *variables == other.variables
            && *lists == other.lists
            && *dicts == other.dicts
            && *block_defs == other.block_defs
    }
}

impl<K> Default for BlockGraph<K> {
    fn default() -> Self {
        Self {
            strands: Vec::new(),
            floating_values: Vec::new(),
            comments: Vec::new(),
            variables: Vec::new(),
            lists: Vec::new(),
            dicts: Vec::new(),
            block_defs: Vec::new(),
        }
    }
}

impl<K> BlockGraph<K> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn strand(&self, id: &str) -> Option<&Strand<K>> {
        self.strands.iter().find(|s| s.id == id).map(|s| &**s)
    }

    /// The strand, writable. Copies it first if a snapshot still shares it.
    pub fn strand_mut(&mut self, id: &str) -> Option<&mut Strand<K>>
    where
        K: Clone,
    {
        self.strands
            .iter_mut()
            .find(|s| s.id == id)
            .map(Arc::make_mut)
    }

    /// Every strand, writable. Copies each one a snapshot still shares, so
    /// prefer [`Self::strand_mut`] when only one changes.
    pub fn strands_mut(&mut self) -> impl Iterator<Item = &mut Strand<K>>
    where
        K: Clone,
    {
        self.strands.iter_mut().map(Arc::make_mut)
    }

    /// Adds a strand at the end.
    pub fn push_strand(&mut self, strand: Strand<K>) {
        self.strands.push(Arc::new(strand));
    }

    pub fn floating_value(&self, id: &str) -> Option<&FloatingValue> {
        self.floating_values.iter().find(|f| f.id == id)
    }

    pub fn floating_value_mut(&mut self, id: &str) -> Option<&mut FloatingValue> {
        self.floating_values.iter_mut().find(|f| f.id == id)
    }

    pub fn comment_mut(&mut self, id: &str) -> Option<&mut Comment> {
        self.comments.iter_mut().find(|c| c.id == id)
    }

    pub fn block_def(&self, id: &str) -> Option<&BlockDef> {
        self.block_defs.iter().find(|b| b.id == id)
    }

    pub fn block_def_mut(&mut self, id: &str) -> Option<&mut BlockDef> {
        self.block_defs.iter_mut().find(|b| b.id == id)
    }

    /// Writes live runtime variable values back into `variables` - called
    /// before the document is saved, once a run finishes.
    pub fn sync_variables_from(&mut self, values: &HashMap<String, Evaluated>) {
        for var in &mut self.variables {
            if let Some(v) = values.get(&var.name) {
                var.value = v.clone();
            }
        }
    }

    /// Declared variables and their persisted values, as the runtime store
    /// wants them.
    pub fn variable_values(&self) -> HashMap<String, Evaluated> {
        self.variables
            .iter()
            .map(|v| (v.name.clone(), v.value.clone()))
            .collect()
    }

    /// Declares a variable starting at `0`, returning its trimmed name.
    pub fn create_variable(&mut self, name: &str) -> Result<String, String> {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err("Variable name can't be empty".to_string());
        }
        if self.variables.iter().any(|v| v.name == trimmed) {
            return Err(format!("A variable named \"{trimmed}\" already exists"));
        }
        self.variables.push(VariableDef {
            name: trimmed.clone(),
            value: Evaluated::Number(0.0),
        });
        Ok(trimmed)
    }

    /// Sets a declared variable's stored value.
    pub fn set_variable_value(&mut self, name: &str, value: Evaluated) -> Result<(), String> {
        let var = self
            .variables
            .iter_mut()
            .find(|v| v.name == name)
            .ok_or_else(|| format!("There's no variable named \"{name}\""))?;
        var.value = value;
        Ok(())
    }

    /// Removes `name` from the declared variables. Existing references are
    /// left in place - `Value::resolve_vars` defaults an unknown name to `0`.
    pub fn remove_variable(&mut self, name: &str) {
        self.variables.retain(|v| v.name != name);
    }

    /// Declared lists and their persisted items, as a runtime store wants them.
    pub fn list_values(&self) -> HashMap<String, Vec<ListItem>> {
        self.lists
            .iter()
            .map(|list| (list.name.clone(), list.items.clone()))
            .collect()
    }

    /// Writes live runtime list contents back into their declared lists.
    pub fn sync_lists_from(&mut self, values: &HashMap<String, Vec<ListItem>>) {
        for list in &mut self.lists {
            if let Some(items) = values.get(&list.name) {
                list.items = items.clone();
            }
        }
    }

    /// Declares a list starting empty, returning its trimmed name.
    pub fn create_list(&mut self, name: &str) -> Result<String, String> {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err("List name can't be empty".to_string());
        }
        if self.lists.iter().any(|list| list.name == trimmed) {
            return Err(format!("A list named \"{trimmed}\" already exists"));
        }
        self.lists.push(ListDef {
            name: trimmed.clone(),
            items: Vec::new(),
            editor_visible: false,
            editor_x: 0,
            editor_y: 0,
        });
        Ok(trimmed)
    }

    /// Removes `name` from the declared lists. Existing references are left
    /// in place - reporters on an unknown list read as empty.
    pub fn remove_list(&mut self, name: &str) {
        self.lists.retain(|list| list.name != name);
    }

    /// Replaces a list's items. `ListItem` is literal-only by construction,
    /// which enforces the literal-only list contract.
    pub fn set_list_items(&mut self, name: &str, items: Vec<ListItem>) -> Result<(), String> {
        let Some(list) = self.lists.iter_mut().find(|list| list.name == name) else {
            return Err("List not found".to_string());
        };
        list.items = items;
        Ok(())
    }

    /// Saves whether a list's editable canvas monitor is open and where it sits.
    pub fn set_list_editor_state(
        &mut self,
        name: &str,
        visible: bool,
        x: i32,
        y: i32,
    ) -> Result<(), String> {
        let Some(list) = self.lists.iter_mut().find(|list| list.name == name) else {
            return Err("List not found".to_string());
        };
        list.editor_visible = visible;
        list.editor_x = x.max(0);
        list.editor_y = y.max(0);
        Ok(())
    }

    /// Declared dicts and their persisted entries, as a runtime store wants them.
    pub fn dict_values(&self) -> HashMap<String, Vec<DictEntry>> {
        self.dicts
            .iter()
            .map(|dict| (dict.name.clone(), dict.entries.clone()))
            .collect()
    }

    /// Writes live runtime dict contents back into their declared dicts.
    pub fn sync_dicts_from(&mut self, values: &HashMap<String, Vec<DictEntry>>) {
        for dict in &mut self.dicts {
            if let Some(entries) = values.get(&dict.name) {
                dict.entries = entries.clone();
            }
        }
    }

    /// Declares a dict starting empty, returning its trimmed name.
    pub fn create_dict(&mut self, name: &str) -> Result<String, String> {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err("Dict name can't be empty".to_string());
        }
        if self.dicts.iter().any(|dict| dict.name == trimmed) {
            return Err(format!("A dict named \"{trimmed}\" already exists"));
        }
        self.dicts.push(DictDef {
            name: trimmed.clone(),
            entries: Vec::new(),
            editor_visible: false,
            editor_x: 0,
            editor_y: 0,
        });
        Ok(trimmed)
    }

    /// Removes `name` from the declared dicts. Existing references are left
    /// in place - reporters on an unknown dict read as empty.
    pub fn remove_dict(&mut self, name: &str) {
        self.dicts.retain(|dict| dict.name != name);
    }

    /// Replaces a dict's entries. `DictEntry` values are literal-only by
    /// construction, which enforces the literal-only dict contract.
    pub fn set_dict_entries(&mut self, name: &str, entries: Vec<DictEntry>) -> Result<(), String> {
        let Some(dict) = self.dicts.iter_mut().find(|dict| dict.name == name) else {
            return Err("Dict not found".to_string());
        };
        dict.entries = entries;
        Ok(())
    }

    /// Saves whether a dict's editable canvas monitor is open and where it sits.
    pub fn set_dict_editor_state(
        &mut self,
        name: &str,
        visible: bool,
        x: i32,
        y: i32,
    ) -> Result<(), String> {
        let Some(dict) = self.dicts.iter_mut().find(|dict| dict.name == name) else {
            return Err("Dict not found".to_string());
        };
        dict.editor_visible = visible;
        dict.editor_x = x.max(0);
        dict.editor_y = y.max(0);
        Ok(())
    }
}

impl<K: BlockKind> BlockGraph<K> {
    /// Every instruction on the canvas, nested ones included.
    pub fn walk_instructions(&self, f: &mut dyn FnMut(&Instruction<K>)) {
        for strand in &self.strands {
            for ins in &strand.instructions {
                ins.walk(&mut *f);
            }
        }
    }

    /// Mutable counterpart to [`BlockGraph::walk_instructions`].
    pub fn walk_instructions_mut(&mut self, f: &mut dyn FnMut(&mut Instruction<K>)) {
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.walk_mut(&mut *f);
            }
        }
    }

    /// Every value anywhere in the document - inside instructions (nested
    /// ones included) and parked on open canvas.
    pub fn visit_values_mut(&mut self, f: &mut dyn FnMut(&mut Value, InputValueType)) {
        self.walk_instructions_mut(&mut |ins| ins.kind.visit_values_mut(&mut *f));
        for floating in &mut self.floating_values {
            f(&mut floating.value, InputValueType::Any);
        }
    }

    /// The strand holding `block_id`'s body.
    pub fn block_body(&self, block_id: &str) -> Option<&Strand<K>> {
        self.strands
            .iter()
            .find(|s| s.block_header_id() == Some(block_id))
            .map(|s| &**s)
    }

    /// Every instruction id reachable from any strand, nested ones included
    /// - the "still alive" set comment attachments are checked against.
    pub fn instruction_ids(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        self.walk_instructions(&mut |ins| {
            out.insert(ins.id.clone());
        });
        out
    }

    /// Drops any comment attached to an instruction that no longer exists.
    /// Call after any mutation that can remove instructions or strands.
    pub fn prune_orphaned_comments(&mut self) {
        // The id walk costs a pass over every block, so skip it with nothing attached.
        if self.comments.iter().all(|c| c.attached_to.is_none()) {
            return;
        }
        let live = self.instruction_ids();
        self.comments
            .retain(|c| c.attached_to.as_deref().is_none_or(|id| live.contains(id)));
    }

    /// Renames a declared variable and every reference to it, returning the
    /// trimmed name. Renaming to its own current name is a no-op success.
    pub fn rename_variable(&mut self, old: &str, new: &str) -> Result<String, String> {
        let trimmed = new.trim().to_string();
        if trimmed.is_empty() {
            return Err("Variable name can't be empty".to_string());
        }
        if trimmed != old && self.variables.iter().any(|v| v.name == trimmed) {
            return Err(format!("A variable named \"{trimmed}\" already exists"));
        }
        let Some(var) = self.variables.iter_mut().find(|v| v.name == old) else {
            return Err("Variable not found".to_string());
        };
        if trimmed == old {
            return Ok(trimmed);
        }
        var.name = trimmed.clone();
        let new = trimmed.as_str();
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.rename_var(old, new);
            }
        }
        for floating in &mut self.floating_values {
            floating.value.rename_var(old, new);
        }
        Ok(trimmed)
    }

    /// Renames a declared list and every reference to it, returning the
    /// trimmed name. Renaming to its own current name is a no-op success.
    /// Command targets rename via [`BlockKind::visit_refs_mut`]; reporter
    /// name args rename inside every value tree.
    pub fn rename_list(&mut self, old: &str, new: &str) -> Result<String, String> {
        let trimmed = new.trim().to_string();
        if trimmed.is_empty() {
            return Err("List name can't be empty".to_string());
        }
        if trimmed != old && self.lists.iter().any(|list| list.name == trimmed) {
            return Err(format!("A list named \"{trimmed}\" already exists"));
        }
        let Some(list) = self.lists.iter_mut().find(|list| list.name == old) else {
            return Err("List not found".to_string());
        };
        if trimmed == old {
            return Ok(trimmed);
        }
        list.name = trimmed.clone();
        let new = trimmed.as_str();
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.rename_list(old, new);
            }
        }
        for floating in &mut self.floating_values {
            rename_list_in_value(&mut floating.value, old, new);
        }
        Ok(trimmed)
    }

    /// Renames a declared dict and every reference to it, returning the
    /// trimmed name. Renaming to its own current name is a no-op success.
    /// Command targets rename via [`BlockKind::visit_refs_mut`]; reporter
    /// name args rename inside every value tree.
    pub fn rename_dict(&mut self, old: &str, new: &str) -> Result<String, String> {
        let trimmed = new.trim().to_string();
        if trimmed.is_empty() {
            return Err("Dict name can't be empty".to_string());
        }
        if trimmed != old && self.dicts.iter().any(|dict| dict.name == trimmed) {
            return Err(format!("A dict named \"{trimmed}\" already exists"));
        }
        let Some(dict) = self.dicts.iter_mut().find(|dict| dict.name == old) else {
            return Err("Dict not found".to_string());
        };
        if trimmed == old {
            return Ok(trimmed);
        }
        dict.name = trimmed.clone();
        let new = trimmed.as_str();
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.rename_dict(old, new);
            }
        }
        for floating in &mut self.floating_values {
            rename_dict_in_value(&mut floating.value, old, new);
        }
        Ok(trimmed)
    }

    /// Defines a custom block: the [`BlockDef`] plus its empty body strand
    /// at `(x, y)`, headed by `header`. Caller validates `pieces` first.
    pub fn create_block(
        &mut self,
        pieces: Vec<BlockPiece>,
        shape: BlockShape,
        color: String,
        x: i32,
        y: i32,
        header: impl FnOnce(&str) -> K,
    ) -> String {
        let id = new_id();
        self.block_defs.push(BlockDef {
            id: id.clone(),
            pieces,
            shape,
            color,
            icon: String::new(),
            identifier: String::new(),
            description: String::new(),
        });
        let header = Instruction::new(header(&id));
        self.push_strand(Strand::with_instructions(x, y, vec![header]));
        id
    }

    /// Renames `Value::Param` reads within `block_id`'s own body. The
    /// caller still updates [`BlockDef::pieces`] separately.
    pub fn rename_block_input_body(&mut self, block_id: &str, old: &str, new: &str) {
        for strand in self.strands_mut() {
            if strand.block_header_id() == Some(block_id) {
                for ins in &mut strand.instructions {
                    ins.rename_param(old, new);
                }
            }
        }
    }

    /// Renames `old` to `new` in every [`BlockKind::branch_ref_mut`] inside
    /// the block's own body, so a renamed branch piece keeps running.
    pub fn rename_block_branch_body(&mut self, block_id: &str, old: &str, new: &str) {
        for strand in self.strands_mut() {
            if strand.block_header_id() == Some(block_id) {
                for ins in &mut strand.instructions {
                    ins.walk_mut(&mut |child| {
                        if let Some(name) = child.kind.branch_ref_mut()
                            && name == old
                        {
                            *name = new.to_string();
                        }
                    });
                }
            }
        }
    }

    /// Rebuilds every call site's `args` for `new_pieces`, carrying values
    /// over by [`BlockPiece::id`] so a rename keeps them; new inputs get the
    /// declared default or typed blank. Call before overwriting the pieces.
    pub fn reconcile_block_call_args(
        &mut self,
        block_id: &str,
        old_pieces: &[BlockPiece],
        new_pieces: &[BlockPiece],
    ) {
        let old_input_ids: Vec<&str> = old_pieces
            .iter()
            .filter(|p| matches!(p, BlockPiece::Input { .. }))
            .map(BlockPiece::id)
            .collect();
        let mapping: Vec<(Option<usize>, Value)> = new_pieces
            .iter()
            .filter_map(|piece| {
                piece.input_default().map(|value| {
                    (
                        old_input_ids.iter().position(|old| *old == piece.id()),
                        value,
                    )
                })
            })
            .collect();

        let mut rebuild = |args: &mut Vec<Value>| {
            *args = mapping
                .iter()
                .map(|(old_idx, default_value)| {
                    old_idx
                        .and_then(|i| args.get(i).cloned())
                        .unwrap_or_else(|| default_value.clone())
                })
                .collect();
        };
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.for_each_call_args_mut(block_id, &mut rebuild);
            }
        }
        for floating in &mut self.floating_values {
            floating
                .value
                .for_each_call_args_mut(block_id, &mut rebuild);
        }
    }

    /// Rebuilds every call site's branch bodies for `new_pieces`, matched by
    /// [`BlockPiece::id`], so reordering or removing a branch keeps each body
    /// with its branch. A new branch starts empty. Call before overwriting
    /// the pieces.
    pub fn reconcile_block_call_branches(
        &mut self,
        block_id: &str,
        old_pieces: &[BlockPiece],
        new_pieces: &[BlockPiece],
    ) {
        let branch_ids = |pieces: &[BlockPiece]| -> Vec<String> {
            pieces
                .iter()
                .filter(|p| matches!(p, BlockPiece::Branch { .. }))
                .map(|p| p.id().to_string())
                .collect()
        };
        let old_ids = branch_ids(old_pieces);
        let mapping: Vec<Option<usize>> = branch_ids(new_pieces)
            .iter()
            .map(|id| old_ids.iter().position(|old| old == id))
            .collect();
        if mapping.len() == old_ids.len() && mapping.iter().enumerate().all(|(i, m)| *m == Some(i))
        {
            return;
        }
        fn remap<T: Default>(branches: &mut Vec<T>, mapping: &[Option<usize>]) {
            let mut old = std::mem::take(branches);
            *branches = mapping
                .iter()
                .map(|i| {
                    i.and_then(|i| old.get_mut(i))
                        .map(std::mem::take)
                        .unwrap_or_default()
                })
                .collect();
        }
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.for_each_call_branches_mut(block_id, &mut |b| remap(b, &mapping), &mut |b| {
                    remap(b, &mapping)
                });
            }
        }
        for floating in &mut self.floating_values {
            floating
                .value
                .for_each_call_branches_mut(block_id, &mut |b| remap(b, &mapping));
        }
    }

    /// Deletes a custom block: its [`BlockDef`], its body strand, and every
    /// call of it, so no reference is left dangling.
    pub fn remove_block(&mut self, block_id: &str) {
        self.block_defs.retain(|b| b.id != block_id);
        self.strands
            .retain(|s| s.block_header_id() != Some(block_id));
        for strand in self.strands_mut() {
            strand
                .instructions
                .retain(|ins| !ins.kind.calls_block(block_id));
            for ins in &mut strand.instructions {
                ins.walk_mut(&mut |ins| {
                    for slot in 0..K::BODY_SLOTS {
                        if let Some(body) = ins.kind.body_mut(slot) {
                            body.retain(|child| !child.kind.calls_block(block_id));
                        }
                    }
                });
                ins.scrub_block_calls(block_id);
            }
        }
        for floating in &mut self.floating_values {
            floating.value.scrub_block_calls(block_id);
        }
        self.prune_orphaned_comments();
    }

    /// Repairs boolean slots poisoned by a legacy blank, once per load. A
    /// custom block's call sites need [`BlockDef`] lookups the instruction
    /// can't do itself, so they're handled here rather than per-kind.
    pub fn migrate_bool_slots(&mut self) {
        for strand in self.strands_mut() {
            for ins in &mut strand.instructions {
                ins.migrate_bool_slots();
            }
        }
        for floating in &mut self.floating_values {
            floating.value.migrate_bool_slots(false);
        }

        let boolean_inputs: Vec<(String, Vec<bool>)> = self
            .block_defs
            .iter()
            .map(|def| {
                let types = def
                    .input_types()
                    .map(|t| t == InputValueType::Bool)
                    .collect();
                (def.id.clone(), types)
            })
            .collect();
        for (block_id, expected) in boolean_inputs {
            let mut repair = |args: &mut Vec<Value>| {
                for (arg, expects_bool) in args.iter_mut().zip(&expected) {
                    if *expects_bool {
                        arg.migrate_bool_slots(true);
                    }
                }
            };
            for strand in self.strands_mut() {
                for ins in &mut strand.instructions {
                    ins.for_each_call_args_mut(&block_id, &mut repair);
                }
            }
            for floating in &mut self.floating_values {
                floating
                    .value
                    .for_each_call_args_mut(&block_id, &mut repair);
            }
        }
    }

    /// Canonicalizes every persisted block color, so a hand-edited or
    /// imported document can't hand the frontend an unsafe CSS value.
    pub fn normalize_block_colors(&mut self) {
        for def in &mut self.block_defs {
            def.color = crate::graph::normalize_block_color(&def.color)
                .unwrap_or_else(crate::graph::default_block_color);
        }
    }
}
