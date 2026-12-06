//! The block vocabulary a canvas draws from: each instruction type's row
//! (`BlockRegistry.qml`'s `rows`/`builtinRows`) and each operator's words
//! (`defaultOperators`). Hosts register their own on top, as JSON.

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Stack,
    Header,
    Cap,
}

/// One piece of a row, as a host registers it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Piece {
    Label {
        text: String,
    },
    Value {
        field: String,
        key: String,
        #[serde(default)]
        unit: Option<String>,
        #[serde(default)]
        bool: bool,
        #[serde(default)]
        r#box: bool,
    },
    Dropdown {
        key: String,
        options: String,
        #[serde(default)]
        placeholder: Option<String>,
    },
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    #[serde(default)]
    pub shape: Option<Shape>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub head: Vec<Piece>,
    #[serde(default)]
    pub mouths: Vec<String>,
    #[serde(default)]
    pub separators: Vec<String>,
    /// "part" gives the block a square tab: it only stacks with other parts.
    #[serde(default)]
    pub connector: String,
    /// Per mouth, the connector the blocks inside it take.
    #[serde(default)]
    pub mouth_connectors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Number,
    Text,
    Bool,
    Any,
}

/// An operator's words around its arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct Operator {
    #[serde(default)]
    pub prefix: String,
    /// One word for every gap, or one per gap.
    #[serde(default, deserialize_with = "one_or_many")]
    pub infix: Vec<String>,
    #[serde(default)]
    pub suffix: String,
    pub result: Kind,
    /// The argument drawn as a dropdown while it holds text.
    #[serde(default, rename = "enumArg", deserialize_with = "enum_index")]
    pub enum_arg: Option<usize>,
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Infix {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Infix::deserialize(d)? {
        Infix::One(s) => vec![s],
        Infix::Many(v) => v,
    })
}

fn enum_index<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    #[derive(Deserialize)]
    struct EnumArg {
        index: usize,
    }
    Ok(Option::<EnumArg>::deserialize(d)?.map(|e| e.index))
}

impl Operator {
    pub fn infix_at(&self, index: usize) -> &str {
        match self.infix.len() {
            0 => "",
            1 => &self.infix[0],
            _ => self.infix.get(index - 1).map_or("", String::as_str),
        }
    }
}

/// Blockstitch's own C-shaped blocks and the bodies each wraps.
pub const CONTROL_BLOCKS: &[(&str, &[&str])] = &[
    ("If", &["body"]),
    ("IfElse", &["then_body", "else_body"]),
    ("Repeat", &["body"]),
    ("Forever", &["body"]),
    ("While", &["body"]),
];

const BUILTIN_ICONS: &[(&str, &str)] = &[
    ("SetVariable", "equal"),
    ("ChangeVariable", "trending-up"),
    ("AddToList", "plus"),
    ("DeleteOfList", "trash"),
    ("DeleteAllOfList", "trash"),
    ("ShiftList", "arrow-left"),
    ("InsertIntoList", "plus"),
    ("ReplaceItemOfList", "repeat"),
    ("ReverseList", "rotate"),
    ("Return", "undo"),
    ("If", "git-branch"),
    ("IfElse", "git-fork"),
    ("Repeat", "repeat"),
    ("Forever", "infinity"),
    ("While", "rotate"),
    ("EscapeLoop", "log-out"),
    ("ContinueLoop", "skip-forward"),
    ("BlockHeader", "blocks"),
    ("CallBlock", "blocks"),
    ("BranchCallBlock", "blocks"),
    ("RunBranch", "git-branch"),
];

#[derive(Debug, Clone)]
pub struct Registry {
    pub rows: HashMap<String, Row>,
    pub builtin_rows: HashMap<String, Row>,
    pub operators: HashMap<String, Operator>,
    pub icons: HashMap<String, String>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            rows: HashMap::new(),
            builtin_rows: builtin_rows(),
            operators: builtin_operators(),
            icons: HashMap::new(),
        }
    }
}

impl Registry {
    /// `BlockRegistry.registerRows`, from the same JSON.
    pub fn register_rows(&mut self, rows: HashMap<String, Row>) {
        self.rows.extend(rows);
    }
    pub fn register_operators(&mut self, ops: HashMap<String, Operator>) {
        self.operators.extend(ops);
    }

    pub fn row(&self, ty: &str) -> Option<&Row> {
        self.rows.get(ty).or_else(|| self.builtin_rows.get(ty))
    }
    pub fn operator(&self, op: &str) -> Option<&Operator> {
        self.operators.get(op)
    }
    pub fn icon_for(&self, ty: &str) -> &str {
        if let Some(icon) = self.row(ty).and_then(|r| r.icon.as_deref()) {
            return icon;
        }
        if let Some(icon) = self.icons.get(ty) {
            return icon;
        }
        BUILTIN_ICONS
            .iter()
            .find(|(t, _)| *t == ty)
            .map_or("blocks", |(_, i)| i)
    }
    pub fn mouth_keys(&self, ty: &str) -> Vec<String> {
        if let Some(r) = self.row(ty).filter(|r| !r.mouths.is_empty()) {
            return r.mouths.clone();
        }
        CONTROL_BLOCKS
            .iter()
            .find(|(t, _)| *t == ty)
            .map(|(_, m)| m.iter().map(|s| s.to_string()).collect())
            .unwrap_or_default()
    }
    pub fn is_control_block(&self, ty: &str) -> bool {
        CONTROL_BLOCKS.iter().any(|(t, _)| *t == ty)
    }
    pub fn is_wrap(&self, ty: &str) -> bool {
        ty == "BranchCallBlock" || !self.mouth_keys(ty).is_empty()
    }
    pub fn is_header(&self, ty: &str) -> bool {
        match self.row(ty).and_then(|r| r.shape) {
            Some(shape) => shape == Shape::Header,
            None => ty == "BlockHeader",
        }
    }
    pub fn is_cap(&self, ty: &str) -> bool {
        match self.row(ty).and_then(|r| r.shape) {
            Some(shape) => shape == Shape::Cap,
            None => matches!(ty, "Return" | "EscapeLoop" | "ContinueLoop"),
        }
    }
    pub fn separator(&self, ty: &str, slot: usize) -> String {
        match self.row(ty) {
            Some(r) if !r.separators.is_empty() => {
                r.separators.get(slot).cloned().unwrap_or_default()
            }
            _ if ty == "IfElse" => "else".into(),
            _ => String::new(),
        }
    }
    pub fn connector(&self, ty: &str) -> &str {
        self.row(ty).map_or("", |r| r.connector.as_str())
    }
    pub fn mouth_connector(&self, ty: &str, slot: usize) -> &str {
        self.row(ty)
            .and_then(|r| r.mouth_connectors.get(slot))
            .map_or("", String::as_str)
    }
    pub fn is_bool_op(&self, op: &str) -> bool {
        self.operator(op).is_some_and(|o| o.result == Kind::Bool)
    }
}

fn label(text: &str) -> Piece {
    Piece::Label { text: text.into() }
}
fn value(field: &str, key: &str) -> Piece {
    Piece::Value {
        field: field.into(),
        key: key.into(),
        unit: None,
        bool: false,
        r#box: false,
    }
}
fn dropdown(options: &str) -> Piece {
    let placeholder = (options == "lists").then(|| "Choose list".to_string());
    Piece::Dropdown {
        key: "name".into(),
        options: options.into(),
        placeholder,
    }
}

fn builtin_rows() -> HashMap<String, Row> {
    let var = || dropdown("variables");
    let list = || dropdown("lists");
    let stack = |head: Vec<Piece>| Row {
        head,
        ..Default::default()
    };
    let cap = |head: Vec<Piece>| Row {
        shape: Some(Shape::Cap),
        head,
        ..Default::default()
    };
    [
        (
            "SetVariable",
            stack(vec![
                label("set"),
                var(),
                label("to"),
                value("SetVariableValue", "value"),
            ]),
        ),
        (
            "ChangeVariable",
            stack(vec![
                label("change"),
                var(),
                label("by"),
                value("ChangeVariableValue", "value"),
            ]),
        ),
        (
            "AddToList",
            stack(vec![
                label("add"),
                value("AddToListValue", "value"),
                label("to"),
                list(),
            ]),
        ),
        (
            "DeleteOfList",
            stack(vec![
                label("delete"),
                value("DeleteOfListIndex", "index"),
                label("of"),
                list(),
            ]),
        ),
        (
            "DeleteAllOfList",
            stack(vec![label("delete all of"), list()]),
        ),
        (
            "ShiftList",
            stack(vec![
                label("shift"),
                list(),
                label("by"),
                value("ShiftListAmount", "amount"),
            ]),
        ),
        (
            "InsertIntoList",
            stack(vec![
                label("insert"),
                value("InsertIntoListValue", "value"),
                label("at"),
                value("InsertIntoListIndex", "index"),
                label("of"),
                list(),
            ]),
        ),
        (
            "ReplaceItemOfList",
            stack(vec![
                label("replace item"),
                value("ReplaceItemOfListIndex", "index"),
                label("of"),
                list(),
                label("with"),
                value("ReplaceItemOfListValue", "value"),
            ]),
        ),
        ("ReverseList", stack(vec![label("reverse"), list()])),
        (
            "Return",
            cap(vec![label("return"), value("ReturnValue", "value")]),
        ),
        ("EscapeLoop", cap(vec![label("break loop")])),
        ("ContinueLoop", cap(vec![label("continue loop")])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

fn builtin_operators() -> HashMap<String, Operator> {
    use Kind::*;
    let op = |prefix: &str, infix: &str, suffix: &str, result, enum_arg| Operator {
        prefix: prefix.into(),
        infix: if infix.is_empty() {
            vec![]
        } else {
            vec![infix.into()]
        },
        suffix: suffix.into(),
        result,
        enum_arg,
    };
    [
        ("Add", op("", "+", "", Number, None)),
        ("Sub", op("", "\u{2212}", "", Number, None)),
        ("Mul", op("", "\u{d7}", "", Number, None)),
        ("Div", op("", "/", "", Number, None)),
        ("Mod", op("", "mod", "", Number, None)),
        ("Round", op("round", "", "", Number, None)),
        ("Math", op("", "of", "", Number, Some(0))),
        ("Random", op("pick random", "to", "", Number, None)),
        ("Join", op("join", "", "", Text, None)),
        ("NewLine", op("new line", "", "", Text, None)),
        ("Tab", op("tab character", "", "", Text, None)),
        ("IndexOf", op("index of", "in", "", Number, None)),
        ("LastIndexOf", op("last index of", "in", "", Number, None)),
        ("LetterOf", op("letter", "of", "", Text, None)),
        ("Length", op("length of", "", "", Number, None)),
        ("Case", op("", "to", "", Text, Some(1))),
        ("Eq", op("", "=", "", Bool, None)),
        ("Neq", op("", "\u{2260}", "", Bool, None)),
        ("Gt", op("", ">", "", Bool, None)),
        ("Lt", op("", "<", "", Bool, None)),
        ("Gte", op("", "\u{2265}", "", Bool, None)),
        ("Lte", op("", "\u{2264}", "", Bool, None)),
        ("And", op("", "and", "", Bool, None)),
        ("Or", op("", "or", "", Bool, None)),
        ("Not", op("not", "", "", Bool, None)),
        ("True", op("true", "", "", Bool, None)),
        ("False", op("false", "", "", Bool, None)),
        ("CurrentTime", op("current", "", "", Number, Some(0))),
        ("ListItem", op("item", "of", "", Text, Some(1))),
        ("ListItemNumber", op("item # of", "in", "", Number, Some(1))),
        ("ListAmount", op("amount of", "in", "", Number, Some(1))),
        ("ListLength", op("length of", "", "", Number, Some(0))),
        ("ListContains", op("", "contains", "", Bool, Some(0))),
        ("ListItemExists", op("item", "exists in", "", Bool, Some(1))),
        ("ListIsEmpty", op("is", "", "empty?", Bool, Some(0))),
        ("ListAsJson", op("", "", "as JSON", Text, Some(0))),
        ("DictValue", op("value", "in", "", Text, Some(1))),
        ("DictHasKey", op("", "has key", "", Bool, Some(0))),
        ("DictSize", op("size of", "", "", Number, Some(0))),
        ("DictKeys", op("keys of", "", "", Text, Some(0))),
        ("DictAsJson", op("", "", "as JSON", Text, Some(0))),
        ("DictIsEmpty", op("is", "", "empty?", Bool, Some(0))),
        ("RecordField", op("field", "of record", "", Any, None)),
        (
            "RecordHasField",
            op("has field", "in record", "", Bool, None),
        ),
        (
            "StructuredListItem",
            op("item", "of list value", "", Any, None),
        ),
        (
            "StructuredListLength",
            op("length of list value", "", "", Number, None),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}
