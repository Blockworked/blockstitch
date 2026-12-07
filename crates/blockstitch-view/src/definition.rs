//! Make a Block's model, ported from `BlockDefinitionEditor.qml`: the pieces
//! being edited (labels, inputs, branches, buttons) with their stable ids,
//! the branches and separators, the preview's groups, shape, color, icon and
//! details, what `validate()` refuses and the draft a host gets. Fields the
//! editor doesn't show ride along in each piece's saved JSON. Held to the
//! real editor by `tests/parity/definition.sh`.

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::collections::js_number;

/// What the host's runtime supports, as the editor's capability flags.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub allow_branches: bool,
    /// Off when a reporter's branches can't run.
    pub allow_reporter_branches: bool,
    pub allow_defaults: bool,
    pub allow_custom_color: bool,
    pub shapes: Vec<String>,
    pub color_presets: Vec<String>,
    /// The Details popup's title, note and identifier placeholder.
    pub details_title: String,
    pub details_note: String,
    pub identifier_placeholder: String,
}

pub const COLOR_PRESETS: [&str; 23] = [
    "#4C97FF", "#9966FF", "#C65BCF", "#FFBF00", "#FFAB19", "#5BA9D0", "#59C059", "#FF8C1A",
    "#FF5B1F", "#FF6680", "#19B88E", "#FF4D4F", "#FF7F7F", "#FFB77B", "#FFF28A", "#8BF77A",
    "#78F0B0", "#70D5E8", "#7DB5F5", "#8080F5", "#C667E8", "#F27AED", "#B3B3B3",
];

impl Default for Config {
    fn default() -> Self {
        Config {
            allow_branches: true,
            allow_reporter_branches: true,
            allow_defaults: true,
            allow_custom_color: true,
            shapes: ["Normal", "Ending", "ReturnsValue", "ReturnsBool"]
                .map(String::from)
                .into(),
            color_presets: COLOR_PRESETS.map(String::from).into(),
            details_title: "Details".into(),
            details_note: "A public identifier and a description for this block.".into(),
            identifier_placeholder: "AUTHOR_BLOCKNAME".into(),
        }
    }
}

/// One row of the editor's piece model.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub component: bool,
    /// Label, Input, Branch or Button.
    pub kind: String,
    /// A label's or button's text, an input's or branch's name.
    pub name: String,
    pub value_type: String,
    pub id: String,
    /// The default's kind, or empty for none.
    pub default_kind: String,
    pub default_text: String,
    /// The piece as loaded or last patched, so unshown fields survive.
    pub json: Option<Map<String, Value>>,
    pub multiline: bool,
}

impl Piece {
    pub(crate) fn saved(&self) -> Map<String, Value> {
        self.json.clone().unwrap_or_default()
    }

    pub(crate) fn ui(&self) -> Map<String, Value> {
        match self.saved().get("ui") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        }
    }
}

/// A branch piece: its model index, name and the separator label below it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Branch {
    pub index: usize,
    pub name: String,
    pub sep: String,
    #[serde(rename = "sepIndex")]
    pub sep_index: i64,
}

/// A run of pieces the preview draws together: a component and the pieces
/// after it, or one plain piece.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub component: bool,
    pub indices: Vec<usize>,
}

/// What the editor sent its host.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    Create(Value),
    Edit(String, Value),
    Cancel,
}

/// The editor's popups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Appearance,
    Icon,
    Inputs,
    Details,
}

/// Version 4 UUIDs from a seeded xorshift, so tests can replay them.
#[derive(Debug, Clone, PartialEq)]
pub struct Ids(u64);

impl Ids {
    pub fn new(seed: u64) -> Self {
        Ids(seed | 1)
    }

    pub fn fresh(&mut self) -> String {
        let mut word = || {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        };
        let (a, b) = (word(), word());
        format!(
            "{:08x}-{:04x}-4{:03x}-{:x}{:03x}-{:012x}",
            a >> 32,
            (a >> 16) & 0xffff,
            a & 0xfff,
            8 | (b >> 62),
            (b >> 48) & 0xfff,
            b & 0xffff_ffff_ffff
        )
    }
}

/// The editor's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub config: Config,
    /// The block being edited; empty while making a new one.
    pub block_id: String,
    pub original: Option<Value>,
    pub pieces: Vec<Piece>,
    pub selected: i64,
    pub editing: i64,
    /// The in-place editor's text while a piece is being edited.
    pub editor_text: Option<String>,
    pub shape: String,
    pub color: String,
    /// Lucide name; empty means the default blocks icon.
    pub icon: String,
    pub identifier: String,
    pub description: String,
    pub custom_open: bool,
    pub hue: f64,
    pub saturation: f64,
    pub value: f64,
    pub validation_error: String,
    /// The separator fields' text, one per branch but the last.
    pub separators: Vec<String>,
    /// The branches the separator rows were built from.
    rows: Vec<Branch>,
    pub popup: Option<Popup>,
    pub icon_search: String,
    pub sent: Vec<Sent>,
    pub ids: Ids,
}

pub const NEW_NAME: &str = "block name";

fn blank(kind: &str, name: &str, value_type: &str, id: String) -> Piece {
    Piece {
        component: false,
        kind: kind.into(),
        name: name.into(),
        value_type: value_type.into(),
        id,
        default_kind: String::new(),
        default_text: String::new(),
        json: None,
        multiline: false,
    }
}

/// JavaScript's `String(v)` for the values a definition holds.
pub fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        Value::Number(n) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f == f.trunc() && f.abs() < 1e21 {
                format!("{}", f as i64)
            } else {
                format!("{f}")
            }
        }
        v => v.to_string(),
    }
}

fn num(f: f64) -> Value {
    serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
}

pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

pub(crate) fn finite_number(text: &str) -> bool {
    !js_trim(text).is_empty() && js_number(text).is_some_and(f64::is_finite)
}

/// `hsvToHex`: hue in degrees, saturation and value 0 to 1.
pub fn hsv_to_hex(h: f64, s: f64, v: f64) -> String {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let i = ((h / 60.0).floor() as i64).clamp(0, 5) as usize;
    let rgb = [
        [c, x, 0.0],
        [x, c, 0.0],
        [0.0, c, x],
        [0.0, x, c],
        [x, 0.0, c],
        [c, 0.0, x],
    ][i];
    let byte = |k: f64| ((k + m) * 255.0 + 0.5).floor() as i64;
    format!(
        "#{:02X}{:02X}{:02X}",
        byte(rgb[0]),
        byte(rgb[1]),
        byte(rgb[2])
    )
}

/// `hexToHsv`: `[hue, saturation, value]` of `#RRGGBB`, else None.
pub fn hex_to_hsv(hex: &str) -> Option<[f64; 3]> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let rgb: Vec<f64> = (0..3)
        .map(|i| f64::from(u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).unwrap()) / 255.0)
        .collect();
    let max = rgb.iter().copied().fold(f64::MIN, f64::max);
    let min = rgb.iter().copied().fold(f64::MAX, f64::min);
    let delta = max - min;
    let mut hue = 0.0;
    if delta != 0.0 {
        hue = if max == rgb[0] {
            60.0 * (((rgb[1] - rgb[2]) / delta) % 6.0)
        } else if max == rgb[1] {
            60.0 * ((rgb[2] - rgb[0]) / delta + 2.0)
        } else {
            60.0 * ((rgb[0] - rgb[1]) / delta + 4.0)
        };
    }
    Some([
        (hue + 360.0) % 360.0,
        if max == 0.0 { 0.0 } else { delta / max },
        max,
    ])
}

impl Definition {
    pub fn new(config: Config, seed: u64) -> Self {
        let mut d = Definition {
            config,
            block_id: String::new(),
            original: None,
            pieces: vec![],
            selected: 0,
            editing: -1,
            editor_text: None,
            shape: "Normal".into(),
            color: "#4C97FF".into(),
            icon: String::new(),
            identifier: String::new(),
            description: String::new(),
            custom_open: false,
            hue: 215.0,
            saturation: 0.7,
            value: 1.0,
            validation_error: String::new(),
            separators: vec![],
            rows: vec![],
            popup: None,
            icon_search: String::new(),
            sent: vec![],
            ids: Ids::new(seed),
        };
        d.reset();
        d
    }

    fn blank(&mut self, kind: &str, name: &str, value_type: &str) -> Piece {
        let id = self.ids.fresh();
        blank(kind, name, value_type, id)
    }

    /// Starts editing `def`, a definition as the host's state holds it.
    pub fn load(&mut self, def: &Value) {
        self.block_id = def["id"].as_str().unwrap_or("").into();
        self.original = Some(def.clone());
        self.pieces.clear();
        for p in def["pieces"].as_array().into_iter().flatten() {
            let kind = p["kind"].as_str().unwrap_or("").to_string();
            let text_like = kind == "Label" || kind == "Button";
            let name = if text_like { &p["text"] } else { &p["name"] };
            let name = if truthy(Some(name)) {
                js_string(name)
            } else {
                String::new()
            };
            let input = kind == "Input";
            let value_type = match &p["value_type"] {
                v if input && truthy(Some(v)) => js_string(v),
                _ => "Any".into(),
            };
            let id = match &p["id"] {
                v if truthy(Some(v)) => js_string(v),
                _ => self.ids.fresh(),
            };
            let default = &p["default_value"];
            let (default_kind, default_text) = if truthy(Some(default)) {
                (js_string(&default["kind"]), js_string(&default["value"]))
            } else {
                (String::new(), String::new())
            };
            self.pieces.push(Piece {
                component: truthy(p.get("component")),
                multiline: input && truthy(p.get("multiline")),
                kind,
                name,
                value_type,
                id,
                default_kind,
                default_text,
                json: p.as_object().cloned(),
            });
        }
        if self.pieces.is_empty() {
            let p = self.blank("Label", NEW_NAME, "Any");
            self.pieces.push(p);
        }
        self.selected = 0;
        self.editing = -1;
        self.editor_text = None;
        let field = |k: &str, or: &str| match &def[k] {
            v if truthy(Some(v)) => js_string(v),
            _ => or.to_string(),
        };
        self.shape = field("shape", "Normal");
        self.color = field("color", "#4C97FF");
        self.icon = field("icon", "");
        self.identifier = field("identifier", "");
        self.description = field("description", "");
        self.validation_error.clear();
        self.custom_open = false;
        self.popup = None;
        // Clearing the model empties the branch rows first.
        self.rows.clear();
        self.separators.clear();
        self.touched();
    }

    /// Starts a new block.
    pub fn reset(&mut self) {
        self.block_id.clear();
        self.original = None;
        self.pieces.clear();
        let p = self.blank("Label", NEW_NAME, "Any");
        self.pieces.push(p);
        self.selected = 0;
        self.editing = -1;
        self.editor_text = None;
        self.shape = if self.offers("Normal") {
            "Normal".into()
        } else {
            self.config.shapes.first().cloned().unwrap_or_default()
        };
        self.color = self
            .config
            .color_presets
            .first()
            .cloned()
            .unwrap_or_else(|| "#4C97FF".into());
        self.icon.clear();
        self.identifier.clear();
        self.description.clear();
        self.validation_error.clear();
        self.custom_open = false;
        self.popup = None;
        // Clearing the model empties the branch rows first.
        self.rows.clear();
        self.separators.clear();
        self.touched();
    }

    fn offers(&self, shape: &str) -> bool {
        self.config.shapes.iter().any(|s| s == shape)
    }

    /// The pieces changed. The branch rows rebuild, dropping separator
    /// drafts, only when the branches read differently (a Repeater keeps an
    /// equal array model).
    fn touched(&mut self) {
        let b = self.branches();
        if b == self.rows {
            return;
        }
        self.separators = b[..b.len().saturating_sub(1)]
            .iter()
            .map(|b| b.sep.clone())
            .collect();
        self.rows = b;
    }

    /// Sets a piece's fields; the model only reports a real change.
    fn set_piece(&mut self, i: usize, f: impl FnOnce(&mut Piece)) {
        let before = self.pieces[i].clone();
        f(&mut self.pieces[i]);
        if self.pieces[i] != before {
            self.touched();
        }
    }

    pub fn returns_value(&self) -> bool {
        self.shape == "ReturnsValue" || self.shape == "ReturnsBool"
    }

    pub fn has_branches(&self) -> bool {
        self.pieces.iter().any(|p| p.kind == "Branch")
    }

    pub fn branches_offered(&self) -> bool {
        self.config.allow_branches && (self.config.allow_reporter_branches || !self.returns_value())
    }

    pub fn offers_commands(&self) -> bool {
        self.offers("Normal") || self.offers("Ending")
    }

    pub fn offers_reporters(&self) -> bool {
        self.offers("ReturnsValue") || self.offers("ReturnsBool")
    }

    /// `branchInfo`.
    pub fn branches(&self) -> Vec<Branch> {
        let mut out = vec![];
        for (i, p) in self.pieces.iter().enumerate() {
            if p.kind != "Branch" {
                continue;
            }
            let (mut sep, mut sep_index) = (String::new(), -1);
            for (j, q) in self.pieces.iter().enumerate().skip(i + 1) {
                if q.kind == "Branch" {
                    break;
                }
                if q.kind == "Label" {
                    sep = q.name.clone();
                    sep_index = j as i64;
                    break;
                }
            }
            out.push(Branch {
                index: i,
                name: p.name.clone(),
                sep,
                sep_index,
            });
        }
        out
    }

    /// `previewGroups`.
    pub fn groups(&self) -> Vec<Group> {
        let mut groups: Vec<Group> = vec![];
        let mut open = false;
        for (i, p) in self.pieces.iter().enumerate() {
            if p.kind == "Branch" {
                open = false;
            } else if p.component {
                groups.push(Group {
                    component: true,
                    indices: vec![i],
                });
                open = true;
            } else if open {
                groups.last_mut().unwrap().indices.push(i);
            } else {
                groups.push(Group {
                    component: false,
                    indices: vec![i],
                });
            }
        }
        groups
    }

    fn selected_index(&self) -> Option<usize> {
        usize::try_from(self.selected)
            .ok()
            .filter(|&i| i < self.pieces.len())
    }

    pub fn commit_separator(&mut self, ordinal: usize, label: &str) {
        let Some(branch) = self.branches().get(ordinal).cloned() else {
            return;
        };
        let text = js_trim(label).to_string();
        if branch.sep_index >= 0 {
            self.set_piece(branch.sep_index as usize, |p| p.name = text);
        } else if !text.is_empty() {
            let at = branch.index + 1;
            let p = self.blank("Label", &text, "Any");
            self.pieces.insert(at, p);
            if self.selected >= at as i64 {
                self.selected += 1;
            }
            self.touched();
        }
    }

    pub fn commit_separator_edits(&mut self) {
        let branches = self.branches();
        let edits: Vec<(usize, String)> = self
            .separators
            .iter()
            .enumerate()
            .filter(|(i, s)| branches.get(*i).is_some_and(|b| &b.sep != *s))
            .map(|(i, s)| (i, s.clone()))
            .collect();
        for (i, text) in edits {
            self.commit_separator(i, &text);
        }
    }

    /// Types into separator field `ordinal`.
    pub fn type_separator(&mut self, ordinal: usize, text: &str) {
        if let Some(s) = self.separators.get_mut(ordinal) {
            *s = text.into();
        }
    }

    /// A separator field took the keyboard.
    pub fn focus_separator(&mut self) {
        self.commit_piece();
        self.selected = -1;
    }

    /// `branchPreviewWidth`: name lengths count UTF-16 units.
    pub fn branch_preview_width(&self) -> f64 {
        let mut width: f64 = 270.0;
        for b in self.branches() {
            let name = match &self.editor_text {
                Some(t) if self.editing == b.index as i64 => t.as_str(),
                _ => b.name.as_str(),
            };
            width = width.max(name.encode_utf16().count() as f64 * 10.0 + 170.0);
        }
        width
    }

    fn first_branch(&self) -> Option<usize> {
        self.pieces.iter().position(|p| p.kind == "Branch")
    }

    pub fn first_shape(&self, options: &[&str]) -> String {
        options
            .iter()
            .find(|s| self.offers(s))
            .map_or_else(|| self.shape.clone(), |s| s.to_string())
    }

    fn next_name(&self, prefix: &str) -> String {
        (1..)
            .map(|n| format!("{prefix}{n}"))
            .find(|c| {
                !self
                    .pieces
                    .iter()
                    .any(|p| p.kind != "Label" && &p.name == c)
            })
            .unwrap()
    }

    pub fn add_component(&mut self) {
        self.add_piece("Input", "Bool");
        let name = self.next_name("component");
        if let Some(i) = self.selected_index() {
            self.set_piece(i, |p| {
                p.component = true;
                p.name = name.clone();
                p.default_kind = "Bool".into();
                p.default_text = "false".into();
            });
            // The deferred focus finds the piece renamed.
            if self.editing == i as i64 {
                self.editor_text = Some(name);
            }
        }
    }

    /// Adds a piece after the selection (header pieces stay before the
    /// branches) and starts editing it.
    pub fn add_piece(&mut self, kind: &str, value_type: &str) {
        self.commit_piece();
        self.commit_separator_edits();
        if kind == "Branch" && self.has_branches() {
            let p = self.blank("Label", "", "Any");
            self.pieces.push(p);
            self.touched();
        }
        let name = match kind {
            "Label" => "label".into(),
            "Branch" => self.next_name("branch"),
            "Button" => self.next_name("settings"),
            _ => self.next_name("value"),
        };
        let mut at = self.pieces.len();
        if kind != "Branch" {
            if let Some(i) = self.selected_index() {
                at = i + 1;
            }
            if let Some(b) = self.first_branch() {
                at = at.min(b);
            }
        }
        let p = self.blank(kind, &name, value_type);
        self.pieces.insert(at, p);
        self.selected = at as i64;
        self.touched();
        self.begin_edit(at);
    }

    /// A click on piece `index`: edits it in place, its text selected.
    pub fn begin_edit(&mut self, index: usize) {
        if index >= self.pieces.len() {
            return;
        }
        // Only pieces the preview shows can take a click.
        let shown = self.pieces[index].kind == "Branch"
            || self.groups().iter().any(|g| g.indices.contains(&index));
        if !shown {
            return;
        }
        self.commit_piece();
        self.selected = index as i64;
        self.editing = index as i64;
        self.editor_text = Some(self.pieces[index].name.clone());
    }

    /// Types into the piece being edited.
    pub fn type_piece(&mut self, text: &str) {
        if self.editor_text.is_some() {
            self.editor_text = Some(text.into());
        }
    }

    pub fn commit_piece(&mut self) {
        if let (Some(text), Ok(i)) = (self.editor_text.clone(), usize::try_from(self.editing))
            && i < self.pieces.len()
        {
            let name = js_trim(&text).to_string();
            if !name.is_empty() || self.pieces[i].kind == "Label" {
                self.set_piece(i, |p| p.name = name);
            }
        }
        self.editor_text = None;
        self.editing = -1;
    }

    /// Escape in the in-place editor drops the typing.
    pub fn cancel_edit(&mut self) {
        self.editor_text = None;
        self.editing = -1;
    }

    /// A click on the preview's empty canvas.
    pub fn click_canvas(&mut self) {
        self.commit_piece();
        self.commit_separator_edits();
        self.selected = -1;
    }

    pub fn move_selected(&mut self, delta: i64) {
        self.commit_piece();
        self.commit_separator_edits();
        let target = self.selected + delta;
        if target < 0 || target >= self.pieces.len() as i64 {
            return;
        }
        // An out of range move does nothing, but the selection still follows.
        if let Some(i) = self.selected_index() {
            let p = self.pieces.remove(i);
            self.pieces.insert(target as usize, p);
            self.touched();
        }
        self.selected = target;
    }

    pub fn move_branch(&mut self, ordinal: i64, delta: i64) {
        self.commit_piece();
        self.commit_separator_edits();
        let branches = self.branches();
        let target = ordinal + delta;
        if ordinal < 0 || target < 0 || target >= branches.len() as i64 {
            return;
        }
        let (Some(from), Some(to)) = (
            branches.get(ordinal as usize).map(|b| b.index),
            branches.get(target as usize).map(|b| b.index),
        ) else {
            return;
        };
        let first = self.pieces[from].clone();
        let second = self.pieces[to].clone();
        self.set_piece(from, |p| *p = second);
        self.set_piece(to, |p| *p = first);
        self.selected = to as i64;
    }

    pub fn remove_branch(&mut self, ordinal: usize) {
        self.commit_piece();
        self.commit_separator_edits();
        let branches = self.branches();
        let Some(branch) = branches.get(ordinal).cloned() else {
            return;
        };
        // The separator after a branch belongs to its gap; the last branch
        // takes the gap before it instead.
        let sep = if ordinal + 1 < branches.len() {
            branch.sep_index
        } else if ordinal > 0 {
            branches[ordinal - 1].sep_index
        } else {
            -1
        };
        let mut indices = vec![branch.index];
        if sep >= 0 {
            indices.push(sep as usize);
        }
        indices.sort_unstable_by(|a, b| b.cmp(a));
        for i in indices {
            self.pieces.remove(i);
        }
        self.touched();
        let branches = self.branches();
        self.selected = if !branches.is_empty() {
            branches[ordinal.min(branches.len() - 1)].index as i64
        } else if !self.pieces.is_empty() {
            branch.index.min(self.pieces.len() - 1) as i64
        } else {
            -1
        };
    }

    pub fn remove_selected(&mut self) {
        if self.pieces.is_empty() {
            return;
        }
        self.commit_piece();
        self.commit_separator_edits();
        let Some(i) = self.selected_index() else {
            return;
        };
        if self.pieces[i].kind == "Branch" {
            if let Some(ordinal) = self.branches().iter().position(|b| b.index == i) {
                self.remove_branch(ordinal);
            }
            return;
        }
        let removed = self.pieces[i].id.clone();
        for j in 0..self.pieces.len() {
            if self.pieces[j].kind == "Button" {
                let inputs: Vec<Value> = match self.pieces[j].saved().get("inputs") {
                    Some(Value::Array(a)) => a
                        .iter()
                        .filter(|v| v.as_str() != Some(removed.as_str()))
                        .cloned()
                        .collect(),
                    _ => vec![],
                };
                self.update_button(j, json!({ "inputs": inputs }));
            }
        }
        self.pieces.remove(i);
        self.touched();
        self.selected = if self.pieces.is_empty() {
            -1
        } else {
            self.selected.clamp(0, self.pieces.len() as i64 - 1)
        };
    }

    pub fn set_input_default(&mut self, index: usize, kind: &str, text: &str) {
        self.set_piece(index, |p| {
            p.default_kind = kind.into();
            p.default_text = text.into();
        });
    }

    pub fn update_piece_ui(&mut self, index: usize, patch: &Value) {
        let mut saved = self.pieces[index].saved();
        let mut ui = self.pieces[index].ui();
        if let Value::Object(m) = patch {
            ui.extend(m.clone());
        }
        saved.insert("ui".into(), Value::Object(ui));
        self.set_piece(index, |p| p.json = Some(saved));
    }

    /// One choice a line, `label | value` or just a label.
    pub fn set_choices(&mut self, index: usize, text: &str) {
        let choices: Vec<Value> = text
            .split('\n')
            .filter(|l| !js_trim(l).is_empty())
            .map(|l| {
                let (label, value) = l.split_once('|').unwrap_or((l, l));
                json!({ "label": js_trim(label), "value": js_trim(value) })
            })
            .collect();
        self.update_piece_ui(index, &json!({ "choices": choices }));
        if let Some(first) = choices.first() {
            self.set_piece(index, |p| p.multiline = false);
            let p = &self.pieces[index];
            let held = p.default_kind == "Text"
                && choices
                    .iter()
                    .any(|c| c["value"].as_str() == Some(&p.default_text));
            if !held {
                let v = first["value"].as_str().unwrap_or("").to_string();
                self.set_input_default(index, "Text", &v);
            }
        }
    }

    pub fn update_button(&mut self, index: usize, patch: Value) {
        let mut saved = self.pieces[index].saved();
        if let Value::Object(m) = patch {
            saved.extend(m);
        }
        self.set_piece(index, |p| p.json = Some(saved));
    }

    pub fn set_multiline(&mut self, index: usize, on: bool) {
        self.set_piece(index, |p| p.multiline = on);
    }

    /// The inputs a settings button can show.
    pub fn screen_input_choices(&self) -> Vec<(String, String)> {
        self.pieces
            .iter()
            .filter(|p| p.kind == "Input")
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect()
    }

    fn input_default(p: &Piece) -> Option<Value> {
        if p.default_kind.is_empty() {
            return None;
        }
        let value = match p.default_kind.as_str() {
            "Number" => num(js_number(&p.default_text).unwrap_or(f64::NAN)),
            "Bool" => Value::Bool(p.default_text == "true"),
            _ => Value::String(p.default_text.clone()),
        };
        Some(json!({ "kind": p.default_kind, "value": value }))
    }

    pub fn defaults_valid(&self) -> bool {
        !self.pieces.iter().any(|p| {
            p.kind == "Input" && p.default_kind == "Number" && !finite_number(&p.default_text)
        })
    }

    /// The pieces as the host gets them.
    pub fn result_pieces(&self) -> Vec<Value> {
        let mut ids = self.ids.clone();
        self.pieces
            .iter()
            .map(|p| {
                let name = js_trim(&p.name).to_string();
                let mut piece = p.saved();
                piece.insert("kind".into(), json!(p.kind));
                let id = if p.id.is_empty() {
                    ids.fresh()
                } else {
                    p.id.clone()
                };
                piece.insert("id".into(), json!(id));
                if p.kind == "Label" || p.kind == "Button" {
                    piece.insert("text".into(), json!(name));
                    if p.kind == "Button" {
                        let title = piece.get("title").filter(|t| truthy(Some(t))).cloned();
                        piece.insert("title".into(), title.unwrap_or_else(|| json!(name)));
                        let inputs = piece.get("inputs").filter(|t| truthy(Some(t))).cloned();
                        piece.insert("inputs".into(), inputs.unwrap_or_else(|| json!([])));
                        piece.remove("name");
                    }
                } else {
                    piece.insert("name".into(), json!(name));
                    if p.kind == "Input" {
                        piece.insert("value_type".into(), json!(p.value_type));
                        if p.component {
                            piece.insert("component".into(), json!(true));
                        } else {
                            piece.remove("component");
                        }
                        if p.multiline && p.value_type != "Bool" {
                            piece.insert("multiline".into(), json!(true));
                        } else {
                            piece.remove("multiline");
                        }
                        // A host without defaults passes the stored one through.
                        if self.config.allow_defaults {
                            match Self::input_default(p) {
                                Some(v) => piece.insert("default_value".into(), v),
                                None => piece.remove("default_value"),
                            };
                        }
                    }
                }
                Value::Object(piece)
            })
            .collect()
    }

    /// What the host sends.
    pub fn draft(&self) -> Value {
        json!({
            "pieces": self.result_pieces(),
            "shape": self.shape,
            "color": self.color,
            "icon": self.icon,
            "identifier": js_trim(&self.identifier),
            "description": js_trim(&self.description),
        })
    }

    /// The first problem with the pieces, or "". The host still validates.
    pub fn validate(&self) -> String {
        if self.config.allow_defaults && !self.defaults_valid() {
            return "Enter a finite number for each numeric default".into();
        }
        let (mut has_label, mut after_branch) = (false, false);
        let mut names = std::collections::HashSet::new();
        for p in &self.pieces {
            let text = js_trim(&p.name);
            if p.kind == "Branch" {
                after_branch = true;
            }
            if p.component && after_branch {
                return "Components must come before branches".into();
            }
            if p.kind == "Button" {
                let saved = p.saved();
                let title = match saved.get("title") {
                    Some(t) if truthy(Some(t)) => js_string(t),
                    _ => text.to_string(),
                };
                if text.is_empty() || js_trim(&title).is_empty() || !has_items(saved.get("inputs"))
                {
                    return "Choose inputs for every settings button in Inputs".into();
                }
                continue;
            }
            if p.kind == "Label" {
                has_label |= !text.is_empty();
                continue;
            }
            if p.kind == "Branch" && self.returns_value() && !self.config.allow_reporter_branches {
                return "A block that returns a value can't have branches".into();
            }
            if text.is_empty() {
                return "Every input and branch needs a name".into();
            }
            if !names.insert(text.to_string()) {
                return "Input and branch names must be unique".into();
            }
        }
        let result = self.result_pieces();
        let shown: Vec<Value> = result
            .iter()
            .filter(|p| p["kind"] == "Button")
            .flat_map(|p| p["inputs"].as_array().cloned().unwrap_or_default())
            .collect();
        for input in result.iter().filter(|p| p["kind"] == "Input") {
            let ui = &input["ui"];
            let choices = ui["choices"].as_array().cloned().unwrap_or_default();
            if truthy(ui.get("screen_only")) && !shown.contains(&input["id"]) {
                return "Every hidden input needs a settings button".into();
            }
            if truthy(input.get("component"))
                && (truthy(ui.get("screen_only")) || !choices.is_empty())
            {
                return "Component toggles must stay on the block".into();
            }
            if choices.len() > 128 {
                return "A dropdown can have at most 128 choices".into();
            }
            let mut seen = vec![];
            for c in &choices {
                let label = c["label"].as_str().unwrap_or("");
                let value = &c["value"];
                if js_trim(label).is_empty() || !truthy(Some(value)) || seen.contains(value) {
                    return "Choices need labels and unique non-empty values".into();
                }
                seen.push(value.clone());
            }
            let default = &input["default_value"];
            if !choices.is_empty()
                && truthy(Some(default))
                && (default["kind"] != "Text" || !seen.contains(&default["value"]))
            {
                return "Choose a starting value from the dropdown choices".into();
            }
        }
        if !has_label {
            return "Give the block a name".into();
        }
        String::new()
    }

    /// Sends the draft, or shows why not. True when sent.
    pub fn submit(&mut self) -> bool {
        self.commit_piece();
        self.commit_separator_edits();
        self.validation_error = self.validate();
        if !self.validation_error.is_empty() {
            if self.config.allow_defaults && !self.defaults_valid() {
                self.popup = Some(Popup::Inputs);
            }
            return false;
        }
        let draft = self.draft();
        self.sent.push(if self.block_id.is_empty() {
            Sent::Create(draft)
        } else {
            Sent::Edit(self.block_id.clone(), draft)
        });
        true
    }

    pub fn cancel(&mut self) {
        self.sent.push(Sent::Cancel);
    }

    /// Shows a refusal from the host.
    pub fn fail(&mut self, message: &str) {
        self.validation_error = message.into();
    }

    pub fn set_returns_value(&mut self, on: bool) {
        self.shape = if on {
            self.first_shape(&["ReturnsValue", "ReturnsBool"])
        } else {
            self.first_shape(&["Normal", "Ending"])
        };
    }

    /// A preset swatch.
    pub fn pick_preset(&mut self, color: &str) {
        self.color = color.into();
        self.custom_open = false;
    }

    fn load_custom_color(&mut self, hex: &str) {
        let Some([h, s, v]) = hex_to_hsv(hex) else {
            return;
        };
        // A grey has no hue of its own: keep the one showing.
        if s > 0.001 && v > 0.001 {
            self.hue = h;
        }
        self.saturation = s;
        self.value = v;
    }

    pub fn toggle_custom(&mut self) {
        if !self.custom_open {
            let c = self.color.clone();
            self.load_custom_color(&c);
        }
        self.custom_open = !self.custom_open;
    }

    /// The picker square: saturation across, value down, each 0 to 1.
    pub fn pick_field(&mut self, s: f64, v: f64) {
        self.saturation = s.clamp(0.0, 1.0);
        self.value = v.clamp(0.0, 1.0);
        self.color = hsv_to_hex(self.hue, self.saturation, self.value);
    }

    pub fn pick_hue(&mut self, h: f64) {
        self.hue = h.clamp(0.0, 359.99);
        self.color = hsv_to_hex(self.hue, self.saturation, self.value);
    }

    /// The hex field finished: a valid `#RRGGBB` (the `#` optional) wins.
    pub fn enter_hex(&mut self, text: &str) {
        let typed = js_trim(text).to_uppercase();
        let hex = if typed.starts_with('#') {
            typed
        } else {
            format!("#{typed}")
        };
        if hex_to_hsv(&hex).is_some() {
            self.color = hex.clone();
            self.load_custom_color(&hex);
        }
    }

    pub fn open(&mut self, popup: Popup) {
        if popup == Popup::Inputs {
            self.commit_piece();
        }
        if popup == Popup::Icon {
            self.icon_search.clear();
        }
        self.popup = Some(popup);
    }

    pub fn close_popups(&mut self) {
        self.popup = None;
    }

    /// `Icons.paths` names matching the icon search.
    pub fn shown_icons<'a>(&self, all: &'a [&'a str]) -> Vec<&'a str> {
        let q = js_trim(&self.icon_search).to_lowercase();
        all.iter()
            .copied()
            .filter(|n| n.contains(q.as_str()))
            .collect()
    }
}

fn has_items(v: Option<&Value>) -> bool {
    v.and_then(Value::as_array).is_some_and(|a| !a.is_empty())
}
