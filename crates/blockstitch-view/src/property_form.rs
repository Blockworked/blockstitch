//! The schema-built property form (`PropertyForm.qml` with its
//! `PropertyEditor.qml` rows): which rows show, what an edit reports, and what
//! it paints, Qt Quick Layouts included.
//!
//! It only asks, as the QML does: an edit gives the whole next record and the
//! host decides whether to take it.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::collections::js_number;
use crate::controls::{Button, Combo, Control, Field, Slider, State, Switch};
use crate::definition::js_string;
use crate::layout::centred;
use crate::measure::{DEMI_BOLD, NORMAL};
use crate::paint::Painter;
use crate::qlayout::{self, Cell};
use crate::scene::{Item, Text};

pub type Rect = (f64, f64, f64, f64);

/// One step from the top record down to what an editor edits.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A field of a record (the field's schema, for its default).
    Field(Value),
    /// An item of a list.
    Item(usize),
    /// The body of an enum's variant: the record itself when tagged.
    Variant { tag: Option<String>, name: String },
}

/// What a control or heading does.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Number,
    Text,
    Multiline,
    Host,
    Json,
    Bool,
    Choice,
    Slider,
    Vec3(usize),
    Optional,
    Variant,
    Remove(usize),
    Add,
    /// A group heading of the form keyed `form`.
    Flip {
        form: String,
        label: String,
    },
    /// A nested struct's heading.
    Nest(String),
}

/// Where a control sits in the record, and the editor it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub steps: Vec<Step>,
    /// The editor's field schema and the value it shows.
    pub field: Value,
    pub value: Value,
    pub what: What,
}

impl Target {
    /// The names of the fields on the way down, as the QML's rows nest.
    pub fn names(&self) -> Vec<String> {
        self.steps
            .iter()
            .filter_map(|s| match s {
                Step::Field(f) => Some(name_of(f)),
                _ => None,
            })
            .collect()
    }

    /// Which control this is, whatever the values: stays the same while
    /// the record changes under it.
    pub fn key(&self) -> String {
        let mut out: Vec<String> = self
            .steps
            .iter()
            .map(|s| match s {
                Step::Field(f) => format!("f:{}", name_of(f)),
                Step::Item(i) => format!("i:{i}"),
                Step::Variant { name, .. } => format!("v:{name}"),
            })
            .collect();
        out.push(format!("{:?}", self.what));
        out.join("/")
    }

    /// Whether a click gives it keyboard focus, so a focused field loses it.
    pub fn takes_focus(&self) -> bool {
        !matches!(
            self.what,
            What::Choice | What::Variant | What::Flip { .. } | What::Nest(_)
        )
    }
}

/// What the user did to a control.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A field's editing finished with this text.
    Text(String),
    /// A host editor supplied a replacement value.
    Edited(Value),
    /// A switch was toggled to this.
    Toggle(bool),
    /// A combo's entry was activated.
    Pick(usize),
    /// A slider moved to this value.
    Slide(f64),
    /// A button or heading was clicked.
    Click,
}

/// A drawn control the host makes live.
#[derive(Debug, Clone)]
pub enum Widget {
    Control(Control),
    /// A multi-line TextArea on its box, with its text.
    Area(String),
    /// A host editor slot, keyed by schema type.
    Host(String),
}

#[derive(Debug, Clone, Default)]
pub struct FormPaint {
    pub items: Vec<Item>,
    /// Every control and heading, with where it is.
    pub controls: Vec<(Rect, Target, Widget)>,
    pub headings: Vec<(Rect, Target)>,
    /// The rows showing, as paths of field names in drawing order.
    pub rows: Vec<String>,
    /// The form's implicit height.
    pub height: f64,
}

/// How each control looks right now, keyed by its place in `controls`.
#[derive(Debug, Clone, Default)]
pub struct FormLook {
    pub states: HashMap<usize, State>,
    /// Controls the host draws itself (a live text field), by index.
    pub bare: HashSet<usize>,
    /// Leave every control out.
    pub all_bare: bool,
    /// Implicit heights of host editors, by schema type.
    pub host_editor_heights: HashMap<String, f64>,
}

#[derive(Debug, Clone)]
pub struct PropertyForm {
    pub fields: Vec<Value>,
    pub value: Value,
    /// Headings over named fields: `[{label, fields, collapsed}]`.
    pub groups: Vec<Value>,
    pub label_width: f64,
    /// Group headings flipped from how the schema starts them, by form.
    flipped: HashSet<String>,
    /// Nested structs opened or closed by the user, by key.
    nests: HashMap<String, bool>,
}

fn present(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Null))
}

pub fn num(f: f64) -> Value {
    let f = if f == 0.0 { 0.0 } else { f };
    if f.fract() == 0.0 && f.abs() < 9e15 {
        Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
    }
}

fn as_f64(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}

/// JavaScript's `String(n)`.
pub fn js_number_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if n == 0.0 {
        return "0".into();
    }
    let a = n.abs();
    if !(1e-6..1e21).contains(&a) {
        let s = format!("{n:e}");
        return match s.split_once('e') {
            Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
            _ => s,
        };
    }
    if n.fract() == 0.0 {
        return format!("{}", n as i128);
    }
    format!("{n}")
}

/// `Number(v)` for a value a field holds.
fn js_value_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::String(s) => js_number(s).unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// `shown`: seven significant digits, no f32 noise.
pub fn shown(v: Option<&Value>) -> String {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return String::new();
    };
    let n = js_value_number(v);
    if n.is_finite() && n.fract() == 0.0 {
        return js_number_string(n);
    }
    if !n.is_finite() {
        return js_number_string(n);
    }
    let p: f64 = format!("{n:.6e}").parse().unwrap_or(n);
    js_number_string(p)
}

// Give choices readable labels without changing the values an edit writes.
fn option_label(field: &Value, key: String) -> String {
    field["ui"]["option_labels"]
        .get(&key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or(key)
}

/// "bar_color" reads as "Bar color".
pub fn label_of(field: &Value) -> String {
    if let Some(l) = field.pointer("/ui/label").and_then(Value::as_str)
        && !l.is_empty()
    {
        return l.into();
    }
    let spaced = field
        .get("name")
        .map(js_string)
        .unwrap_or_default()
        .replace('_', " ");
    let mut c = spaced.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn name_of(field: &Value) -> String {
    field.get("name").map(js_string).unwrap_or_default()
}

fn default_of(field: &Value) -> Value {
    field.get("default").cloned().unwrap_or(Value::Null)
}

fn value_of(value: &Value, field: &Value) -> Value {
    match value.as_object().and_then(|o| o.get(&name_of(field))) {
        Some(v) => v.clone(),
        None => default_of(field),
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Array(a) => !a.is_empty(),
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Object(_) => true,
    }
}

fn kind_of(field: &Value) -> String {
    field
        .get("type")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("text")
        .into()
}

fn ui_str<'a>(field: &'a Value, key: &str) -> &'a str {
    field
        .get("ui")
        .and_then(|u| u.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn ui_flag(field: &Value, key: &str) -> bool {
    field.get("ui").and_then(|u| u.get(key)).is_some_and(truthy)
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// What a fresh value of type `t` starts as.
pub fn zero_of(t: &Value) -> Value {
    if t.is_null() {
        return Value::Null;
    }
    let min = as_f64(t.get("min"));
    match kind_of(t).as_str() {
        "bool" => Value::Bool(false),
        "int" | "number" => num(min.filter(|m| *m > 0.0).unwrap_or(0.0)),
        "color" => "#FFFFFF".into(),
        "vec3" => serde_json::json!([0, 0, 0]),
        "choice" => t
            .get("options")
            .and_then(Value::as_array)
            .and_then(|o| o.first().cloned())
            .unwrap_or_else(|| "".into()),
        "list" => Value::Array(vec![]),
        "map" => Value::Object(Map::new()),
        "optional" | "opaque" => Value::Null,
        "struct" => {
            let mut out = Map::new();
            for f in arr(t.get("fields").unwrap_or(&Value::Null)) {
                let v = if present(f.get("default")) {
                    default_of(&f)
                } else {
                    zero_of(&f)
                };
                out.insert(name_of(&f), v);
            }
            Value::Object(out)
        }
        "enum" => match t
            .get("variants")
            .and_then(Value::as_array)
            .and_then(|v| v.first())
        {
            Some(v) => variant_value(t, v),
            None => Value::Null,
        },
        _ => "".into(),
    }
}

fn tag_of(field: &Value) -> Option<String> {
    field
        .get("tag")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// A variant's fresh value: serde's internal `{tag: Name, ...}` or the
/// external `"Name"` / `{Name: payload}`.
fn variant_value(t: &Value, variant: &Value) -> Value {
    let fields = variant.get("fields").and_then(Value::as_array);
    let has_fields = fields.is_some_and(|f| !f.is_empty());
    let name = name_of(variant);
    let body = has_fields
        .then(|| zero_of(&serde_json::json!({"type": "struct", "fields": variant.get("fields")})));
    if let Some(tag) = tag_of(t) {
        let mut out = body
            .and_then(|b| b.as_object().cloned())
            .unwrap_or_default();
        out.insert(tag, name.into());
        return Value::Object(out);
    }
    let inner = variant.get("inner").filter(|v| truthy(v));
    if !has_fields && inner.is_none() {
        return name.into();
    }
    let mut out = Map::new();
    out.insert(
        name,
        match inner {
            Some(i) => zero_of(i),
            None => body.unwrap_or(Value::Null),
        },
    );
    Value::Object(out)
}

fn variant_name(field: &Value, v: &Value) -> String {
    if let Some(tag) = tag_of(field) {
        return v.get(&tag).map(js_string).unwrap_or_default();
    }
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => o.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

fn variant_of(field: &Value, v: &Value) -> Option<Value> {
    let name = variant_name(field, v);
    arr(field.get("variants").unwrap_or(&Value::Null))
        .into_iter()
        .find(|x| name_of(x) == name)
}

fn object_or_empty(v: &Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o.clone(),
        _ => Map::new(),
    }
}

/// `value` with `leaf` set at the end of `steps`, defaults filled in on the way.
pub fn apply(value: &Value, steps: &[Step], leaf: Value) -> Value {
    let Some((first, rest)) = steps.split_first() else {
        return leaf;
    };
    match first {
        Step::Field(f) => {
            let mut out = object_or_empty(value);
            let cur = value_of(value, f);
            out.insert(name_of(f), apply(&cur, rest, leaf));
            Value::Object(out)
        }
        Step::Item(i) => {
            let mut list = arr(value);
            let cur = list.get(*i).cloned().unwrap_or(Value::Null);
            let next = apply(&cur, rest, leaf);
            if *i < list.len() {
                list[*i] = next;
            } else {
                list.resize(*i, Value::Null);
                list.push(next);
            }
            Value::Array(list)
        }
        Step::Variant { tag, name } => match tag {
            Some(tag) => {
                let mut out = object_or_empty(&apply(value, rest, leaf));
                out.insert(tag.clone(), name.clone().into());
                Value::Object(out)
            }
            None => {
                let body = value.get(name).cloned().unwrap_or(Value::Null);
                let mut out = Map::new();
                out.insert(name.clone(), apply(&body, rest, leaf));
                Value::Object(out)
            }
        },
    }
}

/// One box of a Qt Quick layout tree, and what it draws.
struct Node {
    kind: Kind,
    /// Implicit size.
    w: f64,
    h: f64,
    spacing: f64,
    kids: Vec<Kid>,
    draw: Draw,
}

#[derive(PartialEq)]
enum Kind {
    Leaf,
    Row,
    Col,
    /// A Loader (not a layout) whose item fills it.
    Wrap,
}

struct Kid {
    node: Node,
    fill: bool,
    pref: Option<f64>,
    min: Option<f64>,
    top: bool,
    margin: f64,
}

enum Draw {
    None,
    Label(String),
    Small(String),
    Heading {
        text: String,
        open: bool,
        target: Target,
    },
    Widget(Box<Widget>, Box<Target>),
}

impl Node {
    fn leaf(w: f64, h: f64, draw: Draw) -> Node {
        Node {
            kind: Kind::Leaf,
            w,
            h,
            spacing: 0.0,
            kids: vec![],
            draw,
        }
    }
    fn layout(kind: Kind, spacing: f64, kids: Vec<Kid>) -> Node {
        let mut n = Node {
            kind,
            w: 0.0,
            h: 0.0,
            spacing,
            kids,
            draw: Draw::None,
        };
        let (_, w, _) = n.hints();
        n.w = w;
        n.h = n.height();
        n
    }
    fn wrap(inner: Node) -> Node {
        Node {
            kind: Kind::Wrap,
            w: inner.w,
            h: inner.h,
            spacing: 0.0,
            kids: vec![Kid::fill(inner)],
            draw: Draw::None,
        }
    }

    /// Minimum, preferred and maximum width, as a parent layout reads them.
    fn hints(&self) -> (f64, f64, f64) {
        match self.kind {
            Kind::Leaf | Kind::Wrap => (0.0, self.w, f64::INFINITY),
            Kind::Row => {
                let gaps = self.spacing * self.kids.len().saturating_sub(1) as f64;
                let (mut a, mut b, mut c) = (gaps, gaps, gaps);
                for k in &self.kids {
                    let h = k.cell().hints();
                    a += h.0;
                    b += h.1;
                    c += h.2;
                }
                (a, b, c)
            }
            Kind::Col => {
                let (mut a, mut b, mut c) = (0f64, 0f64, 0f64);
                for k in &self.kids {
                    let h = k.cell().hints();
                    a = a.max(h.0 + k.margin);
                    b = b.max(h.1 + k.margin);
                    c = c.max(h.2 + k.margin);
                }
                (a, b, c)
            }
        }
    }

    fn height(&self) -> f64 {
        match self.kind {
            Kind::Leaf => self.h,
            Kind::Wrap => self.kids[0].node.h,
            Kind::Row => self
                .kids
                .iter()
                .map(|k| k.node.h.ceil())
                .fold(0.0, f64::max),
            Kind::Col => {
                let cells: Vec<Cell> = self.kids.iter().map(|k| Cell::fixed(k.node.h)).collect();
                qlayout::implicit(&cells, self.spacing)
            }
        }
    }
}

impl Kid {
    fn of(node: Node) -> Kid {
        Kid {
            node,
            fill: false,
            pref: None,
            min: None,
            top: false,
            margin: 0.0,
        }
    }
    fn fill(node: Node) -> Kid {
        Kid {
            fill: true,
            ..Kid::of(node)
        }
    }
    fn cell(&self) -> Cell {
        let (min, pref, max) = self.node.hints();
        match self.node.kind {
            Kind::Row | Kind::Col => Cell {
                implicit: pref,
                min: Some(min),
                preferred: None,
                max: Some(max),
                fill: self.fill,
            },
            _ => Cell {
                implicit: self.node.w,
                min: self.min,
                preferred: self.pref,
                max: None,
                fill: self.fill,
            },
        }
    }
}

struct Ctx<'a, 'b> {
    p: &'a Painter<'b>,
    record: Value,
    flipped: &'a HashSet<String>,
    nests: &'a HashMap<String, bool>,
    host_editor_heights: &'a HashMap<String, f64>,
    live_forms: HashSet<String>,
    live_nests: HashSet<String>,
    rows: Vec<String>,
}

/// `read`: a sibling, a dotted path below one, or `/path` from the top.
fn read(c: &Ctx, fields: &[Value], value: &Value, path: &str) -> Value {
    let from_top = path.starts_with('/');
    let mut steps: Vec<&str> = (if from_top { &path[1..] } else { path })
        .split('.')
        .collect();
    let mut at = if from_top {
        c.record.clone()
    } else {
        let first = steps.remove(0);
        match fields.iter().find(|f| name_of(f) == first) {
            Some(f) => value_of(value, f),
            None => value.get(first).cloned().unwrap_or(Value::Null),
        }
    };
    for s in steps {
        at = match &at {
            Value::Object(o) => o.get(s).cloned().unwrap_or(Value::Null),
            Value::Array(a) => s
                .parse::<usize>()
                .ok()
                .and_then(|i| a.get(i).cloned())
                .unwrap_or(Value::Null),
            _ => Value::Null,
        };
    }
    at
}

fn holds(c: &Ctx, fields: &[Value], value: &Value, when: Option<&Value>) -> bool {
    let Some(when) = when.filter(|w| truthy(w)) else {
        return true;
    };
    for part in arr(when.get("all").unwrap_or(&Value::Null)) {
        if !holds(c, fields, value, Some(&part)) {
            return false;
        }
    }
    let Some(path) = when
        .get("field")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return true;
    };
    let now = read(c, fields, value, path);
    if present(when.get("equals")) {
        return now == when["equals"];
    }
    if present(when.get("not_equals")) {
        return now != when["not_equals"];
    }
    let list = |k: &str| {
        when.get(k)
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
    };
    if let Some(one) = list("one_of") {
        return one.contains(&now);
    }
    if let Some(none) = list("not_one_of") {
        return !none.contains(&now);
    }
    truthy(&now)
}

struct Section {
    label: String,
    collapsed: bool,
    members: Vec<usize>,
}

fn sections(fields: &[Value], groups: &[Value]) -> Vec<Section> {
    let mut named: Vec<Section> = vec![];
    let mut placed: HashSet<String> = HashSet::new();
    fn group<'s>(named: &'s mut Vec<Section>, label: &str, collapsed: bool) -> &'s mut Section {
        match named.iter().position(|s| s.label == label) {
            Some(i) => &mut named[i],
            None => {
                named.push(Section {
                    label: label.into(),
                    collapsed,
                    members: vec![],
                });
                named.last_mut().unwrap()
            }
        }
    }
    for g in groups {
        let label = g.get("label").and_then(Value::as_str).unwrap_or("");
        let into = group(&mut named, label, g.get("collapsed").is_some_and(truthy));
        for name in arr(g.get("fields").unwrap_or(&Value::Null)) {
            let name = js_string(&name);
            if let Some(i) = fields.iter().position(|f| name_of(f) == name)
                && !placed.contains(&name)
            {
                into.members.push(i);
                placed.insert(name);
            }
        }
    }
    for (i, f) in fields.iter().enumerate() {
        let name = name_of(f);
        if placed.contains(&name) || f.get("ui").is_none_or(|u| !truthy(u)) {
            continue;
        }
        let g = ui_str(f, "group");
        if !g.is_empty() {
            group(&mut named, g, false).members.push(i);
            placed.insert(name);
        } else if ui_flag(f, "advanced") {
            group(&mut named, "Advanced", true).members.push(i);
            placed.insert(name);
        }
    }
    let loose: Vec<usize> = (0..fields.len())
        .filter(|&i| !placed.contains(&name_of(&fields[i])))
        .collect();
    let mut out = vec![];
    if !loose.is_empty() {
        out.push(Section {
            label: String::new(),
            collapsed: false,
            members: loose,
        });
    }
    out.extend(named);
    out
}

const SMALL: f64 = 11.0;
const TEXT: f64 = 12.0;

fn field_ctl(text: String) -> Widget {
    Widget::Control(Control::Field(Field {
        text,
        enabled: true,
        font_size: Some(TEXT),
        ..Default::default()
    }))
}

impl<'a, 'b> Ctx<'a, 'b> {
    fn widget(&self, w: Widget, h: f64, target: Target) -> Node {
        let iw = match &w {
            Widget::Control(c) => self.p.implicit_size(c).0,
            Widget::Area(_) | Widget::Host(_) => 0.0,
        };
        Node::leaf(iw, h, Draw::Widget(Box::new(w), Box::new(target)))
    }

    fn heading(&self, text: String, open: bool, target: Target) -> Kid {
        Kid::fill(Node::leaf(0.0, 22.0, Draw::Heading { text, open, target }))
    }

    fn small(&self, text: String, pref: Option<f64>) -> Kid {
        let (w, h) = if text.is_empty() {
            (0.0, self.p.line(SMALL, NORMAL))
        } else {
            self.p.measure.text(&text, SMALL, NORMAL)
        };
        Kid {
            pref,
            ..Kid::of(Node::leaf(w, h, Draw::Small(text)))
        }
    }

    fn form(
        &mut self,
        fields: &[Value],
        groups: &[Value],
        value: &Value,
        key: &str,
        label_width: f64,
        steps: &[Step],
    ) -> Node {
        self.live_forms.insert(key.into());
        let mut kids = vec![];
        for s in sections(fields, groups) {
            let flip = format!("{key}|{}", s.label);
            let open = if self.flipped.contains(&flip) {
                s.collapsed
            } else {
                !s.collapsed
            };
            let mut rows = vec![];
            if !s.label.is_empty() {
                let t = Target {
                    steps: steps.to_vec(),
                    field: Value::Null,
                    value: Value::Null,
                    what: What::Flip {
                        form: key.into(),
                        label: s.label.clone(),
                    },
                };
                rows.push(self.heading(s.label.clone(), open, t));
            }
            if open {
                for &i in &s.members {
                    let f = &fields[i];
                    let shows = {
                        let when = f.get("ui").and_then(|u| u.get("visible_when"));
                        holds(self, fields, value, when)
                    };
                    if shows {
                        let row = self.row(f, value, key, label_width, steps);
                        rows.push(Kid::fill(Node::wrap(row)));
                    }
                }
            }
            kids.push(Kid::fill(Node::layout(Kind::Col, 6.0, rows)));
        }
        Node::layout(Kind::Col, 6.0, kids)
    }

    fn row(
        &mut self,
        f: &Value,
        value: &Value,
        key: &str,
        label_width: f64,
        steps: &[Step],
    ) -> Node {
        let name = name_of(f);
        let mut steps = steps.to_vec();
        steps.push(Step::Field(f.clone()));
        let path: Vec<String> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Field(f) => Some(name_of(f)),
                _ => None,
            })
            .collect();
        self.rows.push(path.join("/"));
        let held = value_of(value, f);
        let key = format!("{key}/{name}");
        if kind_of(f) == "struct" {
            let open = *self.nests.get(&key).unwrap_or(&!ui_flag(f, "advanced"));
            self.live_nests.insert(key.clone());
            let t = Target {
                steps: steps.clone(),
                field: f.clone(),
                value: held.clone(),
                what: What::Nest(key.clone()),
            };
            let mut kids = vec![self.heading(label_of(f), open, t)];
            if open {
                let inner_value = if truthy(&held) {
                    held
                } else {
                    Value::Object(Map::new())
                };
                let form = self.form(
                    &arr(f.get("fields").unwrap_or(&Value::Null)),
                    &[],
                    &inner_value,
                    &key,
                    label_width - 10.0,
                    &steps,
                );
                kids.push(Kid {
                    margin: 10.0,
                    ..Kid::fill(Node::wrap(form))
                });
            }
            return Node::layout(Kind::Col, 6.0, kids);
        }
        let text = label_of(f);
        let (tw, th) = self.p.measure.text(&text, TEXT, NORMAL);
        let label = Kid {
            pref: Some(label_width),
            top: true,
            ..Kid::of(Node::leaf(tw, 7.0 + th, Draw::Label(text)))
        };
        let editor = self.editor(f, &held, &key, label_width, &steps);
        Node::layout(Kind::Row, 6.0, vec![label, Kid::fill(editor)])
    }

    fn target(&self, steps: &[Step], field: &Value, value: &Value, what: What) -> Target {
        Target {
            steps: steps.to_vec(),
            field: field.clone(),
            value: value.clone(),
            what,
        }
    }

    /// `PropertyEditor`: one value of `field`.
    fn editor(
        &mut self,
        field: &Value,
        value: &Value,
        key: &str,
        label_width: f64,
        steps: &[Step],
    ) -> Node {
        let kind = kind_of(field);
        let widget = ui_str(field, "widget");
        let unit = ui_str(field, "unit").to_string();
        let t = |what| self.target(steps, field, value, what);
        let mut kids = vec![];
        if kind != "list" && kind != "struct" {
            let slider =
                widget == "slider" && present(field.get("min")) && present(field.get("max"));
            let content = if let Some(&height) = self.host_editor_heights.get(&kind) {
                self.widget(Widget::Host(kind.clone()), height, t(What::Host))
            } else if slider {
                let step = as_f64(field.pointer("/ui/step"))
                    .filter(|s| *s != 0.0)
                    .unwrap_or(if kind == "int" { 1.0 } else { 0.0 });
                let n = js_value_number(value);
                let s = Slider {
                    value: if n.is_nan() { 0.0 } else { n },
                    from: as_f64(field.get("min")).unwrap_or(0.0),
                    to: as_f64(field.get("max")).unwrap_or(1.0),
                    step_size: step,
                    ticks: false,
                    enabled: true,
                    state: State::default(),
                };
                let mut sl = s.clone();
                sl.set_value(s.value);
                let ctl = self.widget(Widget::Control(Control::Slider(sl)), 26.0, t(What::Slider));
                Node::layout(
                    Kind::Row,
                    8.0,
                    vec![Kid::fill(ctl), self.small(shown(Some(value)), Some(36.0))],
                )
            } else if widget == "multiline" {
                let text = if value.is_null() {
                    String::new()
                } else {
                    js_string(value)
                };
                self.widget(Widget::Area(text), 72.0, t(What::Multiline))
            } else {
                match kind.as_str() {
                    "bool" => {
                        let sw = Control::Switch(Switch {
                            checked: *value == Value::Bool(true),
                            enabled: true,
                            ..Default::default()
                        });
                        let sw = self.widget(Widget::Control(sw), 28.0, t(What::Bool));
                        Node::layout(
                            Kind::Row,
                            5.0,
                            vec![Kid::of(sw), Kid::fill(Node::leaf(0.0, 0.0, Draw::None))],
                        )
                    }
                    "int" | "number" => {
                        self.widget(field_ctl(shown(Some(value))), 30.0, t(What::Number))
                    }
                    "vec3" => {
                        let v = match value {
                            Value::Array(a) => a.clone(),
                            _ => vec![Value::from(0); 3],
                        };
                        let kids = (0..3)
                            .map(|i| Kid {
                                min: Some(40.0),
                                ..Kid::fill(self.widget(
                                    field_ctl(shown(v.get(i))),
                                    30.0,
                                    t(What::Vec3(i)),
                                ))
                            })
                            .collect();
                        Node::layout(Kind::Row, 4.0, kids)
                    }
                    "choice" => {
                        let options: Vec<String> =
                            arr(field.get("options").unwrap_or(&Value::Null))
                                .iter()
                                .map(|value| option_label(field, js_string(value)))
                                .collect();
                        let current = arr(field.get("options").unwrap_or(&Value::Null))
                            .iter()
                            .position(|o| o == value);
                        self.combo(options, current, t(What::Choice))
                    }
                    "enum" => {
                        let variants = arr(field.get("variants").unwrap_or(&Value::Null));
                        let names: Vec<String> = variants.iter().map(name_of).collect();
                        let current = variant_of(field, value).map(|v| name_of(&v));
                        let at = current.and_then(|c| names.iter().position(|n| *n == c));
                        let labels = names
                            .into_iter()
                            .map(|name| option_label(field, name))
                            .collect();
                        self.combo(labels, at, t(What::Variant))
                    }
                    "optional" => {
                        let on = !value.is_null();
                        let sw = Control::Switch(Switch {
                            checked: on,
                            enabled: true,
                            ..Default::default()
                        });
                        let sw = self.widget(Widget::Control(sw), 28.0, t(What::Optional));
                        let inner = if on {
                            let mut f = field
                                .get("inner")
                                .cloned()
                                .unwrap_or_else(|| serde_json::json!({"type": "opaque"}));
                            if let (Some(o), Some(ui)) = (f.as_object_mut(), field.get("ui"))
                                && !o.contains_key("ui")
                            {
                                o.insert("ui".into(), ui.clone());
                            }
                            Node::wrap(self.editor(
                                &f,
                                value,
                                &format!("{key}?"),
                                label_width,
                                steps,
                            ))
                        } else {
                            Node::leaf(0.0, 0.0, Draw::None)
                        };
                        let mut kids = vec![Kid::of(sw), Kid::fill(inner)];
                        if !on {
                            kids.push(Kid::fill(Node::leaf(0.0, 0.0, Draw::None)));
                        }
                        Node::layout(Kind::Row, 6.0, kids)
                    }
                    "map" | "opaque" => {
                        let text = if value.is_null() {
                            String::new()
                        } else {
                            value.to_string()
                        };
                        self.widget(field_ctl(text), 30.0, t(What::Json))
                    }
                    _ => {
                        let text = if value.is_null() {
                            String::new()
                        } else {
                            js_string(value)
                        };
                        let mut ctl = field_ctl(text);
                        if let Widget::Control(Control::Field(f)) = &mut ctl {
                            f.max_length =
                                as_f64(field.get("max_len")).map(|m| m.max(0.0) as usize);
                        }
                        self.widget(ctl, 30.0, t(What::Text))
                    }
                }
            };
            let mut row = vec![Kid::fill(Node::wrap(content))];
            if !unit.is_empty() && kind != "optional" {
                row.push(self.small(unit, None));
            }
            kids.push(Kid::fill(Node::layout(Kind::Row, 4.0, row)));
        }
        if kind == "enum"
            && let Some(variant) = variant_of(field, value)
        {
            let vfields = arr(variant.get("fields").unwrap_or(&Value::Null));
            let inner = variant.get("inner").filter(|v| truthy(v));
            if !vfields.is_empty() || inner.is_some() {
                let tag = tag_of(field);
                let vname = name_of(&variant);
                let body = if tag.is_some() {
                    value.clone()
                } else {
                    value.get(&vname).cloned().unwrap_or(Value::Null)
                };
                let mut vsteps = steps.to_vec();
                vsteps.push(Step::Variant { tag, name: vname });
                let vkey = format!("{key}#");
                let node = match inner {
                    Some(i) => self.editor(i, &body, &vkey, label_width, &vsteps),
                    None => {
                        let body = if truthy(&body) {
                            body
                        } else {
                            Value::Object(Map::new())
                        };
                        self.form(&vfields, &[], &body, &vkey, label_width - 10.0, &vsteps)
                    }
                };
                kids.push(Kid {
                    margin: 10.0,
                    ..Kid::fill(Node::wrap(node))
                });
            }
        }
        if kind == "struct" {
            let body = if truthy(value) {
                value.clone()
            } else {
                Value::Object(Map::new())
            };
            let form = self.form(
                &arr(field.get("fields").unwrap_or(&Value::Null)),
                &[],
                &body,
                key,
                label_width,
                steps,
            );
            kids.push(Kid::fill(Node::wrap(form)));
        }
        if kind == "list" {
            let items = arr(value);
            let item_field = field
                .get("item")
                .filter(|v| truthy(v))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({"type": "text"}));
            for (i, v) in items.iter().enumerate() {
                let mut isteps = steps.to_vec();
                isteps.push(Step::Item(i));
                let ed = self.editor(&item_field, v, &format!("{key}/{i}"), label_width, &isteps);
                let remove = Button {
                    icon_name: "x".into(),
                    implicit_width: Some(26.0),
                    implicit_height: Some(26.0),
                    enabled: true,
                    ..Default::default()
                };
                let rm = self.widget(
                    Widget::Control(Control::Button(remove)),
                    26.0,
                    self.target(steps, field, value, What::Remove(i)),
                );
                kids.push(Kid::fill(Node::layout(
                    Kind::Row,
                    4.0,
                    vec![
                        Kid::fill(Node::wrap(ed)),
                        Kid {
                            top: true,
                            ..Kid::of(rm)
                        },
                    ],
                )));
            }
            let room = match as_f64(field.get("max_len")) {
                Some(m) => (items.len() as f64) < m,
                None => true,
            };
            if room {
                let add = Button {
                    icon_name: "plus".into(),
                    text: "Add item".into(),
                    implicit_height: Some(28.0),
                    font_size: Some(TEXT),
                    enabled: true,
                    ..Default::default()
                };
                kids.push(Kid::of(self.widget(
                    Widget::Control(Control::Button(add)),
                    28.0,
                    self.target(steps, field, value, What::Add),
                )));
            }
        }
        Node::layout(Kind::Col, 4.0, kids)
    }

    fn combo(&self, model: Vec<String>, current: Option<usize>, t: Target) -> Node {
        let c = Combo {
            model,
            current_index: current.unwrap_or(usize::MAX),
            enabled: true,
            font_size: Some(TEXT),
            ..Default::default()
        };
        self.widget(Widget::Control(Control::Combo(c)), 30.0, t)
    }
}

/// Lays `node` out in (x, y, w, h) and paints it.
fn place(node: &Node, r: Rect, p: &Painter, look: &FormLook, out: &mut FormPaint) {
    let (x, y, w, h) = r;
    match node.kind {
        Kind::Leaf => paint_leaf(node, r, p, look, out),
        Kind::Wrap => place(&node.kids[0].node, r, p, look, out),
        Kind::Row => {
            let cells: Vec<Cell> = node.kids.iter().map(Kid::cell).collect();
            let spots = qlayout::distribute(&cells, w, node.spacing);
            for ((k, c), (at, size)) in node.kids.iter().zip(&cells).zip(spots) {
                let kw = c.size_in(size);
                let kh = k.node.h.ceil().min(h);
                let ky = if k.top { 0.0 } else { qlayout::centre(h, kh) };
                place(&k.node, (x + at, y + ky, kw, kh), p, look, out);
            }
        }
        Kind::Col => {
            let mut at = 0.0;
            for k in &node.kids {
                let c = k.cell();
                let (_, _, max) = c.hints();
                let avail = w - k.margin;
                let kw = if k.fill { max.min(avail) } else { c.hints().1 };
                let kh = k.node.h.ceil();
                place(&k.node, (x + k.margin, y + at, kw, kh), p, look, out);
                at += kh + node.spacing;
            }
        }
    }
}

fn paint_leaf(node: &Node, (x, y, w, h): Rect, p: &Painter, look: &FormLook, out: &mut FormPaint) {
    match &node.draw {
        Draw::None => {}
        Draw::Label(text) => {
            let (tw, _) = p.measure.text(text, TEXT, NORMAL);
            let mut t = p.label(text, TEXT, (x, y, w, h), p.c("textDim"), 1.0);
            t.baseline = 7.0 + p.font(TEXT, NORMAL).ascent;
            t.content_width = tw;
            t.elide = true;
            out.items.push(Item::Text(t));
        }
        Draw::Small(text) => {
            if !text.is_empty() {
                out.items.push(Item::Text(p.label(
                    text,
                    SMALL,
                    (x, y, w, h),
                    p.c("textDim"),
                    1.0,
                )));
            }
        }
        Draw::Heading { text, open, target } => {
            let (tw, th) = p.measure.text(text, TEXT, DEMI_BOLD);
            let row_h = th.max(13.0);
            let ry = y + centred(h, row_h);
            out.items.push(p.glyph(
                if *open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                x,
                ry + centred(row_h, 13.0),
                13.0,
                p.c("textDim"),
                2.0,
                false,
            ));
            let mut t = p.label("", TEXT, (x + 17.0, ry, tw, th), p.c("text"), 1.0);
            t.text = text.clone();
            t.content_width = tw;
            t.weight = f64::from(DEMI_BOLD);
            t.baseline = p.font(TEXT, DEMI_BOLD).ascent;
            out.items.push(Item::Text(t));
            out.headings.push(((x, y, w, h), target.clone()));
        }
        Draw::Widget(widget, target) => {
            let index = out.controls.len();
            let mut widget = (**widget).clone();
            if let Widget::Control(c) = &mut widget {
                let st = look.states.get(&index).cloned().unwrap_or_default();
                match c {
                    Control::Button(b) => b.state = st,
                    Control::Switch(s) => s.state = st,
                    Control::Slider(s) => s.state = st,
                    Control::Combo(c) => c.state = st,
                    Control::Field(f) => f.state = st,
                    Control::Check(c) => c.state = st,
                }
            }
            let bare = look.all_bare || look.bare.contains(&index);
            match &widget {
                _ if bare => {}
                Widget::Control(c) => p.paint_control(c, x, y, w, h, &mut out.items),
                Widget::Host(_) => {}
                Widget::Area(text) => {
                    out.items.push(Item::Rect {
                        x,
                        y,
                        w,
                        h,
                        color: p.c("field"),
                        radius: 4.0,
                        border: Some(p.c("border")),
                        border_width: 1.0,
                        opacity: 1.0,
                    });
                    if !text.is_empty() {
                        out.items.push(Item::Text(Text {
                            x,
                            y,
                            w,
                            h,
                            text: text.clone(),
                            color: p.c("text"),
                            opacity: 1.0,
                            size: TEXT,
                            weight: f64::from(NORMAL),
                            italic: false,
                            baseline: 6.0 + p.font(TEXT, NORMAL).ascent,
                            h_align: 1,
                            left_padding: 10.0,
                            content_width: p.measure.input(text, TEXT, NORMAL),
                            elide: false,
                            line_height: p.line(TEXT, NORMAL),
                            breaks: p.measure.wrap(text, TEXT, NORMAL, w - 20.0),
                            family: None,
                        }));
                    }
                }
            }
            out.controls
                .push(((x, y, w, h), (**target).clone(), widget));
        }
    }
}

impl PropertyForm {
    pub fn new(fields: Vec<Value>, value: Value) -> Self {
        PropertyForm {
            fields,
            value,
            groups: vec![],
            label_width: 78.0,
            flipped: HashSet::new(),
            nests: HashMap::new(),
        }
    }

    /// `flip`: turns a top-level group heading over.
    pub fn flip(&mut self, label: &str) {
        self.toggle_flip(&format!("|{label}"));
    }

    fn toggle_flip(&mut self, key: &str) {
        if !self.flipped.remove(key) {
            self.flipped.insert(key.into());
        }
    }

    /// The form `w` wide at (x, y), as its QML paints it. Folding state of
    /// rows that went away is forgotten, as their delegates are.
    pub fn paint(&mut self, p: &Painter, (x, y): (f64, f64), w: f64, look: &FormLook) -> FormPaint {
        let mut c = Ctx {
            p,
            record: self.value.clone(),
            flipped: &self.flipped,
            nests: &self.nests,
            host_editor_heights: &look.host_editor_heights,
            live_forms: HashSet::new(),
            live_nests: HashSet::new(),
            rows: vec![],
        };
        let node = c.form(
            &self.fields,
            &self.groups,
            &self.value,
            "",
            self.label_width,
            &[],
        );
        let (forms, nests) = (c.live_forms, c.live_nests);
        let mut out = FormPaint {
            height: node.h,
            rows: c.rows,
            ..Default::default()
        };
        place(&node, (x, y, w, node.h), p, look, &mut out);
        self.nests.retain(|k, _| nests.contains(k));
        self.flipped
            .retain(|k| forms.contains(k.split('|').next().unwrap_or("")));
        out
    }

    /// What `input` on `target` reports: the whole next record, or `None`
    /// when it changes nothing (or only folds a heading).
    pub fn input(&mut self, target: &Target, input: Input) -> Option<Value> {
        let field = &target.field;
        let value = &target.value;
        let leaf = match (&target.what, input) {
            (What::Flip { form, label }, _) => {
                self.toggle_flip(&format!("{form}|{label}"));
                return None;
            }
            (What::Nest(key), _) => {
                let open = *self.nests.get(key).unwrap_or(&!ui_flag(field, "advanced"));
                self.nests.insert(key.clone(), !open);
                return None;
            }
            (What::Host, Input::Edited(value)) => value,
            (What::Bool, Input::Toggle(on)) => Value::Bool(on),
            (What::Number, Input::Text(text)) => {
                let n = js_number(&text);
                let n = match n {
                    Some(n) if !text.trim().is_empty() && n.is_finite() => n,
                    _ => return None,
                };
                let next = clamp(field, n);
                if js_value_number(value) == next && value.is_number() {
                    return None;
                }
                num(next)
            }
            (What::Text | What::Multiline, Input::Text(text)) => {
                let now = if value.is_null() {
                    String::new()
                } else {
                    js_string(value)
                };
                if text == now {
                    return None;
                }
                text.into()
            }
            (What::Slider, Input::Slide(v)) => num(clamp(field, v)),
            (What::Vec3(i), Input::Text(text)) => {
                let n = match js_number(&text) {
                    Some(n) if !text.trim().is_empty() && n.is_finite() => n,
                    _ => return None,
                };
                let mut v = match value {
                    Value::Array(a) => a.clone(),
                    _ => vec![Value::from(0); 3],
                };
                if v.len() <= *i {
                    v.resize(i + 1, Value::Null);
                }
                v[*i] = num(n);
                Value::Array(v)
            }
            (What::Choice, Input::Pick(i)) => {
                let v = arr(field.get("options").unwrap_or(&Value::Null))
                    .get(i)
                    .cloned()?;
                if v == *value {
                    return None;
                }
                v
            }
            (What::Json, Input::Text(text)) => {
                if text.trim().is_empty() {
                    if value.is_null() {
                        return None;
                    }
                    Value::Null
                } else {
                    serde_json::from_str(&text).ok()?
                }
            }
            (What::Optional, Input::Toggle(on)) => {
                if on {
                    if present(field.get("default")) {
                        default_of(field)
                    } else {
                        zero_of(field.get("inner").unwrap_or(&Value::Null))
                    }
                } else {
                    Value::Null
                }
            }
            (What::Variant, Input::Pick(i)) => {
                let picked = arr(field.get("variants").unwrap_or(&Value::Null))
                    .get(i)
                    .cloned()?;
                if variant_of(field, value).is_some_and(|v| name_of(&v) == name_of(&picked)) {
                    return None;
                }
                variant_value(field, &picked)
            }
            (What::Remove(i), _) => {
                let mut list = arr(value);
                if *i < list.len() {
                    list.remove(*i);
                }
                Value::Array(list)
            }
            (What::Add, _) => {
                let mut list = arr(value);
                let item = field
                    .get("item")
                    .filter(|v| truthy(v))
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({"type": "text"}));
                list.push(zero_of(&item));
                Value::Array(list)
            }
            _ => return None,
        };
        Some(apply(&self.value, &target.steps, leaf))
    }

    /// The most characters a field takes (`maximumLength`).
    pub fn max_length(target: &Target) -> Option<usize> {
        match target.what {
            What::Text => as_f64(target.field.get("max_len")).map(|m| m.max(0.0) as usize),
            _ => None,
        }
    }

    /// What a field shows once its editing finished: the value, formatted.
    pub fn shown_text(target: &Target) -> String {
        match target.what {
            What::Number => shown(Some(&target.value)),
            What::Vec3(i) => shown(target.value.get(i)),
            What::Json if !target.value.is_null() => target.value.to_string(),
            What::Text | What::Multiline if !target.value.is_null() => js_string(&target.value),
            _ => String::new(),
        }
    }
}

fn clamp(field: &Value, n: f64) -> f64 {
    let mut v = n;
    if let Some(m) = as_f64(field.get("min")) {
        v = v.max(m);
    }
    if let Some(m) = as_f64(field.get("max")) {
        v = v.min(m);
    }
    if kind_of(field) == "int" {
        // Math.round: halves go up.
        (v + 0.5).floor()
    } else {
        v
    }
}
