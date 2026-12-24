//! Finds a saved block or value by where an edit says it is, inside a custom
//! reporter's branches too.

use serde_json::Value;

use crate::comments::Floating;
use crate::drag::{Branch, list_for};
use crate::rows::Registry;
use crate::snap::Step;
use crate::value_drag::{Location, field_value, value_argument};

/// A document's strands and floating values, by id.
pub struct Lookup<'r, 'a> {
    pub registry: &'r Registry,
    pub strands: Vec<(&'a str, &'a [Value])>,
    pub floating: Vec<(&'a str, &'a Value)>,
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn strand(value: &Value) -> Option<(&str, &[Value])> {
    Some((value["id"].as_str()?, list(&value["instructions"])))
}

impl<'r, 'a> Lookup<'r, 'a> {
    pub fn new(registry: &'r Registry, strands: &'a [Value], floating: &'a [Floating]) -> Self {
        Self {
            registry,
            strands: strands.iter().filter_map(strand).collect(),
            floating: floating.iter().map(|f| (&*f.id, &f.value)).collect(),
        }
    }

    /// Reads a saved graph's `strands` and `floating_values`.
    pub fn graph(registry: &'r Registry, graph: &'a Value) -> Self {
        Self {
            registry,
            strands: list(&graph["strands"]).iter().filter_map(strand).collect(),
            floating: list(&graph["floating_values"])
                .iter()
                .filter_map(|f| Some((f["id"].as_str()?, &f["value"])))
                .collect(),
        }
    }

    /// A strand's blocks, or those of the reporter branch `id` names.
    pub fn blocks(&self, id: &str) -> Option<&'a [Value]> {
        let Some(Branch { location, slot }) = Branch::parse(id) else {
            return Some(self.strands.iter().find(|(s, _)| *s == id)?.1);
        };
        // A branch nothing was dropped into yet isn't saved.
        Some(list(&self.value(&location)?["branches"][slot]))
    }

    /// The block at `path` in strand or branch `id`.
    pub fn block(&self, id: &str, path: &[Step]) -> Option<&'a Value> {
        let (last, base) = path.split_last()?;
        list_for(self.registry, self.blocks(id)?, base).get(last.index)
    }

    /// The value at `at`: a block's field, a floating value or an argument
    /// of either.
    pub fn value(&self, at: &Location) -> Option<&'a Value> {
        let value = match at {
            Location::Floating { floating_id, .. } => {
                self.floating.iter().find(|(f, _)| f == floating_id)?.1
            }
            Location::Field {
                strand_id,
                index,
                field_id,
                ..
            } => field_value(self.registry, self.block(strand_id, index)?, field_id)?,
        };
        value_argument(value, at.path())
    }

    /// The block with id `id`, wherever it is.
    pub fn find(&self, id: &str) -> Option<&'a Value> {
        self.strands
            .iter()
            .find_map(|(_, blocks)| self.find_in(blocks, id))
            .or_else(|| self.floating.iter().find_map(|(_, v)| self.inside(v, id)))
    }

    fn find_in(&self, blocks: &'a [Value], id: &str) -> Option<&'a Value> {
        blocks.iter().find_map(|block| {
            if block["id"] == id {
                return Some(block);
            }
            self.inside(block, id)
        })
    }

    /// Looks in the mouths and reporters' branches anywhere in `value`.
    fn inside(&self, value: &'a Value, id: &str) -> Option<&'a Value> {
        match value {
            Value::Array(items) => items.iter().find_map(|v| self.inside(v, id)),
            Value::Object(map) => {
                let mouths = map
                    .get("type")
                    .and_then(Value::as_str)
                    .map(|ty| self.registry.mouth_keys(ty))
                    .unwrap_or_default();
                map.iter().find_map(|(key, v)| {
                    if key == "branches" {
                        list(v).iter().find_map(|b| self.find_in(list(b), id))
                    } else if mouths.contains(key) {
                        self.find_in(list(v), id)
                    } else {
                        self.inside(v, id)
                    }
                })
            }
            _ => None,
        }
    }
}
