//! The Stitch controls as GPUI views. blockstitch-view says what each one
//! paints; this drives them the way Qt Quick Controls do: pointer, keys,
//! focus, and a text field editing through `LineEdit` with an input method.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use blockstitch_view::controls::{Control, State};
use blockstitch_view::edit::{Key, LineEdit};
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{NORMAL, Table, TextMeasure};
use blockstitch_view::paint::{FontMetrics, Painter, theme};
use blockstitch_view::popups::COMBO_ROW;
use blockstitch_view::scene::Item;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, ElementInputHandler,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, FontFeatures, FontStyle,
    FontWeight, HitboxBehavior, KeyDownEvent, KeyUpEvent, LineLayout, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, SharedString, Subscription, Task,
    TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WindowTextSystem, canvas, deferred,
    div, fill, point, prelude::*, px, size,
};

use crate::popups::{Pointer, surface};
use crate::{FONT_FAMILY, color, paint_list};

const FIELD_TEXT: f64 = 13.0;
/// Half of Qt's default cursorFlashTime.
const BLINK: Duration = Duration::from_millis(500);

fn font(weight: u16) -> Font {
    Font {
        family: FONT_FAMILY.into(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight(f32::from(weight)),
        style: FontStyle::Normal,
    }
}

fn run(len: usize, weight: u16, color: gpui::Hsla) -> TextRun {
    TextRun {
        len,
        font: font(weight),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Measures with GPUI's own text system, or with widths Qt recorded where
/// a parity run supplies them.
pub struct Measure {
    text: WindowTextSystem,
    table: Option<Table>,
}

impl Measure {
    pub fn new(cx: &App, table: Option<Table>) -> Self {
        Measure {
            text: WindowTextSystem::new(cx.text_system().clone()),
            table,
        }
    }
    fn layout(&self, text: &str, size: f64, weight: u16) -> Arc<LineLayout> {
        let text = text.replace('\n', " ");
        let runs = [run(text.len(), weight, gpui::black())];
        self.text.layout_line(&text, px(size as f32), &runs, None)
    }
    fn recorded(&self, kind: &str, text: &str, size: f64, weight: u16) -> Option<(f64, f64)> {
        self.table.as_ref()?.lookup(kind, text, size, weight)
    }
    pub fn metrics(&self, size: f64, weight: u16) -> FontMetrics {
        let l = self.layout("Hg", size, weight);
        let (ascent, descent) = (f64::from(l.ascent), f64::from(l.descent));
        FontMetrics {
            size,
            weight,
            ascent,
            height: ascent + descent,
        }
    }
}

impl TextMeasure for Measure {
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.recorded("text", text, size, weight)
            .unwrap_or_else(|| {
                let l = self.layout(text, size, weight);
                (f64::from(l.width), f64::from(l.ascent + l.descent).ceil())
            })
    }
    fn advance(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.recorded("advance", text, size, weight)
            .map_or_else(|| f64::from(self.layout(text, size, weight).width), |m| m.0)
    }
    fn input(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.recorded("input", text, size, weight)
            .map_or_else(|| f64::from(self.layout(text, size, weight).width), |m| m.0)
    }
    fn edit(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.recorded("edit", text, size, weight)
            .unwrap_or_else(|| {
                let lines: Vec<&str> = text.split('\n').collect();
                let w = lines
                    .iter()
                    .map(|l| f64::from(self.layout(l, size, weight).width))
                    .fold(0.0, f64::max);
                (w, lines.len() as f64)
            })
    }
    fn line_height(&self, size: f64, weight: u16) -> f64 {
        self.recorded("lineHeight", "", size, weight)
            .map_or_else(|| self.metrics(size, weight).height, |m| m.0)
    }
}

/// What every control shares: theme, measuring, font metrics and icons.
pub struct Kit {
    pub dark: bool,
    pub measure: Measure,
    pub fonts: Vec<FontMetrics>,
    pub icons: Icons,
}

impl Kit {
    /// `fonts` may be Qt's recorded metrics; sizes it lacks come from GPUI.
    pub fn new(cx: &App, dark: bool, table: Option<Table>, mut fonts: Vec<FontMetrics>) -> Self {
        let measure = Measure::new(cx, table);
        for size in 9..=24 {
            for weight in [NORMAL, 500, 600, 700] {
                let size = f64::from(size);
                if !fonts.iter().any(|f| f.size == size && f.weight == weight) {
                    fonts.push(measure.metrics(size, weight));
                }
            }
        }
        Kit {
            dark,
            measure,
            fonts,
            icons: Icons::default(),
        }
    }
    pub fn painter(&self) -> Painter<'_> {
        Painter {
            dark: self.dark,
            registry: None,
            measure: &self.measure,
            fonts: &self.fonts,
            icons: &self.icons,
        }
    }
    fn font(&self, size: f64, weight: u16) -> FontMetrics {
        *self
            .fonts
            .iter()
            .find(|f| f.size == size && f.weight == weight)
            .expect("Kit::new fills every size")
    }
    fn c(&self, name: &str) -> gpui::Hsla {
        color(theme(name, self.dark), 1.0)
    }
}

/// What a control tells its owner.
#[derive(Debug, Clone, PartialEq)]
pub enum ControlEvent {
    Clicked,
    Toggled(bool),
    /// A slider's new value.
    Moved(f64),
    /// A combo box's new index, from the keyboard.
    Selected(usize),
    /// A combo box asks for its list.
    Open,
    /// A text field's new text.
    Edited(String),
    /// A right click on a text field, at this window point: the host shows
    /// its text menu (blockstitch's `textMenu`) there.
    ContextMenu(f64, f64),
}

/// What a host's text menu can ask of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Undo,
    Redo,
}

/// An input method's uncommitted text, shown at the cursor.
struct Preedit {
    text: String,
    /// Where the input method's own cursor sits in it, in UTF-16 units.
    cursor: usize,
}

#[derive(Default)]
struct FieldState {
    edit: LineEdit,
    preedit: Option<Preedit>,
    hscroll: f64,
    /// When the caret last had to show, which restarts the blink.
    shown: Option<Instant>,
    selecting: bool,
    /// The text as last laid out, and where it starts in the control.
    layout: Option<(String, Arc<LineLayout>, f64)>,
}

impl FieldState {
    /// The text with any preedit spliced in at the cursor.
    fn display(&self) -> String {
        let text = self.edit.text();
        match &self.preedit {
            Some(p) => {
                let at = byte_of(&text, self.edit.cursor().min(self.edit.len()));
                format!("{}{}{}", &text[..at], p.text, &text[at..])
            }
            None => text,
        }
    }
    fn preedit_range(&self) -> Option<Range<usize>> {
        let p = self.preedit.as_ref()?;
        let at = self.edit.cursor().min(self.edit.len());
        Some(at..at + p.text.encode_utf16().count())
    }
    /// The caret, in UTF-16 units of `display()`.
    fn caret(&self) -> usize {
        let at = self.edit.cursor().min(self.edit.len());
        at + self.preedit.as_ref().map_or(0, |p| p.cursor)
    }
    fn commit_preedit(&mut self) -> bool {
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
fn byte_of(s: &str, utf16: usize) -> usize {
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
fn utf16_of(s: &str, byte: usize) -> usize {
    s[..byte.min(s.len())].encode_utf16().count()
}

/// One Stitch control.
pub struct StitchControl {
    kit: Rc<Kit>,
    pub control: Control,
    focus: FocusHandle,
    /// Its size, when the owner sets one; else its implicit size.
    pub size: Option<(f64, f64)>,
    hovered: bool,
    pressed: bool,
    /// The press began on a switch's track.
    on_track: bool,
    /// Focus came from a click, so no focus ring (`visualFocus`).
    mouse_focus: bool,
    field: Option<FieldState>,
    /// A spec that says `down` (a pressed look held for a test or a menu).
    held_down: bool,
    /// A combo box's open list, and its lit row.
    list: Option<Option<usize>>,
    _blink: Option<Task<()>>,
    _blur: Subscription,
}

impl EventEmitter<ControlEvent> for StitchControl {}

impl Focusable for StitchControl {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn state_mut(c: &mut Control) -> &mut State {
    match c {
        Control::Button(b) => &mut b.state,
        Control::Check(c) => &mut c.state,
        Control::Switch(s) => &mut s.state,
        Control::Slider(s) => &mut s.state,
        Control::Combo(c) => &mut c.state,
        Control::Field(f) => &mut f.state,
    }
}

fn enabled(c: &Control) -> bool {
    match c {
        Control::Button(b) => b.enabled,
        Control::Check(c) => c.enabled,
        Control::Switch(s) => s.enabled,
        Control::Slider(s) => s.enabled,
        Control::Combo(c) => c.enabled,
        Control::Field(f) => f.enabled,
    }
}

fn inside(b: Bounds<Pixels>, p: Point<Pixels>) -> bool {
    b.contains(&p)
}

impl StitchControl {
    pub fn new(
        control: Control,
        kit: Rc<Kit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let on = enabled(&control);
        let focus = cx.focus_handle().tab_stop(on);
        let field = match &control {
            Control::Field(f) => Some(FieldState {
                edit: LineEdit::new(&f.text),
                ..FieldState::default()
            }),
            _ => None,
        };
        let blink = field.as_ref().map(|_| {
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let alive = this.update_in(cx, |this, window, cx| {
                        if this.focus.is_focused(window) {
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
        });
        let blur = cx.on_blur(&focus, window, |this, _, cx| {
            this.mouse_focus = false;
            if let Some(f) = &mut this.field {
                // Qt commits a preedit and drops the selection on focus out.
                f.commit_preedit();
                let c = f.edit.cursor();
                f.edit.move_cursor(c, false);
            }
            cx.notify();
        });
        let held_down = state_mut(&mut control.clone()).down;
        StitchControl {
            list: None,
            held_down,
            kit,
            control,
            focus,
            size: None,
            hovered: false,
            pressed: false,
            on_track: false,
            mouse_focus: false,
            field,
            _blink: blink,
            _blur: blur,
        }
    }

    pub fn implicit_size(&self) -> (f64, f64) {
        self.kit.painter().implicit_size(&self.shown())
    }

    pub fn text(&self) -> Option<String> {
        self.field.as_ref().map(|f| f.edit.text())
    }

    fn box_size(&self) -> (f64, f64) {
        self.size.unwrap_or_else(|| self.implicit_size())
    }

    /// The control as it should paint now: its state, and a field's text.
    fn shown(&self) -> Control {
        let mut c = self.control.clone();
        if let (Control::Field(f), Some(s)) = (&mut c, &self.field) {
            f.text = s.display();
        }
        if let Control::Combo(c) = &mut c {
            c.open = self.list.is_some();
        }
        c
    }

    /// Shows a combo box's list, lit at its current row, as opening does.
    pub fn open_list(&mut self, cx: &mut Context<Self>) {
        if let Control::Combo(c) = &self.control {
            self.list = Some(Some(c.current_index));
            cx.emit(ControlEvent::Open);
            cx.notify();
        }
    }

    pub fn close_list(&mut self, cx: &mut Context<Self>) {
        if self.list.take().is_some() {
            cx.notify();
        }
    }

    fn choose(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Control::Combo(c) = &mut self.control
            && i < c.model.len()
        {
            if c.current_index != i {
                c.current_index = i;
                cx.emit(ControlEvent::Selected(i));
            }
            self.close_list(cx);
        }
    }

    fn list_pointer(&mut self, p: &Pointer, cx: &mut Context<Self>) {
        let rows = match &self.control {
            Control::Combo(c) => c.model.len(),
            _ => return,
        };
        let row = |y: f64| {
            let i = ((y - 4.0) / COMBO_ROW).floor();
            (i >= 0.0 && (i as usize) < rows).then_some(i as usize)
        };
        match *p {
            Pointer::Move { at, inside: true } => {
                if let Some(i) = row(at.1)
                    && self.list != Some(Some(i))
                {
                    self.list = Some(Some(i));
                    cx.notify();
                }
            }
            Pointer::Down { inside: false, .. } => {
                // Pressing the combo itself toggles the list there instead.
                let on_combo = self.hovered;
                if !on_combo {
                    self.close_list(cx);
                }
            }
            Pointer::Up {
                at,
                inside: true,
                button: MouseButton::Left,
            } => {
                if let Some(i) = row(at.1) {
                    self.choose(i, cx);
                }
            }
            _ => {}
        }
    }

    fn sync_state(&mut self, focused: bool) {
        let visual = focused && !self.mouse_focus;
        let (hovered, pressed) = (self.hovered, self.pressed || self.held_down);
        let s = state_mut(&mut self.control);
        s.hovered = hovered;
        s.down = pressed;
        s.focus = focused;
        s.visual_focus = visual;
    }

    fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            self.mouse_focus = true;
            window.focus(&self.focus, cx);
        }
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.field {
            f.shown = Some(Instant::now());
            let text = f.edit.text();
            if let Control::Field(c) = &mut self.control
                && c.text != text
            {
                c.text = text.clone();
                cx.emit(ControlEvent::Edited(text));
            }
        }
        cx.notify();
    }

    /// The UTF-16 position nearest `x` (in control coordinates) in a field.
    fn field_position(&self, x: f64) -> usize {
        let Some(f) = &self.field else { return 0 };
        let Some((text, layout, start)) = &f.layout else {
            return 0;
        };
        let i = layout.closest_index_for_x(px((x - start) as f32));
        utf16_of(text, i).min(f.edit.len())
    }

    fn press(
        &mut self,
        at: (f64, f64),
        ev: &MouseDownEvent,
        track: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !enabled(&self.control) {
            return;
        }
        self.take_focus(window, cx);
        self.pressed = true;
        match &mut self.control {
            Control::Switch(_) => {
                self.on_track = inside(track, ev.position);
            }
            Control::Field(_) => {
                let pos = self.field_position(at.0);
                let f = self.field.as_mut().expect("a field has state");
                f.commit_preedit();
                match ev.click_count {
                    2 => f.edit.select_word_at(pos),
                    n if n >= 3 => f.edit.key(Key::SelectAll, false),
                    _ => f.edit.move_cursor(pos, ev.modifiers.shift),
                }
                f.selecting = true;
                self.edited(cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn drag(&mut self, at: (f64, f64), cx: &mut Context<Self>) {
        if !self.pressed {
            return;
        }
        let w = self.box_size().0;
        match &mut self.control {
            Control::Slider(s) => {
                let old = s.value;
                s.drag_to(at.0, w);
                if s.value != old {
                    cx.emit(ControlEvent::Moved(s.value));
                }
                cx.notify();
            }
            Control::Field(_) => {
                let pos = self.field_position(at.0);
                let f = self.field.as_mut().expect("a field has state");
                if f.selecting {
                    f.edit.move_cursor(pos, true);
                    self.edited(cx);
                }
            }
            _ => {}
        }
    }

    fn release(&mut self, at: (f64, f64), within: bool, on_track: bool, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.pressed, false) {
            return;
        }
        let w = self.box_size().0;
        match &mut self.control {
            Control::Button(_) if within => cx.emit(ControlEvent::Clicked),
            Control::Check(c) if within => {
                c.checked = !c.checked;
                cx.emit(ControlEvent::Toggled(c.checked));
            }
            Control::Switch(s) if self.on_track && on_track => {
                s.checked = !s.checked;
                cx.emit(ControlEvent::Toggled(s.checked));
            }
            Control::Slider(s) => {
                let old = s.value;
                s.drag_to(at.0, w);
                if s.value != old {
                    cx.emit(ControlEvent::Moved(s.value));
                }
            }
            Control::Combo(_) if within => {
                if self.list.is_some() {
                    self.list = None;
                } else {
                    self.on_track = false;
                    self.open_list(cx);
                    return;
                }
            }
            Control::Field(_) => {
                let f = self.field.as_mut().expect("a field has state");
                f.selecting = false;
                // X11 and Wayland's primary selection, as Qt keeps it.
                if let Some(s) = f.edit.copy() {
                    cx.write_to_primary(ClipboardItem::new_string(s));
                }
            }
            _ => {}
        }
        self.on_track = false;
        cx.notify();
    }

    fn middle_click(&mut self, at: (f64, f64), window: &mut Window, cx: &mut Context<Self>) {
        if self.field.is_none() || !enabled(&self.control) {
            return;
        }
        self.take_focus(window, cx);
        let pos = self.field_position(at.0);
        let clip = cx.read_from_primary().and_then(|c| c.text());
        let f = self.field.as_mut().expect("a field has state");
        f.edit.move_cursor(pos, false);
        if let Some(clip) = clip {
            f.edit.insert(&clip);
        }
        self.edited(cx);
    }

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !enabled(&self.control) {
            return;
        }
        let k = &ev.keystroke;
        let m = k.modifiers;
        let mut handled = true;
        if let (Some(lit), Control::Combo(c)) = (self.list, &self.control) {
            // The open list has the keys, as ComboBox's popup takes them.
            let n = c.model.len();
            match k.key.as_str() {
                "up" => self.list = Some(Some(lit.map_or(0, |i| i.saturating_sub(1)))),
                "down" => {
                    self.list = Some(Some(lit.map_or(0, |i| (i + 1).min(n.saturating_sub(1)))))
                }
                "enter" | "space" => match lit {
                    Some(i) => self.choose(i, cx),
                    None => self.close_list(cx),
                },
                "escape" => self.close_list(cx),
                _ => handled = false,
            }
            if handled {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        match &mut self.control {
            Control::Button(_) | Control::Check(_) if k.key == "space" && !m.modified() => {
                self.pressed = true;
            }
            Control::Switch(s) if k.key == "space" && !m.modified() => {
                s.checked = !s.checked;
                cx.emit(ControlEvent::Toggled(s.checked));
            }
            Control::Slider(s) if k.key == "left" || k.key == "right" => {
                self.pressed = true;
                let old = s.value;
                s.step(k.key == "right");
                if s.value != old {
                    cx.emit(ControlEvent::Moved(s.value));
                }
            }
            Control::Combo(c) if k.key == "up" || k.key == "down" => {
                let n = c.model.len();
                let i = if k.key == "up" {
                    c.current_index.saturating_sub(1)
                } else {
                    (c.current_index + 1).min(n.saturating_sub(1))
                };
                if i != c.current_index && n > 0 {
                    c.current_index = i;
                    cx.emit(ControlEvent::Selected(i));
                }
            }
            Control::Combo(_) if k.key == "space" && !m.modified() => self.pressed = true,
            Control::Field(_) => handled = self.field_key(ev, window, cx),
            _ => handled = false,
        }
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn key_up(&mut self, ev: &KeyUpEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        match &mut self.control {
            Control::Button(_) | Control::Check(_) | Control::Combo(_)
                if key == "space" && self.pressed =>
            {
                self.release((0.0, 0.0), true, false, cx);
            }
            Control::Slider(_) if (key == "left" || key == "right") && self.pressed => {
                self.pressed = false;
                cx.notify();
            }
            _ => {}
        }
    }

    /// Qt's QKeySequence bindings for a line edit, per platform.
    fn field_key(
        &mut self,
        ev: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let mac = cfg!(target_os = "macos");
        // Ctrl on Linux and Windows, Cmd on macOS.
        let cmd = if mac { m.platform } else { m.control };
        let word = if mac { m.alt } else { m.control };
        let f = self.field.as_mut().expect("a field has state");
        if f.preedit.is_some() {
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
                if let Some(s) = f.edit.cut() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                self.edited(cx);
                return true;
            }
            "delete" if word => Some(Key::DeleteWordForward),
            "delete" => Some(Key::Delete),
            "insert" if shift && !mac => return self.paste(cx),
            "insert" if m.control && !mac => {
                if let Some(s) = f.edit.copy() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                return true;
            }
            "a" if cmd => Some(Key::SelectAll),
            "z" if cmd && shift => Some(Key::Redo),
            "z" if cmd => Some(Key::Undo),
            "y" if cmd && !mac => Some(Key::Redo),
            "c" if cmd => {
                if let Some(s) = f.edit.copy() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                return true;
            }
            "x" if cmd => {
                if let Some(s) = f.edit.cut() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
                self.edited(cx);
                return true;
            }
            "v" if cmd => return self.paste(cx),
            _ => None,
        };
        let Some(key) = key else { return false };
        let shift = shift && !matches!(key, Key::Undo | Key::Redo | Key::SelectAll);
        f.edit.key(key, shift);
        self.edited(cx);
        true
    }

    /// Runs a text menu's choice on a field.
    pub fn edit(&mut self, action: EditAction, cx: &mut Context<Self>) {
        let Some(f) = &mut self.field else { return };
        match action {
            EditAction::Cut => {
                if let Some(s) = f.edit.cut() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
            }
            EditAction::Copy => {
                if let Some(s) = f.edit.copy() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                }
            }
            EditAction::Paste => {
                self.paste(cx);
                return;
            }
            EditAction::SelectAll => f.edit.key(Key::SelectAll, false),
            EditAction::Undo => f.edit.key(Key::Undo, false),
            EditAction::Redo => f.edit.key(Key::Redo, false),
        }
        self.edited(cx);
    }

    /// Whether a field can undo, redo, or has a selection, for its menu.
    pub fn edit_state(&self) -> Option<(bool, bool, bool)> {
        self.field.as_ref().map(|f| {
            (
                f.edit.can_undo(),
                f.edit.can_redo(),
                !f.edit.selection().is_empty(),
            )
        })
    }

    fn paste(&mut self, cx: &mut Context<Self>) -> bool {
        let clip = cx.read_from_clipboard().and_then(|c| c.text());
        if let (Some(f), Some(clip)) = (&mut self.field, clip) {
            // TextInput pastes one line.
            f.edit.paste(&clip.replace(['\r', '\n'], " "));
            self.edited(cx);
        }
        true
    }

    /// Lays the field's text out and scrolls it the way ensureVisible does.
    fn layout_field(&mut self, w: f64, window: &mut Window) {
        let Some(f) = &mut self.field else { return };
        let text = f.display();
        let runs = [run(text.len(), NORMAL, gpui::black())];
        let layout = window
            .text_system()
            .layout_line(&text, px(FIELD_TEXT as f32), &runs, None);
        let room = (w - 20.0).max(0.0);
        let caret = byte_of(&text, f.caret());
        let cix = f64::from(layout.x_for_index(caret));
        let used = f64::from(layout.width).max(cix);
        let mut hs = f.hscroll;
        if used <= room {
            hs = 0.0;
        } else if cix - hs >= room {
            hs = cix - room;
        } else if cix - hs < 0.0 && hs < used {
            hs = cix;
        } else if used - hs < room {
            hs = used - room;
        } else if room - hs > used {
            hs = room - used;
        }
        // Qt keeps hscroll in whole pixels.
        f.hscroll = hs.trunc();
        f.layout = Some((text, layout, 10.0 - f.hscroll));
    }
}

/// What a field draws over its paint list: selection, text, preedit, caret.
struct FieldPaint {
    text: String,
    start: f64,
    baseline: f64,
    ascent: f64,
    height: f64,
    selection: Range<usize>,
    preedit: Option<Range<usize>>,
    caret: Option<usize>,
    color: gpui::Hsla,
    selection_color: gpui::Hsla,
}

impl FieldPaint {
    fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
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
                let mut r = run(
                    w[1] - w[0],
                    NORMAL,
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
            .shape_line(text, px(FIELD_TEXT as f32), &runs, None);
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

impl Render for StitchControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (w, h) = self.box_size();
        let focused = self.focus.is_focused(window);
        self.sync_state(focused);
        self.layout_field(w, window);
        let kit = self.kit.clone();
        let shown = self.shown();
        let mut items: Vec<Item> = vec![];
        kit.painter()
            .paint_control(&shown, 0.0, 0.0, w, h, &mut items);
        let on = enabled(&self.control);

        // A field's own text is drawn here, with its selection and caret.
        let field = self.field.as_ref().and_then(|f| {
            let (text, _, start) = f.layout.clone()?;
            if text.is_empty() {
                return None;
            }
            items.pop();
            let fm = kit.font(FIELD_TEXT, NORMAL);
            let line = fm.height.ceil();
            let blink_on = f
                .shown
                .is_none_or(|t| (t.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2));
            let editable = on && !f.edit.read_only;
            let sel = f.edit.selection();
            Some(FieldPaint {
                text,
                start,
                baseline: 5.0 + (h - 10.0 - line) / 2.0 + fm.ascent,
                ascent: fm.ascent,
                height: fm.height,
                selection: if f.preedit.is_some() { 0..0 } else { sel },
                preedit: f.preedit_range(),
                caret: (focused && editable && blink_on).then(|| f.caret()),
                color: kit.c("text"),
                selection_color: kit.c("accent"),
            })
        });
        if let Some(f) = &mut self.field
            && focused
            && f.shown.is_none()
        {
            f.shown = Some(Instant::now());
        }
        // A switch only takes clicks on its track.
        let track = match (&shown, items.first()) {
            (Control::Switch(_), Some(Item::Rect { x, y, w, h, .. })) => Some((*x, *y, *w, *h)),
            _ => None,
        };
        let cursor = if !on {
            CursorStyle::Arrow
        } else if self.field.is_some() {
            CursorStyle::IBeam
        } else {
            CursorStyle::PointingHand
        };
        let entity = cx.entity();
        let focus = self.focus.clone();
        let is_field = self.field.is_some();
        let list = match (&shown, self.list) {
            (Control::Combo(c), Some(lit)) => {
                let painter = kit.painter();
                let b = painter.combo_list_box(c, 0.0, 0.0, w, h);
                let mut items = vec![];
                painter.paint_combo_list(c, (0.0, 0.0, b.2, b.3), lit, 0.0, &mut items);
                Some(
                    deferred(
                        div()
                            .absolute()
                            .left(px(b.0 as f32))
                            .top(px(b.1 as f32))
                            .w(px(b.2 as f32))
                            .h(px(b.3 as f32))
                            .child(surface(
                                items,
                                cx.entity(),
                                true,
                                Some(CursorStyle::PointingHand),
                                |this: &mut Self, p, _, cx| this.list_pointer(p, cx),
                            )),
                    )
                    .with_priority(1),
                )
            }
            _ => None,
        };

        div()
            .track_focus(&self.focus)
            .w(px(w as f32))
            .h(px(h as f32))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(|this, ev: &KeyUpEvent, _, cx| this.key_up(ev, cx)))
            .child(
                canvas(
                    move |bounds, window, _| {
                        let track = track.map(|(x, y, w, h)| {
                            let b = Bounds::new(
                                point(
                                    bounds.origin.x + px(x as f32),
                                    bounds.origin.y + px(y as f32),
                                ),
                                size(px(w as f32), px(h as f32)),
                            );
                            (b, window.insert_hitbox(b, HitboxBehavior::Normal))
                        });
                        (window.insert_hitbox(bounds, HitboxBehavior::Normal), track)
                    },
                    move |bounds, (hitbox, track), window, cx| {
                        // The pointer cursor shows where a press does something.
                        window.set_cursor_style(cursor, track.as_ref().map_or(&hitbox, |t| &t.1));
                        let track = track.map_or(bounds, |t| t.0);
                        paint_list(&items, bounds.origin, window, cx);
                        if let Some(f) = &field {
                            f.paint(bounds.origin, window, cx);
                        }
                        if is_field {
                            window.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, entity.clone()),
                                cx,
                            );
                        }
                        let local = move |p: Point<Pixels>| {
                            (
                                f64::from(p.x - bounds.origin.x),
                                f64::from(p.y - bounds.origin.y),
                            )
                        };
                        let e = entity.clone();
                        let hb = hitbox.clone();
                        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
                                return;
                            }
                            e.update(cx, |this, cx| match ev.button {
                                MouseButton::Left => {
                                    this.press(local(ev.position), ev, track, window, cx)
                                }
                                MouseButton::Right if is_field => {
                                    cx.emit(ControlEvent::ContextMenu(
                                        f64::from(ev.position.x),
                                        f64::from(ev.position.y),
                                    ))
                                }
                                MouseButton::Middle => {
                                    this.middle_click(local(ev.position), window, cx)
                                }
                                _ => {}
                            });
                            cx.stop_propagation();
                        });
                        let e = entity.clone();
                        let hb = hitbox.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let over = hb.is_hovered(window);
                            e.update(cx, |this, cx| {
                                if this.hovered != over {
                                    this.hovered = over;
                                    cx.notify();
                                }
                                if ev.pressed_button == Some(MouseButton::Left) {
                                    this.drag(local(ev.position), cx);
                                }
                            });
                        });
                        let e = entity.clone();
                        let hb = hitbox;
                        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                                return;
                            }
                            let within = hb.is_hovered(window);
                            let on_track = inside(track, ev.position);
                            e.update(cx, |this, cx| {
                                this.release(local(ev.position), within, on_track, cx)
                            });
                        });
                    },
                )
                .size_full(),
            )
            .children(list)
    }
}

impl EntityInputHandler for StitchControl {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.field.as_ref()?.display();
        let n = text.encode_utf16().count();
        let r = range.start.min(n)..range.end.min(n);
        *actual = Some(r.clone());
        Some(text[byte_of(&text, r.start)..byte_of(&text, r.end)].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let f = self.field.as_ref()?;
        if f.preedit.is_some() {
            let c = f.caret();
            return Some(UTF16Selection {
                range: c..c,
                reversed: false,
            });
        }
        let range = f.edit.selection();
        Some(UTF16Selection {
            reversed: !range.is_empty() && f.edit.cursor() == range.start,
            range,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.field.as_ref()?.preedit_range()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.field
            && f.commit_preedit()
        {
            self.edited(cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !enabled(&self.control) {
            return;
        }
        let Some(f) = &mut self.field else { return };
        if f.preedit.take().is_none()
            && let Some(r) = range
            && r != f.edit.selection()
        {
            f.edit.select(r.start, r.end);
        }
        // One line, as TextInput keeps it.
        f.edit.insert(&text.replace(['\r', '\n'], ""));
        self.edited(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !enabled(&self.control) {
            return;
        }
        let Some(f) = &mut self.field else { return };
        if f.preedit.is_none() {
            if let Some(r) = range
                && r != f.edit.selection()
            {
                f.edit.select(r.start, r.end);
            }
            // A composition replaces the selection, as Qt's does.
            if !f.edit.selection().is_empty() {
                f.edit.insert("");
            }
        }
        let len = text.encode_utf16().count();
        f.preedit = (!text.is_empty()).then(|| Preedit {
            text: text.to_string(),
            cursor: selected.map_or(len, |s| s.end.min(len)),
        });
        f.shown = Some(Instant::now());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let f = self.field.as_ref()?;
        let (text, layout, start) = f.layout.as_ref()?;
        let fm = self.kit.font(FIELD_TEXT, NORMAL);
        let h = self.box_size().1;
        let top = 5.0 + (h - 10.0 - fm.height.ceil()) / 2.0;
        let x = |i: usize| start + f64::from(layout.x_for_index(byte_of(text, i)));
        let (x0, x1) = (x(range.start), x(range.end));
        Some(Bounds::new(
            point(
                bounds.origin.x + px(x0 as f32),
                bounds.origin.y + px(top as f32),
            ),
            size(px((x1 - x0).max(1.0) as f32), px(fm.height as f32)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let f = self.field.as_ref()?;
        let (text, layout, start) = f.layout.as_ref()?;
        let i = layout.closest_index_for_x(px(f64::from(p.x) as f32 - *start as f32));
        Some(utf16_of(text, i))
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(f) = &mut self.field {
            f.edit.select(range.start, range.end);
            self.edited(cx);
        }
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        self.field
            .as_ref()
            .map(|f| f.display().encode_utf16().count())
    }
}
