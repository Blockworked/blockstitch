//! blockstitch's dialogs as their QML paints them: the StitchDialog chrome
//! (dim, box, title, close button, footer buttons) around NameDialog,
//! TextEditorDialog, BlockSettingsDialog and a StitchScreenDialog of text
//! fields. Held to the QML by `tests/parity/dialogs-paint.sh`.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::controls::{Button, Check, Combo, Control, Field, State};
use crate::layout::centred;
use crate::measure::NORMAL;
use crate::paint::Painter;
use crate::scene::{Item, Text};

pub type Rect = (f64, f64, f64, f64);

const DIM: &str = "#a3101113";
const BOLD: u16 = 700;
/// The Controls default font, which Labels and plain Texts use.
const SMALL: f64 = 12.0;
const HEADER: f64 = 58.0;
/// DialogButtonBox: 8 above the buttons, 18 at the sides and below.
const FOOTER: f64 = 8.0 + 38.0 + 18.0;

/// One field of a BlockSettingsDialog, as its `fields` model spells it.
#[derive(Debug, Clone, Default)]
pub struct SettingsField {
    pub id: String,
    pub label: String,
    pub bool: bool,
    /// (label, value) pairs for a combo box.
    pub choices: Vec<(String, String)>,
    pub multiline: bool,
}

impl SettingsField {
    pub fn from_json(v: &Value) -> Self {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        SettingsField {
            id: s("id"),
            label: s("label"),
            bool: v.get("bool").and_then(Value::as_bool).unwrap_or(false),
            choices: v
                .get("choices")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|c| {
                            let t = |k: &str| {
                                c.get(k).and_then(Value::as_str).unwrap_or("").to_string()
                            };
                            (t("label"), t("value"))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            multiline: v.get("multiline").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

/// A custom block settings form and the arguments it was opened against.
pub struct SettingsDraft {
    pieces: Value,
    args: Value,
    inputs: Vec<(String, usize)>,
}

impl SettingsDraft {
    pub fn open(
        definition: &Value,
        button_id: &str,
        instruction: &Value,
    ) -> Option<(Self, Dialog)> {
        let pieces = definition.get("pieces")?.as_array()?;
        let button = pieces
            .iter()
            .find(|p| p["kind"] == "Button" && p["id"] == button_id)?;
        let args = instruction["args"].clone();
        let mut inputs = vec![];
        let mut fields = vec![];
        let mut values = Map::new();
        let declared: Vec<_> = pieces.iter().filter(|p| p["kind"] == "Input").collect();
        for id in button["inputs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let Some((index, input)) = declared.iter().enumerate().find(|(_, p)| p["id"] == id)
            else {
                continue;
            };
            let mut field = SettingsField::from_json(&serde_json::json!({
                "id": id, "label": input["name"], "bool": input["value_type"] == "Bool",
                "multiline": input["multiline"], "choices": input["ui"]["choices"]
            }));
            let value = args.get(index);
            if let Some(value) = value {
                values.insert(id.into(), value.clone());
            }
            if field.label.is_empty() {
                field.label = id.into();
            }
            fields.push(field);
            inputs.push((id.into(), index));
        }
        let mut dialog = Dialog::settings(fields, values);
        dialog.title_override = button["title"].as_str().map(str::to_owned);
        Some((
            Self {
                pieces: definition["pieces"].clone(),
                args,
                inputs,
            },
            dialog,
        ))
    }

    pub fn apply(
        &self,
        definition: &Value,
        current: &Value,
        changes: &Map<String, Value>,
    ) -> Result<Option<Value>, &'static str> {
        if changes.is_empty() {
            return Ok(None);
        }
        if definition["pieces"] != self.pieces {
            return Err("The block changed. Reopen its settings.");
        }
        let mut updated = current.clone();
        let mut args = current["args"].as_array().cloned().unwrap_or_default();
        for (id, value) in changes {
            let Some((_, index)) = self.inputs.iter().find(|(input, _)| input == id) else {
                return Err("The block's inputs changed. Reopen its settings.");
            };
            if self.args.get(*index) != args.get(*index) {
                return Err("An input changed while this screen was open. Reopen its settings.");
            }
            if args.len() <= *index {
                args.resize(*index + 1, Value::Null);
            }
            args[*index] = value.clone();
        }
        updated["args"] = Value::Array(args);
        Ok(Some(updated))
    }
}

#[derive(Debug, Clone)]
pub enum Kind {
    /// "Make a ..." or "Rename ...".
    Name {
        noun: String,
        /// The name being renamed, when renaming.
        rename: String,
        placeholder: String,
        text: String,
        error: String,
    },
    Text {
        text: String,
        /// The area's text as edited.
        draft: String,
        monospace: bool,
        read_only: bool,
    },
    Settings {
        fields: Vec<SettingsField>,
        /// What the dialog was opened with.
        values: Map<String, Value>,
        /// The fields changed from `values`, as Apply hands them over.
        changes: Map<String, Value>,
        error: String,
        /// Number fields holding something that isn't one.
        invalid: BTreeMap<String, bool>,
    },
    /// A StitchScreenDialog over a column of text fields.
    Screen {
        title: String,
        description: String,
        fields: Vec<String>,
    },
}

/// What the pointer can be over in a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Outside the box, on the dim.
    Outside,
    /// Inside, on nothing that takes a click.
    Dialog,
    Close,
    /// A footer button, or the settings dialog's Cancel (0) and Apply (1).
    Button(usize),
    /// The name field, a settings field or a screen field, by index.
    Field(usize),
    /// The text editor's area, or a settings field's.
    Area(usize),
    Check(usize),
    Combo(usize),
    /// The scrolling form.
    Scroll,
}

#[derive(Debug, Clone, Default)]
pub struct DialogLook {
    pub hovered: Option<Part>,
    pub down: Option<Part>,
    pub focus: Option<Part>,
    /// How far the form is scrolled.
    pub scroll: f64,
    /// The host draws the text fields and areas itself, over their rects.
    pub bare: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DialogPanel {
    pub items: Vec<Item>,
    /// Topmost last; each with the rect that clips it, if any.
    pub hits: Vec<(Rect, Part, Option<Rect>)>,
    /// The dialog's own box.
    pub frame: Rect,
    /// The scrolling viewport, and how tall what scrolls in it is.
    pub scroll_view: Option<Rect>,
    pub content_height: f64,
    /// The fields and combo boxes, as each would be built.
    pub controls: Vec<(Rect, Part, Control)>,
    /// Where each text area's text goes, with its font size, padding, wrap
    /// and monospace.
    pub areas: Vec<(Rect, Part, AreaStyle)>,
    pub reporter_controls: Vec<ReporterControl>,
}

#[derive(Debug, Clone)]
pub struct ReporterControl {
    pub bounds: Rect,
    pub field: usize,
    pub path: Vec<usize>,
    pub control: Control,
    pub choices: Vec<crate::rows::Choice>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaStyle {
    pub size: f64,
    pub padding: f64,
    pub wrap: bool,
    pub mono: bool,
    pub read_only: bool,
}

fn inside((x, y, w, h): Rect, px: f64, py: f64) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

impl DialogPanel {
    pub fn hit(&self, x: f64, y: f64) -> Part {
        self.hits
            .iter()
            .rev()
            .find(|(r, _, clip)| inside(*r, x, y) && clip.is_none_or(|c| inside(c, x, y)))
            .map(|h| h.1)
            .unwrap_or(if inside(self.frame, x, y) {
                Part::Dialog
            } else {
                Part::Outside
            })
    }

    pub fn max_scroll(&self) -> f64 {
        self.scroll_view
            .map_or(0.0, |v| (self.content_height - v.3).max(0.0))
    }
}

/// NameDialog's phrases: (make, rename, label).
fn phrases(noun: &str) -> (String, String, String) {
    let (make, rename, label) = match noun {
        "variable" => ("Make a Variable", "Rename Variable", "Variable name"),
        "list" => ("Make a List", "Rename List", "List name"),
        "dict" => ("Make a Dict", "Rename Dict", "Dict name"),
        _ => {
            return (
                format!("Make a {noun}"),
                format!("Rename {noun}"),
                "Name".into(),
            );
        }
    };
    (make.into(), rename.into(), label.into())
}

/// `BlockRegistry.componentEnabled`.
pub fn enabled(v: Option<&Value>) -> bool {
    match v {
        Some(v) => match v.get("kind").and_then(Value::as_str) {
            Some("Op") => v.get("op").and_then(Value::as_str) == Some("True"),
            Some("Bool") => v.get("value").and_then(Value::as_bool).unwrap_or(false),
            Some("Number") => v.get("value").and_then(Value::as_f64).unwrap_or(0.0) != 0.0,
            _ => false,
        },
        None => false,
    }
}

/// `BlockRegistry.componentValue`.
pub fn component_value(on: bool) -> Value {
    serde_json::json!({
        "kind": "Op", "op": if on { "True" } else { "False" }, "args": [],
        "saved": { "kind": "Bool" }
    })
}

/// A plain value a settings field shows: none of the editors take a reporter.
fn expression(v: Option<&Value>) -> bool {
    let Some(v) = v else { return false };
    let kind = v.get("kind").and_then(Value::as_str).unwrap_or("");
    let op = v.get("op").and_then(Value::as_str).unwrap_or("");
    !matches!(kind, "Number" | "Text" | "Bool")
        && !(kind == "Op" && (op == "True" || op == "False"))
}

/// `String(value.value)`.
fn shown(v: Option<&Value>) -> String {
    match v.and_then(|v| v.get("value")) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => crate::property_form::js_number_string(n.as_f64().unwrap_or(0.0)),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// What a dialog emits, in the order its QML signals fire.
#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    Accepted,
    Rejected,
    /// NameDialog's trimmed name, and the name being renamed.
    Submitted(String, String),
    TextAccepted(String),
    ApplyRequested(Value),
}

pub struct Dialog {
    pub kind: Kind,
    pub visible: bool,
    pub title_override: Option<String>,
}

impl Dialog {
    pub fn new(kind: Kind) -> Self {
        Dialog {
            kind,
            visible: true,
            title_override: None,
        }
    }

    pub fn name(noun: &str, rename: &str, placeholder: &str) -> Self {
        Dialog::new(Kind::Name {
            noun: noun.into(),
            rename: rename.into(),
            placeholder: placeholder.into(),
            text: rename.into(),
            error: String::new(),
        })
    }

    pub fn text(text: &str, monospace: bool, read_only: bool) -> Self {
        Dialog::new(Kind::Text {
            text: text.into(),
            draft: text.into(),
            monospace,
            read_only,
        })
    }

    pub fn settings(fields: Vec<SettingsField>, values: Map<String, Value>) -> Self {
        Dialog::new(Kind::Settings {
            fields,
            values,
            changes: Map::new(),
            error: String::new(),
            invalid: BTreeMap::new(),
        })
    }

    /// A settings field's value: its change, else what it opened with.
    pub fn current(&self, id: &str) -> Option<&Value> {
        match &self.kind {
            Kind::Settings {
                values, changes, ..
            } => changes.get(id).or_else(|| values.get(id)),
            _ => None,
        }
    }

    /// No settings field holds a number that isn't one.
    pub fn valid(&self) -> bool {
        match &self.kind {
            Kind::Settings { invalid, .. } => !invalid.values().any(|v| *v),
            _ => true,
        }
    }

    /// Shows a validation or apply error without closing the dialog.
    pub fn fail(&mut self, message: &str) {
        match &mut self.kind {
            Kind::Name { error, .. } | Kind::Settings { error, .. } => *error = message.into(),
            _ => {}
        }
        self.visible = true;
    }

    fn set_value(&mut self, id: &str, value: Value) {
        if let Kind::Settings {
            values,
            changes,
            error,
            ..
        } = &mut self.kind
        {
            if values.get(id) == Some(&value) {
                changes.remove(id);
            } else {
                changes.insert(id.into(), value);
            }
            error.clear();
        }
    }

    /// Edits one leaf in a reporter draft while preserving its enclosing chips.
    pub fn edit_reporter_leaf(&mut self, field: usize, path: &[usize], text: &str) {
        let Kind::Settings { fields, .. } = &self.kind else {
            return;
        };
        let Some(field) = fields.get(field) else {
            return;
        };
        let id = field.id.clone();
        let Some(mut reporter) = self.current(&id).cloned() else {
            return;
        };
        let Some(leaf) = path.iter().try_fold(&mut reporter, |value, index| {
            value.get_mut("args")?.get_mut(*index)
        }) else {
            return;
        };
        if shown(Some(leaf)) == text {
            return;
        }
        let number = (leaf["kind"] == "Number" && !text.trim().is_empty())
            .then(|| crate::collections::js_number(text))
            .flatten()
            .filter(|n| n.is_finite());
        *leaf = match number {
            Some(value) => {
                serde_json::json!({"kind":"Number","value":crate::property_form::num(value)})
            }
            None => serde_json::json!({"kind":"Text","value":text}),
        };
        self.set_value(&id, reporter);
    }

    pub fn selected(&mut self, part: Part, index: usize) {
        let (Kind::Settings { fields, .. }, Part::Combo(field)) = (&self.kind, part) else {
            return;
        };
        let Some(field) = fields.get(field) else {
            return;
        };
        let Some((_, value)) = field.choices.get(index) else {
            return;
        };
        let (id, value) = (
            field.id.clone(),
            serde_json::json!({"kind": "Text", "value": value}),
        );
        self.set_value(&id, value);
    }

    /// The user changed the text of a field or area to `text`.
    pub fn edited(&mut self, part: Part, text: &str) {
        let id = match (&mut self.kind, part) {
            (Kind::Name { text: t, error, .. }, Part::Field(0)) => {
                *t = text.into();
                error.clear();
                return;
            }
            (
                Kind::Text {
                    draft,
                    read_only: false,
                    ..
                },
                Part::Area(0),
            ) => {
                *draft = text.into();
                return;
            }
            (Kind::Screen { fields, .. }, Part::Field(i)) => {
                if let Some(f) = fields.get_mut(i) {
                    *f = text.into();
                }
                return;
            }
            (Kind::Settings { fields, .. }, Part::Field(i) | Part::Area(i)) => {
                match fields.get(i) {
                    Some(f) => f.id.clone(),
                    None => return,
                }
            }
            _ => return,
        };
        if let Part::Area(_) = part {
            self.set_value(&id, serde_json::json!({ "kind": "Text", "value": text }));
            return;
        }
        let numeric = self
            .current(&id)
            .and_then(|v| v.get("kind"))
            .and_then(Value::as_str)
            == Some("Number");
        let n = crate::collections::js_number(text).filter(|n| n.is_finite());
        let bad = numeric && (text.trim().is_empty() || n.is_none());
        if let Kind::Settings { invalid, .. } = &mut self.kind {
            invalid.insert(id.clone(), bad);
        }
        if bad {
            return;
        }
        let value = if numeric {
            serde_json::json!({ "kind": "Number", "value": crate::property_form::num(n.unwrap_or(0.0)) })
        } else {
            serde_json::json!({ "kind": "Text", "value": text })
        };
        self.set_value(&id, value);
    }

    /// A press on `part`.
    pub fn click(&mut self, part: Part) -> Vec<Signal> {
        match (&self.kind, part) {
            (Kind::Name { .. }, Part::Outside) => vec![],
            (_, Part::Outside | Part::Close) => self.reject(),
            (Kind::Settings { .. }, Part::Button(0)) => self.reject(),
            (Kind::Settings { changes, .. }, Part::Button(1)) => {
                if self.valid() {
                    vec![Signal::ApplyRequested(Value::Object(changes.clone()))]
                } else {
                    vec![]
                }
            }
            (Kind::Settings { fields, .. }, Part::Check(i)) => {
                let Some(id) = fields.get(i).map(|f| f.id.clone()) else {
                    return vec![];
                };
                let on = !enabled(self.current(&id));
                self.set_value(&id, component_value(on));
                vec![]
            }
            (Kind::Settings { .. }, _) => vec![],
            (
                Kind::Text {
                    read_only: true, ..
                },
                Part::Button(0),
            ) => self.reject(),
            (_, Part::Button(0)) => self.accept(),
            (_, Part::Button(1)) => self.reject(),
            _ => vec![],
        }
    }

    /// Whether a press on `part` takes the keyboard: not outside, and not on
    /// a disabled Apply.
    pub fn takes_focus(&self, part: Part) -> bool {
        match (&self.kind, part) {
            (_, Part::Outside | Part::Dialog | Part::Scroll) => false,
            (Kind::Settings { .. }, Part::Button(1)) => self.valid(),
            _ => true,
        }
    }

    /// Return in a field, or Ctrl+Return in the text editor.
    pub fn enter(&mut self, part: Part) -> Vec<Signal> {
        match (&self.kind, part) {
            (Kind::Name { .. }, Part::Field(0)) => self.accept(),
            (
                Kind::Text {
                    read_only: false, ..
                },
                Part::Area(0),
            ) => self.accept(),
            _ => vec![],
        }
    }

    pub fn escape(&mut self) -> Vec<Signal> {
        self.reject()
    }

    fn reject(&mut self) -> Vec<Signal> {
        self.visible = false;
        vec![Signal::Rejected]
    }

    fn accept(&mut self) -> Vec<Signal> {
        let mut out = vec![];
        match &self.kind {
            Kind::Name {
                noun, rename, text, ..
            } => {
                let name = text.trim();
                if name.is_empty() {
                    // It reopens with the error.
                    let empty = match noun.as_str() {
                        "variable" => "Variable name can't be empty",
                        "list" => "List name can't be empty",
                        "dict" => "Dict name can't be empty",
                        _ => "The name can't be empty",
                    };
                    self.fail(empty);
                    return vec![Signal::Accepted];
                }
                out.push(Signal::Submitted(name.into(), rename.clone()));
            }
            Kind::Text {
                draft,
                read_only: false,
                ..
            } => out.push(Signal::TextAccepted(draft.clone())),
            _ => {}
        }
        self.visible = false;
        out.push(Signal::Accepted);
        out
    }

    /// What has focus as the dialog opens.
    pub fn opening_focus(&self) -> Option<Part> {
        match self.kind {
            Kind::Name { .. } => Some(Part::Field(0)),
            Kind::Text { .. } => Some(Part::Area(0)),
            _ => None,
        }
    }

    pub fn title(&self) -> String {
        if let Some(title) = &self.title_override {
            return title.clone();
        }
        match &self.kind {
            Kind::Name { noun, rename, .. } => {
                let (make, re, _) = phrases(noun);
                if rename.is_empty() { make } else { re }
            }
            Kind::Text { read_only, .. } => if *read_only {
                "Inspect value"
            } else {
                "Edit text"
            }
            .into(),
            Kind::Settings { .. } => String::new(),
            Kind::Screen { title, .. } => title.clone(),
        }
    }

    /// The footer's buttons, in order: (text, primary).
    pub fn buttons(&self) -> Vec<(&'static str, bool)> {
        match &self.kind {
            Kind::Name { .. } | Kind::Screen { .. } => vec![("OK", true), ("Cancel", false)],
            Kind::Text {
                read_only: true, ..
            } => vec![("Close", false)],
            Kind::Text { .. } => vec![("Done", true), ("Cancel", false)],
            Kind::Settings { .. } => vec![],
        }
    }

    /// The box's width in a window `ww` wide.
    fn width(&self, ww: f64) -> f64 {
        match &self.kind {
            Kind::Name { .. } => 384f64.min(ww - 32.0).max(0.0),
            Kind::Screen { .. } => 560f64.min(ww - 32.0).max(0.0),
            Kind::Text { .. } => (ww - 48.0).min(640.0),
            Kind::Settings { .. } => 540f64.min(ww - 32.0),
        }
    }

    /// Everything the open dialog paints in a `ww` by `wh` window.
    pub fn paint(&self, p: &Painter, ww: f64, wh: f64, look: &DialogLook) -> DialogPanel {
        self.paint_with_reporters(p, ww, wh, look, None)
    }

    pub fn paint_with_reporters(
        &self,
        p: &Painter,
        ww: f64,
        wh: f64,
        look: &DialogLook,
        layout: Option<&crate::layout::Context<'_>>,
    ) -> DialogPanel {
        let mut d = Draw {
            p,
            look,
            layout,
            out: DialogPanel::default(),
        };
        d.dialog(self, ww, wh);
        d.out
    }
}

struct Draw<'a, 'p> {
    p: &'a Painter<'p>,
    look: &'a DialogLook,
    layout: Option<&'a crate::layout::Context<'p>>,
    out: DialogPanel,
}

impl Draw<'_, '_> {
    fn reporter(
        &mut self,
        i: usize,
        value: &Value,
        boolean: bool,
        (x, y, w): (f64, f64, f64),
    ) -> f64 {
        use crate::layout::{ChipOptions, Kind, Slot};
        let Some(layout) = self.layout else {
            return 0.0;
        };
        let hint = self.label("Reporter inputs", (x, y, w), self.p.c("textDim"));
        let Ok(chip) = layout.chip(
            value,
            &ChipOptions {
                force_boolean: boolean,
                ..Default::default()
            },
        ) else {
            return hint;
        };
        let y = y + hint + 5.0;
        let mut items = vec![];
        self.p.paint(&chip, x, y, &mut items);
        if self.look.bare {
            let mut trail = vec![
                (Some("settings".into()), None),
                (None, Some(Slot::Field(String::new()))),
            ];
            crate::value_drag::walk(&chip, x, y, &mut trail, &mut |node, x, y, at| {
                let Some(at) = at else { return };
                let (control, choices) = match &node.kind {
                    Kind::Leaf { text, .. } => {
                        items.retain(|item| !matches!(item, Item::Text(t) if t.x == x && t.y == y && t.left_padding == 7.0));
                        (
                            Control::Field(Field {
                                text: text.clone(),
                                enabled: true,
                                ..Default::default()
                            }),
                            vec![],
                        )
                    }
                    Kind::EnumLeaf { choices, .. } => {
                        let value = crate::value_drag::value_argument(value, &at.path)
                            .and_then(|value| value["value"].as_str());
                        items.retain(|item| !matches!(item,
                            Item::Rect { x: a, y: b, w, h, .. } if *a == x && *b == y && *w == node.w && *h == node.h
                        ) && !matches!(item, Item::Text(t) if t.x >= x && t.y >= y && t.x < x + node.w && t.y < y + node.h));
                        (
                            Control::Combo(Combo {
                                model: choices.iter().map(|c| c.label.clone()).collect(),
                                current_index: choices
                                    .iter()
                                    .position(|c| Some(c.value.as_str()) == value)
                                    .unwrap_or(usize::MAX),
                                enabled: true,
                                ..Default::default()
                            }),
                            choices.clone(),
                        )
                    }
                    _ => return,
                };
                self.out.reporter_controls.push(ReporterControl {
                    bounds: (x, y, node.w, node.h),
                    field: i,
                    path: at.path,
                    control,
                    choices,
                });
            });
        }
        self.out.items.extend(items);
        hint + 5.0 + chip.h
    }

    fn rect(&mut self, (x, y, w, h): Rect, color: String, radius: f64, border: Option<String>) {
        let bw = if border.is_some() { 1.0 } else { 0.0 };
        self.out.items.push(Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border,
            border_width: bw,
            opacity: 1.0,
        });
    }

    fn state(&self, part: Part) -> State {
        State {
            hovered: self.look.hovered == Some(part),
            down: self.look.down == Some(part),
            focus: self.look.focus == Some(part),
            visual_focus: false,
        }
    }

    /// A word-wrapping Text `w` wide; its height.
    fn wrapped(
        &mut self,
        text: &str,
        size: f64,
        weight: u16,
        (x, y, w): (f64, f64, f64),
        color: String,
    ) -> f64 {
        let (_, h, t) = self.wrapped_text(text, size, weight, (x, y, w), color);
        self.out.items.push(Item::Text(t));
        h
    }

    fn wrapped_text(
        &self,
        text: &str,
        size: f64,
        weight: u16,
        (x, y, w): (f64, f64, f64),
        color: String,
    ) -> (f64, f64, Text) {
        let (cw, h, breaks) = self.p.measure.wrapped(text, size, weight, w);
        let lines = (breaks.len() + 1) as f64;
        let mut t = self.p.label("", size, (x, y, w, h), color, 1.0);
        t.text = text.into();
        t.weight = f64::from(weight);
        t.baseline = self.p.font(size, weight).ascent;
        t.content_width = cw;
        if !breaks.is_empty() {
            t.line_height = h / lines;
        }
        t.breaks = breaks;
        (cw, h, t)
    }

    fn wrapped_height(&self, text: &str, size: f64, weight: u16, w: f64) -> f64 {
        self.p.measure.wrapped(text, size, weight, w).1
    }

    fn label(&mut self, text: &str, (x, y, w): (f64, f64, f64), color: String) -> f64 {
        let h = self.p.line(SMALL, NORMAL);
        self.out.items.push(Item::Text(self.p.label(
            text,
            SMALL,
            (x, y, w, h),
            color,
            1.0,
        )));
        h
    }

    fn control(&mut self, r: Rect, part: Part, clip: Option<Rect>, c: Control) {
        let bare = self.look.bare && matches!(c, Control::Field(_) | Control::Combo(_));
        if !bare {
            self.p
                .paint_control(&c, r.0, r.1, r.2, r.3, &mut self.out.items);
        }
        self.out.hits.push((r, part, clip));
        if matches!(c, Control::Field(_) | Control::Combo(_)) {
            self.out.controls.push((r, part, c));
        }
    }

    /// A TextArea: its box, then its text. `at_end` puts the cursor (and so
    /// the dumped baseline) on the last line.
    #[allow(clippy::too_many_arguments)]
    fn area(
        &mut self,
        (x, y, w, h): Rect,
        part: Part,
        text: &str,
        style: AreaStyle,
        text_box: Rect,
        at_end: bool,
        clip: Option<Rect>,
    ) {
        self.out.areas.push((text_box, part, style));
        self.out.hits.push(((x, y, w, h), part, clip));
        if self.look.bare || text.is_empty() {
            return;
        }
        let p = self.p;
        let font = p.font_in(style.mono, style.size, NORMAL);
        let line = font.height.ceil();
        let (tx, ty, tw, th) = text_box;
        let breaks = if style.wrap {
            p.measure
                .wrap(text, style.size, NORMAL, tw - 2.0 * style.padding)
        } else {
            vec![]
        };
        let lines = if style.wrap {
            breaks.len() + 1
        } else {
            text.matches('\n').count() + 1
        };
        let row = if at_end { lines - 1 } else { 0 };
        self.out.items.push(Item::Text(Text {
            x: tx,
            y: ty,
            w: tw,
            h: th,
            text: text.into(),
            color: p.c("text"),
            opacity: 1.0,
            size: style.size,
            weight: f64::from(NORMAL),
            italic: false,
            baseline: style.padding + row as f64 * line + font.ascent,
            h_align: 1,
            left_padding: style.padding + 4.0,
            content_width: p.measure.edit(text, style.size, NORMAL).0,
            elide: false,
            line_height: line,
            breaks,
            family: style.mono.then(|| "monospace".into()),
        }));
    }

    fn dialog(&mut self, d: &Dialog, ww: f64, wh: f64) {
        let p = self.p;
        let w = d.width(ww);
        let title = d.title();
        let header_text = (w - 44.0 - 38.0).max(0.0);
        let header = if title.is_empty() {
            0.0
        } else {
            HEADER.max(self.wrapped_height(&title, 16.0, BOLD, header_text) + 28.0)
        };
        let buttons = d.buttons();
        let footer = if buttons.is_empty() { 0.0 } else { FOOTER };
        let bottom = if buttons.is_empty() { 22.0 } else { 6.0 };
        let cw = w - 44.0;
        let natural = self.content_height(d, cw);
        let implicit = header + 4.0 + natural + bottom + footer;
        let h = match d.kind {
            Kind::Settings { .. } => 600f64.min(wh - 32.0),
            Kind::Text { .. } => implicit,
            _ => implicit.min(wh - 32.0).max(0.0),
        };
        let (x, y) = ((ww - w) / 2.0, (wh - h) / 2.0);
        self.out.frame = (x, y, w, h);
        self.rect((0.0, 0.0, ww, wh), DIM.into(), 0.0, None);
        self.rect((x, y, w, h), p.c("panel"), 12.0, Some(p.c("border")));
        let ch = h - header - 4.0 - bottom - footer;
        let (cx, cy) = (x + 22.0, y + header + 4.0);
        self.content(d, (cx, cy, cw, ch));
        // The footer's buttons, right-aligned.
        if !buttons.is_empty() {
            let mut right = x + w - 18.0;
            let by = y + h - footer + 8.0;
            let mut placed = vec![];
            for (i, (text, primary)) in buttons.iter().enumerate().rev() {
                let b = Button {
                    text: (*text).into(),
                    primary: *primary,
                    enabled: true,
                    state: self.state(Part::Button(i)),
                    ..Default::default()
                };
                let bw = p.implicit_size(&Control::Button(b.clone())).0;
                right -= bw;
                placed.push(((right, by, bw, 38.0), i, b));
                right -= 8.0;
            }
            for (r, i, b) in placed.into_iter().rev() {
                self.control(r, Part::Button(i), None, Control::Button(b));
            }
        }
        if header > 0.0 {
            let (_, th, t) = self.wrapped_text(
                &title,
                16.0,
                BOLD,
                (x + 22.0, 0.0, header_text),
                p.c("text"),
            );
            let mut t = t;
            t.y = y + centred(header, th);
            self.out.items.push(Item::Text(t));
            let close = Button {
                icon_name: "x".into(),
                flat: true,
                radius: Some(15.0),
                implicit_width: Some(30.0),
                implicit_height: Some(30.0),
                enabled: true,
                state: self.state(Part::Close),
                ..Default::default()
            };
            let r = (x + w - 14.0 - 30.0, y + centred(header, 30.0), 30.0, 30.0);
            self.control(r, Part::Close, None, Control::Button(close));
        }
    }

    /// How tall the content is with nothing to stop it.
    fn content_height(&self, d: &Dialog, cw: f64) -> f64 {
        let p = self.p;
        match &d.kind {
            Kind::Name { error, .. } => {
                let mut h = p.line(SMALL, NORMAL) + 8.0 + 34.0;
                if !error.is_empty() {
                    h += 8.0 + self.wrapped_height(error, SMALL, NORMAL, cw);
                }
                h
            }
            Kind::Text {
                draft: text,
                monospace,
                read_only,
                ..
            } => {
                let b = self.text_box_height(text, *monospace, cw);
                if *read_only {
                    b
                } else {
                    b + 8.0 + p.line(11.0, NORMAL)
                }
            }
            Kind::Settings { .. } => 0.0,
            Kind::Screen {
                description,
                fields,
                ..
            } => {
                let mut h = 0.0;
                if !description.is_empty() {
                    h += self.wrapped_height(description, SMALL, NORMAL, cw);
                }
                let n = fields.len() as f64;
                h + n * 34.0 + (n - 1.0).max(0.0) * 12.0
            }
        }
    }

    fn text_box_height(&self, text: &str, mono: bool, cw: f64) -> f64 {
        let p = self.p;
        let line = p.font_in(mono, 13.0, NORMAL).height.ceil();
        let lines = if text.is_empty() {
            1
        } else if mono {
            text.matches('\n').count() + 1
        } else {
            p.measure.wrap(text, 13.0, NORMAL, cw - 2.0 - 18.0).len() + 1
        };
        360f64.min(140f64.max(lines as f64 * line + 20.0))
    }

    fn content(&mut self, d: &Dialog, (x, y, w, h): Rect) {
        let p = self.p;
        match &d.kind {
            Kind::Name {
                noun,
                placeholder,
                text,
                error,
                ..
            } => {
                let clip = (x, y, w, h);
                self.clip(clip);
                let top = y - self.look.scroll;
                let (_, _, label) = phrases(noun);
                let lw = p.measure.text(&label, SMALL, NORMAL).0;
                let lh = self.label(&label, (x, top, lw), p.c("text"));
                let fy = top + lh + 8.0;
                let field = Field {
                    text: text.clone(),
                    placeholder_text: placeholder.clone(),
                    enabled: true,
                    state: self.state(Part::Field(0)),
                    ..Default::default()
                };
                self.control(
                    (x, fy, w, 34.0),
                    Part::Field(0),
                    Some(clip),
                    Control::Field(field),
                );
                if !error.is_empty() {
                    self.wrapped(error, SMALL, NORMAL, (x, fy + 42.0, w), p.c("danger"));
                }
                self.unclip();
                self.scrolls(clip, self.content_height(d, w));
            }
            Kind::Text {
                draft: text,
                monospace,
                read_only,
                ..
            } => {
                let bh = self.text_box_height(text, *monospace, w);
                let focus = self.look.focus == Some(Part::Area(0));
                self.rect(
                    (x, y, w, bh),
                    p.c("field"),
                    6.0,
                    Some(p.c(if focus { "accent" } else { "border" })),
                );
                let inner = (x + 1.0, y + 1.0, w - 2.0, bh - 2.0);
                self.clip(inner);
                let style = AreaStyle {
                    size: 13.0,
                    padding: 9.0,
                    wrap: !monospace,
                    mono: *monospace,
                    read_only: *read_only,
                };
                self.area(
                    (x, y, w, bh),
                    Part::Area(0),
                    text,
                    style,
                    inner,
                    !read_only,
                    None,
                );
                self.unclip();
                if !read_only {
                    let hint = "Enter adds a line. Ctrl+Enter saves.";
                    let (tw, _) = p.measure.text(hint, 11.0, NORMAL);
                    let lh = p.line(11.0, NORMAL);
                    self.out.items.push(Item::Text(p.label(
                        hint,
                        11.0,
                        (x, y + bh + 8.0, tw, lh),
                        p.c("textDim"),
                        1.0,
                    )));
                }
            }
            Kind::Settings {
                fields,
                values: initial,
                error,
                ..
            } => {
                let invalid = &!d.valid();
                let message = if *invalid {
                    "Enter a finite number".to_string()
                } else {
                    error.clone()
                };
                let eh = if message.is_empty() {
                    0.0
                } else {
                    self.wrapped_height(&message, SMALL, NORMAL, w) + 12.0
                };
                let view = (x, y, w, (h - eh - 12.0 - 38.0).max(0.0));
                self.clip(view);
                let mut at = y - self.look.scroll;
                let lh = p.line(SMALL, NORMAL);
                for (i, f) in fields.iter().enumerate() {
                    if i > 0 {
                        at += 14.0;
                    }
                    let value = d.current(&f.id);
                    let lw = p.measure.text(&f.label, SMALL, NORMAL).0.ceil();
                    self.label(&f.label, (x, at, lw), p.c("text"));
                    at += lh + 5.0;
                    if let Some(value) = value.filter(|value| expression(Some(value))) {
                        at += self.reporter(i, value, f.bool, (x, at, w));
                        continue;
                    }
                    if f.bool {
                        let c = Check {
                            text: "Enabled".into(),
                            checked: enabled(value),
                            enabled: true,
                            state: self.state(Part::Check(i)),
                        };
                        let cw = p.implicit_size(&Control::Check(c.clone())).0.ceil();
                        self.control(
                            (x, at, cw, 28.0),
                            Part::Check(i),
                            Some(view),
                            Control::Check(c),
                        );
                        at += 28.0;
                    } else if !f.choices.is_empty() {
                        let want = value.and_then(|v| v.get("value")).and_then(Value::as_str);
                        let c = Combo {
                            model: f.choices.iter().map(|c| c.0.clone()).collect(),
                            current_index: f
                                .choices
                                .iter()
                                .position(|c| Some(c.1.as_str()) == want)
                                .unwrap_or(usize::MAX),
                            enabled: true,
                            state: self.state(Part::Combo(i)),
                            ..Default::default()
                        };
                        self.control(
                            (x, at, w, 34.0),
                            Part::Combo(i),
                            Some(view),
                            Control::Combo(c),
                        );
                        at += 34.0;
                    } else if f.multiline {
                        let r = (x, at, w, 110.0);
                        self.rect(r, p.c("field"), 6.0, Some(p.c("border")));
                        let style = AreaStyle {
                            size: SMALL,
                            padding: 6.0,
                            wrap: true,
                            mono: false,
                            read_only: false,
                        };
                        self.area(r, Part::Area(i), &shown(value), style, r, false, Some(view));
                        at += 110.0;
                    } else {
                        let field = Field {
                            text: shown(initial.get(&f.id)),
                            enabled: true,
                            state: self.state(Part::Field(i)),
                            ..Default::default()
                        };
                        self.control(
                            (x, at, w, 34.0),
                            Part::Field(i),
                            Some(view),
                            Control::Field(field),
                        );
                        at += 34.0;
                    }
                }
                self.unclip();
                let natural = at + self.look.scroll - y;
                self.scrolls(view, natural);
                let mut by = y + view.3 + 12.0;
                if !message.is_empty() {
                    self.wrapped(&message, SMALL, NORMAL, (x, by, w), p.c("danger"));
                    by += eh;
                }
                // Cancel and Apply, right-aligned in a RowLayout.
                let cancel = Button {
                    text: "Cancel".into(),
                    enabled: true,
                    state: self.state(Part::Button(0)),
                    ..Default::default()
                };
                let apply = Button {
                    text: "Apply".into(),
                    primary: true,
                    enabled: !invalid,
                    state: self.state(Part::Button(1)),
                    ..Default::default()
                };
                let aw = p.implicit_size(&Control::Button(apply.clone())).0.ceil();
                let cw = p.implicit_size(&Control::Button(cancel.clone())).0.ceil();
                let ax = x + w - aw;
                let cx = ax - 5.0 - cw;
                self.control(
                    (cx, by, cw, 38.0),
                    Part::Button(0),
                    None,
                    Control::Button(cancel),
                );
                self.control(
                    (ax, by, aw, 38.0),
                    Part::Button(1),
                    None,
                    Control::Button(apply),
                );
            }
            Kind::Screen {
                description,
                fields,
                ..
            } => {
                let mut top = y;
                let mut described = None;
                if !description.is_empty() {
                    let (_, dh, t) =
                        self.wrapped_text(description, SMALL, NORMAL, (x, y, w), p.c("textDim"));
                    described = Some(t);
                    top += dh;
                }
                let view = (x, top, w, (y + h - top).max(0.0));
                self.clip(view);
                let mut at = top - self.look.scroll;
                for (i, text) in fields.iter().enumerate() {
                    let field = Field {
                        text: text.clone(),
                        enabled: true,
                        state: self.state(Part::Field(i)),
                        ..Default::default()
                    };
                    self.control(
                        (x, at, w, 34.0),
                        Part::Field(i),
                        Some(view),
                        Control::Field(field),
                    );
                    at += 46.0;
                }
                self.unclip();
                let n = fields.len() as f64;
                self.scrolls(view, n * 34.0 + (n - 1.0).max(0.0) * 12.0);
                // The page's header paints after its content.
                if let Some(t) = described {
                    self.out.items.push(Item::Text(t));
                }
            }
        }
    }

    fn scrolls(&mut self, view: Rect, height: f64) {
        self.out.scroll_view = Some(view);
        self.out.content_height = height;
        self.out.hits.insert(0, (view, Part::Scroll, None));
    }

    /// ScrollView and its Flickable each clip.
    fn clip(&mut self, (x, y, w, h): Rect) {
        for _ in 0..2 {
            self.out.items.push(Item::Clip { x, y, w, h });
        }
    }

    fn unclip(&mut self) {
        self.out.items.push(Item::Unclip);
        self.out.items.push(Item::Unclip);
    }
}
