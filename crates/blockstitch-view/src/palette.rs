//! The palette's model, ported from `PalettePanel.qml`: its categories, the
//! sections every block lands in, and search. `tests/palette.rs` holds it to
//! what the real panel shows for a set of queries.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::rows::{Options, Piece, Registry};

/// `[op, result, arity]`: a reporter the palette offers.
pub type OpSpec = (String, String, usize);

pub const OPERATORS: &[(&str, &str, usize)] = &[
    ("Add", "number", 2),
    ("Sub", "number", 2),
    ("Mul", "number", 2),
    ("Div", "number", 2),
    ("Mod", "number", 2),
    ("Round", "number", 1),
    ("Math", "number", 2),
    ("Random", "number", 2),
    ("Join", "text", 2),
    ("Join3", "text", 3),
    ("NewLine", "text", 0),
    ("Tab", "text", 0),
    ("IndexOf", "text", 2),
    ("LastIndexOf", "text", 2),
    ("LetterOf", "text", 2),
    ("Length", "text", 1),
    ("Case", "text", 2),
    ("Eq", "bool", 2),
    ("Neq", "bool", 2),
    ("Gt", "bool", 2),
    ("Lt", "bool", 2),
    ("Gte", "bool", 2),
    ("Lte", "bool", 2),
    ("And", "bool", 2),
    ("Or", "bool", 2),
    ("Not", "bool", 1),
    ("True", "bool", 0),
    ("False", "bool", 0),
    ("CurrentTime", "number", 1),
];
pub const LIST_OPERATORS: &[(&str, &str, usize)] = &[
    ("ListItem", "text", 2),
    ("ListItemNumber", "number", 2),
    ("ListAmount", "number", 2),
    ("ListLength", "number", 1),
    ("ListContains", "bool", 2),
    ("ListItemExists", "bool", 2),
    ("ListIsEmpty", "bool", 1),
    ("ListAsJson", "text", 1),
];
pub const DICT_OPERATORS: &[(&str, &str, usize)] = &[
    ("DictValue", "text", 2),
    ("DictHasKey", "bool", 2),
    ("DictSize", "number", 1),
    ("DictKeys", "text", 1),
    ("DictAsJson", "text", 1),
    ("DictIsEmpty", "bool", 1),
];
/// From blockstitch-core's operator descriptors.
pub const STRUCTURED_OPERATORS: &[(&str, &str, usize)] = &[
    ("RecordField", "any", 2),
    ("RecordHasField", "bool", 2),
    ("StructuredListItem", "any", 2),
    ("StructuredListLength", "number", 1),
];

fn specs(list: &[(&str, &str, usize)]) -> Vec<OpSpec> {
    list.iter()
        .map(|(o, r, a)| (o.to_string(), r.to_string(), *a))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub after: Option<String>,
}

/// A host's section: `items` names types and ops, plus `@variables`,
/// `@lists` and `@dicts`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionSpec {
    pub category: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub action_text: String,
    #[serde(default)]
    pub items: Vec<String>,
}

/// What a host hands the panel, under the panel's own property names.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub instruction_types: Vec<String>,
    pub list_instruction_types: Vec<String>,
    pub dict_instruction_types: Vec<String>,
    pub sections_list_blocks: bool,
    pub dicts_enabled: bool,
    pub block_library_enabled: bool,
    pub extra_operators: Vec<Value>,
    pub extra_categories: HashMap<String, String>,
    pub app_categories: Vec<Category>,
    pub sections: Vec<SectionSpec>,
    pub variables: Vec<String>,
    pub block_definitions: Vec<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Instruction,
    Operator,
    Variables,
    Lists,
    Dicts,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub name: String,
    pub spec: Option<OpSpec>,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub category: String,
    pub title: String,
    pub action: String,
    pub action_text: String,
    pub items: Vec<Item>,
}

/// A pack of read-only (community) definitions.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub blocks: Vec<Value>,
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `"SetVariable"` -> `"set variable"`.
pub fn humanize(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_ascii_uppercase() {
            let p = chars[i - 1];
            if p.is_ascii_lowercase() || p.is_ascii_digit() {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out.to_lowercase()
}

/// `BlockRegistry.definitionLabel`: a definition's words, slots in brackets.
pub fn definition_label(def: &Value) -> String {
    def.get("pieces")
        .and_then(Value::as_array)
        .map(|ps| {
            ps.iter()
                .filter(|p| str_of(p, "kind") != "Branch")
                .map(|p| match str_of(p, "kind") {
                    "Label" | "Button" => str_of(p, "text").to_string(),
                    _ => format!("({})", str_of(p, "name")),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

pub struct Palette<'a> {
    pub config: &'a Config,
    pub registry: &'a Registry,
}

impl Palette<'_> {
    fn all_operators(&self) -> Vec<OpSpec> {
        let mut out = specs(OPERATORS);
        out.extend(specs(STRUCTURED_OPERATORS));
        for o in &self.config.extra_operators {
            out.push((
                o[0].as_str().unwrap_or("").into(),
                o[1].as_str().unwrap_or("").into(),
                o[2].as_u64().unwrap_or(0) as usize,
            ));
        }
        out
    }

    /// `instructionTypes`, plus with `sectionsListBlocks` the ones only sections name.
    pub fn all_instruction_types(&self) -> Vec<String> {
        let c = self.config;
        let mut out = c.instruction_types.clone();
        if !c.sections_list_blocks {
            return out;
        }
        let mut skip: std::collections::HashSet<String> = self
            .all_operators()
            .into_iter()
            .chain(specs(LIST_OPERATORS))
            .chain(specs(DICT_OPERATORS))
            .map(|o| o.0)
            .collect();
        skip.extend(c.list_instruction_types.iter().cloned());
        skip.extend(c.dict_instruction_types.iter().cloned());
        skip.extend(out.iter().cloned());
        for s in &c.sections {
            for name in &s.items {
                if name.starts_with('@') || skip.contains(name) {
                    continue;
                }
                skip.insert(name.clone());
                out.push(name.clone());
            }
        }
        out
    }

    pub fn categories(&self) -> Vec<Category> {
        let cat = |id: &str, name: &str, icon: &str| Category {
            id: id.into(),
            name: name.into(),
            icon: icon.into(),
            after: None,
        };
        let mut out = vec![
            cat("all", "All", "layout-grid"),
            cat("events", "Events", "zap"),
            cat("control", "Flow", "git-branch"),
            cat("data", "Data", "variable"),
            cat("operators", "Operators", "equal"),
        ];
        let extra = &self.config.app_categories;
        for c in extra
            .iter()
            .filter(|c| c.after.as_deref().is_some_and(|a| !a.is_empty()))
        {
            let after = c.after.as_deref().unwrap();
            match out.iter().position(|o| o.id == after) {
                Some(at) => out.insert(at + 1, c.clone()),
                None => out.push(c.clone()),
            }
        }
        out.extend(
            extra
                .iter()
                .filter(|c| c.after.as_deref().is_none_or(str::is_empty))
                .cloned(),
        );
        out.push(cat("custom", "Custom", "blocks"));
        if self.config.block_library_enabled {
            out.push(cat("community", "Community", "package"));
        }
        out
    }

    fn section_category(&self, name: &str) -> Option<&str> {
        self.config
            .sections
            .iter()
            .find(|s| s.items.iter().any(|i| i == name))
            .map(|s| s.category.as_str())
    }
    pub fn instruction_category(&self, ty: &str) -> String {
        if let Some(c) = self.config.extra_categories.get(ty) {
            return c.clone();
        }
        if let Some(c) = self.section_category(ty) {
            return c.into();
        }
        let reg = self.registry;
        if reg.is_header(ty) {
            "events".into()
        } else if reg.is_control_block(ty) || ["EscapeLoop", "ContinueLoop", "Return"].contains(&ty)
        {
            "control".into()
        } else {
            "data".into()
        }
    }
    pub fn operator_category(&self, op: &str) -> String {
        if let Some(c) = self.config.extra_categories.get(op) {
            return c.clone();
        }
        self.section_category(op).unwrap_or("operators").into()
    }

    fn default_sections(&self) -> Vec<SectionSpec> {
        let c = self.config;
        let names =
            |ops: &[(&str, &str, usize)]| ops.iter().map(|o| o.0.to_string()).collect::<Vec<_>>();
        let section = |category: &str, title: &str, action: &str, items: Vec<String>| SectionSpec {
            category: category.into(),
            title: title.into(),
            action: action.into(),
            action_text: String::new(),
            items,
        };
        let mut lists = vec!["@lists".to_string()];
        lists.extend(names(LIST_OPERATORS));
        lists.extend(c.list_instruction_types.iter().cloned());
        let mut dicts = vec!["@dicts".to_string()];
        dicts.extend(names(DICT_OPERATORS));
        dicts.extend(c.dict_instruction_types.iter().cloned());
        vec![
            section(
                "data",
                "Variables",
                "makeVariable",
                vec![
                    "@variables".into(),
                    "SetVariable".into(),
                    "ChangeVariable".into(),
                ],
            ),
            section("data", "Lists", "makeList", lists),
            section("data", "Dicts", "makeDict", dicts),
            section(
                "operators",
                "Structured data",
                "",
                names(STRUCTURED_OPERATORS),
            ),
        ]
    }

    /// `resolvedSections`: the host's sections (plus the defaults it didn't
    /// replace), then every block no section named, ordered by category.
    pub fn resolved_sections(&self) -> Vec<Section> {
        let c = self.config;
        let mut known: HashMap<String, Item> = HashMap::new();
        let mut order: Vec<String> = vec![];
        let mut add = |name: &str, kind: ItemKind, spec: Option<OpSpec>, category: String| {
            if !known.contains_key(name) {
                known.insert(
                    name.into(),
                    Item {
                        kind,
                        name: name.into(),
                        spec,
                        category,
                    },
                );
                order.push(name.into());
            }
        };
        for t in self.all_instruction_types() {
            add(
                &t,
                ItemKind::Instruction,
                None,
                self.instruction_category(&t),
            );
        }
        for o in self.all_operators() {
            let cat = self.operator_category(&o.0);
            add(&o.0.clone(), ItemKind::Operator, Some(o), cat);
        }
        for o in specs(LIST_OPERATORS) {
            add(&o.0.clone(), ItemKind::Operator, Some(o), "data".into());
        }
        for t in &c.list_instruction_types {
            add(t, ItemKind::Instruction, None, "data".into());
        }
        if c.dicts_enabled {
            for o in specs(DICT_OPERATORS) {
                add(&o.0.clone(), ItemKind::Operator, Some(o), "data".into());
            }
            for t in &c.dict_instruction_types {
                add(t, ItemKind::Instruction, None, "data".into());
            }
        }
        let mut given = c.sections.clone();
        let tokens: Vec<&String> = c
            .sections
            .iter()
            .flat_map(|s| s.items.iter())
            .filter(|i| i.starts_with('@'))
            .collect();
        for s in self.default_sections() {
            if !tokens.contains(&&s.items[0]) {
                given.push(s);
            }
        }
        let mut used = std::collections::HashSet::new();
        let mut out: Vec<Section> = vec![];
        for s in &given {
            if s.items.iter().any(|i| i == "@dicts") && !c.dicts_enabled {
                continue;
            }
            let mut items = vec![];
            for name in &s.items {
                let token = |kind| Item {
                    kind,
                    name: name.clone(),
                    spec: None,
                    category: String::new(),
                };
                match name.as_str() {
                    "@variables" => items.push(token(ItemKind::Variables)),
                    "@lists" => items.push(token(ItemKind::Lists)),
                    "@dicts" => items.push(token(ItemKind::Dicts)),
                    _ => {
                        if let Some(item) = known.get(name)
                            && used.insert(name.clone())
                        {
                            items.push(item.clone());
                        }
                    }
                }
            }
            if !items.is_empty() {
                out.push(Section {
                    category: s.category.clone(),
                    title: s.title.clone(),
                    action: s.action.clone(),
                    action_text: s.action_text.clone(),
                    items,
                });
            }
        }
        for name in &order {
            if used.contains(name) {
                continue;
            }
            let item = known[name].clone();
            let last = out.iter().rposition(|s| s.category == item.category);
            match last {
                Some(l) if out[l].title.is_empty() && out[l].action.is_empty() => {
                    out[l].items.push(item)
                }
                _ => out.insert(
                    last.map_or(out.len(), |l| l + 1),
                    Section {
                        category: item.category.clone(),
                        title: String::new(),
                        action: String::new(),
                        action_text: String::new(),
                        items: vec![item],
                    },
                ),
            }
        }
        let cats = self.categories();
        let rank = |c: &str| cats.iter().position(|x| x.id == c).unwrap_or(cats.len());
        // A stable sort, so sections keep their order within a category.
        out.sort_by_key(|s| rank(&s.category));
        out
    }

    /// `communityPacks`: read-only definitions grouped by pack, by name.
    pub fn community_packs(&self) -> Vec<Pack> {
        let mut packs: Vec<Pack> = vec![];
        for def in &self.config.block_definitions {
            if !truthy(def.get("read_only")) {
                continue;
            }
            let given = def
                .get("packs")
                .and_then(Value::as_array)
                .filter(|p| !p.is_empty());
            let memberships: Vec<(String, String)> = match given {
                Some(ps) => ps
                    .iter()
                    .map(|p| (value_text(p.get("id")), value_text(p.get("name"))))
                    .collect(),
                None => {
                    let pack = str_of(def, "pack_name");
                    vec![(
                        if pack.is_empty() { "community" } else { pack }.into(),
                        if pack.is_empty() {
                            "Community blocks"
                        } else {
                            pack
                        }
                        .into(),
                    )]
                }
            };
            for (id, name) in memberships {
                match packs.iter_mut().find(|p| p.id == id) {
                    Some(p) => p.blocks.push(def.clone()),
                    None => packs.push(Pack {
                        id,
                        name,
                        blocks: vec![def.clone()],
                    }),
                }
            }
        }
        // localeCompare under Qt's C locale: code point order.
        packs.sort_by(|a, b| a.name.cmp(&b.name));
        packs
    }

    pub fn instruction_texts(&self, ty: &str) -> Vec<String> {
        let mut out = vec![humanize(ty)];
        let control: &[&str] = match ty {
            "If" => &["if", "then"],
            "IfElse" => &["if", "then", "else"],
            "Repeat" => &["repeat"],
            "Forever" => &["forever"],
            "While" => &["while"],
            _ => &[],
        };
        out.extend(control.iter().map(|s| s.to_string()));
        if let Some(row) = self.registry.row(ty) {
            out.extend(piece_texts(&row.head));
            for c in &row.components {
                out.push(c.label.clone());
                out.extend(piece_texts(&c.pieces));
            }
        }
        out
    }

    pub fn operator_texts(&self, op: &str) -> Vec<String> {
        let mut out = vec![humanize(op)];
        if let Some(spec) = self.registry.operator(op) {
            out.push(spec.prefix.clone());
            out.push(spec.suffix.clone());
            if spec.infix.is_empty() {
                out.push(String::new());
            }
            out.extend(spec.infix.iter().cloned());
            if let Some(e) = &spec.enum_arg {
                out.extend(option_labels(e.options.iter().map(|c| c.label.clone())));
            }
        }
        out
    }

    /// The search index and every other entry a search can show.
    pub fn search(&self, text: &str) -> Search {
        let mut index = HashMap::new();
        for s in self.resolved_sections() {
            for item in s.items {
                let key = match item.kind {
                    ItemKind::Instruction => (
                        item.name.clone(),
                        Entry::new(&self.instruction_texts(&item.name).join(" ")),
                    ),
                    ItemKind::Operator => (
                        item.name.clone(),
                        Entry::new(&self.operator_texts(&item.name).join(" ")),
                    ),
                    _ => continue,
                };
                index.insert((item.kind == ItemKind::Instruction, key.0), key.1);
            }
        }
        let mut entries: Vec<Entry> = index.values().cloned().collect();
        let c = self.config;
        entries.extend(c.variables.iter().map(|v| Entry::new(&humanize(v))));
        entries.extend(
            c.block_definitions
                .iter()
                .map(|d| Entry::new(&humanize(&definition_label(d)))),
        );
        entries.extend(
            self.community_packs()
                .iter()
                .map(|p| Entry::new(&humanize(&p.name))),
        );
        Search::new(text, index, &entries, c.variables.clone())
    }
}

fn value_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn option_labels(labels: impl Iterator<Item = String>) -> Vec<String> {
    labels
        .filter(|l| l.is_empty() || !l.bytes().all(|b| b.is_ascii_digit()))
        .collect()
}

fn piece_texts(pieces: &[Piece]) -> Vec<String> {
    let mut out = vec![];
    for p in pieces {
        let options = match p {
            Piece::Label { text } => {
                out.push(text.clone());
                None
            }
            Piece::Button { text, .. } => {
                out.push(text.clone().unwrap_or_default());
                None
            }
            Piece::Value { options, .. } => options.as_ref(),
            Piece::Dropdown { options, .. } => Some(options),
            _ => None,
        };
        if let Some(Options::List(choices)) = options {
            out.extend(option_labels(choices.iter().map(|c| c.label.clone())));
        }
        if let Piece::Value { unit: Some(u), .. } = p
            && !u.is_empty()
        {
            out.push(u.clone());
        }
    }
    out
}

/// A search entry: its text, lower case and space-padded, and its words of
/// three or more letters.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    text: Vec<u16>,
    words: Vec<Vec<u16>>,
}

fn is_word_unit(u: u16) -> bool {
    matches!(u, 0x61..=0x7a | 0x30..=0x39) || u >= 0xc0
}

impl Entry {
    pub fn new(text: &str) -> Self {
        let lower: Vec<u16> = text.to_lowercase().encode_utf16().collect();
        let mut padded = vec![b' ' as u16];
        padded.extend(&lower);
        padded.push(b' ' as u16);
        let words = lower
            .split(|u| !is_word_unit(*u))
            .filter(|w| w.len() >= 3)
            .map(<[u16]>::to_vec)
            .collect();
        Self {
            text: padded,
            words,
        }
    }
    fn contains(&self, token: &[u16]) -> bool {
        token.is_empty() || self.text.windows(token.len()).any(|w| w == token)
    }
}

/// One query: every word must appear somewhere in an entry; only when
/// nothing matches that way do near misses count.
pub struct Search {
    tokens: Vec<Vec<u16>>,
    index: HashMap<(bool, String), Entry>,
    variables: Vec<String>,
    near: bool,
    no_results: bool,
}

impl Search {
    fn new(
        text: &str,
        index: HashMap<(bool, String), Entry>,
        entries: &[Entry],
        variables: Vec<String>,
    ) -> Self {
        let tokens: Vec<Vec<u16>> = text
            .trim()
            .to_lowercase()
            .split(char::is_whitespace)
            .filter(|t| !t.is_empty())
            .map(|t| t.encode_utf16().collect())
            .collect();
        let mut s = Self {
            tokens,
            index,
            variables,
            near: false,
            no_results: false,
        };
        let searching = s.searching();
        s.near = searching && !entries.iter().any(|e| s.exact(e));
        s.no_results = searching && s.near && !entries.iter().any(|e| s.near_match(e));
        s
    }
    pub fn searching(&self) -> bool {
        !self.tokens.is_empty()
    }
    pub fn near_search(&self) -> bool {
        self.near
    }
    pub fn no_results(&self) -> bool {
        self.no_results
    }
    fn exact(&self, e: &Entry) -> bool {
        self.tokens.iter().all(|t| e.contains(t))
    }
    fn near_match(&self, e: &Entry) -> bool {
        self.tokens
            .iter()
            .all(|t| e.contains(t) || (t.len() >= 4 && e.words.iter().any(|w| near_word(t, w))))
    }
    pub fn entry_matches(&self, e: &Entry) -> bool {
        self.exact(e) || (self.near && self.near_match(e))
    }
    /// `matches`: a variable, definition or pack name.
    pub fn matches(&self, label: &str) -> bool {
        self.entry_matches(&Entry::new(&humanize(label)))
    }
    pub fn item_matches(&self, item: &Item) -> bool {
        let key = match item.kind {
            ItemKind::Instruction => (true, item.name.clone()),
            ItemKind::Operator => (false, item.name.clone()),
            ItemKind::Variables => return self.variables.iter().any(|v| self.matches(v)),
            _ => return false,
        };
        match self.index.get(&key) {
            Some(e) => self.entry_matches(e),
            None => self.matches(&item.name),
        }
    }
}

/// A query word near enough a block word, or the start of one (typing).
fn near_word(token: &[u16], word: &[u16]) -> bool {
    let limit = if token.len() >= 8 { 2 } else { 1 };
    edit_distance(token, word, limit) <= limit
        || (word.len() > token.len() && edit_distance(token, &word[..token.len()], limit) <= limit)
}

/// Damerau-Levenshtein (optimal string alignment) distance, or `limit + 1`
/// once it's past `limit`.
pub fn edit_distance(a: &[u16], b: &[u16], limit: usize) -> usize {
    if a.len().abs_diff(b.len()) > limit {
        return limit + 1;
    }
    let mut prev2: Option<Vec<usize>> = None;
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        let mut best = i;
        for j in 1..=b.len() {
            let mut d = (prev[j] + 1)
                .min(row[j - 1] + 1)
                .min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if let Some(p2) = &prev2
                && i > 1
                && j > 1
                && a[i - 1] == b[j - 2]
                && a[i - 2] == b[j - 1]
            {
                d = d.min(p2[j - 2] + 1);
            }
            row.push(d);
            best = best.min(d);
        }
        if best > limit {
            return limit + 1;
        }
        prev2 = Some(prev);
        prev = row;
    }
    prev[b.len()]
}
