//! The Stitch controls as GPUI views. blockstitch-view says what each one
//! paints; this drives them the way Qt Quick Controls do: pointer, keys,
//! focus, and a text field editing through `LineEdit` with an input method.

mod choices;

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use web_time::{Duration, Instant};

use blockstitch_view::area::{Area, AreaKey, Lines};
use blockstitch_view::controls::{Control, Field, State};
use blockstitch_view::edit::{Key, LineEdit};
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{NORMAL, Table, TextMeasure};
use blockstitch_view::paint::{FontMetrics, Painter, theme};
use blockstitch_view::popups::COMBO_ROW;
use blockstitch_view::scene::Item;
use gpui::{
    AccessibleAction, App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase,
    ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    FontFeatures, FontStyle, FontWeight, HitboxBehavior, KeyDownEvent, KeyUpEvent, LineLayout,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Subscription,
    Task, TextRun, UTF16Selection, Window, WindowTextSystem, canvas, deferred, div, point,
    prelude::*, px, size,
};

use crate::access::{AccessNode, control_node};
use crate::popups::{Pointer, surface};
use crate::text_input::{AreaPaint, FieldPaint, FieldState, Preedit, byte_of, utf16_of};
use crate::tooltip::{TOOLTIP_DELAY, Tip};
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

pub(crate) fn run(len: usize, weight: u16, color: gpui::Hsla) -> TextRun {
    run_in(false, len, weight, color)
}

/// A run in the monospace family with `mono`.
pub(crate) fn run_in(mono: bool, len: usize, weight: u16, color: gpui::Hsla) -> TextRun {
    let mut font = font(weight);
    if mono {
        font.family = crate::label::mono_family();
    }
    TextRun {
        len,
        font,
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
        self.layout_in(text, size, weight, false)
    }
    fn layout_in(&self, text: &str, size: f64, weight: u16, mono: bool) -> Arc<LineLayout> {
        let text = text.replace('\n', " ");
        let runs = [run_in(mono, text.len(), weight, gpui::black())];
        self.text.layout_line(&text, px(size as f32), &runs, None)
    }
    pub(crate) fn area_width(&self, text: &str, size: f64, mono: bool) -> f64 {
        if mono {
            f64::from(self.layout_in(text, size, NORMAL, true).width)
        } else {
            self.advance(text, size, NORMAL)
        }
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
            mono: false,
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
    fn text_box(&self, text: &str, size: f64, weight: u16, mono: bool) -> (f64, f64, f64) {
        if !mono {
            let (w, lines) = self.edit(text, size, weight);
            return (w, lines, self.line_height(size, weight));
        }
        let metrics = self.layout_in("Hg", size, weight, true);
        let mut width = 0.0_f64;
        let mut lines = 0;
        for line in text.split('\n') {
            width = width.max(f64::from(self.layout_in(line, size, weight, true).width));
            lines += 1;
        }
        (
            width,
            f64::from(lines),
            f64::from(metrics.ascent + metrics.descent),
        )
    }
    fn line_height(&self, size: f64, weight: u16) -> f64 {
        self.recorded("lineHeight", "", size, weight)
            .map_or_else(|| self.metrics(size, weight).height, |m| m.0)
    }
    fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> (f64, f64, Vec<usize>) {
        let breaks = self.wrap(text, size, weight, width);
        if let Some((w, h)) = self.recorded("wrap", text, size, weight) {
            return (w, h, breaks);
        }
        if breaks.is_empty() {
            let (w, h) = self.text(text, size, weight);
            return (w.min(width), h, breaks);
        }
        let chars: Vec<char> = text.chars().collect();
        let mut starts = vec![0];
        starts.extend(&breaks);
        starts.push(chars.len());
        let widest = starts
            .windows(2)
            .map(|p| {
                let line: String = chars[p[0]..p[1]].iter().collect();
                f64::from(self.layout(line.trim_end(), size, weight).width)
            })
            .fold(0.0, f64::max);
        let line = self.metrics(size, weight).height.ceil();
        (widest, (breaks.len() + 1) as f64 * line, breaks)
    }
    fn wrap(&self, text: &str, size: f64, weight: u16, width: f64) -> Vec<usize> {
        // A recorded text wraps where Qt wrapped it, and one never recorded
        // wrapping by GPUI's widths.
        match &self.table {
            Some(t) if t.breaks(text, size, weight).is_some() => {
                t.breaks(text, size, weight).unwrap_or_default()
            }
            Some(t) if t.lookup("input", text, size, weight).is_some() => vec![],
            _ => self.wrap_by_width(text, size, weight, width),
        }
    }
}

impl Measure {
    fn wrap_by_width(&self, text: &str, size: f64, weight: u16, width: f64) -> Vec<usize> {
        struct Gpui<'a>(&'a Measure);
        impl TextMeasure for Gpui<'_> {
            fn text(&self, t: &str, s: f64, w: u16) -> (f64, f64) {
                self.0.text(t, s, w)
            }
            fn advance(&self, t: &str, s: f64, w: u16) -> f64 {
                f64::from(self.0.layout(t, s, w).width)
            }
            fn input(&self, t: &str, s: f64, w: u16) -> f64 {
                self.0.input(t, s, w)
            }
            fn edit(&self, t: &str, s: f64, w: u16) -> (f64, f64) {
                self.0.edit(t, s, w)
            }
            fn line_height(&self, s: f64, w: u16) -> f64 {
                self.0.line_height(s, w)
            }
        }
        Gpui(self).wrap(text, size, weight, width)
    }
}

/// What every control shares: theme, measuring, font metrics and icons.
pub struct Kit {
    pub dark: bool,
    /// Match input menus in forms to the guided canvas choices.
    pub styled_choices: bool,
    pub measure: Measure,
    pub fonts: Vec<FontMetrics>,
    pub icons: Icons,
    /// Multiplies popups' durations, as `Motion.durationScale`: 0 is instant.
    pub duration_scale: std::cell::Cell<f64>,
}

impl Kit {
    /// `fonts` may be Qt's recorded metrics; sizes it lacks come from GPUI.
    pub fn new(cx: &App, dark: bool, table: Option<Table>, mut fonts: Vec<FontMetrics>) -> Self {
        crate::label::resolve_mono(cx);
        let measure = Measure::new(cx, table);
        for size in 9..=32 {
            for weight in [NORMAL, 500, 600, 700, 900] {
                let size = f64::from(size);
                if !fonts
                    .iter()
                    .any(|f| !f.mono && f.size == size && f.weight == weight)
                {
                    fonts.push(measure.metrics(size, weight));
                }
            }
        }
        let size = blockstitch_view::tokens::BLOCK_TEXT;
        if !fonts
            .iter()
            .any(|f| f.mono && f.size == size && f.weight == NORMAL)
        {
            let m = measure.layout_in("Hg", size, NORMAL, true);
            fonts.push(FontMetrics {
                size,
                weight: NORMAL,
                ascent: f64::from(m.ascent),
                height: f64::from(m.ascent + m.descent),
                mono: true,
            });
        }
        Kit {
            dark,
            styled_choices: false,
            measure,
            fonts,
            icons: Icons::default(),
            duration_scale: std::cell::Cell::new(1.0),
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
    pub(crate) fn font(&self, size: f64, weight: u16) -> FontMetrics {
        *self
            .fonts
            .iter()
            .find(|f| !f.mono && f.size == size && f.weight == weight)
            .expect("Kit::new fills every size")
    }
    pub fn c(&self, name: &str) -> gpui::Hsla {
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
    /// Return or Enter in a text field.
    Accepted,
    /// A text field lost the keyboard (Qt's `editingFinished` on focus out).
    EditingFinished,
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
    /// Removes the selection without copying it.
    Delete,
    SelectAll,
    Undo,
    Redo,
}

/// A text field drawn bare over its host's own paint, as a TextInput or a
/// TextField with a background of its own: only text, selection and caret.
#[derive(Debug, Clone, PartialEq)]
pub struct Bare {
    pub size: f64,
    pub weight: u16,
    pub color: String,
    /// `horizontalAlignment: AlignHCenter`, else left after `pad`.
    pub centred: bool,
    /// Left and right padding.
    pub pad: f64,
}

/// One Stitch control.
pub struct StitchControl {
    kit: Rc<Kit>,
    pub control: Control,
    /// Set for a field its host paints the box of.
    pub bare: Option<Bare>,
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
    menu_scroll: gpui::UniformListScrollHandle,
    /// A multi-line field's Up and Down memory.
    area: Area,
    /// Shown above it after `tooltip_delay` of hover (`ToolTip.text`).
    pub tooltip: Option<String>,
    pub tooltip_delay: Duration,
    /// Its name for assistive technology (`Accessible.name`); else its own
    /// text, a field's placeholder or its tooltip.
    pub accessible_name: Option<String>,
    /// Said after the name (`Accessible.description`).
    pub accessible_description: Option<String>,
    /// A stable id automation tools can find it by.
    pub accessible_id: Option<String>,
    tip: Tip,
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
            Control::Field(f) => {
                let mut edit = LineEdit::new(&f.text);
                edit.max_length = f.max_length;
                edit.read_only = f.read_only;
                edit.password = f.password;
                Some(FieldState {
                    edit,
                    ..FieldState::default()
                })
            }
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
            if this.kit.styled_choices {
                this.close_list(cx);
            }
            if let Some(f) = &mut this.field {
                // Qt commits a preedit and drops the selection on focus out.
                f.commit_preedit();
                let c = f.edit.cursor();
                f.edit.move_cursor(c, false);
                cx.emit(ControlEvent::EditingFinished);
            }
            cx.notify();
        });
        let held_down = state_mut(&mut control.clone()).down;
        StitchControl {
            bare: None,
            list: None,
            menu_scroll: Default::default(),
            area: Area::default(),
            tooltip: None,
            tooltip_delay: TOOLTIP_DELAY,
            accessible_name: None,
            accessible_description: None,
            accessible_id: None,
            tip: Tip::default(),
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

    /// Sets or clears its tooltip text.
    pub fn set_tooltip(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        if self.tooltip != text {
            self.tooltip = text;
            self.tip.clear(cx);
        }
    }

    /// Names it for assistive technology, over its text and tooltip.
    pub fn set_accessible_name(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        if self.accessible_name != name {
            self.accessible_name = name;
            cx.notify();
        }
    }

    /// Its accessibility node as the next frame exposes it.
    pub fn access_node(&self) -> AccessNode {
        let lit = match (&self.control, self.list) {
            (Control::Combo(c), Some(Some(i))) => c.model.get(i).map(String::as_str),
            (Control::Combo(c), Some(None)) => Some(c.display_text()),
            _ => None,
        };
        let mut n = control_node(
            &self.shown_text_only(),
            self.accessible_name.as_deref(),
            self.tooltip.as_deref(),
            lit,
        );
        if let Some(d) = self.accessible_description.clone() {
            n.description = Some(d);
        }
        n.id = self.accessible_id.clone();
        n
    }

    /// The spec with a field's live text, unmasked (the node masks it).
    fn shown_text_only(&self) -> Control {
        let mut c = self.control.clone();
        if let (Control::Field(f), Some(s)) = (&mut c, &self.field) {
            f.text = s.edit.text();
        }
        c
    }

    /// The actions a screen reader may ask of it now: none while disabled.
    pub fn reader_actions(&self) -> Vec<AccessibleAction> {
        use AccessibleAction::*;
        if !enabled(&self.control) {
            return vec![];
        }
        match &self.control {
            Control::Button(_) | Control::Check(_) | Control::Switch(_) => vec![Click],
            Control::Combo(_) => vec![Click, Expand, Collapse],
            Control::Slider(_) => vec![Increment, Decrement, SetValue],
            Control::Field(f) if !f.read_only && !f.password => vec![SetValue],
            Control::Field(_) => vec![],
        }
    }

    /// Does what a screen reader asked, as the pointer or keys would.
    pub fn accessible_action(
        &mut self,
        action: AccessibleAction,
        data: Option<&accesskit::ActionData>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use AccessibleAction::*;
        if !self.reader_actions().contains(&action) {
            return;
        }
        let open = self.list.is_some();
        match (&mut self.control, action, data) {
            (Control::Button(_), ..) => cx.emit(ControlEvent::Clicked),
            (Control::Check(c), ..) => {
                c.checked = !c.checked;
                cx.emit(ControlEvent::Toggled(c.checked));
            }
            (Control::Switch(s), ..) => {
                s.checked = !s.checked;
                cx.emit(ControlEvent::Toggled(s.checked));
            }
            (Control::Combo(_), Click, _) | (Control::Combo(_), Expand, _) if !open => {
                self.open_list(cx)
            }
            (Control::Combo(_), Click, _) | (Control::Combo(_), Collapse, _) if open => {
                self.close_list(cx)
            }
            (Control::Slider(s), Increment | Decrement, _) => {
                let old = s.value;
                s.step(action == Increment);
                if s.value != old {
                    cx.emit(ControlEvent::Moved(s.value));
                }
            }
            (Control::Slider(s), SetValue, Some(accesskit::ActionData::NumericValue(v))) => {
                let old = s.value;
                s.set_value(*v);
                if s.value != old {
                    cx.emit(ControlEvent::Moved(s.value));
                }
            }
            (Control::Field(_), SetValue, Some(accesskit::ActionData::Value(v))) => {
                if let Some(state) = &mut self.field {
                    state.edit.key(Key::SelectAll, false);
                    state.edit.insert(v);
                }
                self.edited(cx);
            }
            _ => return,
        }
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// The tooltip showing now, once hover has outlasted its delay.
    pub fn shown_tooltip(&self) -> Option<&str> {
        self.tip.shown()
    }

    fn hover_tip(&mut self, over: bool, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let target = self.tooltip.clone().filter(|_| over).map(|text| {
            let top = point(bounds.origin.x + bounds.size.width / 2.0, bounds.origin.y);
            (text, top, self.tooltip_delay)
        });
        self.tip.hover(target, |c: &mut Self| &mut c.tip, cx);
    }

    pub fn implicit_size(&self) -> (f64, f64) {
        self.kit.painter().implicit_size(&self.shown())
    }

    /// Replaces a field's text, as a binding to `text` does, without `Edited`.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.field {
            let old = std::mem::replace(&mut f.edit, LineEdit::new(text));
            f.edit.max_length = old.max_length;
            f.edit.read_only = old.read_only;
            f.edit.password = old.password;
            if let Control::Field(c) = &mut self.control {
                c.text = text.into();
            }
            cx.notify();
        }
    }

    /// Puts a field's cursor at its start.
    pub fn home(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.field {
            f.edit.move_cursor(0, false);
            cx.notify();
        }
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
            self.list = Some(c.choosable(c.current_index).then_some(c.current_index));
            if self.kit.styled_choices {
                self.menu_scroll = Default::default();
                if let Some(Some(i)) = self.list {
                    self.menu_scroll
                        .scroll_to_item(i, gpui::ScrollStrategy::Nearest);
                }
            }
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
            && c.choosable(i)
        {
            if c.current_index != i {
                c.current_index = i;
                cx.emit(ControlEvent::Selected(i));
            }
            self.close_list(cx);
        }
    }

    fn list_pointer(&mut self, p: &Pointer, cx: &mut Context<Self>) {
        let combo = match &self.control {
            Control::Combo(c) => c.clone(),
            _ => return,
        };
        // A hint row is no row: it neither lights nor chooses.
        let row = |y: f64| {
            let i = ((y - 4.0) / COMBO_ROW).floor();
            (i >= 0.0 && combo.choosable(i as usize)).then_some(i as usize)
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

    fn spec(&self) -> Option<&Field> {
        match &self.control {
            Control::Field(f) => Some(f),
            _ => None,
        }
    }

    fn multiline(&self) -> bool {
        self.spec().is_some_and(|f| f.multiline)
    }

    /// The text's size and weight: a bare field's own, else the spec's.
    fn text_font(&self) -> (f64, u16) {
        match &self.bare {
            Some(b) => (b.size, b.weight),
            None => (
                self.spec().and_then(|f| f.font_size).unwrap_or(FIELD_TEXT),
                NORMAL,
            ),
        }
    }

    /// A TextArea's padding: its sides, then top and bottom.
    fn area_pad(&self) -> (f64, f64) {
        let p = self.spec().and_then(|f| f.padding).unwrap_or(6.0);
        (p + 4.0, p)
    }

    fn mono(&self) -> bool {
        self.spec().is_some_and(|f| f.mono)
    }

    /// A multi-line field's visual lines at its width (TextArea padding off).
    fn lines(&self) -> Option<Lines> {
        let f = self.field.as_ref().filter(|_| self.multiline())?;
        let (size, weight) = self.text_font();
        let text = f.display();
        let w = self.box_size().0 - 2.0 * self.area_pad().0;
        let breaks = if self.spec().is_some_and(|f| f.no_wrap) {
            text.char_indices()
                .filter(|(_, c)| *c == '\n')
                .map(|(i, _)| text[..i].encode_utf16().count() + 1)
                .collect()
        } else {
            self.kit.painter().measure.wrap(&text, size, weight, w)
        };
        Some(Lines::new(&text, &breaks))
    }

    /// One line's height in the field's family.
    fn line_of(&self, size: f64, weight: u16) -> f64 {
        self.kit
            .painter()
            .font_in(self.mono(), size, weight)
            .height
            .ceil()
    }

    /// The position nearest a point in a multi-line field.
    fn area_position(&self, (x, y): (f64, f64)) -> Option<usize> {
        let lines = self.lines()?;
        let (size, weight) = self.text_font();
        let line_h = self.line_of(size, weight);
        let (px_, py) = self.area_pad();
        let line = ((y - py) / line_h).floor().max(0.0) as usize;
        let painter = self.kit.painter();
        let width = |s: &str| painter.measure.advance(s, size, weight);
        Some(lines.at_x(line.min(lines.count() - 1), x - px_, &width))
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
        self.tip.clear(cx);
        if !enabled(&self.control) {
            return;
        }
        self.take_focus(window, cx);
        self.pressed = true;
        match &mut self.control {
            Control::Switch(_) => {
                self.on_track = inside(track, ev.position);
            }
            Control::Field(_) => self.select_at(at, ev.click_count, ev.modifiers.shift, cx),
            _ => {}
        }
        cx.notify();
    }

    fn select_at(&mut self, at: (f64, f64), count: usize, extend: bool, cx: &mut Context<Self>) {
        let pos = self
            .area_position(at)
            .unwrap_or_else(|| self.field_position(at.0));
        self.area.forget();
        let f = self.field.as_mut().expect("a field has state");
        f.commit_preedit();
        match count {
            2 => f.edit.select_word_at(pos),
            n if n >= 3 => f.edit.key(Key::SelectAll, false),
            _ => f.edit.move_cursor(pos, extend),
        }
        f.selecting = true;
        self.edited(cx);
    }

    /// Start the press that opened an inline field before its first frame.
    pub(crate) fn press_inline(
        &mut self,
        at: (f64, f64),
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.layout_field(self.box_size().0, window);
        self.take_focus(window, cx);
        self.pressed = true;
        self.select_at(at, count, window.modifiers().shift, cx);
    }

    pub(crate) fn finish_inline(&mut self) -> String {
        let f = self.field.as_mut().expect("an inline field has state");
        f.commit_preedit();
        f.edit.text()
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
                let pos = self
                    .area_position(at)
                    .unwrap_or_else(|| self.field_position(at.0));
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
            Control::Button(b) if within && b.enabled => cx.emit(ControlEvent::Clicked),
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
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                if let Some(s) = f.edit.copy() {
                    cx.write_to_primary(ClipboardItem::new_string(s));
                }
            }
            _ => {}
        }
        self.on_track = false;
        cx.notify();
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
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
            match k.key.as_str() {
                "up" | "down" => {
                    let next = c.step_from(lit, k.key == "down");
                    self.list = Some(next.or(lit));
                    if self.kit.styled_choices
                        && let Some(i) = next
                    {
                        self.menu_scroll
                            .scroll_to_item(i, gpui::ScrollStrategy::Nearest);
                    }
                }
                "home" | "end" if self.kit.styled_choices => {
                    if let Some(i) = c.step_from(None, k.key == "home") {
                        self.list = Some(Some(i));
                        self.menu_scroll
                            .scroll_to_item(i, gpui::ScrollStrategy::Nearest);
                    }
                }
                "tab" if self.kit.styled_choices => {
                    self.close_list(cx);
                    handled = false;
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
            Control::Combo(_) if self.kit.styled_choices && k.key == "enter" => self.open_list(cx),
            Control::Combo(c) if k.key == "up" || k.key == "down" => {
                let from = c.choosable(c.current_index).then_some(c.current_index);
                if let Some(i) = c.step_from(from, k.key == "down")
                    && i != c.current_index
                {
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
        if let Some(lines) = self.lines() {
            let k = &ev.keystroke;
            let m = k.modifiers;
            let mac = cfg!(target_os = "macos");
            let cmd = if mac { m.platform } else { m.control };
            let key = match k.key.as_str() {
                "up" if mac && m.platform => Some(AreaKey::Start),
                "down" if mac && m.platform => Some(AreaKey::End),
                "up" => Some(AreaKey::Up),
                "down" => Some(AreaKey::Down),
                "home" if cmd => Some(AreaKey::Start),
                "end" if cmd => Some(AreaKey::End),
                "home" => Some(AreaKey::Line(Key::Home)),
                "end" => Some(AreaKey::Line(Key::End)),
                "left" if mac && m.platform => Some(AreaKey::Line(Key::Home)),
                "right" if mac && m.platform => Some(AreaKey::Line(Key::End)),
                "enter" if cmd && self.spec().is_some_and(|f| f.ctrl_enter_accepts) => {
                    cx.emit(ControlEvent::Accepted);
                    return true;
                }
                "enter" => Some(AreaKey::Newline),
                // A TextArea leaves the page keys alone.
                "pageup" | "pagedown" => return true,
                _ => None,
            };
            let (size, weight) = self.text_font();
            let f = self.field.as_mut().expect("a field has state");
            if f.preedit.is_some() {
                return false;
            }
            if let Some(key) = key {
                let painter = self.kit.painter();
                let width = |s: &str| painter.measure.advance(s, size, weight);
                self.area.key(&mut f.edit, key, m.shift, &lines, &width);
            } else if f.key(ev, cx) {
                self.area.forget();
            } else {
                return false;
            }
            self.edited(cx);
            return true;
        }
        let f = self.field.as_mut().expect("a field has state");
        if ev.keystroke.key == "enter" && f.preedit.is_none() {
            cx.emit(ControlEvent::Accepted);
            return true;
        }
        if !f.key(ev, cx) {
            return false;
        }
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
            EditAction::Delete => {
                if f.edit.selection().is_empty() {
                    return;
                }
                f.edit.key(Key::Delete, false)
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

    /// Whether Copy (and so Cut) has something to take: a selection, and
    /// not a password (`TextEditingMenu.canCopy`).
    pub fn can_copy(&self) -> bool {
        self.field.as_ref().is_some_and(|f| f.edit.copy().is_some())
    }

    fn paste(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(f) = &mut self.field
            && f.paste(cx)
        {
            self.edited(cx);
        }
        true
    }

    /// Lays the field's text out and scrolls it the way ensureVisible does.
    fn layout_field(&mut self, w: f64, window: &mut Window) {
        let (size, weight) = self.text_font();
        let multiline = self.multiline();
        let left = self.bare.as_ref().map_or_else(
            || self.spec().and_then(|f| f.left_padding).unwrap_or(10.0),
            |b| b.pad,
        );
        let right = self.bare.as_ref().map_or_else(
            || self.spec().and_then(|f| f.right_padding).unwrap_or(10.0),
            |b| b.pad,
        );
        let Some(f) = &mut self.field else { return };
        if multiline {
            f.layout = None;
            return;
        }
        let text = f.display();
        let runs = [run(text.len(), weight, gpui::black())];
        let layout = window
            .text_system()
            .layout_line(&text, px(size as f32), &runs, None);
        if let Some(b) = &self.bare
            && b.centred
        {
            let start = (w - f64::from(layout.width)) / 2.0;
            f.hscroll = 0.0;
            f.layout = Some((text, layout, start));
            return;
        }
        let room = (w - left - right).max(0.0);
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
        f.layout = Some((text, layout, left - f.hscroll));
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
        let bare = self.bare.clone();
        let (text_size, weight) = self.text_font();
        let lines = self.lines();
        if lines.is_some() && bare.is_none() {
            items.push(Item::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                color: kit.painter().c("field"),
                radius: 4.0,
                border: Some(kit.painter().c(if focused { "accent" } else { "border" })),
                border_width: 1.0,
                opacity: 1.0,
            });
        } else if bare.is_none() {
            kit.painter()
                .paint_control(&shown, 0.0, 0.0, w, h, &mut items);
            if kit.styled_choices
                && let Control::Combo(c) = &shown
            {
                choices::style(&kit, c, &mut items);
            }
        }
        // A multi-line field's lines, selection and caret.
        let area = lines.and_then(|lines| {
            let f = self.field.as_ref()?;
            let mono = self.mono();
            let fm = kit.painter().font_in(mono, text_size, weight);
            let blink_on = f
                .shown
                .is_none_or(|t| (t.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2));
            Some(AreaPaint {
                size: text_size,
                mono,
                text: f.display(),
                starts: (0..lines.count()).map(|i| lines.start(i)).collect(),
                line_height: fm.height.ceil(),
                ascent: fm.ascent,
                selection: if f.preedit.is_some() {
                    0..0
                } else {
                    f.edit.selection()
                },
                preedit: f.preedit_range(),
                caret: (focused && enabled(&self.control) && !f.edit.read_only && blink_on)
                    .then(|| f.caret()),
                color: kit.c("text"),
                selection_color: kit.c("accent"),
            })
        });
        let pad = self.area_pad();
        let on = enabled(&self.control);

        // A field's own text is drawn here, with its selection and caret.
        let field = self.field.as_ref().and_then(|f| {
            let (text, _, start) = f.layout.clone()?;
            if text.is_empty() {
                return None;
            }
            if bare.is_none() {
                items.pop();
            }
            let size = text_size;
            let fm = kit.font(size, weight);
            let line = fm.height.ceil();
            let blink_on = f
                .shown
                .is_none_or(|t| (t.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2));
            let editable = on && !f.edit.read_only;
            let sel = f.edit.selection();
            Some(FieldPaint {
                mono: self.spec().is_some_and(|f| f.mono),
                size,
                weight,
                text,
                start,
                baseline: match &bare {
                    Some(_) => (h - line) / 2.0 + fm.ascent,
                    None => 5.0 + (h - 10.0 - line) / 2.0 + fm.ascent,
                },
                ascent: fm.ascent,
                height: fm.height,
                selection: if f.preedit.is_some() { 0..0 } else { sel },
                preedit: f.preedit_range(),
                caret: (focused && editable && blink_on).then(|| f.caret()),
                color: bare
                    .as_ref()
                    .map_or_else(|| kit.c("text"), |b| crate::color(&b.color, 1.0)),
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
            (Control::Combo(c), Some(_)) if kit.styled_choices => {
                Some(self.combo_popup(c, (w, h), window, cx))
            }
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
                    .with_priority(1)
                    .into_any_element(),
                )
            }
            _ => None,
        };

        let node = self.access_node();
        let mut root = node.apply(div().id("stitch-control"));
        for action in self.reader_actions() {
            let this = cx.entity().downgrade();
            root = root.on_a11y_action(action, move |data, window, cx| {
                let _ = this.update(cx, |c, cx| c.accessible_action(action, data, window, cx));
            });
        }
        root.track_focus(&self.focus)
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
                            window.with_content_mask(
                                Some(gpui::ContentMask { bounds }),
                                |window| {
                                    f.paint(bounds.origin, window, cx);
                                },
                            );
                        }
                        if let Some(a) = &area {
                            let at = bounds.origin + point(px(pad.0 as f32), px(pad.1 as f32));
                            window
                                .with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                                    a.paint(at, window, cx)
                                });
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
                                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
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
                                    this.hover_tip(over, bounds, cx);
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
            .children(self.tip.element(&kit))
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
        let multiline = self.multiline();
        let Some(f) = &mut self.field else { return };
        if f.preedit.take().is_none()
            && let Some(r) = range
            && r != f.edit.selection()
        {
            f.edit.select(r.start, r.end);
        }
        // One line, as TextInput keeps it; a TextArea takes them all.
        if multiline {
            f.edit.insert(&text.replace('\r', ""));
        } else {
            f.edit.insert(&text.replace(['\r', '\n'], ""));
        }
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
