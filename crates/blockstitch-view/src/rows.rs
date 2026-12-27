//! The block vocabulary a canvas draws from: each instruction type's row
//! (`BlockRegistry.qml`'s `rows`/`builtinRows`) and each operator's words
//! (`defaultOperators`). Hosts register their own on top, as JSON.

use std::collections::HashMap;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Stack,
    Header,
    Cap,
}

/// One `(value, label)` entry of a dropdown.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Choice {
    #[serde(deserialize_with = "text_value")]
    pub value: String,
    pub label: String,
}

/// Where a dropdown's choices come from: the canvas's variables, lists or
/// dicts by name, or a fixed list.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Options {
    Named(String),
    List(Vec<Choice>),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum PieceIndex {
    List(usize),
    Field(String),
}

impl PieceIndex {
    pub fn get<'a>(&self, value: &'a serde_json::Value) -> Option<&'a serde_json::Value> {
        match self {
            Self::List(index) => value.get(index),
            Self::Field(key) => value.get(key),
        }
    }

    pub fn set(&self, container: &mut serde_json::Value, value: serde_json::Value) {
        match self {
            Self::List(index) => {
                let mut items = container
                    .as_array_mut()
                    .map(std::mem::take)
                    .unwrap_or_default();
                if items.len() <= *index {
                    items.resize(index + 1, Value::String(String::new()));
                }
                items[*index] = value;
                *container = Value::Array(items);
            }
            Self::Field(key) => {
                if !container.is_object() {
                    *container = Value::Object(Default::default());
                }
                container[key] = value;
            }
        }
    }
}

/// A picker button inside a value slot (`pick` / `pickAction`).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Pick {
    #[serde(default)]
    pub icon: Option<String>,
    /// What a click asks the host for (`pickSchedule`, `pickNativeUi`...).
    #[serde(default)]
    pub action: Option<String>,
    /// Its tooltip, already translated.
    #[serde(default, deserialize_with = "loose_text")]
    pub tip: Option<String>,
}

/// An operator's picker button: after argument `index` while it holds text
/// (`pickArg`), or after the whole operator (`pickOp`, no index).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct OpPick {
    #[serde(default)]
    pub index: Option<usize>,
    pub action: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default, deserialize_with = "loose_text")]
    pub tip: Option<String>,
}

/// A string, or None for anything else (an untranslated `{"$tr": ...}`).
fn loose_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Some(s),
        _ => None,
    })
}

/// One piece of a row, as a host registers it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Piece {
    Label {
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    Value {
        field: String,
        key: String,
        /// The slot is entry `index` of the array under `key` (a call's
        /// args), or one key of the record there.
        #[serde(default)]
        index: Option<PieceIndex>,
        #[serde(default)]
        unit: Option<String>,
        #[serde(default)]
        bool: bool,
        /// A multi-line text box on a line of its own under the row.
        #[serde(default)]
        r#box: bool,
        #[serde(default)]
        box_label: Option<String>,
        /// Fixed choices: the slot is a dropdown while it holds text.
        #[serde(default)]
        options: Option<Options>,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        key_capture: bool,
        #[serde(default)]
        pick: Option<Pick>,
        #[serde(default)]
        pick_action: Option<String>,
        /// The pick button hides while this instruction field is set.
        #[serde(default)]
        expression: Option<String>,
        #[serde(default)]
        monospace: bool,
    },
    Dropdown {
        key: String,
        #[serde(default)]
        index: Option<PieceIndex>,
        options: Options,
        #[serde(default)]
        placeholder: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Text {
        key: String,
        #[serde(default)]
        index: Option<PieceIndex>,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        min_width: Option<f64>,
        #[serde(default)]
        max_width: Option<f64>,
    },
    Button {
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        icon: Option<String>,
        /// An instruction field holding a picture (a data: URI) to show.
        #[serde(default)]
        image: Option<String>,
        /// The custom screen the button opens.
        #[serde(default)]
        screen: Option<String>,
    },
    /// Where the row's components go, if not at its end.
    Components,
}

/// An optional part of a row, added with the row's "+" and removed with its "x".
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Component {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub pieces: Vec<Piece>,
    /// Fields whose presence keeps this component from being offered.
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// A custom block's component: on while `args[index]` is true.
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default = "empty_text")]
    pub fresh: serde_json::Value,
}

fn empty_text() -> serde_json::Value {
    serde_json::Value::String(String::new())
}

impl Component {
    pub fn set(&self, instruction: &mut serde_json::Value, enabled: bool) {
        if let Some(index) = self.index {
            if let Some(arg) = instruction
                .get_mut("args")
                .and_then(|args| args.get_mut(index))
            {
                *arg = serde_json::json!({
                    "kind": "Op", "op": if enabled { "True" } else { "False" },
                    "args": [], "saved": {"kind": "Bool"}
                });
            }
        } else if let Some(fields) = instruction.as_object_mut() {
            if enabled {
                for key in &self.conflicts {
                    fields.remove(key);
                }
                fields.insert(self.key.clone(), self.fresh.clone());
            } else {
                fields.remove(&self.key);
            }
        }
    }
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
    #[serde(default)]
    pub components: Vec<Component>,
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
    #[serde(default, rename = "enumArg")]
    pub enum_arg: Option<EnumArg>,
    /// A picker button after one argument (`pickArg`).
    #[serde(default, rename = "pickArg")]
    pub pick_arg: Option<OpPick>,
    /// A picker button after the whole operator (`pickOp`).
    #[serde(default, rename = "pickOp")]
    pub pick_op: Option<OpPick>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnumArg {
    pub index: usize,
    /// Fixed choices, or the canvas's lists or dicts through `source`.
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub source: Option<String>,
}

fn text_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    })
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

type ResolveRow = dyn Fn(&str, &serde_json::Value) -> Option<Row>;

/// The host's rows that depend on the instruction they draw, as QML's
/// function-valued row properties (`when`, texts that follow a field).
#[derive(Clone)]
pub struct Resolver(pub Rc<ResolveRow>);

impl std::fmt::Debug for Resolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Resolver")
    }
}

/// Optional completions next to editable text, separate from closed enums.
#[derive(Clone, Copy)]
pub enum Input<'a> {
    Text(&'a str),
    Slot(&'a str),
    Argument(usize),
}

type Suggest = dyn Fn(&Value, Input<'_>) -> Vec<Choice>;

#[derive(Clone)]
pub struct Suggestions(pub Rc<Suggest>);

impl std::fmt::Debug for Suggestions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Suggestions")
    }
}

/// Presentation for one reporter argument, addressed by its saved index.
#[derive(Default)]
pub struct Argument {
    pub hidden: bool,
    pub placeholder: Option<String>,
    pub infix: Option<String>,
    pub options: Option<Vec<Choice>>,
}

type FormatArgument = dyn Fn(&Value, usize) -> Argument;

#[derive(Clone)]
pub struct Arguments(pub Rc<FormatArgument>);

impl std::fmt::Debug for Arguments {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Arguments")
    }
}

/// Ready-to-use boolean expressions supplied by the host. The palette and
/// canvas share the list even when their widths and draft fields differ.
#[derive(Debug, Clone, Default)]
pub struct Conditions(Rc<std::cell::RefCell<Vec<(String, Value)>>>);

impl Conditions {
    pub fn replace(&self, values: Vec<(String, Value)>) {
        self.0.replace(values);
    }

    pub fn entries(&self) -> std::cell::Ref<'_, Vec<(String, Value)>> {
        self.0.borrow()
    }
}

#[derive(Debug, Clone)]
pub struct Registry {
    pub conditions: Conditions,
    /// Optional width in document units for block rows and floating values.
    /// Inputs stay intact even if a single field exceeds the limit.
    pub row_width: Option<f64>,
    /// Enter adds the first palette result. Activated entries use free space
    /// or the end of the only visible script when the connection is valid.
    pub quick_add: bool,
    pub suggestions: Option<Suggestions>,
    pub arguments: Option<Arguments>,
    /// Instructions and operators whose dropdown selects a keyboard key.
    pub key_menus: Vec<String>,
    /// Short descriptions shown on hover, indexed alongside host search terms.
    pub help: HashMap<String, String>,
    pub keywords: HashMap<String, String>,
    /// Everyday phrases that should match as closely as the displayed name.
    pub aliases: HashMap<String, Vec<String>>,
    pub rows: HashMap<String, Row>,
    /// Tried before `rows` for a block on the canvas.
    pub resolver: Option<Resolver>,
    pub builtin_rows: HashMap<String, Row>,
    pub operators: HashMap<String, Operator>,
    /// Host reporters selected by a leading text argument. Their layouts
    /// describe the remaining arguments in the same order as the palette.
    pub tagged_operators: HashMap<String, HashMap<String, Operator>>,
    pub icons: HashMap<String, String>,
    pub variable_fields: HashMap<String, Vec<String>>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            row_width: None,
            quick_add: false,
            conditions: Conditions::default(),
            suggestions: None,
            arguments: None,
            key_menus: vec![],
            help: HashMap::new(),
            keywords: HashMap::new(),
            aliases: HashMap::new(),
            rows: HashMap::new(),
            resolver: None,
            builtin_rows: builtin_rows(),
            operators: builtin_operators(),
            tagged_operators: HashMap::new(),
            icons: HashMap::new(),
            variable_fields: HashMap::new(),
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

    /// Fields that refer to a variable, for the palette's insertion policy.
    pub fn register_variable_fields(&mut self, fields: HashMap<String, Vec<String>>) {
        self.variable_fields.extend(fields);
    }

    pub fn row(&self, ty: &str) -> Option<&Row> {
        self.rows.get(ty).or_else(|| self.builtin_rows.get(ty))
    }
    /// The row `ins` draws with, when the host's resolver gives one.
    pub fn resolve(&self, ty: &str, ins: &serde_json::Value) -> Option<Row> {
        self.resolver.as_ref().and_then(|r| (r.0)(ty, ins))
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
    /// The blocks in each of `ins`'s mouths.
    pub fn bodies<'v>(&self, ins: &'v Value) -> Vec<&'v [Value]> {
        let ty = ins["type"].as_str().unwrap_or_default();
        if ty == "BranchCallBlock" {
            let branches = ins
                .get("branches")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            return branches
                .iter()
                .map(|b| b.as_array().map(Vec::as_slice).unwrap_or_default())
                .collect();
        }
        let keys = self.mouth_keys(ty);
        (0..keys.len().max(1))
            .map(|k| {
                keys.get(k)
                    .and_then(|key| ins.get(key))
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            })
            .collect()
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
        index: None,
        unit: None,
        bool: false,
        r#box: false,
        box_label: None,
        options: None,
        placeholder: None,
        key_capture: false,
        pick: None,
        pick_action: None,
        expression: None,
        monospace: false,
    }
}
fn dropdown(options: &str) -> Piece {
    let placeholder = (options == "lists").then(|| "Choose list".to_string());
    Piece::Dropdown {
        key: "name".into(),
        index: None,
        options: Options::Named(options.into()),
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
    let choices = |list: &[(&str, &str)]| -> Vec<Choice> {
        list.iter()
            .map(|(v, l)| Choice {
                value: v.to_string(),
                label: l.to_string(),
            })
            .collect()
    };
    let math = choices(&[
        ("Abs", "abs"),
        ("Floor", "floor"),
        ("Ceiling", "ceiling"),
        ("Sign", "sign"),
        ("Sqrt", "sqrt"),
        ("Sin", "sin"),
        ("Cos", "cos"),
        ("Tan", "tan"),
        ("Asin", "asin"),
        ("Acos", "acos"),
        ("Atan", "atan"),
        ("Ln", "ln"),
        ("Log", "log"),
        ("Log2", "log2"),
        ("EPower", "e ^"),
        ("TenPower", "10 ^"),
    ]);
    let case = choices(&[("Upper", "uppercase"), ("Lower", "lowercase")]);
    let time = choices(&[
        ("Year", "year"),
        ("Month", "month"),
        ("Date", "date"),
        ("DayOfWeek", "day of week"),
        ("Hour", "hour"),
        ("Minute", "minute"),
        ("Second", "second"),
    ]);
    let fixed = |index, options: &Vec<Choice>| {
        Some(EnumArg {
            index,
            options: options.clone(),
            source: None,
        })
    };
    let named = |index, source: &str| {
        Some(EnumArg {
            index,
            options: vec![],
            source: Some(source.into()),
        })
    };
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
        pick_arg: None,
        pick_op: None,
    };
    [
        ("Add", op("", "+", "", Number, None)),
        ("Sub", op("", "\u{2212}", "", Number, None)),
        ("Mul", op("", "\u{d7}", "", Number, None)),
        ("Div", op("", "/", "", Number, None)),
        ("Mod", op("", "mod", "", Number, None)),
        ("Round", op("round", "", "", Number, None)),
        ("Math", op("", "of", "", Number, fixed(0, &math))),
        ("Random", op("pick random", "to", "", Number, None)),
        ("Join", op("join", "", "", Text, None)),
        ("NewLine", op("new line", "", "", Text, None)),
        ("Tab", op("tab character", "", "", Text, None)),
        ("IndexOf", op("index of", "in", "", Number, None)),
        ("LastIndexOf", op("last index of", "in", "", Number, None)),
        ("LetterOf", op("letter", "of", "", Text, None)),
        ("Length", op("length of", "", "", Number, None)),
        ("Case", op("", "to", "", Text, fixed(1, &case))),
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
        (
            "CurrentTime",
            op("current", "", "", Number, fixed(0, &time)),
        ),
        ("ListItem", op("item", "of", "", Text, named(1, "lists"))),
        (
            "ListItemNumber",
            op("item # of", "in", "", Number, named(1, "lists")),
        ),
        (
            "ListAmount",
            op("amount of", "in", "", Number, named(1, "lists")),
        ),
        (
            "ListLength",
            op("length of", "", "", Number, named(0, "lists")),
        ),
        (
            "ListContains",
            op("", "contains", "", Bool, named(0, "lists")),
        ),
        (
            "ListItemExists",
            op("item", "exists in", "", Bool, named(1, "lists")),
        ),
        (
            "ListIsEmpty",
            op("is", "", "empty?", Bool, named(0, "lists")),
        ),
        ("ListAsJson", op("", "", "as JSON", Text, named(0, "lists"))),
        ("DictValue", op("value", "in", "", Text, named(1, "dicts"))),
        ("DictHasKey", op("", "has key", "", Bool, named(0, "dicts"))),
        ("DictSize", op("size of", "", "", Number, named(0, "dicts"))),
        ("DictKeys", op("keys of", "", "", Text, named(0, "dicts"))),
        ("DictAsJson", op("", "", "as JSON", Text, named(0, "dicts"))),
        (
            "DictIsEmpty",
            op("is", "", "empty?", Bool, named(0, "dicts")),
        ),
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
