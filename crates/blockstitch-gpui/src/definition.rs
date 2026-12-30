//! Make a Block as a GPUI view: `BlockDefinitionEditor` painted from the
//! shared view crate, with its in-place piece editor, separator fields and
//! the Appearance, icon, Inputs and Details popups. Edits go to the shared
//! `Definition` model; what it sends (create, edit, cancel) is re-emitted.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_view::controls::{Control, Field};
use blockstitch_view::definition::{Definition, Popup, Sent};
use blockstitch_view::definition_panel::{ADDS, Look, Panel, Part};
use blockstitch_view::definition_popups::{Pop, PopupLook, PopupPanel};
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{DEMI_BOLD, NORMAL};
use gpui::{
    Context, CursorStyle, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    Render, ScrollEvent, Subscription, Window, div, prelude::*, px,
};
use serde_json::json;

use crate::controls::{Bare, ControlEvent, Kit, StitchControl};
use crate::popups::{Pointer, surface};
use crate::scroll::{
    LINE_HEIGHT, LIST_TOUCHPAD_BASE, scroll_pixels, scroll_pixels_with_base,
};

/// What the editor tells its host: what the model sent.
#[derive(Debug, Clone)]
pub enum DefinitionEvent {
    Sent(Sent),
}

/// A text input or combo box of the editor's own, laid over its paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    /// The in-place editor of the piece being edited.
    Editor(usize),
    Separator(usize),
    Pop(Pop),
}

struct Overlay {
    control: Entity<StitchControl>,
    _subs: Vec<Subscription>,
}

pub struct StitchDefinition {
    origin: Rc<std::cell::Cell<gpui::Point<gpui::Pixels>>>,
    kit: Rc<Kit>,
    pub d: Definition,
    /// The editor's own size, and the window its popups centre in.
    pub size: (f64, f64),
    pub window: (f64, f64),
    look: Look,
    popup_look: PopupLook,
    /// Open popups, bottom first: the icon picker opens over Appearance.
    stack: Vec<Popup>,
    pressed_part: Option<Part>,
    pressed_pop: Option<Pop>,
    overlays: HashMap<Slot, Overlay>,
    focus: FocusHandle,
    /// What shows around the editor, under the popups' dim (a QML Window is white).
    pub backdrop: Option<gpui::Hsla>,
}

impl EventEmitter<DefinitionEvent> for StitchDefinition {}

impl Focusable for StitchDefinition {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StitchDefinition {
    pub fn new(
        kit: Rc<Kit>,
        d: Definition,
        size: (f64, f64),
        window: (f64, f64),
        cx: &mut Context<Self>,
    ) -> Self {
        StitchDefinition {
            origin: Default::default(),
            kit,
            d,
            size,
            window,
            look: Look {
                bare: true,
                ..Look::default()
            },
            popup_look: PopupLook {
                bare: true,
                ..PopupLook::default()
            },
            stack: vec![],
            pressed_part: None,
            pressed_pop: None,
            overlays: HashMap::new(),
            focus: cx.focus_handle(),
            backdrop: None,
        }
    }

    /// Starts over on `def` (or a fresh block), popups closed.
    pub fn load(&mut self, def: Option<&serde_json::Value>, cx: &mut Context<Self>) {
        self.d.close_popups();
        self.stack.clear();
        match def {
            Some(def) => self.d.load(def),
            None => self.d.reset(),
        }
        self.d.sent.clear();
        self.overlays.clear();
        self.look = Look {
            bare: true,
            ..Look::default()
        };
        self.popup_look = PopupLook {
            bare: true,
            ..PopupLook::default()
        };
        cx.notify();
    }

    /// The popups open now, bottom first.
    pub fn popups(&self) -> &[Popup] {
        &self.stack
    }

    pub fn panel(&self) -> Panel {
        self.d
            .paint(&self.kit.painter(), self.size.0, self.size.1, &self.look)
    }

    /// Popup `layer` of the stack, painted; only the top one is live.
    fn popup_panel(&self, layer: usize) -> PopupPanel {
        let mut d = self.d.clone();
        d.popup = Some(self.stack[layer]);
        let top = layer + 1 == self.stack.len();
        let look = if top {
            self.popup_look.clone()
        } else {
            PopupLook::default()
        };
        d.paint_popup(&self.kit.painter(), self.window.0, self.window.1, &look)
    }

    fn top_panel(&self) -> Option<PopupPanel> {
        (!self.stack.is_empty()).then(|| self.popup_panel(self.stack.len() - 1))
    }

    /// Opens `p` as its button would.
    pub fn open_popup(&mut self, p: Popup) {
        self.open(p);
    }

    fn open(&mut self, p: Popup) {
        self.d.open(p);
        if p != Popup::Icon {
            self.stack.clear();
        }
        self.stack.push(p);
        self.popup_look = PopupLook {
            bare: true,
            ..PopupLook::default()
        };
    }

    fn close_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stack.pop();
        self.d.popup = self.stack.last().copied();
        self.popup_look = PopupLook {
            bare: true,
            ..PopupLook::default()
        };
        window.focus(&self.focus, cx);
    }

    /// Re-emits what the model sent since last time.
    fn flush(&mut self, cx: &mut Context<Self>) {
        for s in std::mem::take(&mut self.d.sent) {
            cx.emit(DefinitionEvent::Sent(s));
        }
        cx.notify();
    }

    fn panel_pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        if !self.stack.is_empty() {
            return;
        }
        match *p {
            Pointer::Move { at, inside } => {
                let over = inside.then(|| self.panel().hit(at.0, at.1)).flatten();
                if over != self.look.hovered {
                    self.look.hovered = over;
                    cx.notify();
                }
            }
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } => {
                let part = self.panel().hit(at.0, at.1);
                if matches!(part, Some(Part::Separator(_))) {
                    return;
                }
                // A press off the fields takes the keyboard, as QML's would.
                window.focus(&self.focus, cx);
                self.pressed_part = part;
                self.look.down = part;
                cx.notify();
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                inside,
            } => {
                let Some(part) = self.pressed_part.take() else {
                    return;
                };
                self.look.down = None;
                if inside && self.panel().hit(at.0, at.1) == Some(part) {
                    self.tapped(part, window, cx);
                }
                self.flush(cx);
            }
            _ => {}
        }
    }

    fn tapped(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.d;
        let n = d.pieces.len();
        match part {
            Part::Canvas => {
                d.click_canvas();
                window.focus(&self.focus, cx);
            }
            Part::Piece(i) => {
                if d.editing != i as i64 {
                    d.begin_edit(i);
                }
            }
            Part::PieceAction(i, k) => match k {
                0 if i > 0 => d.move_selected(-1),
                1 => d.remove_selected(),
                2 if i + 1 < n => d.move_selected(1),
                _ => {}
            },
            Part::BranchAction(o, k) => {
                let count = d.branches().len();
                match k {
                    0 if o > 0 => d.move_branch(o as i64, -1),
                    1 => d.remove_branch(o),
                    2 if o + 1 < count => d.move_branch(o as i64, 1),
                    _ => {}
                }
            }
            Part::Separator(_) => {}
            Part::Appearance => self.open(Popup::Appearance),
            Part::Inputs => self.open(Popup::Inputs),
            Part::Details => self.open(Popup::Details),
            Part::Add(k) => {
                let a = &ADDS[k];
                if a.kind == "Component" {
                    d.add_component();
                } else {
                    d.add_piece(a.kind, a.value_type);
                }
            }
            Part::Shape(k) => {
                let rv = d.returns_value();
                d.shape = match (k, rv) {
                    (0, true) => "ReturnsValue",
                    (0, false) => "Normal",
                    (_, true) => "ReturnsBool",
                    (_, false) => "Ending",
                }
                .into();
            }
            Part::Returns => {
                let on = !d.returns_value();
                d.set_returns_value(on);
            }
            Part::Cancel => d.cancel(),
            Part::Submit => {
                d.submit();
            }
        }
    }

    fn popup_pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.top_panel() else {
            return;
        };
        match *p {
            Pointer::Move { at, .. } => {
                if let Some(part) = self.pressed_pop {
                    self.pick(part, &panel, at);
                    cx.notify();
                    return;
                }
                let over = Some(panel.hit(at.0, at.1));
                if over != self.popup_look.hovered {
                    self.popup_look.hovered = over;
                    cx.notify();
                }
            }
            Pointer::Down {
                at,
                button: MouseButton::Left,
                ..
            } => {
                let part = panel.hit(at.0, at.1);

                if part == Pop::Outside {
                    self.close_top(window, cx);
                    cx.notify();
                    return;
                }
                if panel.controls.iter().any(|c| c.1 == part) {
                    return;
                }
                window.focus(&self.focus, cx);
                self.pressed_pop = Some(part);
                self.popup_look.down = Some(part);
                self.pick(part, &panel, at);
                cx.notify();
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } => {
                let Some(part) = self.pressed_pop.take() else {
                    return;
                };
                self.popup_look.down = None;
                if panel.hit(at.0, at.1) == part {
                    self.popup_tapped(part, window, cx);
                }
                self.flush(cx);
            }
            _ => {}
        }
    }

    /// The colour field and hue strip follow a press and its drag.
    fn pick(&mut self, part: Pop, panel: &PopupPanel, (x, y): (f64, f64)) {
        let Some((r, _, _)) = panel.hits.iter().find(|h| h.1 == part) else {
            return;
        };
        match part {
            Pop::Field => {
                let s = ((x - r.0) / r.2).clamp(0.0, 1.0);
                let v = 1.0 - ((y - r.1) / r.3).clamp(0.0, 1.0);
                self.d.pick_field(s, v);
            }
            Pop::Hue => self.d.pick_hue((x - r.0) / r.2 * 360.0),
            _ => {}
        }
    }

    fn popup_tapped(&mut self, part: Pop, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.d;
        match part {
            Pop::Swatch(k) => {
                let c = d.config.color_presets[k].clone();
                d.pick_preset(&c);
            }
            Pop::Custom => d.toggle_custom(),
            Pop::IconButton => self.open(Popup::Icon),
            Pop::ResetIcon => d.icon.clear(),
            Pop::CustomDone => d.custom_open = false,
            Pop::Done => {
                if self.stack.last() != Some(&Popup::Inputs) || d.defaults_valid() {
                    self.close_top(window, cx);
                }
            }
            Pop::Tile(k) => {
                let names = Icons::names();
                if let Some(name) = d.shown_icons(&names).get(k) {
                    d.icon = (*name).into();
                }
                self.close_top(window, cx);
            }
            Pop::Multiline(i) => {
                let on = !d.pieces[i].multiline;
                d.set_multiline(i, on);
            }
            Pop::ScreenOnly(i) => {
                let on = d.pieces[i]
                    .json
                    .as_ref()
                    .and_then(|j| j.get("ui"))
                    .and_then(|u| u.get("screen_only"))
                    .is_some_and(|v| v == &json!(true));
                d.update_piece_ui(i, &json!({ "screen_only": !on }));
            }
            Pop::Bool(i) => {
                let p = &d.pieces[i];
                let on = if p.default_kind.is_empty() {
                    false
                } else {
                    p.default_text == "true"
                };
                d.set_input_default(i, "Bool", if on { "false" } else { "true" });
            }
            Pop::ScreenInput(i, k) => {
                let id = d.screen_input_choices()[k].0.clone();
                let mut picks: Vec<String> = d.pieces[i]
                    .json
                    .as_ref()
                    .and_then(|j| j.get("inputs"))
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let had = picks.contains(&id);
                picks.retain(|p| p != &id);
                if !had {
                    picks.push(id);
                }
                d.update_button(i, json!({ "inputs": picks }));
            }
            _ => {}
        }
    }

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key != "escape" {
            return;
        }
        if !self.stack.is_empty() {
            self.close_top(window, cx);
        } else if self.d.editing >= 0 {
            self.d.cancel_edit();
            window.focus(&self.focus, cx);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        if !self.stack.is_empty() {
            return;
        }
        let delta = scroll_pixels(ev, LINE_HEIGHT, cx.compositor_name());
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        let local = ev.position - self.origin.get();
        let (x, y) = (f64::from(local.x), f64::from(local.y));
        let panel = self.panel();
        let p = panel.preview;
        if x >= p.0 && y >= p.1 && x < p.0 + p.2 && y < p.1 + p.3 {
            cx.stop_propagation();
            let (sx, sy) = panel.scroll;
            let (cw, ch) = panel.content;
            self.look.scroll = Some((
                (sx - dx).clamp(0.0, (cw - p.2).max(0.0)),
                (sy - dy).clamp(0.0, (ch - p.3).max(0.0)),
            ));
            cx.notify();
        }
    }

    /// What one of the editor's own controls says.
    fn control_event(
        &mut self,
        slot: Slot,
        ev: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let d = &mut self.d;
        match (slot, ev) {
            (Slot::Editor(i), ControlEvent::Edited(t)) if d.editing == i as i64 => d.type_piece(t),
            (Slot::Editor(i), ControlEvent::Accepted | ControlEvent::EditingFinished)
                if d.editing == i as i64 =>
            {
                d.commit_piece();
                if matches!(ev, ControlEvent::Accepted) {
                    window.focus(&self.focus, cx);
                }
            }
            (Slot::Separator(k), ControlEvent::Edited(t)) => d.type_separator(k, t),
            (Slot::Separator(k), ControlEvent::EditingFinished) => {
                let text = d.separators.get(k).cloned().unwrap_or_default();
                d.commit_separator(k, &text);
                if self.look.focus == Some(k) {
                    self.look.focus = None;
                }
            }
            (Slot::Separator(_), ControlEvent::Accepted) => window.focus(&self.focus, cx),
            (Slot::Pop(Pop::Hex), ControlEvent::Accepted | ControlEvent::EditingFinished) => {
                let text = self.overlays[&slot]
                    .control
                    .read(cx)
                    .text()
                    .unwrap_or_default();
                d.enter_hex(&text);
                let color = d.color.clone();
                let c = self.overlays[&slot].control.clone();
                c.update(cx, |c, cx| c.set_text(&color, cx));
            }
            (Slot::Pop(Pop::Search), ControlEvent::Edited(t)) => {
                d.icon_search = t.clone();
                self.popup_look.scroll = 0.0;
            }
            (Slot::Pop(Pop::Identifier), ControlEvent::Edited(t)) => d.identifier = t.clone(),
            (Slot::Pop(Pop::Description), ControlEvent::Edited(t)) => d.description = t.clone(),
            (Slot::Pop(Pop::Number(i)), ControlEvent::Edited(t)) => {
                d.set_input_default(i, "Number", t)
            }
            (Slot::Pop(Pop::Title(i)), ControlEvent::Edited(t)) => {
                d.update_button(i, json!({ "title": t }))
            }
            (Slot::Pop(Pop::DefaultType(i)), ControlEvent::Selected(k)) => {
                let text = *k == 1;
                d.set_input_default(
                    i,
                    if text { "Text" } else { "Number" },
                    if text { "" } else { "0" },
                );
            }
            (Slot::Pop(Pop::Choice(i)), ControlEvent::Selected(k)) => {
                let value = d.pieces[i]
                    .json
                    .as_ref()
                    .and_then(|j| j.get("ui"))
                    .and_then(|u| u.get("choices"))
                    .and_then(|c| c.get(*k))
                    .map(blockstitch_view::definition::js_string);
                if let Some(v) = value {
                    d.set_input_default(i, "Text", &v);
                }
            }
            _ => return,
        }
        self.flush(cx);
    }

    fn focused(&mut self, slot: Slot, cx: &mut Context<Self>) {
        if let Slot::Separator(k) = slot {
            self.d.focus_separator();
            self.look.focus = Some(k);
            cx.notify();
        }
    }

    /// Keeps one control per slot that shows, built from `spec`, synced to
    /// the model unless it has the keyboard.
    fn sync(
        &mut self,
        slot: Slot,
        spec: Control,
        bare: Option<Bare>,
        size: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StitchControl> {
        if !self.overlays.contains_key(&slot) {
            let kit = self.kit.clone();
            let control = cx.new(|cx| StitchControl::new(spec.clone(), kit, window, cx));
            let mut subs = vec![cx.subscribe_in(
                &control,
                window,
                move |this: &mut Self, _, ev: &ControlEvent, window, cx| {
                    this.control_event(slot, ev, window, cx)
                },
            )];
            let handle = control.read(cx).focus_handle(cx);
            subs.push(cx.on_focus(&handle, window, move |this: &mut Self, _, cx| {
                this.focused(slot, cx)
            }));
            if let Slot::Editor(_) = slot {
                control.update(cx, |c, cx| {
                    c.edit(crate::controls::EditAction::SelectAll, cx)
                });
                window.focus(&handle, cx);
            }
            self.overlays.insert(
                slot,
                Overlay {
                    control,
                    _subs: subs,
                },
            );
        }
        let control = self.overlays[&slot].control.clone();
        control.update(cx, |c, cx| {
            let focused = c.focus_handle(cx).is_focused(window);
            c.size = Some(size);
            c.bare = bare;
            match (&mut c.control, &spec) {
                (Control::Field(old), Control::Field(new)) => {
                    old.placeholder_text = new.placeholder_text.clone();
                    old.mono = new.mono;
                    if !focused && c.text().as_deref() != Some(new.text.as_str()) {
                        c.set_text(&new.text, cx);
                    }
                }
                (Control::Combo(old), Control::Combo(new)) => {
                    old.model = new.model.clone();
                    old.current_index = new.current_index;
                }
                _ => {}
            }
        });
        control
    }
}

fn place(x: f64, y: f64, w: f64, h: f64) -> gpui::Div {
    div()
        .absolute()
        .left(px(x as f32))
        .top(px(y as f32))
        .w(px(w as f32))
        .h(px(h as f32))
}

impl Render for StitchDefinition {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel();
        let kit = self.kit.clone();
        let painter = kit.painter();
        let mut used = vec![];
        let mut fields = vec![];
        // The in-place piece editor.
        if let Some((i, (x, y, w, h))) = panel.editor {
            let piece = &self.d.pieces[i];
            let input = piece.kind == "Input" || piece.kind == "Button";
            let spec = Control::Field(Field {
                text: self.d.editor_text.clone().unwrap_or_default(),
                enabled: true,
                ..Default::default()
            });
            let bare = Bare {
                size: 13.0,
                weight: if input { DEMI_BOLD } else { NORMAL },
                color: painter.c(if input { "accent" } else { "text" }),
                centred: true,
                pad: 0.0,
            };
            let slot = Slot::Editor(i);
            let c = self.sync(slot, spec, Some(bare), (w, h), window, cx);
            used.push(slot);
            fields.push(place(x, y, w, h).child(c));
        }
        // The separator fields, clipped to the preview.
        let p = panel.preview;
        let mut seps = vec![];
        for (k, &(x, y, w, h)) in panel.separators.iter().enumerate() {
            let spec = Control::Field(Field {
                text: self.d.separators.get(k).cloned().unwrap_or_default(),
                enabled: true,
                ..Default::default()
            });
            let bare = Bare {
                size: 12.0,
                weight: NORMAL,
                color: painter.c("text"),
                centred: false,
                pad: 7.0,
            };
            let slot = Slot::Separator(k);
            let c = self.sync(slot, spec, Some(bare), (w, h), window, cx);
            used.push(slot);
            seps.push(place(x - p.0, y - p.1, w, h).child(c));
        }
        let hovered = self.look.hovered;
        let cursor = match hovered {
            Some(Part::Canvas | Part::Separator(_)) | None => CursorStyle::Arrow,
            Some(_) => CursorStyle::PointingHand,
        };
        let (w, h) = self.size;
        let mut root = div()
            .relative()
            .track_focus(&self.focus)
            .w(px(self.window.0 as f32))
            .h(px(self.window.1 as f32))
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.on_scroll(ev, cx)));
        if let Some(b) = self.backdrop {
            root = root.bg(b);
        }
        let origin = self.origin.clone();
        let mut root = root
            .child(
                gpui::canvas(
                    move |bounds, _, _| origin.set(bounds.origin),
                    |_, _, _, _| (),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(place(0.0, 0.0, w, h).child(surface(
                panel.items,
                cx.entity(),
                false,
                Some(cursor),
                Self::panel_pointer,
            )))
            .child(place(p.0, p.1, p.2, p.3).overflow_hidden().children(seps))
            .children(fields);
        // The popups, each over a dim of its own; only the top one is live.
        for layer in 0..self.stack.len() {
            let top = layer + 1 == self.stack.len();
            let pp = self.popup_panel(layer);
            let mut l = place(0.0, 0.0, self.window.0, self.window.1).child(surface(
                pp.items.clone(),
                cx.entity(),
                true,
                None,
                move |this: &mut Self, p, window, cx| {
                    if top {
                        this.popup_pointer(p, window, cx)
                    }
                },
            ));
            if top {
                // The modal surface blocks the editor's hitbox underneath it.
                if let Some((x, y, w, h)) = pp.scroll_view {
                    let max = pp.max_scroll();
                    l = l.child(place(x, y, w, h).on_scroll(cx.listener(
                        move |this, ev: &ScrollEvent, _, cx| {
                            cx.stop_propagation();
                            let dy = f64::from(
                                scroll_pixels_with_base(
                                    ev,
                                    LINE_HEIGHT,
                                    cx.compositor_name(),
                                    LIST_TOUCHPAD_BASE,
                                )
                                .y,
                            );
                            let look = &mut this.popup_look;
                            let scroll = (look.scroll - dy).clamp(0., max);
                            if scroll != look.scroll {
                                look.scroll = scroll;
                                look.hovered = None;
                                cx.notify();
                            }
                        },
                    )));
                }
                let view = pp
                    .scroll_view
                    .filter(|_| self.stack[layer] == Popup::Inputs);
                let mut inner = vec![];
                for (r, part, spec) in &pp.controls {
                    let slot = Slot::Pop(*part);
                    let c = self.sync(slot, spec.clone(), None, (r.2, r.3), window, cx);
                    used.push(slot);
                    let (ox, oy) = view.map_or((0.0, 0.0), |v| (v.0, v.1));
                    inner.push(place(r.0 - ox, r.1 - oy, r.2, r.3).child(c));
                }
                l = match view {
                    Some(v) => l.child(place(v.0, v.1, v.2, v.3).overflow_hidden().children(inner)),
                    None => l.children(inner),
                };
            }
            root = root.child(l);
        }
        self.overlays.retain(|s, _| used.contains(s));
        root
    }
}
