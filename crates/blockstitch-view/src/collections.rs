//! A list's or dict's editor card, ported from `ListEditorCard.qml` and
//! `DictEditorCard.qml`: a header that drags the card and closes it, a row
//! of fields per item, an add button and a count. The cards float over the
//! canvas in view coordinates. `tests/collections.rs` holds the paint to
//! `tests/parity/collections.sh`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::controls::{Button, Control, Field, State};
use crate::measure::NORMAL;
use crate::paint::Painter;
use crate::scene::{Item, Text};

const HEADER: f64 = 44.0;
const FOOTER: f64 = 46.0;
const ROW: f64 = 34.0;
const SPACING: f64 = 6.0;
const PAD: f64 = 10.0;
const BUTTON: f64 = 28.0;
const INDEX_WIDTH: f64 = 18.0;
const KEY_WIDTH: f64 = 128.0;
const ARROW: f64 = 13.0;

/// A list as the host gives the canvas (`lists`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ListData {
    pub name: String,
    #[serde(default)]
    pub items: Vec<Value>,
    #[serde(default)]
    pub editor_visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_y: Option<f64>,
}

/// One key and value of a dict.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub key: String,
    pub value: Value,
}

/// A dict as the host gives the canvas (`dicts`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DictData {
    pub name: String,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub editor_visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_y: Option<f64>,
}

pub type Rect = (f64, f64, f64, f64);

/// A text field on a card.
#[derive(Debug, Clone, PartialEq)]
pub struct CardField {
    pub rect: Rect,
    pub text: String,
    pub placeholder: &'static str,
    /// Numbers show in the accent color.
    pub number: bool,
}

/// One item's or entry's row.
#[derive(Debug, Clone, PartialEq)]
pub struct CardRow {
    /// The list's index label.
    pub index: Option<Rect>,
    /// The item's field, or the key's and the value's.
    pub fields: Vec<CardField>,
    pub trash: Rect,
}

/// A card laid out, in the overlay's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub name: String,
    pub dict: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub close: Rect,
    /// The scrolled area between header and footer.
    pub body: Rect,
    /// How far the rows scroll (`contentY`), and how tall they are.
    pub scroll: f64,
    pub content_height: f64,
    pub rows: Vec<CardRow>,
    pub add: Rect,
}

/// What the pointer is over on a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Header,
    Close,
    Field(usize, usize),
    Trash(usize),
    Add,
    Body,
}

/// What a card is showing: the hovered and pressed parts, and the field
/// that has the keyboard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub hovered: Option<Part>,
    pub down: Option<Part>,
    pub focus: Option<(usize, usize)>,
}

/// `anchors.verticalCenter` offset of a `child` tall item in a `parent` tall
/// one: Qt centres an odd whole height on its lower half pixel.
fn centre(parent: f64, child: f64) -> f64 {
    let half = |h: f64| {
        if h.fract() == 0.0 && (h as i64) % 2 == 1 {
            (h + 1.0) / 2.0
        } else {
            h / 2.0
        }
    };
    half(parent) - half(child)
}

fn contains((x, y, w, h): Rect, px: f64, py: f64) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

fn text_of(v: &Value) -> String {
    match &v["value"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_string(n.as_f64().unwrap_or(0.0)),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

impl Card {
    fn lay_out(
        name: &str,
        dict: bool,
        at: (Option<f64>, Option<f64>),
        rows: Vec<(Option<Value>, Value)>,
        overlay: (f64, f64),
        scroll: f64,
    ) -> Card {
        let (w, cap) = if dict { (360.0, 420.0) } else { (300.0, 400.0) };
        let n = rows.len() as f64;
        let h = f64::min(cap, 90.0 + f64::max(64.0, n * 40.0 + 14.0));
        let x = at.0.unwrap_or(36.0).min((overlay.0 - w).max(0.0)).max(0.0);
        let y = at.1.unwrap_or(36.0).min((overlay.1 - h).max(0.0)).max(0.0);
        let body = (x, y + HEADER, w, h - HEADER - FOOTER);
        let content_height = if rows.is_empty() {
            2.0 * PAD + 44.0
        } else {
            2.0 * PAD + n * ROW + (n - 1.0) * SPACING
        };
        let scroll = scroll.clamp(0.0, (content_height - body.3).max(0.0));
        let rw = w - 2.0 * PAD;
        let trash_dy = centre(ROW, BUTTON);
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(i, (key, value))| {
                let (rx, ry) = (x + PAD, body.1 + PAD - scroll + i as f64 * (ROW + SPACING));
                let number = value["kind"] == "Number";
                let text = text_of(&value);
                if let Some(key) = key {
                    let vw = rw - KEY_WIDTH - ARROW - BUTTON - 3.0 * SPACING;
                    let vx = rx + KEY_WIDTH + SPACING + ARROW + SPACING;
                    CardRow {
                        index: None,
                        fields: vec![
                            CardField {
                                rect: (rx, ry, KEY_WIDTH, ROW),
                                text: key.as_str().unwrap_or("").into(),
                                placeholder: "key",
                                number: false,
                            },
                            CardField {
                                rect: (vx, ry, vw, ROW),
                                text,
                                placeholder: "value",
                                number,
                            },
                        ],
                        trash: (vx + vw + SPACING, ry + trash_dy, BUTTON, BUTTON),
                    }
                } else {
                    let fw = rw - INDEX_WIDTH - BUTTON - 2.0 * SPACING;
                    let fx = rx + INDEX_WIDTH + SPACING;
                    CardRow {
                        index: Some((rx, ry, INDEX_WIDTH, ROW)),
                        fields: vec![CardField {
                            rect: (fx, ry, fw, ROW),
                            text,
                            placeholder: "",
                            number,
                        }],
                        trash: (fx + fw + SPACING, ry + trash_dy, BUTTON, BUTTON),
                    }
                }
            })
            .collect();
        // The header's row sits 10 px in, 24 tall.
        let close = (
            x + w - PAD - BUTTON,
            y + PAD + centre(HEADER - 2.0 * PAD, BUTTON),
            BUTTON,
            BUTTON,
        );
        Card {
            name: name.into(),
            dict,
            x,
            y,
            w,
            h,
            close,
            body,
            scroll,
            content_height,
            rows,
            add: (x + PAD, y + h - FOOTER + centre(FOOTER, 30.0), 0.0, 30.0),
        }
    }

    pub fn list(l: &ListData, overlay: (f64, f64), scroll: f64) -> Card {
        let rows = l.items.iter().map(|v| (None, v.clone())).collect();
        Card::lay_out(
            &l.name,
            false,
            (l.editor_x, l.editor_y),
            rows,
            overlay,
            scroll,
        )
    }

    pub fn dict(d: &DictData, overlay: (f64, f64), scroll: f64) -> Card {
        let rows = d
            .entries
            .iter()
            .map(|e| (Some(Value::String(e.key.clone())), e.value.clone()))
            .collect();
        Card::lay_out(
            &d.name,
            true,
            (d.editor_x, d.editor_y),
            rows,
            overlay,
            scroll,
        )
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        contains((self.x, self.y, self.w, self.h), x, y)
    }

    fn add_button(&self) -> Button {
        Button {
            text: if self.dict { "Add entry" } else { "Add item" }.into(),
            icon_name: "plus".into(),
            implicit_height: Some(30.0),
            enabled: true,
            ..Default::default()
        }
    }

    /// The add button's box, now its label is measured.
    pub fn add_rect(&self, painter: &Painter) -> Rect {
        let (w, _) = painter.implicit_size(&Control::Button(self.add_button()));
        (self.add.0, self.add.1, w, self.add.3)
    }

    /// What part of the card `(x, y)` is on, if any.
    pub fn hit(&self, painter: &Painter, x: f64, y: f64) -> Option<Part> {
        if !self.contains(x, y) {
            return None;
        }
        if contains(self.close, x, y) {
            return Some(Part::Close);
        }
        if y < self.y + HEADER {
            return Some(Part::Header);
        }
        if contains(self.body, x, y) {
            for (i, r) in self.rows.iter().enumerate() {
                if contains(r.trash, x, y) {
                    return Some(Part::Trash(i));
                }
                if let Some(j) = r.fields.iter().position(|f| contains(f.rect, x, y)) {
                    return Some(Part::Field(i, j));
                }
            }
            return Some(Part::Body);
        }
        contains(self.add_rect(painter), x, y).then_some(Part::Add)
    }

    /// The card as its QML paints it.
    pub fn paint(&self, painter: &Painter, look: Look, out: &mut Vec<Item>) {
        self.paint_with(painter, look, true, out);
    }

    /// The card, leaving its text fields out when a frontend draws them.
    pub fn paint_with(&self, painter: &Painter, look: Look, fields: bool, out: &mut Vec<Item>) {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        let rect = |x, y, w, h, color: String, radius, border: Option<String>| Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border_width: if border.is_some() { 1.0 } else { 0.0 },
            border,
            opacity: 1.0,
        };
        let dim = painter.c("textDim");
        let clear = || "#00000000".to_string();
        out.push(rect(
            x,
            y,
            w,
            h,
            painter.c("panel"),
            12.0,
            Some(painter.c("borderSoft")),
        ));
        out.push(Item::Clip { x, y, w, h });
        out.push(rect(x, y, w, HEADER, clear(), 0.0, None));
        out.push(rect(
            x,
            y + HEADER - 1.0,
            w,
            1.0,
            painter.c("borderSoft"),
            0.0,
            None,
        ));
        let (hx, hy, hh) = (x + PAD, y + PAD, HEADER - 2.0 * PAD);
        let icon = if self.dict { "book-key" } else { "layers" };
        out.push(painter.glyph(
            icon,
            hx,
            hy + centre(hh, 16.0),
            16.0,
            dim.clone(),
            2.0,
            false,
        ));
        let tw = w - 2.0 * PAD - 16.0 - BUTTON - 16.0;
        let (cw, th) = painter.measure.text(&self.name, 13.0, 600);
        out.push(Item::Text(Text {
            x: hx + 24.0,
            y: hy + centre(hh, th),
            w: tw,
            h: th,
            text: self.name.clone(),
            color: painter.c("text"),
            opacity: 1.0,
            size: 13.0,
            weight: 600.0,
            italic: false,
            baseline: painter.font(13.0, 600).ascent,
            h_align: 1,
            left_padding: 0.0,
            content_width: cw,
            elide: true,
            line_height: 0.0,
            breaks: vec![],
            family: None,
        }));
        let state = |p: Part| State {
            hovered: look.hovered == Some(p),
            down: look.down == Some(p),
            ..Default::default()
        };
        let icon_button = |name: &str, p: Part, danger: bool| {
            Control::Button(Button {
                icon_name: name.into(),
                flat: true,
                danger,
                implicit_width: Some(BUTTON),
                implicit_height: Some(BUTTON),
                enabled: true,
                state: state(p),
                ..Default::default()
            })
        };
        let (bx, by, bw, bh) = self.close;
        painter.paint_control(&icon_button("x", Part::Close, false), bx, by, bw, bh, out);
        let (vx, vy, vw, vh) = self.body;
        out.push(Item::Clip {
            x: vx,
            y: vy,
            w: vw,
            h: vh,
        });
        if self.rows.is_empty() {
            let text = if self.dict {
                "This dict is empty."
            } else {
                "This list is empty."
            };
            let mut t = painter.label(
                text,
                12.0,
                (vx + PAD, vy + PAD - self.scroll, vw - 2.0 * PAD, 44.0),
                dim.clone(),
                1.0,
            );
            t.h_align = 4;
            t.baseline =
                (44.0 - painter.line(12.0, NORMAL)) / 2.0 + painter.font(12.0, NORMAL).ascent;
            out.push(Item::Text(t));
        }
        for (i, r) in self.rows.iter().enumerate() {
            if let Some((ix, iy, iw, ih)) = r.index {
                let label = (i + 1).to_string();
                let (_, lh) = painter.measure.text(&label, 11.0, NORMAL);
                let mut t = painter.label(
                    &label,
                    11.0,
                    (ix, iy + centre(ih, lh), iw, lh),
                    dim.clone(),
                    1.0,
                );
                t.h_align = 2;
                out.push(Item::Text(t));
            }
            for (j, f) in r.fields.iter().enumerate() {
                if j == 1 {
                    // The arrow between a key and its value.
                    let (kx, ky, kw, kh) = r.fields[0].rect;
                    out.push(painter.glyph(
                        "arrow-right",
                        kx + kw + SPACING,
                        ky + centre(kh, ARROW),
                        ARROW,
                        dim.clone(),
                        2.0,
                        false,
                    ));
                }
                let field = Field {
                    text: f.text.clone(),
                    placeholder_text: f.placeholder.into(),
                    color: f.number.then(|| painter.c("accent")),
                    state: State {
                        focus: look.focus == Some((i, j)),
                        ..Default::default()
                    },
                    enabled: true,
                    ..Default::default()
                };
                let (fx, fy, fw, fh) = f.rect;
                if fields {
                    painter.paint_control(&Control::Field(field), fx, fy, fw, fh, out);
                }
            }
            let hovered = look.hovered == Some(Part::Trash(i));
            let (tx, ty, tw, th) = r.trash;
            painter.paint_control(
                &icon_button("trash-2", Part::Trash(i), hovered),
                tx,
                ty,
                tw,
                th,
                out,
            );
        }
        out.push(Item::Unclip);
        let fy = y + h - FOOTER;
        out.push(rect(x, fy, w, FOOTER, clear(), 0.0, None));
        out.push(rect(x, fy, w, 1.0, painter.c("borderSoft"), 0.0, None));
        let mut add = self.add_button();
        add.state = state(Part::Add);
        let (ax, ay, aw, ah) = self.add_rect(painter);
        painter.paint_control(&Control::Button(add), ax, ay, aw, ah, out);
        let n = self.rows.len();
        let count = if self.dict {
            format!("{n} entry(s)")
        } else {
            format!("{n} item(s)")
        };
        let (cw, ch) = painter.measure.text(&count, 11.0, NORMAL);
        out.push(Item::Text(painter.label(
            &count,
            11.0,
            (x + w - 12.0 - cw, fy + centre(FOOTER, ch), cw, ch),
            dim,
            1.0,
        )));
        out.push(Item::Unclip);
    }
}

/// A Flickable's wheel step: three lines of 24 px a notch.
pub const WHEEL_NOTCH: f64 = 72.0;

/// What a card sends, named for the canvas's signals.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CollectionEdit {
    ListEditorStateChanged {
        name: String,
        visible: bool,
        x: f64,
        y: f64,
    },
    DictEditorStateChanged {
        name: String,
        visible: bool,
        x: f64,
        y: f64,
    },
    ListItemsEdited {
        name: String,
        items: Vec<Value>,
    },
    DictEntriesEdited {
        name: String,
        entries: Vec<Entry>,
    },
}

/// `itemFromText`: finite numbers stay numeric.
pub fn item_from_text(text: &str) -> Value {
    match js_number(text) {
        Some(n) if !text.trim().is_empty() && n.is_finite() => {
            serde_json::json!({"kind": "Number", "value": n})
        }
        _ => serde_json::json!({"kind": "Text", "value": text}),
    }
}

/// `String(n)` for the numbers a card shows.
fn js_string(n: f64) -> String {
    if n == 0.0 { "0".into() } else { format!("{n}") }
}

/// `Number(text)`: blank is 0, and junk is NaN (`None`).
pub fn js_number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    let radix = |p: &str, r| {
        let digits = t
            .strip_prefix(p)
            .or_else(|| t.strip_prefix(&p.to_uppercase()))?;
        u64::from_str_radix(digits, r).ok().map(|n| n as f64)
    };
    if let Some(n) = radix("0x", 16)
        .or_else(|| radix("0o", 8))
        .or_else(|| radix("0b", 2))
    {
        return Some(n);
    }
    match t {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    // Rust also reads "inf" and "nan", which JavaScript doesn't.
    if t.chars().any(|c| c.is_alphabetic() && c != 'e' && c != 'E') {
        return None;
    }
    t.parse().ok()
}

/// A card dragged by its header (`MouseArea.drag`): it waits out the drag
/// threshold, then follows the pointer from where it crossed it (`smoothed`),
/// kept inside the overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct CardDrag {
    press: (f64, f64),
    from: (f64, f64),
    /// Where the card is now.
    pub at: (f64, f64),
    pub active: bool,
}

/// `Qt.styleHints.startDragDistance`.
pub const DRAG_THRESHOLD: f64 = 10.0;

impl CardDrag {
    pub fn press(card: &Card, x: f64, y: f64) -> Self {
        Self {
            press: (x, y),
            from: (card.x, card.y),
            at: (card.x, card.y),
            active: false,
        }
    }

    /// The pointer moved to `(x, y)`; `max` is the card's furthest top left.
    pub fn move_to(&mut self, x: f64, y: f64, max: (f64, f64)) {
        if !self.active {
            let d = (x - self.press.0, y - self.press.1);
            if d.0.abs() > DRAG_THRESHOLD || d.1.abs() > DRAG_THRESHOLD {
                self.active = true;
                self.press = (x, y);
            }
            return;
        }
        self.at = (
            (self.from.0 + x - self.press.0).clamp(0.0, max.0.max(0.0)),
            (self.from.1 + y - self.press.1).clamp(0.0, max.1.max(0.0)),
        );
    }
}
