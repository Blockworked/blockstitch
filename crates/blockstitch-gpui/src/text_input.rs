//! A one-line text field's editing state and drawing, shared by the Stitch
//! text field control and the canvas's value fields.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use blockstitch_view::edit::{Key, LineEdit};
use blockstitch_view::measure::NORMAL;
use gpui::{
    App, Bounds, ClipboardItem, KeyDownEvent, LineLayout, Pixels, Point, SharedString, TextAlign,
    TextRun, UnderlineStyle, Window, fill, point, px, size,
};

use crate::controls::run_in;

/// An input method's uncommitted text, shown at the cursor.
pub(crate) struct Preedit {
    pub(crate) text: String,
    /// Where the input method's own cursor sits in it, in UTF-16 units.
    pub(crate) cursor: usize,
}

#[derive(Default)]
pub(crate) struct FieldState {
    pub(crate) edit: LineEdit,
    pub(crate) preedit: Option<Preedit>,
    pub(crate) hscroll: f64,
    /// When the caret last had to show, which restarts the blink.
    pub(crate) shown: Option<Instant>,
    pub(crate) selecting: bool,
    /// A text box or text area, which keeps line breaks.
    pub(crate) multiline: bool,
    /// The text as last laid out, and where it starts in the control.
    pub(crate) layout: Option<(String, Arc<LineLayout>, f64)>,
}

impl FieldState {
    /// The text with any preedit spliced in at the cursor, masked one
    /// bullet per UTF-16 unit for a password.
    pub(crate) fn display(&self) -> String {
        let text = self.edit.text();
        let text = match &self.preedit {
            Some(p) => {
                let at = byte_of(&text, self.edit.cursor().min(self.edit.len()));
                format!("{}{}{}", &text[..at], p.text, &text[at..])
            }
            None => text,
        };
        if self.edit.password {
            let n = text.encode_utf16().count();
            return std::iter::repeat_n(blockstitch_view::edit::MASK, n).collect();
        }
        text
    }
    pub(crate) fn preedit_range(&self) -> Option<Range<usize>> {
        let p = self.preedit.as_ref()?;
        let at = self.edit.cursor().min(self.edit.len());
        Some(at..at + p.text.encode_utf16().count())
    }
    /// The caret, in UTF-16 units of `display()`.
    pub(crate) fn caret(&self) -> usize {
        let at = self.edit.cursor().min(self.edit.len());
        at + self.preedit.as_ref().map_or(0, |p| p.cursor)
    }
    pub(crate) fn commit_preedit(&mut self) -> bool {
        match self.preedit.take() {
            Some(p) if !p.text.is_empty() => {
                self.edit.insert(&p.text);
                true
            }
            _ => false,
        }
    }
}

/// UTF-16 offset to byte offset in `s`.
pub(crate) fn byte_of(s: &str, utf16: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n >= utf16 {
            return i;
        }
        n += c.len_utf16();
    }
    s.len()
}

/// Byte offset to UTF-16 offset in `s`.
pub(crate) fn utf16_of(s: &str, byte: usize) -> usize {
    s[..byte.min(s.len())].encode_utf16().count()
}

impl FieldState {
    /// Qt's QKeySequence bindings for a line edit, per platform. False if the
    /// key isn't one a line edit takes.
    pub(crate) fn key(&mut self, ev: &KeyDownEvent, cx: &mut App) -> bool {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let mac = cfg!(target_os = "macos");
        // Ctrl on Linux and Windows, Cmd on macOS.
        let cmd = if mac { m.platform } else { m.control };
        let word = if mac { m.alt } else { m.control };
        if self.preedit.is_some() {
            // The input method owns the keys while composing.
            return false;
        }
        let shift = m.shift;
        let key = match k.key.as_str() {
            "left" if mac && m.platform => Some(Key::Home),
            "right" if mac && m.platform => Some(Key::End),
            "left" if word => Some(Key::WordLeft),
            "right" if word => Some(Key::WordRight),
            "left" => Some(Key::Left),
            "right" => Some(Key::Right),
            "home" => Some(Key::Home),
            "end" => Some(Key::End),
            "backspace" if word => Some(Key::DeleteWordBack),
            "backspace" => Some(Key::Backspace),
            "delete" if shift && !mac => {
                if let Some(s) = self.edit.cut() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                return true;
            }
            "delete" if word => Some(Key::DeleteWordForward),
            "delete" => Some(Key::Delete),
            "insert" if shift && !mac => {
                self.paste(cx);
                return true;
            }
            "insert" if m.control && !mac => {
                if let Some(s) = self.edit.copy() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                return true;
            }
            "a" if cmd => Some(Key::SelectAll),
            "z" if cmd && shift => Some(Key::Redo),
            "z" if cmd => Some(Key::Undo),
            "y" if cmd && !mac => Some(Key::Redo),
            "c" if cmd => {
                if let Some(s) = self.edit.copy() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                return true;
            }
            "x" if cmd => {
                if let Some(s) = self.edit.cut() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                return true;
            }
            "v" if cmd => {
                self.paste(cx);
                return true;
            }
            _ => None,
        };
        let Some(key) = key else { return false };
        let shift = shift && !matches!(key, Key::Undo | Key::Redo | Key::SelectAll);
        self.edit.key(key, shift);
        true
    }

    /// Pastes the clipboard as one line, as TextInput does. False if empty.
    pub(crate) fn paste(&mut self, cx: &mut App) -> bool {
        let Some(clip) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return false;
        };
        if self.multiline {
            self.edit.paste(&clip.replace("\r\n", "\n"));
        } else {
            self.edit.paste(&clip.replace(['\r', '\n'], " "));
        }
        true
    }
}

/// What a field draws over its paint list: selection, text, preedit, caret.
pub(crate) struct FieldPaint {
    /// In the monospace family.
    pub(crate) mono: bool,
    /// The font size, in pixels.
    pub(crate) size: f64,
    pub(crate) weight: u16,
    pub(crate) text: String,
    pub(crate) start: f64,
    pub(crate) baseline: f64,
    pub(crate) ascent: f64,
    pub(crate) height: f64,
    pub(crate) selection: Range<usize>,
    pub(crate) preedit: Option<Range<usize>>,
    pub(crate) caret: Option<usize>,
    pub(crate) color: gpui::Hsla,
    pub(crate) selection_color: gpui::Hsla,
}

impl FieldPaint {
    pub(crate) fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let (ox, oy) = (f64::from(origin.x), f64::from(origin.y));
        let top = oy + self.baseline - self.ascent;
        let text: SharedString = self.text.clone().into();
        let sel =
            byte_of(&self.text, self.selection.start)..byte_of(&self.text, self.selection.end);
        let pre = self
            .preedit
            .as_ref()
            .map(|r| byte_of(&self.text, r.start)..byte_of(&self.text, r.end));
        // Runs split where the selection and preedit begin and end.
        let mut cuts = vec![0, self.text.len(), sel.start, sel.end];
        if let Some(p) = &pre {
            cuts.extend([p.start, p.end]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        let runs: Vec<TextRun> = cuts
            .windows(2)
            .filter(|w| w[1] > w[0])
            .map(|w| {
                let selected = w[0] >= sel.start && w[1] <= sel.end && sel.end > sel.start;
                let mut r = run_in(
                    self.mono,
                    w[1] - w[0],
                    self.weight,
                    if selected { gpui::white() } else { self.color },
                );
                if pre
                    .as_ref()
                    .is_some_and(|p| w[0] >= p.start && w[1] <= p.end)
                {
                    r.underline = Some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(self.color),
                        wavy: false,
                    });
                }
                r
            })
            .collect();
        let line = window
            .text_system()
            .shape_line(text, px(self.size as f32), &runs, None);
        let x_at = |i: usize| ox + self.start + f64::from(line.x_for_index(i));
        if sel.end > sel.start {
            let (x0, x1) = (x_at(sel.start), x_at(sel.end));
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x0 as f32), px(top as f32)),
                    size(px((x1 - x0) as f32), px(self.height as f32)),
                ),
                self.selection_color,
            ));
        }
        let gpui_top = oy + self.baseline - f64::from(line.ascent);
        let _ = line.paint(
            point(px((ox + self.start) as f32), px(gpui_top as f32)),
            line.ascent + line.descent,
            TextAlign::Left,
            None,
            window,
            cx,
        );
        if let Some(c) = self.caret {
            let x = x_at(byte_of(&self.text, c)).round();
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x as f32), px(top as f32)),
                    size(px(1.0), px(self.height as f32)),
                ),
                self.color,
            ));
        }
    }
}

/// What a text area draws: each visual line, the selection across them,
/// the preedit and the caret.
pub(crate) struct AreaPaint {
    pub(crate) size: f64,
    pub(crate) mono: bool,
    pub(crate) text: String,
    /// Where each visual line starts, in UTF-16 units of `text`.
    pub(crate) starts: Vec<usize>,
    pub(crate) line_height: f64,
    pub(crate) ascent: f64,
    pub(crate) selection: Range<usize>,
    pub(crate) preedit: Option<Range<usize>>,
    pub(crate) caret: Option<usize>,
    pub(crate) color: gpui::Hsla,
    pub(crate) selection_color: gpui::Hsla,
}

impl AreaPaint {
    /// Paints with the first line's top left at `origin`.
    pub(crate) fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let units = self.text.encode_utf16().count();
        let caret_line = self
            .caret
            .map(|c| self.starts.iter().rposition(|&s| s <= c).unwrap_or(0));
        for (i, &start) in self.starts.iter().enumerate() {
            let end = self.starts.get(i + 1).copied().unwrap_or(units);
            let (b0, b1) = (byte_of(&self.text, start), byte_of(&self.text, end));
            let line = self.text[b0..b1].trim_end_matches('\n').to_string();
            let len16 = line.encode_utf16().count();
            let clip = |r: &Range<usize>| {
                let (a, b) = (
                    r.start.clamp(start, start + len16),
                    r.end.clamp(start, start + len16),
                );
                (a - start)..(b - start)
            };
            let paint = FieldPaint {
                mono: self.mono,
                size: self.size,
                weight: NORMAL,
                text: line,
                start: 0.0,
                baseline: self.ascent,
                ascent: self.ascent,
                height: self.line_height,
                selection: clip(&self.selection),
                preedit: self.preedit.as_ref().map(&clip).filter(|r| !r.is_empty()),
                caret: (caret_line == Some(i)).then(|| self.caret.unwrap_or(0) - start),
                color: self.color,
                selection_color: self.selection_color,
            };
            let at = origin + point(px(0.0), px((i as f64 * self.line_height) as f32));
            paint.paint(at, window, cx);
        }
    }
}
