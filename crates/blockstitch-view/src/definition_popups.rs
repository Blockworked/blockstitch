//! Make a Block's popups as their QML paints them: Appearance (presets, the
//! custom color picker, the icon button), the icon picker, Inputs and
//! Details. Held to the QML by `tests/parity/definition-popups.sh`.

use serde_json::Value;

use crate::controls::{Button, Check, Combo, Control, Field, State};
use crate::definition::{Definition, Piece, Popup, finite_number};
use crate::icons::Icons;
use crate::layout::centred;
use crate::measure::NORMAL;
use crate::paint::Painter;
use crate::qlayout::centre;
use crate::scene::{Item, Stop, Text};

pub type Rect = (f64, f64, f64, f64);

const BOLD: u16 = 700;
/// A modal Popup's dim, the Basic style's.
const DIM: &str = "#7f28282a";
const TEXT_AREA: f64 = 12.0;

/// What the pointer can be over in a popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pop {
    /// Outside the popup, on the dim.
    Outside,
    /// Inside, on nothing that takes a click.
    Popup,
    Swatch(usize),
    Custom,
    IconButton,
    ResetIcon,
    /// The saturation and value square.
    Field,
    Hue,
    Hex,
    CustomDone,
    Done,
    Search,
    Tile(usize),
    /// The scrolling area of the icon grid or the Inputs rows.
    Scroll,
    Multiline(usize),
    Choices(usize),
    ScreenOnly(usize),
    Title(usize),
    ScreenInput(usize, usize),
    Choice(usize),
    DefaultType(usize),
    Number(usize),
    Bool(usize),
    TextDefault(usize),
    Identifier,
    Description,
}

#[derive(Debug, Clone, Default)]
pub struct PopupLook {
    pub hovered: Option<Pop>,
    pub down: Option<Pop>,
    pub focus: Option<Pop>,
    /// How far the icon grid or the Inputs rows are scrolled.
    pub scroll: f64,
    /// The host draws the text fields itself, over their hits.
    pub bare: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PopupPanel {
    pub items: Vec<Item>,
    /// Topmost last; each with the rect that clips it, if any.
    pub hits: Vec<(Rect, Pop, Option<Rect>)>,
    /// The popup's own box.
    pub frame: Rect,
    /// The scrolling viewport, and how tall what scrolls in it is.
    pub scroll_view: Option<Rect>,
    pub content_height: f64,
    /// The text fields and combo boxes, for a host's own controls laid
    /// over them, as each would be built.
    pub controls: Vec<(Rect, Pop, Control)>,
    /// The text areas.
    pub areas: Vec<(Rect, Pop)>,
}

fn inside((x, y, w, h): Rect, px: f64, py: f64) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

impl PopupPanel {
    pub fn hit(&self, x: f64, y: f64) -> Pop {
        self.hits
            .iter()
            .rev()
            .find(|(r, _, clip)| inside(*r, x, y) && clip.is_none_or(|c| inside(c, x, y)))
            .map(|h| h.1)
            .unwrap_or(if inside(self.frame, x, y) {
                Pop::Popup
            } else {
                Pop::Outside
            })
    }

    /// The furthest the scrolling area can go.
    pub fn max_scroll(&self) -> f64 {
        self.scroll_view
            .map_or(0.0, |v| (self.content_height - v.3).max(0.0))
    }
}

/// `Qt.hsva(hue / 360, 1, 1, 1)` as QColor holds it: 16-bit channels, read
/// back to 8 bits.
pub fn pure_hue(hue: f64) -> String {
    let hue16 = (hue / 360.0 * 36000.0 + 0.5).floor() as i64;
    let h = if hue16 == 36000 {
        0.0f32
    } else {
        hue16 as f32 / 6000.0
    };
    let i = h as i64;
    let f = h - i as f32;
    let (q, t) = (1.0 - f, 1.0 - (1.0 - f));
    let (r, g, b) = match i {
        0 => (1.0, t, 0.0),
        1 => (q, 1.0, 0.0),
        2 => (0.0, 1.0, t),
        3 => (0.0, q, 1.0),
        4 => (t, 0.0, 1.0),
        _ => (1.0, 0.0, q),
    };
    let byte = |c: f32| {
        let x = (f64::from(c) * 65535.0 + 0.5).floor() as i64;
        (x - (x >> 8) + 0x80) >> 8
    };
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

/// A color string as QML prints it.
fn css(c: &str) -> String {
    c.to_lowercase()
}

/// Items stacked down a ColumnLayout of fixed rows.
struct Stack {
    y: f64,
    spacing: f64,
    first: bool,
}

impl Stack {
    fn new(y: f64, spacing: f64) -> Self {
        Stack {
            y,
            spacing,
            first: true,
        }
    }
    /// Where the next row of `h` goes.
    fn next(&mut self, h: f64) -> f64 {
        if !self.first {
            self.y += self.spacing;
        }
        self.first = false;
        let at = self.y;
        self.y += h;
        at
    }
}

struct Ctx<'a> {
    d: &'a Definition,
    p: &'a Painter<'a>,
    look: &'a PopupLook,
    out: Vec<Item>,
    hits: Vec<(Rect, Pop, Option<Rect>)>,
    clip: Option<Rect>,
    controls: Vec<(Rect, Pop, Control)>,
    areas: Vec<(Rect, Pop)>,
}

impl Ctx<'_> {
    fn state(&self, part: Pop) -> State {
        State {
            hovered: self.look.hovered == Some(part),
            down: self.look.down == Some(part),
            focus: self.look.focus == Some(part),
            visual_focus: false,
        }
    }

    fn hit(&mut self, r: Rect, part: Pop) {
        self.hits.push((r, part, self.clip));
    }

    fn rect(
        &mut self,
        (x, y, w, h): Rect,
        color: String,
        radius: f64,
        border: Option<(String, f64)>,
    ) {
        let (border, border_width) = match border {
            Some((c, w)) => (Some(c), w),
            None => (None, 0.0),
        };
        self.out.push(Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border,
            border_width,
            opacity: 1.0,
        });
    }

    /// A one-line Label: its implicit size, ceiled as a layout gives it.
    fn label_size(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        let (w, h) = self.p.measure.text(text, size, weight);
        (w.ceil(), h)
    }

    fn label(&mut self, text: &str, size: f64, weight: u16, (x, y, w, h): Rect, color: String) {
        let cw = self.p.measure.text(text, size, weight).0;
        self.out.push(Item::Text(Text {
            x,
            y,
            w,
            h,
            text: text.into(),
            color,
            opacity: 1.0,
            size,
            weight: f64::from(weight),
            italic: false,
            baseline: self.p.font(size, weight).ascent,
            h_align: 1,
            left_padding: 0.0,
            content_width: cw,
            elide: false,
            line_height: 0.0,
            breaks: vec![],
            family: None,
        }));
    }

    /// A word-wrapping 12 px Label as wide as its layout: its height.
    fn wrapped_height(&self, text: &str, w: f64) -> f64 {
        self.p.measure.wrapped(text, 12.0, NORMAL, w).1
    }

    fn wrapped(&mut self, text: &str, (x, y, w): (f64, f64, f64), color: String) -> f64 {
        let (cw, h, breaks) = self.p.measure.wrapped(text, 12.0, NORMAL, w);
        let lines = (breaks.len() + 1) as f64;
        self.out.push(Item::Text(Text {
            x,
            y,
            w,
            h,
            text: text.into(),
            color,
            opacity: 1.0,
            size: 12.0,
            weight: f64::from(NORMAL),
            italic: false,
            baseline: self.p.font(12.0, NORMAL).ascent,
            h_align: 1,
            left_padding: 0.0,
            content_width: cw,
            elide: false,
            line_height: if breaks.is_empty() { 0.0 } else { h / lines },
            breaks,
            family: None,
        }));
        h
    }

    fn button(&self, text: &str, icon: &str, primary: bool, part: Pop) -> Button {
        Button {
            text: text.into(),
            icon_name: icon.into(),
            primary,
            enabled: true,
            state: self.state(part),
            ..Default::default()
        }
    }

    fn button_width(&self, b: &Button) -> f64 {
        self.p.implicit_size(&Control::Button(b.clone())).0.ceil()
    }

    fn paint_button(&mut self, b: &Button, r: Rect, part: Pop) {
        let mut out = vec![];
        self.p.paint_button(b, r.0, r.1, r.2, r.3, &mut out);
        self.out.extend(out);
        self.hit(r, part);
    }

    fn control(&mut self, c: Control, r: Rect, part: Pop) {
        let own = matches!(c, Control::Field(_) | Control::Combo(_));
        if !(own && self.look.bare) {
            let mut out = vec![];
            self.p.paint_control(&c, r.0, r.1, r.2, r.3, &mut out);
            self.out.extend(out);
        }
        self.hit(r, part);
        if own {
            self.controls.push((r, part, c));
        }
    }

    fn check(&self, text: &str, checked: bool, part: Pop) -> Check {
        Check {
            text: text.into(),
            checked,
            enabled: true,
            state: self.state(part),
        }
    }

    fn check_width(&self, c: &Check) -> f64 {
        self.p.implicit_size(&Control::Check(c.clone())).0.ceil()
    }

    fn field(&self, text: &str, placeholder: &str, part: Pop) -> Field {
        Field {
            text: text.into(),
            placeholder_text: placeholder.into(),
            enabled: true,
            state: self.state(part),
            ..Default::default()
        }
    }

    /// A Basic TextArea on a field-colored box.
    fn text_area(&mut self, text: &str, r: Rect, part: Pop) {
        let (x, y, w, h) = r;
        self.rect(r, self.p.c("field"), 6.0, Some((self.p.c("border"), 1.0)));
        if !text.is_empty() {
            let line = self.p.line(TEXT_AREA, NORMAL);
            self.out.push(Item::Text(Text {
                x,
                y,
                w,
                h,
                text: text.into(),
                color: self.p.c("text"),
                opacity: 1.0,
                size: TEXT_AREA,
                weight: f64::from(NORMAL),
                italic: false,
                baseline: 6.0 + self.p.font(TEXT_AREA, NORMAL).ascent,
                h_align: 1,
                left_padding: 10.0,
                content_width: self.p.measure.input(text, TEXT_AREA, NORMAL),
                elide: false,
                line_height: line,
                breaks: self.p.measure.wrap(text, TEXT_AREA, NORMAL, w - 20.0),
                family: None,
            }));
        }
        self.hit(r, part);
        self.areas.push((r, part));
    }

    /// A TextArea's own height: its lines and the Basic paddings.
    fn text_area_height(&self, text: &str, w: f64) -> f64 {
        let lines = self.p.measure.wrap(text, TEXT_AREA, NORMAL, w - 20.0).len() + 1;
        12.0 + lines as f64 * self.p.line(TEXT_AREA, NORMAL)
    }

    fn panel(&mut self, frame: Rect, color: &str, radius: f64) {
        self.rect(
            frame,
            self.p.c(color),
            radius,
            Some((self.p.c("border"), 1.0)),
        );
    }
}

impl Definition {
    /// The open popup over a `ww` by `wh` window, as its QML paints it.
    pub fn paint_popup(&self, p: &Painter, ww: f64, wh: f64, look: &PopupLook) -> PopupPanel {
        let mut c = Ctx {
            d: self,
            p,
            look,
            out: vec![],
            hits: vec![],
            clip: None,
            controls: vec![],
            areas: vec![],
        };
        let Some(popup) = self.popup else {
            return PopupPanel::default();
        };
        c.rect((0.0, 0.0, ww, wh), DIM.into(), 0.0, None);
        let mut panel = PopupPanel::default();
        match popup {
            Popup::Appearance => c.appearance(ww, wh, &mut panel),
            Popup::Icon => c.icons(ww, wh, &mut panel),
            Popup::Inputs => c.inputs(ww, wh, &mut panel),
            Popup::Details => c.details(ww, wh, &mut panel),
        }
        panel.items = c.out;
        panel.hits = c.hits;
        panel.controls = c.controls;
        panel.areas = c.areas;
        panel
    }
}

impl Ctx<'_> {
    fn appearance(&mut self, ww: f64, wh: f64, panel: &mut PopupPanel) {
        let d = self.d;
        let w = 500f64.min(ww - 32.0);
        let cw = w - 40.0;
        let presets = &d.config.color_presets;
        let count = presets.len() + usize::from(d.config.allow_custom_color);
        let cols = count.clamp(1, 12);
        let rows = count.div_ceil(12);
        let (gw, gh) = (
            cols as f64 * 30.0 + (cols - 1) as f64 * 7.0,
            rows as f64 * 30.0 + rows.saturating_sub(1) as f64 * 7.0,
        );
        let (title_w, title_h) = self.label_size("Appearance", 18.0, BOLD);
        let picker = d.custom_open;
        let mut h = title_h + 16.0 + gh + 16.0 + 32.0 + 16.0 + 38.0;
        if picker {
            h += 196.0 + 16.0;
        }
        h += 40.0;
        let (x, y) = ((ww - w) / 2.0, (wh - h) / 2.0);
        panel.frame = (x, y, w, h);
        self.panel(panel.frame, "panel", 6.0);
        let (cx, cy) = (x + 20.0, y + 20.0);
        let mut col = Stack::new(cy, 16.0);
        let ty = col.next(title_h);
        self.label(
            "Appearance",
            18.0,
            BOLD,
            (cx, ty, title_w, title_h),
            self.p.c("text"),
        );
        // The swatches.
        let gy = col.next(gh);
        let gx = cx + centre(cw, gw);
        let custom_on = d.custom_open || !presets.contains(&d.color);
        for k in 0..count {
            let (sx, sy) = (gx + (k % 12) as f64 * 37.0, gy + (k / 12) as f64 * 37.0);
            let r = (sx, sy, 30.0, 30.0);
            if k < presets.len() {
                let on = d.color == presets[k];
                let border = if on {
                    (self.p.c("text"), 3.0)
                } else {
                    (self.p.c("border"), 1.0)
                };
                self.rect(r, css(&presets[k]), 15.0, Some(border));
                self.hit(r, Pop::Swatch(k));
            } else {
                let border = if custom_on {
                    (self.p.c("text"), 3.0)
                } else {
                    (self.p.c("border"), 1.0)
                };
                self.rect(r, "#ff6680".into(), 15.0, Some(border));
                let at = centred(30.0, 15.0);
                self.out.push(self.p.glyph(
                    "pipette",
                    sx + at,
                    sy + at,
                    15.0,
                    self.p.c("text"),
                    2.0,
                    false,
                ));
                self.hit(r, Pop::Custom);
            }
        }
        // The icon row.
        let ry = col.next(32.0);
        let (iw, ih) = self.label_size("Icon", 12.0, NORMAL);
        let name = if d.icon.is_empty() {
            "Default"
        } else {
            &d.icon
        };
        let glyph = if d.icon.is_empty() { "blocks" } else { &d.icon };
        let mut icon = self.button(name, glyph, false, Pop::IconButton);
        icon.implicit_height = Some(32.0);
        let bw = self.button_width(&icon);
        let reset = (!d.icon.is_empty()).then(|| {
            let mut b = self.button("Reset", "", false, Pop::ResetIcon);
            b.implicit_height = Some(32.0);
            b
        });
        let rw = reset.as_ref().map_or(0.0, |b| self.button_width(b));
        let row_w = iw + 10.0 + bw + if reset.is_some() { 10.0 + rw } else { 0.0 };
        let rx = cx + centre(cw, row_w);
        self.label(
            "Icon",
            12.0,
            NORMAL,
            (rx, ry + centre(32.0, ih), iw, ih),
            self.p.c("textDim"),
        );
        self.paint_button(&icon, (rx + iw + 10.0, ry, bw, 32.0), Pop::IconButton);
        if let Some(b) = &reset {
            self.paint_button(b, (rx + iw + 20.0 + bw, ry, rw, 32.0), Pop::ResetIcon);
        }
        if picker {
            let py = col.next(196.0);
            self.picker((cx + centre(cw, 430.0), py));
        }
        let done = self.button("Done", "", false, Pop::Done);
        let dw = self.button_width(&done);
        let dy = col.next(38.0);
        self.paint_button(&done, (cx + cw - dw, dy, dw, 38.0), Pop::Done);
    }

    fn picker(&mut self, (px, py): (f64, f64)) {
        let d = self.d;
        let pure = pure_hue(d.hue);
        self.rect(
            (px, py, 430.0, 196.0),
            self.p.c("panelRaised"),
            6.0,
            Some((self.p.c("border"), 1.0)),
        );
        let (fx, fw) = (px + 12.0, 406.0);
        let fy = py + 12.0;
        let fh = 172.0 - 14.0 - 38.0 - 20.0;
        let field = (fx, fy, fw, fh);
        self.out.push(Item::Gradient {
            x: fx,
            y: fy,
            w: fw,
            h: fh,
            radius: 4.0,
            border: Some(self.p.c("border")),
            border_width: 1.0,
            opacity: 1.0,
            horizontal: true,
            stops: vec![
                Stop {
                    position: 0.0,
                    color: "#ffffff".into(),
                },
                Stop {
                    position: 1.0,
                    color: pure.clone(),
                },
            ],
        });
        self.out.push(Item::Clip {
            x: fx,
            y: fy,
            w: fw,
            h: fh,
        });
        self.out.push(Item::Gradient {
            x: fx,
            y: fy,
            w: fw,
            h: fh,
            radius: 0.0,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
            horizontal: false,
            stops: vec![
                Stop {
                    position: 0.0,
                    color: "#00000000".into(),
                },
                Stop {
                    position: 1.0,
                    color: "#000000".into(),
                },
            ],
        });
        let ring = if d.value > 0.6 && d.saturation < 0.5 {
            "#000000"
        } else {
            "#ffffff"
        };
        self.rect(
            (
                fx + d.saturation * fw - 7.0,
                fy + (1.0 - d.value) * fh - 7.0,
                14.0,
                14.0,
            ),
            "#00000000".into(),
            7.0,
            Some((ring.into(), 2.0)),
        );
        self.out.push(Item::Unclip);
        self.hit(field, Pop::Field);
        // The hue strip.
        let sy = fy + fh + 10.0;
        self.out.push(Item::Gradient {
            x: fx,
            y: sy,
            w: fw,
            h: 14.0,
            radius: 7.0,
            border: Some(self.p.c("border")),
            border_width: 1.0,
            opacity: 1.0,
            horizontal: true,
            stops: [
                "#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ff0000",
            ]
            .iter()
            .enumerate()
            .map(|(k, c)| Stop {
                position: k as f64 / 6.0,
                color: (*c).into(),
            })
            .collect(),
        });
        self.rect(
            (fx + d.hue / 360.0 * (fw - 10.0), sy - 2.0, 10.0, 18.0),
            pure,
            5.0,
            Some(("#ffffff".into(), 2.0)),
        );
        self.hit((fx, sy, fw, 14.0), Pop::Hue);
        // Preview, hex and Done.
        let ry = sy + 24.0;
        self.rect(
            (fx, ry + 5.0, 28.0, 28.0),
            css(&d.color),
            14.0,
            Some((self.p.c("border"), 1.0)),
        );
        let mut hex = self.field(&d.color, "", Pop::Hex);
        hex.mono = true;
        self.control(
            Control::Field(hex),
            (fx + 38.0, ry + 2.0, 100.0, 34.0),
            Pop::Hex,
        );
        let mut done = self.button("Done", "", true, Pop::CustomDone);
        done.implicit_width = Some(60.0);
        self.paint_button(&done, (fx + fw - 60.0, ry, 60.0, 38.0), Pop::CustomDone);
    }

    fn icons(&mut self, ww: f64, wh: f64, panel: &mut PopupPanel) {
        let d = self.d;
        let (w, h) = (520f64.min(ww - 48.0), 520f64.min(wh - 48.0));
        let (x, y) = ((ww - w) / 2.0, (wh - h) / 2.0);
        panel.frame = (x, y, w, h);
        self.panel(panel.frame, "block", 8.0);
        let (cx, cy, cw, ch) = (x + 12.0, y + 12.0, w - 24.0, h - 24.0);
        let names = Icons::names();
        let shown = d.shown_icons(&names);
        let (nw, nh) = self.label_size("No icons match", 12.0, NORMAL);
        let empty = shown.is_empty();
        let gh = ch - 44.0 - if empty { nh + 10.0 } else { 0.0 };
        let search = self.field(&d.icon_search, "Search icons", Pop::Search);
        self.control(Control::Field(search), (cx, cy, cw, 34.0), Pop::Search);
        let grid = (cx, cy + 44.0, cw, gh);
        let cols = (cw / 52.0).floor().max(1.0);
        let cell = (cw / cols).floor();
        let rows = (shown.len() as f64 / cols).ceil();
        panel.scroll_view = Some(grid);
        panel.content_height = rows * 52.0;
        let scroll = self.look.scroll.clamp(0.0, panel.max_scroll());
        self.out.push(Item::Clip {
            x: grid.0,
            y: grid.1,
            w: grid.2,
            h: grid.3,
        });
        self.clip = Some(grid);
        self.hit(grid, Pop::Scroll);
        for (k, name) in shown.iter().enumerate() {
            let (tx, ty) = (
                grid.0 + (k as f64 % cols) * cell,
                grid.1 + (k as f64 / cols).floor() * 52.0 - scroll,
            );
            let hovered = self.look.hovered == Some(Pop::Tile(k));
            let on = d.icon == *name;
            let border = if on {
                (self.p.c("accent"), 2.0)
            } else {
                (self.p.c("border"), 1.0)
            };
            self.rect(
                (tx + 3.0, ty + 3.0, cell - 6.0, 46.0),
                self.p.c(if hovered { "hover" } else { "field" }),
                6.0,
                Some(border),
            );
            self.out.push(self.p.glyph(
                name,
                tx + centred(cell, 22.0),
                ty + centred(52.0, 22.0),
                22.0,
                self.p.c("text"),
                2.0,
                false,
            ));
            self.hit((tx, ty, cell, 52.0), Pop::Tile(k));
        }
        self.clip = None;
        self.out.push(Item::Unclip);
        if empty {
            self.label(
                "No icons match",
                12.0,
                NORMAL,
                (cx + centre(cw, nw), grid.1 + gh + 10.0, nw, nh),
                self.p.c("textDim"),
            );
        }
    }

    fn details(&mut self, ww: f64, wh: f64, panel: &mut PopupPanel) {
        let d = self.d;
        let config = &d.config;
        let w = 540f64.min(ww - 48.0);
        let cw = w - 40.0;
        let (tw, th) = self.label_size(&config.details_title, 20.0, BOLD);
        let note = !config.details_note.is_empty();
        let nh = if note {
            self.wrapped_height(&config.details_note, cw)
        } else {
            0.0
        };
        let (iw, ih) = self.label_size("Identifier", 12.0, NORMAL);
        let (dw, dh) = self.label_size("Description", 12.0, NORMAL);
        let rows = 6.0 + f64::from(u8::from(note));
        let h = th + nh + ih + 34.0 + dh + 34.0 + 38.0 + (rows - 1.0) * 12.0 + 40.0;
        let (x, y) = ((ww - w) / 2.0, (wh - h) / 2.0);
        panel.frame = (x, y, w, h);
        self.panel(panel.frame, "panel", 6.0);
        let cx = x + 20.0;
        let mut col = Stack::new(y + 20.0, 12.0);
        let ty = col.next(th);
        self.label(
            &config.details_title,
            20.0,
            BOLD,
            (cx, ty, tw, th),
            self.p.c("text"),
        );
        if note {
            let ny = col.next(nh);
            self.wrapped(&config.details_note, (cx, ny, cw), self.p.c("textDim"));
        }
        let ly = col.next(ih);
        self.label(
            "Identifier",
            12.0,
            NORMAL,
            (cx, ly, iw, ih),
            self.p.c("text"),
        );
        let fy = col.next(34.0);
        let f = self.field(
            &d.identifier,
            &config.identifier_placeholder,
            Pop::Identifier,
        );
        self.control(Control::Field(f), (cx, fy, cw, 34.0), Pop::Identifier);
        let ly = col.next(dh);
        self.label(
            "Description",
            12.0,
            NORMAL,
            (cx, ly, dw, dh),
            self.p.c("text"),
        );
        let fy = col.next(34.0);
        let f = self.field(
            &d.description,
            "Description for Details (optional)",
            Pop::Description,
        );
        self.control(Control::Field(f), (cx, fy, cw, 34.0), Pop::Description);
        let done = self.button("Done", "", false, Pop::Done);
        let bw = self.button_width(&done);
        let by = col.next(38.0);
        self.paint_button(&done, (cx + cw - bw, by, bw, 38.0), Pop::Done);
    }

    fn inputs(&mut self, ww: f64, wh: f64, panel: &mut PopupPanel) {
        let d = self.d;
        let (w, h) = (560f64.min(ww - 48.0), 560f64.min(wh - 48.0));
        let (x, y) = ((ww - w) / 2.0, (wh - h) / 2.0);
        panel.frame = (x, y, w, h);
        self.panel(panel.frame, "panel", 6.0);
        let (cx, cw, ch) = (x + 20.0, w - 40.0, h - 40.0);
        let (tw, th) = self.label_size("Inputs", 20.0, BOLD);
        let note = if d.config.allow_defaults {
            "Starting values for new blocks added from the sidebar (existing blocks keep their values), dropdown choices, settings buttons and text boxes."
        } else {
            "Which inputs get a text box of their own, for text with several lines."
        };
        let nh = self.wrapped_height(note, cw);
        let mut col = Stack::new(y + 20.0, 12.0);
        let ty = col.next(th);
        self.label("Inputs", 20.0, BOLD, (cx, ty, tw, th), self.p.c("text"));
        let ny = col.next(nh);
        self.wrapped(note, (cx, ny, cw), self.p.c("textDim"));
        let vh = ch - th - nh - 38.0 - 36.0;
        let vy = col.next(vh);
        let view = (cx, vy, cw, vh);
        panel.scroll_view = Some(view);
        for _ in 0..2 {
            self.out.push(Item::Clip {
                x: cx,
                y: vy,
                w: cw,
                h: vh,
            });
        }
        self.clip = Some(view);
        self.hit(view, Pop::Scroll);
        // Laid out once to learn the content's height, then painted.
        let mut probe = Ctx {
            d,
            p: self.p,
            look: self.look,
            out: vec![],
            hits: vec![],
            clip: None,
            controls: vec![],
            areas: vec![],
        };
        panel.content_height = probe.input_rows(cx, 0.0, cw);
        let scroll = self.look.scroll.clamp(0.0, panel.max_scroll());
        self.input_rows(cx, vy - scroll, cw);
        self.clip = None;
        self.out.push(Item::Unclip);
        self.out.push(Item::Unclip);
        let done = self.button("Done", "", false, Pop::Done);
        let bw = self.button_width(&done);
        let by = col.next(38.0);
        self.paint_button(&done, (cx + cw - bw, by, bw, 38.0), Pop::Done);
    }

    /// The Inputs rows from `top`: how tall they are.
    fn input_rows(&mut self, x: f64, top: f64, w: f64) -> f64 {
        let d = self.d;
        let mut col = Stack::new(top, 14.0);
        if !d.pieces.iter().any(|p| p.kind == "Input") {
            let text = "Add an input to the block to set its options.";
            let h = self.wrapped_height(text, w);
            let at = col.next(h);
            self.wrapped(text, (x, at, w), self.p.c("textDim"));
        }
        for (i, piece) in d.pieces.iter().enumerate() {
            if piece.kind != "Input" && piece.kind != "Button" {
                continue;
            }
            let h = self.input_row(i, piece, (x, 0.0, w), false);
            let at = col.next(h);
            self.input_row(i, piece, (x, at, w), true);
        }
        col.y - top
    }

    /// One piece's options at `y`: their height, painted when `paint`.
    fn input_row(
        &mut self,
        i: usize,
        piece: &Piece,
        (x, y, w): (f64, f64, f64),
        paint: bool,
    ) -> f64 {
        let d = self.d;
        let saved = piece.saved();
        let ui = piece.ui();
        let choices: Vec<(String, String)> = ui
            .get("choices")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|c| {
                        let s = |k: &str| {
                            c.get(k)
                                .map(crate::definition::js_string)
                                .unwrap_or_default()
                        };
                        (s("label"), s("value"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let input = piece.kind == "Input";
        let boolean = piece.value_type == "Bool";
        let kind = if !piece.default_kind.is_empty() {
            piece.default_kind.as_str()
        } else if boolean {
            "Bool"
        } else if piece.multiline {
            "Text"
        } else {
            "Number"
        };
        let value = if !piece.default_kind.is_empty() {
            piece.default_text.as_str()
        } else if boolean {
            "false"
        } else if piece.multiline {
            ""
        } else {
            "0"
        };
        let defaults = d.config.allow_defaults;
        let mut col = Stack::new(y, 6.0);
        let (nw, nh) = self.label_size(&piece.name, 12.0, BOLD);
        let at = col.next(nh);
        if paint {
            self.label(&piece.name, 12.0, BOLD, (x, at, nw, nh), self.p.c("text"));
        }
        if input && !boolean && choices.is_empty() {
            let c = self.check(
                "Multi-line text box under the block",
                piece.multiline,
                Pop::Multiline(i),
            );
            let cw = self.check_width(&c);
            let at = col.next(28.0);
            if paint {
                self.control(Control::Check(c), (x, at, cw, 28.0), Pop::Multiline(i));
            }
        }
        if input && !boolean {
            let text = "Dropdown choices (one per line; label | value)";
            let lh = self.wrapped_height(text, w);
            let at = col.next(lh + 5.0 + 90.0);
            if paint {
                self.wrapped(text, (x, at, w), self.p.c("textDim"));
                let joined: Vec<String> = choices
                    .iter()
                    .map(|(l, v)| {
                        if l == v {
                            l.clone()
                        } else {
                            format!("{l} | {v}")
                        }
                    })
                    .collect();
                self.text_area(
                    &joined.join("\n"),
                    (x, at + lh + 5.0, w, 90.0),
                    Pop::Choices(i),
                );
            }
        }
        if input {
            let on = crate::definition::truthy(ui.get("screen_only"));
            let c = self.check("Show only in a settings screen", on, Pop::ScreenOnly(i));
            let cw = self.check_width(&c);
            let at = col.next(28.0);
            if paint {
                self.control(Control::Check(c), (x, at, cw, 28.0), Pop::ScreenOnly(i));
            }
        }
        if piece.kind == "Button" {
            let title = match saved.get("title") {
                Some(t) if !crate::definition::js_string(t).is_empty() => {
                    crate::definition::js_string(t)
                }
                _ => piece.name.clone(),
            };
            let picks: Vec<String> = saved
                .get("inputs")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(crate::definition::js_string).collect())
                .unwrap_or_default();
            let screen = d.screen_input_choices();
            let (lw, lh) = self.label_size("Inputs on this screen", 12.0, NORMAL);
            let h = 34.0 + 5.0 + lh + screen.len() as f64 * 33.0;
            let at = col.next(h);
            if paint {
                let f = self.field(&title, "Screen title", Pop::Title(i));
                self.control(Control::Field(f), (x, at, w, 34.0), Pop::Title(i));
                self.label(
                    "Inputs on this screen",
                    12.0,
                    NORMAL,
                    (x, at + 39.0, lw, lh),
                    self.p.c("textDim"),
                );
                for (k, (id, label)) in screen.iter().enumerate() {
                    let c = self.check(label, picks.contains(id), Pop::ScreenInput(i, k));
                    let cw = self.check_width(&c);
                    let cy = at + 39.0 + lh + 5.0 + k as f64 * 33.0;
                    self.control(Control::Check(c), (x, cy, cw, 28.0), Pop::ScreenInput(i, k));
                }
            }
        }
        if input && defaults && !choices.is_empty() {
            let at = col.next(34.0);
            if paint {
                let index = choices
                    .iter()
                    .position(|(_, v)| v == &piece.default_text)
                    .unwrap_or(choices.len());
                let combo = Combo {
                    model: choices.iter().map(|c| c.0.clone()).collect(),
                    current_index: index,
                    enabled: true,
                    state: self.state(Pop::Choice(i)),
                    ..Default::default()
                };
                self.control(Control::Combo(combo), (x, at, w, 34.0), Pop::Choice(i));
            }
        }
        if input && defaults && choices.is_empty() {
            let at = col.next(if boolean { 28.0 } else { 34.0 });
            if paint {
                let mut rx = x;
                if !boolean {
                    let combo = Combo {
                        model: vec!["Number".into(), "Text".into()],
                        current_index: usize::from(kind == "Text"),
                        enabled: true,
                        state: self.state(Pop::DefaultType(i)),
                        ..Default::default()
                    };
                    let cw = self
                        .p
                        .implicit_size(&Control::Combo(combo.clone()))
                        .0
                        .ceil();
                    self.control(
                        Control::Combo(combo),
                        (rx, at, cw, 34.0),
                        Pop::DefaultType(i),
                    );
                    rx += cw + 5.0;
                }
                if kind == "Number" {
                    let f = self.field(value, "", Pop::Number(i));
                    self.control(
                        Control::Field(f),
                        (rx, at, x + w - rx, 34.0),
                        Pop::Number(i),
                    );
                }
                if boolean {
                    let on = value == "true";
                    let c = self.check(if on { "True" } else { "False" }, on, Pop::Bool(i));
                    let cw = self.check_width(&c);
                    self.control(Control::Check(c), (rx, at, cw, 28.0), Pop::Bool(i));
                }
            }
        }
        if input && defaults && choices.is_empty() && kind == "Text" {
            let at = col.next(80.0);
            if paint {
                let view = (x, at, w, 80.0);
                for _ in 0..2 {
                    self.out.push(Item::Clip {
                        x,
                        y: at,
                        w,
                        h: 80.0,
                    });
                }
                let outer = self.clip;
                self.clip = Some(view);
                let th = self.text_area_height(value, w).max(80.0);
                self.text_area(value, (x, at, w, th), Pop::TextDefault(i));
                self.clip = outer;
                self.out.push(Item::Unclip);
                self.out.push(Item::Unclip);
            }
        }
        if input && defaults && kind == "Number" && !finite_number(value) {
            let (ew, eh) = self.label_size("Enter a finite number", 12.0, NORMAL);
            let at = col.next(eh);
            if paint {
                self.label(
                    "Enter a finite number",
                    12.0,
                    NORMAL,
                    (x, at, ew, eh),
                    self.p.c("danger"),
                );
            }
        }
        col.y - y
    }
}
