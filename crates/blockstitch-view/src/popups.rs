//! The Stitch popups (StitchComboBox's list, StitchMenu, StitchDialog,
//! StitchPage) as paint lists, held to the QML by `tests/parity/popups.sh`.
//! A dialog or page paints in two halves around the content its host lays
//! out inside the box the back half returns.

use serde::Deserialize;

use crate::controls::{Button, Combo};
use crate::layout::centred;
use crate::measure::NORMAL;
use crate::paint::Painter;
use crate::scene::Item;

const BOLD: u16 = 700;
/// A combo box's list rows, and the list's tallest.
pub const COMBO_ROW: f64 = 32.0;
const COMBO_LIST_MAX: f64 = 264.0;
const MENU_ROW: f64 = 34.0;
/// A MenuSeparator: 1 px between the Basic style's 6 px vertical padding.
pub const MENU_SEPARATOR: f64 = 13.0;
const MENU_PADDING: f64 = 5.0;
/// StitchMenu's default width (`implicitWidth`).
pub const MENU_WIDTH: f64 = 220.0;
/// A dialog's footer: button box padding above and below a button.
const FOOTER: f64 = 8.0 + 38.0 + 18.0;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MenuItem {
    pub text: String,
    pub icon_name: String,
    pub danger: bool,
    pub shortcut_text: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// A divider line (`MenuSeparator`) instead of a row: never lit or triggered.
    pub separator: bool,
}

impl MenuItem {
    /// A divider between groups of rows.
    pub fn separator() -> Self {
        MenuItem {
            separator: true,
            enabled: false,
            ..Default::default()
        }
    }

    /// It can be lit and triggered: enabled and not a divider.
    pub fn selectable(&self) -> bool {
        self.enabled && !self.separator
    }

    fn height(&self) -> f64 {
        if self.separator {
            MENU_SEPARATOR
        } else {
            MENU_ROW
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default)]
pub struct Dialog {
    pub title: String,
    pub show_close: bool,
    pub width: f64,
    /// The content's height, which the host lays out.
    pub content_height: f64,
    /// Footer buttons left to right, and which are primary (accept roles).
    pub buttons: Vec<(String, bool)>,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub title: String,
    pub description: String,
}

/// A box: x, y, width, height.
pub type Rect = (f64, f64, f64, f64);

impl Painter<'_> {
    fn rect(&self, (x, y, w, h): Rect, color: String, radius: f64, border: Option<String>) -> Item {
        Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border,
            border_width: if radius >= 0.0 { 1.0 } else { 0.0 },
            opacity: 1.0,
        }
    }

    /// A Text item with vertical centring in its box, as `AlignVCenter` places it.
    #[allow(clippy::too_many_arguments)]
    fn centred_text(
        &self,
        text: &str,
        size: f64,
        weight: u16,
        b: Rect,
        color: String,
        opacity: f64,
    ) -> Item {
        let mut t = self.label("", size, b, color, opacity);
        t.text = text.into();
        t.weight = f64::from(weight);
        t.content_width = self.measure.text(text, size, weight).0;
        let f = self.font(size, weight);
        t.baseline = (b.3 - f.height.ceil()) / 2.0 + f.ascent;
        Item::Text(t)
    }

    /// A combo box's open list under the combo at (x, y, w, h): its box.
    pub fn combo_list_box(&self, c: &Combo, x: f64, y: f64, w: f64, h: f64) -> Rect {
        let widest = c
            .model
            .iter()
            .map(|m| self.measure.advance(m, 13.0, NORMAL))
            .fold(0.0, f64::max);
        let lw = w.max(widest.ceil() + 36.0);
        let lh = COMBO_LIST_MAX.min(c.model.len() as f64 * COMBO_ROW + 8.0);
        (x, y + h + 3.0, lw, lh)
    }

    /// The list itself, `scroll` pixels down, with `highlighted` lit.
    pub fn paint_combo_list(
        &self,
        c: &Combo,
        b: Rect,
        highlighted: Option<usize>,
        scroll: f64,
        out: &mut Vec<Item>,
    ) {
        let (x, y, w, h) = b;
        out.push(self.rect(b, self.c("menu"), 6.0, Some(self.c("border"))));
        let inner = (x + 4.0, y + 4.0, w - 8.0, h - 8.0);
        out.push(Item::Clip {
            x: inner.0,
            y: inner.1,
            w: inner.2,
            h: inner.3,
        });
        for (i, text) in c.model.iter().enumerate() {
            let ry = inner.1 + i as f64 * COMBO_ROW - scroll;
            if ry + COMBO_ROW < inner.1 || ry > inner.1 + inner.3 {
                continue;
            }
            let hint = c.placeholder_rows.contains(&i);
            let lit = highlighted == Some(i) && !hint;
            out.push(Item::Rect {
                x: inner.0,
                y: ry,
                w: inner.2,
                h: COMBO_ROW,
                color: if lit {
                    self.c("hover")
                } else {
                    "#00000000".into()
                },
                radius: 4.0,
                border: None,
                border_width: 0.0,
                opacity: 1.0,
            });
            // ItemDelegate's Basic padding is 12 all round.
            let tb = (inner.0 + 12.0, ry + 12.0, inner.2 - 24.0, COMBO_ROW - 24.0);
            let ink = self.c(if hint { "textDim" } else { "text" });
            out.push(self.centred_text(text, 13.0, NORMAL, tb, ink, 1.0));
        }
        out.push(Item::Unclip);
    }

    /// A menu `w` wide at (x, y): its box.
    pub fn menu_box(&self, items: &[MenuItem], x: f64, y: f64, w: f64) -> Rect {
        let h = items.iter().map(MenuItem::height).sum::<f64>() + 2.0 * MENU_PADDING;
        (x, y, w, h)
    }

    /// Each row's box in a menu at `b`; None for a divider.
    pub fn menu_rows(&self, items: &[MenuItem], b: Rect) -> Vec<Option<Rect>> {
        let mut top = b.1 + MENU_PADDING;
        let w = b.2 - 2.0 * MENU_PADDING;
        items
            .iter()
            .map(|m| {
                let r = (b.0 + MENU_PADDING, top, w, m.height());
                top += m.height();
                (!m.separator).then_some(r)
            })
            .collect()
    }

    /// Which row of a menu at `b` is at `py`, if any; a divider is no row.
    pub fn menu_row_at(&self, items: &[MenuItem], b: Rect, py: f64) -> Option<usize> {
        let mut top = b.1 + MENU_PADDING;
        for (i, m) in items.iter().enumerate() {
            if py >= top && py < top + m.height() {
                return (!m.separator).then_some(i);
            }
            top += m.height();
        }
        None
    }

    pub fn paint_menu(
        &self,
        items: &[MenuItem],
        b: Rect,
        highlighted: Option<usize>,
        out: &mut Vec<Item>,
    ) {
        let (x, y, w, h) = b;
        out.push(self.rect(b, self.c("panelRaised"), 8.0, Some(self.c("border"))));
        let (ix, iy, iw) = (x + MENU_PADDING, y + MENU_PADDING, w - 2.0 * MENU_PADDING);
        out.push(Item::Clip {
            x: ix,
            y: iy,
            w: iw,
            h: h - 2.0 * MENU_PADDING,
        });
        let mut next = iy;
        for (i, m) in items.iter().enumerate() {
            let ry = next;
            next += m.height();
            if m.separator {
                // Basic MenuSeparator: 2 px in at the sides, a `border` line.
                out.push(Item::Rect {
                    x: ix + 2.0,
                    y: ry + 6.0,
                    w: iw - 4.0,
                    h: 1.0,
                    color: self.c("border"),
                    radius: 0.0,
                    border: None,
                    border_width: 0.0,
                    opacity: 1.0,
                });
                continue;
            }
            out.push(Item::Rect {
                x: ix,
                y: ry,
                w: iw,
                h: MENU_ROW,
                color: if highlighted == Some(i) {
                    self.c("hover")
                } else {
                    "#00000000".into()
                },
                radius: 5.0,
                border: None,
                border_width: 0.0,
                opacity: 1.0,
            });
            let opacity = if m.enabled { 1.0 } else { 0.45 };
            let (cx, cw) = (ix + 10.0, iw - 22.0);
            let (tw, th) = self.measure.text(&m.text, 12.0, NORMAL);
            let glyph = !m.icon_name.is_empty();
            let row_h = if glyph { th.max(15.0) } else { th };
            let row_y = ry + centred(MENU_ROW, row_h);
            let mut tx = cx;
            if glyph {
                let mut icon = self.glyph(
                    &m.icon_name,
                    cx,
                    row_y + centred(row_h, 15.0),
                    15.0,
                    self.c(if m.danger { "danger" } else { "textDim" }),
                    2.0,
                    false,
                );
                if let Item::Icon { opacity: o, .. } = &mut icon {
                    *o = opacity;
                }
                out.push(icon);
                tx += 15.0 + 9.0;
            }
            let mut t = self.label(
                &m.text,
                12.0,
                (tx, row_y + centred(row_h, th), tw, th),
                self.c(if m.danger { "danger" } else { "text" }),
                opacity,
            );
            t.baseline =
                (th - self.font(12.0, NORMAL).height.ceil()) / 2.0 + self.font(12.0, NORMAL).ascent;
            out.push(Item::Text(t));
            if !m.shortcut_text.is_empty() {
                let (kw, kh) = self.measure.text(&m.shortcut_text, 11.0, NORMAL);
                let mut k = self.label(
                    &m.shortcut_text,
                    11.0,
                    (cx + cw - kw, ry + centred(MENU_ROW, kh), kw, kh),
                    self.c("textDim"),
                    opacity,
                );
                k.baseline = self.font(11.0, NORMAL).ascent;
                out.push(Item::Text(k));
            }
        }
        out.push(Item::Unclip);
    }

    fn dialog_header(&self, d: &Dialog) -> f64 {
        if d.title.is_empty() {
            0.0
        } else {
            58f64.max(self.measure.text(&d.title, 16.0, BOLD).1 + 28.0)
        }
    }

    /// A dialog's box, centred in a window `ww` by `wh`.
    pub fn dialog_box(&self, d: &Dialog, ww: f64, wh: f64) -> Rect {
        let footer = !d.buttons.is_empty();
        let h = self.dialog_header(d)
            + 4.0
            + d.content_height
            + if footer { 6.0 + FOOTER } else { 22.0 };
        (centred(ww, d.width), centred(wh, h), d.width, h)
    }

    /// The modal dim and the dialog's panel: returns the content's box.
    pub fn paint_dialog_back(&self, d: &Dialog, ww: f64, wh: f64, out: &mut Vec<Item>) -> Rect {
        self.paint_dialog_back_inset(d, ww, wh, (0.0, 0.0), out)
    }

    /// The same with the dim kept `inset.0` inside the window and rounded
    /// by `inset.1`, clear of a frame's shadow margin (Blockwork's AppDialog).
    pub fn paint_dialog_back_inset(
        &self,
        d: &Dialog,
        ww: f64,
        wh: f64,
        (margin, radius): (f64, f64),
        out: &mut Vec<Item>,
    ) -> Rect {
        out.push(Item::Rect {
            x: margin,
            y: margin,
            w: (ww - 2.0 * margin).max(0.0),
            h: (wh - 2.0 * margin).max(0.0),
            color: "#a3101113".into(),
            radius,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
        });
        let b = self.dialog_box(d, ww, wh);
        out.push(self.rect(b, self.c("panel"), 12.0, Some(self.c("border"))));
        let top = b.1 + self.dialog_header(d) + 4.0;
        (b.0 + 22.0, top, b.2 - 44.0, d.content_height)
    }

    fn dialog_buttons(&self, d: &Dialog) -> Vec<(Button, f64)> {
        d.buttons
            .iter()
            .map(|(text, primary)| {
                let b = Self::dialog_button(text, *primary);
                let w = self
                    .implicit_size(&crate::controls::Control::Button(b.clone()))
                    .0;
                (b, w)
            })
            .collect()
    }

    /// Each footer button's box, left to right.
    pub fn dialog_button_boxes(&self, d: &Dialog, ww: f64, wh: f64) -> Vec<Rect> {
        let b = self.dialog_box(d, ww, wh);
        let buttons = self.dialog_buttons(d);
        let total: f64 = buttons.iter().map(|(_, w)| w).sum::<f64>()
            + 8.0 * buttons.len().saturating_sub(1) as f64;
        let y = b.1 + b.3 - FOOTER + 8.0;
        let mut x = b.0 + b.2 - 18.0 - total;
        buttons
            .iter()
            .map(|(_, w)| {
                let r = (x, y, *w, 38.0);
                x += w + 8.0;
                r
            })
            .collect()
    }

    /// The close button's box, when there is one.
    pub fn dialog_close_box(&self, d: &Dialog, ww: f64, wh: f64) -> Option<Rect> {
        if d.title.is_empty() || !d.show_close {
            return None;
        }
        let b = self.dialog_box(d, ww, wh);
        let hh = self.dialog_header(d);
        Some((b.0 + b.2 - 14.0 - 30.0, b.1 + centred(hh, 30.0), 30.0, 30.0))
    }

    /// The footer buttons, the title and the close button, over the content.
    pub fn paint_dialog_front(&self, d: &Dialog, ww: f64, wh: f64, out: &mut Vec<Item>) {
        for ((button, _), r) in self
            .dialog_buttons(d)
            .iter()
            .zip(self.dialog_button_boxes(d, ww, wh))
        {
            self.paint_button(button, r.0, r.1, r.2, r.3, out);
        }
        self.paint_dialog_title(d, ww, wh, out);
        if let Some(r) = self.dialog_close_box(d, ww, wh) {
            self.paint_button(&Self::dialog_close(), r.0, r.1, r.2, r.3, out);
        }
    }

    /// The close button, flat and round.
    pub fn dialog_close() -> Button {
        Button {
            icon_name: "x".into(),
            flat: true,
            radius: Some(15.0),
            implicit_width: Some(30.0),
            implicit_height: Some(30.0),
            enabled: true,
            ..Button::default()
        }
    }

    /// A footer button as a control, for a host that runs them live.
    pub fn dialog_button(text: &str, primary: bool) -> Button {
        Button {
            text: text.into(),
            primary,
            enabled: true,
            ..Button::default()
        }
    }

    /// The title alone, for a host that draws the buttons itself.
    pub fn paint_dialog_title(&self, d: &Dialog, ww: f64, wh: f64, out: &mut Vec<Item>) {
        if d.title.is_empty() {
            return;
        }
        let b = self.dialog_box(d, ww, wh);
        let hh = self.dialog_header(d);
        let (_, th) = self.measure.text(&d.title, 16.0, BOLD);
        let w = (b.2 - 44.0 - if d.show_close { 38.0 } else { 0.0 }).max(0.0);
        let mut t = self.label(
            "",
            16.0,
            (b.0 + 22.0, b.1 + centred(hh, th), w, th),
            self.c("text"),
            1.0,
        );
        t.text = d.title.clone();
        t.weight = f64::from(BOLD);
        t.content_width = self.measure.text(&d.title, 16.0, BOLD).0;
        t.baseline = self.font(16.0, BOLD).ascent;
        out.push(Item::Text(t));
    }

    fn page_text_metrics(
        &self,
        text: &str,
        size: f64,
        weight: u16,
        width: f64,
    ) -> (f64, f64, Vec<usize>) {
        let (w, h) = self.measure.text(text, size, weight);
        if w <= width && !text.contains('\n') {
            (w, h, vec![])
        } else {
            self.measure.wrapped(text, size, weight, width.max(1.0))
        }
    }

    fn page_header(&self, p: &Page, w: f64) -> (f64, f64) {
        let th = if p.title.is_empty() {
            0.0
        } else {
            self.page_text_metrics(&p.title, 22.0, BOLD, w).1
        };
        let dh = if p.description.is_empty() {
            0.0
        } else {
            self.page_text_metrics(&p.description, 12.0, NORMAL, w).1
        };
        (th, dh)
    }

    /// A page's background and its content clip: returns the content's box.
    pub fn paint_page_back(&self, p: &Page, b: Rect, out: &mut Vec<Item>) -> Rect {
        let (x, y, w, h) = b;
        out.push(Item::Rect {
            x,
            y,
            w,
            h,
            color: self.c("window"),
            radius: 0.0,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
        });
        let (th, dh) = self.page_header(p, (w - 44.0).max(0.0));
        let header = match (th > 0.0, dh > 0.0) {
            (true, true) => 22.0 + th + 6.0 + dh,
            (true, false) => 22.0 + th,
            (false, true) => 22.0 + dh,
            (false, false) => 0.0,
        };
        let top = y + header + 22.0;
        let content = (
            x + 22.0,
            top,
            (w - 44.0).max(0.0),
            (y + h - 22.0 - top).max(0.0),
        );
        // The ScrollView and its Flickable each clip.
        for _ in 0..2 {
            out.push(Item::Clip {
                x: content.0,
                y: content.1,
                w: content.2,
                h: content.3,
            });
        }
        content
    }

    /// Closes the content clip and paints the title and description.
    pub fn paint_page_front(&self, p: &Page, b: Rect, out: &mut Vec<Item>) {
        out.push(Item::Unclip);
        out.push(Item::Unclip);
        let (x, y, w, _) = b;
        let (th, dh) = self.page_header(p, (w - 44.0).max(0.0));
        if th > 0.0 {
            let mut t = self.label(
                "",
                22.0,
                (x + 22.0, y + 22.0, w - 44.0, th),
                self.c("text"),
                1.0,
            );
            t.text = p.title.clone();
            t.weight = f64::from(BOLD);
            let (width, _, breaks) =
                self.page_text_metrics(&p.title, 22.0, BOLD, (w - 44.0).max(0.0));
            if !breaks.is_empty() {
                t.line_height = th / (breaks.len() + 1) as f64;
                t.breaks = breaks;
            }
            t.content_width = width;
            t.baseline = self.font(22.0, BOLD).ascent;
            out.push(Item::Text(t));
        }
        if dh > 0.0 {
            let dy = if th > 0.0 {
                y + 22.0 + th + 6.0
            } else {
                y + 22.0
            };
            let mut t = self.label(
                &p.description,
                12.0,
                (x + 22.0, dy, w - 44.0, dh),
                self.c("textDim"),
                1.0,
            );
            let (width, _, breaks) =
                self.page_text_metrics(&p.description, 12.0, NORMAL, (w - 44.0).max(0.0));
            if !breaks.is_empty() {
                t.content_width = width;
                t.line_height = dh / (breaks.len() + 1) as f64;
                t.breaks = breaks;
            }
            out.push(Item::Text(t));
        }
    }
}

/// The Basic style's vertical ScrollBar over a view at `b` showing
/// `offset..offset + b.3` of `content` pixels: its handle, if it has one.
pub fn scroll_handle(b: Rect, content: f64, offset: f64) -> Option<Rect> {
    let (x, y, w, h) = b;
    if content <= h || h <= 0.0 {
        return None;
    }
    let size = h / content;
    let position = (offset / content).clamp(0.0, 1.0 - size);
    // QQuickScrollBarPrivate::visualArea: a handle no shorter than it is wide.
    let minimum = 10.0 / h;
    let (vs, vp) = if size < minimum {
        (minimum, position / (1.0 - size) * (1.0 - minimum))
    } else {
        (size, position)
    };
    let room = h - 4.0;
    Some((x + w - 8.0, y + 2.0 + vp * room, 6.0, vs * room))
}

impl Painter<'_> {
    /// The handle, at `opacity` (0.75 while active, fading after).
    pub fn paint_scroll_bar(
        &self,
        b: Rect,
        content: f64,
        offset: f64,
        pressed: bool,
        opacity: f64,
        out: &mut Vec<Item>,
    ) {
        if opacity <= 0.0 {
            return;
        }
        if let Some((x, y, w, h)) = scroll_handle(b, content, offset) {
            out.push(Item::Rect {
                x,
                y,
                w,
                h,
                // The default palette's mid and dark.
                color: if pressed { "#a0a0a0" } else { "#bdbdbd" }.into(),
                radius: 3.0,
                border: None,
                border_width: 0.0,
                opacity,
            });
        }
    }
}
