//! The Stitch controls (StitchButton, StitchCheckBox, StitchSwitch,
//! StitchSlider, StitchComboBox, StitchTextField) as paint lists: their
//! implicit size and what each draws in a given state, held to the QML by
//! `tests/parity/controls.sh`. Qt Quick Controls' Basic style supplies the
//! paddings the Stitch files don't set.

use serde::Deserialize;

use crate::layout::centred;
use crate::measure::NORMAL;
use crate::paint::Painter;
use crate::scene::{Item, Text};

/// One control and the properties set on it, as Gallery.qml spells them.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", content = "props", rename_all = "lowercase")]
pub enum Control {
    Button(Button),
    Check(Check),
    Switch(Switch),
    Slider(Slider),
    Combo(Combo),
    Field(Field),
}

/// What the pointer and keyboard are doing to a control.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub hovered: bool,
    pub down: bool,
    /// Has keyboard focus (`activeFocus`).
    pub focus: bool,
    /// Got it from the keyboard (`visualFocus`), which some draw a ring for.
    pub visual_focus: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Button {
    pub text: String,
    pub icon_name: String,
    pub icon_filled: bool,
    /// Overrides the glyph's color.
    pub icon_color: Option<String>,
    pub primary: bool,
    pub danger: bool,
    pub flat: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub radius: Option<f64>,
    pub implicit_width: Option<f64>,
    pub implicit_height: Option<f64>,
    /// `font.pixelSize`, when not the 13 px default.
    pub font_size: Option<f64>,
    #[serde(flatten)]
    pub state: State,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Check {
    pub text: String,
    pub checked: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(flatten)]
    pub state: State,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Switch {
    /// Its label, which the QML takes from `Accessible.name`.
    pub name: String,
    pub checked: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(flatten)]
    pub state: State,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Slider {
    pub value: f64,
    pub from: f64,
    pub to: f64,
    pub step_size: f64,
    pub ticks: bool,
    pub enabled: bool,
    #[serde(flatten)]
    pub state: State,
}

impl Default for Slider {
    fn default() -> Self {
        Slider {
            value: 0.0,
            from: 0.0,
            to: 1.0,
            step_size: 0.0,
            ticks: false,
            enabled: true,
            state: State::default(),
        }
    }
}

impl Slider {
    /// QQuickSlider::positionAt for a press at `x` in a slider `w` wide.
    pub fn position_at(&self, x: f64, w: f64) -> f64 {
        let extent = w - 2.0 * BASIC_PADDING - 16.0;
        if extent.abs() < 1e-12 {
            return 0.0;
        }
        ((x - BASIC_PADDING - 8.0) / extent).clamp(0.0, 1.0)
    }
    /// SnapAlways: the nearest step.
    pub fn snap_position(&self, pos: f64) -> f64 {
        let range = self.to - self.from;
        if range.abs() < 1e-12 || (self.step_size / range).abs() < 1e-12 {
            return pos;
        }
        let step = self.step_size / range;
        (pos / step).round() * step
    }
    pub fn value_at(&self, pos: f64) -> f64 {
        let v = (self.to - self.from) * pos;
        if self.step_size.abs() < 1e-12 {
            self.from + v
        } else {
            self.from + (v / self.step_size).round() * self.step_size
        }
    }
    /// setValue: clamped to the range.
    pub fn set_value(&mut self, v: f64) {
        let (lo, hi) = (self.from.min(self.to), self.from.max(self.to));
        let v = v.clamp(lo, hi);
        self.value = if v.abs() < 1e-12 { 0.0 } else { v };
    }
    /// The arrow keys: by `stepSize`, or 0.1 without one.
    pub fn step(&mut self, up: bool) {
        let step = if self.step_size.abs() < 1e-12 {
            0.1
        } else {
            self.step_size
        };
        self.set_value(self.value + if up { step } else { -step });
    }
    /// A press or drag at `x`: where SnapAlways puts the value.
    pub fn drag_to(&mut self, x: f64, w: f64) {
        let pos = self.snap_position(self.position_at(x, w));
        self.set_value(self.value_at(pos));
    }

    /// Where the value sits, 0 to 1, snapped to a step as SnapAlways does.
    pub fn position(&self) -> f64 {
        let span = self.to - self.from;
        if span == 0.0 {
            return 0.0;
        }
        let mut v = self
            .value
            .clamp(self.from.min(self.to), self.from.max(self.to));
        if self.step_size > 0.0 {
            v = self.from + ((v - self.from) / self.step_size).round() * self.step_size;
        }
        ((v - self.from) / span).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Combo {
    pub model: Vec<String>,
    pub current_index: usize,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub part_style: bool,
    /// Its list is showing, which holds it down and turns the chevron.
    pub open: bool,
    /// `font.pixelSize`, when not the 13 px default.
    pub font_size: Option<f64>,
    /// Shown dim while no row is chosen (`displayText: "Choose a window"`).
    pub placeholder_text: String,
    /// Rows that only hold a hint: drawn dim, never lit or chosen.
    pub placeholder_rows: Vec<usize>,
    #[serde(flatten)]
    pub state: State,
}

impl Combo {
    pub fn display_text(&self) -> &str {
        self.model
            .get(self.current_index)
            .map_or(self.placeholder_text.as_str(), String::as_str)
    }

    /// Row `i` exists and can be chosen.
    pub fn choosable(&self, i: usize) -> bool {
        i < self.model.len() && !self.placeholder_rows.contains(&i)
    }

    /// What shows is a hint, not a choice.
    pub fn shows_placeholder(&self) -> bool {
        !self.choosable(self.current_index)
    }

    /// The next row from `from` that can be chosen, up or down, if any.
    pub fn step_from(&self, from: Option<usize>, down: bool) -> Option<usize> {
        let n = self.model.len();
        let mut i = from;
        loop {
            let next = match (i, down) {
                (None, true) => 0,
                (None, false) => n.checked_sub(1)?,
                (Some(j), true) if j + 1 < n => j + 1,
                (Some(j), false) if j > 0 => j - 1,
                _ => return None,
            };
            if self.choosable(next) {
                return Some(next);
            }
            i = Some(next);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Field {
    pub text: String,
    pub placeholder_text: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub part_style: bool,
    pub left_padding: Option<f64>,
    /// `rightPadding`, when not the 10 px default.
    pub right_padding: Option<f64>,
    /// The text's color, when not the theme's.
    pub color: Option<String>,
    /// In the monospace family, as a hex color field is.
    pub mono: bool,
    /// `font.pixelSize`, when not the 13 px default.
    pub font_size: Option<f64>,
    /// `maximumLength`, when it has one.
    pub max_length: Option<usize>,
    /// A Basic TextArea on a field box (4 px corners), wrapping its lines.
    pub multiline: bool,
    /// A TextArea's `padding` when not 6 (its sides take 4 more).
    pub padding: Option<f64>,
    /// A TextArea that only breaks at newlines.
    pub no_wrap: bool,
    pub read_only: bool,
    /// Ctrl+Enter in a TextArea finishes it (`Accepted`) instead of adding a line.
    pub ctrl_enter_accepts: bool,
    /// `echoMode: TextInput.Password`: shown masked, never copied or cut.
    pub password: bool,
    #[serde(flatten)]
    pub state: State,
}

impl Field {
    /// The text as it shows: masked for a password.
    pub fn shown_text(&self) -> String {
        if self.password {
            let n = self.text.encode_utf16().count();
            std::iter::repeat_n(crate::edit::MASK, n).collect()
        } else {
            self.text.clone()
        }
    }
}

const BUTTON_TEXT: f64 = 13.0;
const CHECK_TEXT: f64 = 12.0;
const SWITCH_TEXT: f64 = 14.0;
const FIELD_TEXT: f64 = 13.0;
/// The Basic style's padding where a Stitch control keeps it.
const BASIC_PADDING: f64 = 6.0;
/// A disabled button's icon and label (`StitchButton`'s contentItem).
pub const DISABLED_LABEL: f64 = 0.5;

impl Painter<'_> {
    pub(crate) fn label(
        &self,
        text: &str,
        size: f64,
        (x, y, w, h): (f64, f64, f64, f64),
        color: String,
        opacity: f64,
    ) -> Text {
        // An input's width comes from its own measure, set by the caller.
        let cw = if text.is_empty() {
            0.0
        } else {
            self.measure.text(text, size, NORMAL).0
        };
        Text {
            x,
            y,
            w,
            h,
            text: text.into(),
            color,
            opacity,
            size,
            weight: f64::from(NORMAL),
            italic: false,
            baseline: self.font(size, NORMAL).ascent,
            h_align: 1,
            left_padding: 0.0,
            content_width: cw,
            elide: false,
            line_height: 0.0,
            breaks: vec![],
            family: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn glyph(
        &self,
        name: &str,
        x: f64,
        y: f64,
        size: f64,
        color: String,
        stroke: f64,
        filled: bool,
    ) -> Item {
        Item::Icon {
            x,
            y,
            w: size,
            h: size,
            name: name.into(),
            body: self.icons.body(name).into(),
            color,
            stroke_width: stroke,
            filled,
            opacity: 1.0,
            rotation: 0.0,
        }
    }

    /// The size a control takes when nothing sets it.
    pub fn implicit_size(&self, c: &Control) -> (f64, f64) {
        match c {
            Control::Button(b) => {
                let w = b
                    .implicit_width
                    .unwrap_or_else(|| 40f64.max(self.button_row(b).0 + 24.0));
                (w, b.implicit_height.unwrap_or(38.0))
            }
            Control::Check(c) => {
                let text = 25.0 + self.measure.text(&c.text, CHECK_TEXT, NORMAL).0;
                (text + 2.0 * BASIC_PADDING, 28.0)
            }
            // A Row leaves out an empty label, and the spacing before it.
            Control::Switch(s) if s.name.is_empty() => (38.0, 28.0),
            Control::Switch(s) => {
                let text = self.measure.text(&s.name, SWITCH_TEXT, NORMAL).0;
                (38.0 + 9.0 + text, 28.0)
            }
            Control::Slider(_) => (220.0, 26.0),
            Control::Combo(c) => (
                self.measure
                    .text(c.display_text(), c.font_size.unwrap_or(FIELD_TEXT), NORMAL)
                    .0
                    + 42.0,
                34.0,
            ),
            Control::Field(f) => {
                let size = f.font_size.unwrap_or(FIELD_TEXT);
                let text = if f.text.is_empty() {
                    0.0
                } else {
                    self.measure.input(&f.shown_text(), size, NORMAL)
                };
                let held = if f.placeholder_text.is_empty() || !f.text.is_empty() {
                    0.0
                } else {
                    self.measure.text(&f.placeholder_text, size, NORMAL).0
                };
                (text.max(held) + 20.0, 34.0)
            }
        }
    }

    /// A button's icon-and-label row: its width, and the label's x in it.
    fn button_row(&self, b: &Button) -> (f64, f64) {
        let glyph = if b.icon_name.is_empty() { 0.0 } else { 16.0 };
        let text = if b.text.is_empty() {
            0.0
        } else {
            self.measure
                .text(&b.text, b.font_size.unwrap_or(BUTTON_TEXT), NORMAL)
                .0
        };
        let gap = if glyph > 0.0 && text > 0.0 { 8.0 } else { 0.0 };
        (glyph + gap + text, glyph + gap)
    }

    /// What `c` paints in the box (x, y, w, h).
    pub fn paint_control(&self, c: &Control, x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Item>) {
        match c {
            Control::Button(b) => self.paint_button(b, x, y, w, h, out),
            Control::Check(c) => self.paint_check(c, x, y, w, h, out),
            Control::Switch(s) => self.paint_switch(s, x, y, w, h, out),
            Control::Slider(s) => self.paint_slider(s, x, y, w, h, out),
            Control::Combo(c) => self.paint_combo(c, x, y, w, h, out),
            Control::Field(f) => self.paint_field(f, x, y, w, h, out),
        }
    }

    pub(crate) fn paint_button(
        &self,
        b: &Button,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        out: &mut Vec<Item>,
    ) {
        let s = &b.state;
        let color = if s.down {
            if b.primary {
                "#087bd4".into()
            } else {
                self.c("field")
            }
        } else if s.hovered {
            self.c(if b.primary { "accentHover" } else { "hover" })
        } else if b.primary {
            self.c("accent")
        } else if b.flat {
            "#00000000".into()
        } else {
            self.c("panelRaised")
        };
        let border = if b.flat && !s.hovered {
            None
        } else if b.danger {
            Some(self.c("danger"))
        } else if b.primary {
            Some("#50b2ff".into())
        } else {
            Some(self.c("border"))
        };
        let shows = color != "#00000000" || border.is_some();
        if shows {
            out.push(Item::Rect {
                x,
                y,
                w,
                h,
                color,
                radius: b.radius.unwrap_or(6.0),
                border: border.clone(),
                border_width: if border.is_some() { 1.0 } else { 0.0 },
                opacity: if b.enabled { 1.0 } else { 0.42 },
            });
        }
        // The row is centred in the content box (12 px in at the sides, the
        // Basic style's 6 at top and bottom).
        let (cw, ch) = (w - 24.0, h - 2.0 * BASIC_PADDING);
        let (row_w, text_x) = self.button_row(b);
        let size = b.font_size.unwrap_or(BUTTON_TEXT);
        let line = if b.text.is_empty() {
            0.0
        } else {
            self.line(size, NORMAL)
        };
        let row_h = line.max(16.0);
        // The label fades with the box, so a disabled button reads as off.
        let ink = if b.enabled { 1.0 } else { DISABLED_LABEL };
        let (rx, ry) = (
            x + 12.0 + centred(cw, row_w),
            y + BASIC_PADDING + centred(ch, row_h),
        );
        if !b.icon_name.is_empty() {
            let color = match &b.icon_color {
                Some(c) => c.clone(),
                None if b.danger => self.c("danger"),
                None if b.primary => "#ffffff".into(),
                None if b.flat => self.c("textDim"),
                None => self.c("text"),
            };
            let mut glyph = self.glyph(
                &b.icon_name,
                rx,
                ry + centred(row_h, 16.0),
                16.0,
                color,
                2.0,
                b.icon_filled,
            );
            if let Item::Icon { opacity, .. } = &mut glyph {
                *opacity = ink;
            }
            out.push(glyph);
        }
        if !b.text.is_empty() {
            let color = if b.danger {
                self.c("danger")
            } else if b.primary {
                "#ffffff".into()
            } else {
                self.c("text")
            };
            let (tw, _) = self.measure.text(&b.text, size, NORMAL);
            let ty = ry + centred(row_h, line);
            let mut t = self.label(&b.text, size, (rx + text_x, ty, tw, line), color, ink);
            t.elide = true;
            out.push(Item::Text(t));
        }
    }

    fn paint_check(&self, c: &Check, x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Item>) {
        let (ix, iy) = (
            x + BASIC_PADDING,
            y + crate::layout::js_round((h - 17.0) / 2.0),
        );
        let border = if c.checked {
            self.c("accentHover")
        } else if c.state.focus {
            self.c("accent")
        } else {
            self.c("border")
        };
        out.push(Item::Rect {
            x: ix,
            y: iy,
            w: 17.0,
            h: 17.0,
            color: self.c(if c.checked { "accent" } else { "field" }),
            radius: 4.0,
            border: Some(border),
            border_width: 1.0,
            opacity: 1.0,
        });
        if c.checked {
            let at = centred(17.0, 12.0);
            out.push(self.glyph(
                "check",
                ix + at,
                iy + at,
                12.0,
                "#ffffff".into(),
                2.6,
                false,
            ));
        }
        if !c.text.is_empty() {
            let line = self.line(CHECK_TEXT, NORMAL);
            let (bw, bh) = (w - 2.0 * BASIC_PADDING, h - 2.0 * BASIC_PADDING);
            let mut t = self.label(
                &c.text,
                CHECK_TEXT,
                (x + BASIC_PADDING, y + BASIC_PADDING, bw, bh),
                self.c("textDim"),
                if c.enabled { 1.0 } else { 0.45 },
            );
            t.left_padding = 25.0;
            t.baseline = (bh - line) / 2.0 + self.font(CHECK_TEXT, NORMAL).ascent;
            out.push(Item::Text(t));
        }
    }

    fn paint_switch(&self, s: &Switch, x: f64, y: f64, _w: f64, h: f64, out: &mut Vec<Item>) {
        // An empty label is left out of the Row.
        let line = if s.name.is_empty() {
            0.0
        } else {
            self.line(SWITCH_TEXT, NORMAL)
        };
        let row_h = line.max(21.0);
        let ry = y + centred(h, row_h);
        let ty = ry + centred(row_h, 21.0);
        out.push(Item::Rect {
            x,
            y: ty,
            w: 38.0,
            h: 21.0,
            color: self.c(if s.checked { "accent" } else { "panelRaised" }),
            radius: 11.0,
            border: Some(self.c(if s.checked { "accentHover" } else { "border" })),
            border_width: 1.0,
            opacity: 1.0,
        });
        if s.state.visual_focus {
            out.push(Item::Rect {
                x: x - 3.0,
                y: ty - 3.0,
                w: 44.0,
                h: 27.0,
                color: "#00000000".into(),
                radius: 13.5,
                border: Some(self.c("accent")),
                border_width: 2.0,
                opacity: 1.0,
            });
        }
        out.push(Item::Rect {
            x: x + if s.checked { 19.0 } else { 2.0 },
            y: ty + 2.0,
            w: 17.0,
            h: 17.0,
            color: "#f4f4f5".into(),
            radius: 9.0,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
        });
        if !s.name.is_empty() {
            let (tw, _) = self.measure.text(&s.name, SWITCH_TEXT, NORMAL);
            out.push(Item::Text(self.label(
                &s.name,
                SWITCH_TEXT,
                (x + 47.0, ry + centred(row_h, line), tw, line),
                self.c("text"),
                1.0,
            )));
        }
    }

    fn paint_slider(&self, s: &Slider, x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Item>) {
        let p = BASIC_PADDING;
        let (aw, ah) = (w - 2.0 * p, h - 2.0 * p);
        let pos = s.position();
        let (bx, by) = (x + p, y + p + ah / 2.0 - 2.0);
        out.push(Item::Rect {
            x: bx,
            y: by,
            w: aw,
            h: 4.0,
            color: self.c("field"),
            radius: 2.0,
            border: Some(self.c("border")),
            border_width: 1.0,
            opacity: 1.0,
        });
        out.push(Item::Rect {
            x: bx,
            y: by,
            w: 8.0 + pos * (aw - 16.0),
            h: 4.0,
            color: self.c("accent"),
            radius: 2.0,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
        });
        if s.ticks && s.step_size > 0.0 {
            let n = ((s.to - s.from) / s.step_size).round() as i64 + 1;
            for i in 0..n {
                let at = i as f64 * s.step_size / (s.to - s.from);
                out.push(Item::Rect {
                    x: bx + crate::layout::js_round(8.0 + at * (aw - 16.0)),
                    y: by + 9.0,
                    w: 1.0,
                    h: 5.0,
                    color: self.c("border"),
                    radius: 0.0,
                    border: None,
                    border_width: 0.0,
                    opacity: 1.0,
                });
            }
        }
        let st = &s.state;
        out.push(Item::Rect {
            x: x + p + pos * (aw - 16.0),
            y: y + p + ah / 2.0 - 8.0,
            w: 16.0,
            h: 16.0,
            color: if st.down { "#e2e2e4" } else { "#f4f4f5" }.into(),
            radius: 8.0,
            border: Some(if st.down || st.hovered || st.focus {
                self.c("accent")
            } else {
                self.c("border")
            }),
            border_width: 1.0,
            opacity: 1.0,
        });
    }

    fn paint_combo(&self, c: &Combo, x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Item>) {
        let mut st = c.state.clone();
        st.down |= c.open;
        let color = if c.part_style {
            self.c(if st.hovered && !st.down {
                "partFieldHover"
            } else {
                "partField"
            })
        } else if st.down {
            self.c("field")
        } else if st.hovered {
            self.c("hover")
        } else {
            self.c("panelRaised")
        };
        let border = if st.focus {
            self.c("accent")
        } else if c.part_style {
            self.c("partFieldBorder")
        } else {
            self.c("border")
        };
        out.push(Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius: 5.0,
            border: Some(border),
            border_width: 1.0,
            opacity: 1.0,
        });
        let size = c.font_size.unwrap_or(FIELD_TEXT);
        let ink = self.c(if c.enabled { "text" } else { "textDim" });
        let mut chevron = self.glyph(
            "chevron-down",
            x + w - 15.0 - 9.0,
            y + (h - 15.0) / 2.0,
            15.0,
            ink.clone(),
            2.0,
            false,
        );
        if let Item::Icon { rotation, .. } = &mut chevron
            && c.open
        {
            *rotation = 180.0;
        }
        out.push(chevron);
        let line = self.line(size, NORMAL);
        // A hint reads as one: dim, as a field's placeholder is.
        let ink = if c.shows_placeholder() {
            self.c("textDim")
        } else {
            ink
        };
        let mut t = self.label(c.display_text(), size, (x + 10.0, y, w - 42.0, h), ink, 1.0);
        t.baseline = (h - line) / 2.0 + self.font(size, NORMAL).ascent;
        t.elide = true;
        if !t.text.is_empty() {
            out.push(Item::Text(t));
        }
    }

    fn paint_field(&self, f: &Field, x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Item>) {
        let st = &f.state;
        out.push(Item::Rect {
            x,
            y,
            w,
            h,
            color: if !f.enabled {
                self.c("canvas")
            } else {
                self.c(if f.part_style { "partField" } else { "field" })
            },
            radius: 5.0,
            border: Some(if st.focus {
                self.c("accent")
            } else if f.part_style {
                self.c("partFieldBorder")
            } else {
                self.c("border")
            }),
            border_width: if st.focus { 1.5 } else { 1.0 },
            opacity: 1.0,
        });
        let size = f.font_size.unwrap_or(FIELD_TEXT);
        let left = f.left_padding.unwrap_or(10.0);
        let font = self.font_in(f.mono, size, NORMAL);
        let (line, ascent) = (font.height.ceil(), font.ascent);
        if !f.text.is_empty() {
            let color = f.color.clone().unwrap_or_else(|| self.c("text"));
            let mut t = self.label("", size, (x, y, w, h), color, 1.0);
            t.text = f.shown_text();
            t.family = f.mono.then(|| "monospace".into());
            t.left_padding = left;
            t.baseline = 5.0 + (h - 10.0 - line) / 2.0 + ascent;
            t.content_width = self.measure.input(&t.text, size, NORMAL);
            out.push(Item::Text(t));
        } else if !f.placeholder_text.is_empty() {
            let mut t = self.label(
                &f.placeholder_text,
                size,
                (
                    x + left,
                    y + 5.0,
                    w - left - f.right_padding.unwrap_or(10.0),
                    h - 10.0,
                ),
                self.c("textDim"),
                1.0,
            );
            t.baseline = (h - 10.0 - line) / 2.0 + ascent;
            t.elide = true;
            out.push(Item::Text(t));
        }
    }
}
