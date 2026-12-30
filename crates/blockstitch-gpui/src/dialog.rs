//! blockstitch's dialogs as a GPUI view: `Dialog` painted from the shared
//! view crate (dim, box, buttons, checkboxes, combo boxes) with live text
//! fields and areas laid over it. What the model emits is re-emitted.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_view::controls::{Control, Field};
use blockstitch_view::dialogs::{
    AreaStyle, Dialog, DialogLook, DialogPanel, Kind, Part, ReporterControl, Signal,
};
use blockstitch_view::layout::Context as Layout;
use blockstitch_view::measure::NORMAL;
use blockstitch_view::rows::Registry;
use blockstitch_view::tokens::BLOCK_TEXT;
use gpui::{
    AccessibleAction, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, Render, Role, ScrollEvent, Subscription, Window, div, prelude::*, px,
};
use serde_json::Value;

use crate::access::AccessNode;
use crate::controls::{Bare, ControlEvent, EditAction, Kit, StitchControl};
use crate::popups::{Pointer, surface};
use crate::scroll::{LINE_HEIGHT, LIST_TOUCHPAD_BASE, scroll_pixels_with_base};

#[derive(Debug, Clone)]
pub enum DialogEvent {
    Signal(Signal),
}

struct Overlay {
    control: Entity<StitchControl>,
    _subs: Vec<Subscription>,
}

pub(crate) struct ReporterContext {
    pub registry: Rc<Registry>,
    pub definitions: Vec<Value>,
    pub variables: Vec<String>,
    pub lists: Vec<String>,
    pub dicts: Vec<String>,
}

pub struct StitchDialog {
    kit: Rc<Kit>,
    pub dialog: Dialog,
    /// The window it is centred in.
    pub size: (f64, f64),
    overlays: HashMap<Part, Overlay>,
    reporters: HashMap<(usize, Vec<usize>), Overlay>,
    pub(crate) reporter_context: Option<ReporterContext>,
    focus: FocusHandle,
    /// The painted part with the keyboard: a button or checkbox.
    focus_part: Option<Part>,
    hovered: Option<Part>,
    down: Option<Part>,
    /// How far the form is scrolled.
    scroll: f64,
    opened: bool,
}

impl EventEmitter<DialogEvent> for StitchDialog {}

impl Focusable for StitchDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The text a field or area opens with.
fn opening_text(d: &Dialog, part: Part) -> String {
    let shown = |v: Option<&Value>| match v.and_then(|v| v.get("value")) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => {
            blockstitch_view::property_form::js_number_string(n.as_f64().unwrap_or(0.0))
        }
        _ => String::new(),
    };
    match (&d.kind, part) {
        (Kind::Name { text, .. }, _) => text.clone(),
        (Kind::Text { draft, .. }, _) => draft.clone(),
        (Kind::Screen { fields, .. }, Part::Field(i)) => fields.get(i).cloned().unwrap_or_default(),
        (Kind::Settings { fields, values, .. }, Part::Field(i)) => {
            shown(fields.get(i).and_then(|f| values.get(&f.id)))
        }
        (Kind::Settings { fields, .. }, Part::Area(i)) => {
            shown(fields.get(i).and_then(|f| d.current(&f.id)))
        }
        _ => String::new(),
    }
}

impl StitchDialog {
    pub fn new(kit: Rc<Kit>, dialog: Dialog, size: (f64, f64), cx: &mut Context<Self>) -> Self {
        StitchDialog {
            kit,
            dialog,
            size,
            overlays: HashMap::new(),
            reporters: HashMap::new(),
            reporter_context: None,
            focus: cx.focus_handle(),
            focus_part: None,
            hovered: None,
            down: None,
            scroll: 0.0,
            opened: false,
        }
    }

    pub fn kit(&self) -> &Kit {
        &self.kit
    }

    /// What it paints now, with the text fields and areas left to overlays.
    pub fn paint(&self, window: &Window, cx: &gpui::App) -> DialogPanel {
        let p = self.kit.painter();
        let focused = self.focus.is_focused(window);
        let look = DialogLook {
            hovered: self.hovered,
            down: self.down,
            focus: if focused { self.focus_part } else { None }.or_else(|| {
                self.overlays
                    .iter()
                    .find(|(_, o)| o.control.focus_handle(cx).is_focused(window))
                    .map(|(p, _)| *p)
            }),
            scroll: self.scroll,
            bare: true,
        };
        let layout = self.reporter_context.as_ref().map(|context| Layout {
            registry: &context.registry,
            measure: p.measure,
            variables: &context.variables,
            lists: &context.lists,
            dicts: &context.dicts,
            definitions: &context.definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        });
        self.dialog
            .paint_with_reporters(&p, self.size.0, self.size.1, &look, layout.as_ref())
    }

    /// The live text field or area for `part`.
    pub fn control(&self, part: Part) -> Option<Entity<StitchControl>> {
        self.overlays.get(&part).map(|o| o.control.clone())
    }

    fn send(&mut self, signals: Vec<Signal>, cx: &mut Context<Self>) {
        for s in signals {
            cx.emit(DialogEvent::Signal(s));
        }
        cx.notify();
    }

    fn pointer(
        &mut self,
        p: &Pointer,
        panel: &DialogPanel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Fields and areas take their own presses.
        let painted = |part: Part| {
            !matches!(
                part,
                Part::Field(_) | Part::Area(_) | Part::Combo(_) | Part::Scroll
            )
        };
        match *p {
            Pointer::Move { at, .. } => {
                let hit = Some(panel.hit(at.0, at.1)).filter(|p| painted(*p));
                if hit != self.hovered {
                    self.hovered = hit;
                    cx.notify();
                }
            }
            Pointer::Down {
                at,
                button: MouseButton::Left,
                ..
            } => {
                let hit = panel.hit(at.0, at.1);
                if !painted(hit) {
                    return;
                }
                if hit == Part::Outside {
                    // A modal popup closes (or not) on the press itself.
                    let s = self.dialog.click(Part::Outside);
                    self.send(s, cx);
                    return;
                }
                if hit == Part::Button(1) && matches!(&self.dialog.kind, Kind::Settings { .. }) {
                    if let Some(((field, path), overlay)) =
                        self.reporters.iter().find(|(_, overlay)| {
                            overlay.control.focus_handle(cx).is_focused(window)
                                && matches!(overlay.control.read(cx).control, Control::Field(_))
                        })
                    {
                        let text = overlay
                            .control
                            .update(cx, |control, _| control.finish_inline());
                        self.dialog.edit_reporter_leaf(*field, path, &text);
                    }
                }
                if self.dialog.takes_focus(hit) {
                    self.focus_part = Some(hit);
                    window.focus(&self.focus, cx);
                }
                self.down = Some(hit);
                cx.notify();
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } => {
                let Some(down) = self.down.take() else {
                    return;
                };
                cx.notify();
                if panel.hit(at.0, at.1) == down {
                    let s = self.dialog.click(down);
                    self.send(s, cx);
                }
            }
            _ => {}
        }
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let dy = f64::from(
            scroll_pixels_with_base(ev, LINE_HEIGHT, cx.compositor_name(), LIST_TOUCHPAD_BASE).y,
        );
        if dy == 0. {
            return;
        }
        let panel = self.paint(window, cx);
        let (x, y) = (f64::from(ev.position.x), f64::from(ev.position.y));
        if panel
            .scroll_view
            .is_some_and(|v| x >= v.0 && y >= v.1 && x < v.0 + v.2 && y < v.1 + v.3)
        {
            cx.stop_propagation();
            self.scroll = (self.scroll - dy).clamp(0.0, panel.max_scroll());
            cx.notify();
        }
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "escape" && self.dialog.visible {
            let s = self.dialog.escape();
            self.send(s, cx);
            cx.stop_propagation();
        }
    }

    fn control_event(&mut self, part: Part, ev: &ControlEvent, cx: &mut Context<Self>) {
        match ev {
            ControlEvent::Selected(index) => {
                self.dialog.selected(part, *index);
                cx.notify();
            }
            ControlEvent::Edited(text) => {
                self.dialog.edited(part, text);
                cx.notify();
            }
            ControlEvent::Accepted => {
                let s = self.dialog.enter(part);
                self.send(s, cx);
            }
            _ => {}
        }
    }

    fn spec(
        &self,
        part: Part,
        control: Option<&Control>,
        area: Option<&AreaStyle>,
    ) -> (Control, Option<Bare>) {
        let text = opening_text(&self.dialog, part);
        if let Some(a) = area {
            let text_dialog = matches!(self.dialog.kind, Kind::Text { .. });
            let field = Field {
                text,
                enabled: true,
                multiline: true,
                font_size: Some(a.size),
                padding: Some(a.padding),
                no_wrap: !a.wrap,
                mono: a.mono,
                read_only: a.read_only,
                ctrl_enter_accepts: text_dialog,
                ..Default::default()
            };
            let bare = Bare {
                size: a.size,
                weight: NORMAL,
                color: self.kit.painter().c("text"),
                centred: false,
                pad: a.padding + 4.0,
            };
            return (Control::Field(field), Some(bare));
        }
        let mut c = control.cloned().expect("a field");
        if let Control::Field(f) = &mut c {
            f.text = text;
        }
        (c, None)
    }

    fn sync(
        &mut self,
        part: Part,
        size: (f64, f64),
        control: Option<&Control>,
        area: Option<&AreaStyle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StitchControl> {
        if !self.overlays.contains_key(&part) {
            let (spec, bare) = self.spec(part, control, area);
            let kit = self.kit.clone();
            let c = cx.new(|cx| {
                let mut c = StitchControl::new(spec, kit, window, cx);
                c.bare = bare;
                c
            });
            let subs = vec![cx.subscribe_in(
                &c,
                window,
                move |this: &mut Self, _, ev: &ControlEvent, _, cx| {
                    this.control_event(part, ev, cx)
                },
            )];
            self.overlays.insert(
                part,
                Overlay {
                    control: c,
                    _subs: subs,
                },
            );
        }
        let c = self.overlays[&part].control.clone();
        c.update(cx, |c, _| c.size = Some(size));
        c
    }

    fn sync_reporter(
        &mut self,
        input: &ReporterControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StitchControl> {
        let key = (input.field, input.path.clone());
        let reporter = self.reporters.entry(key.clone()).or_insert_with(|| {
            let kit = self.kit.clone();
            let spec = input.control.clone();
            let bare = matches!(spec, Control::Field(_)).then(|| Bare {
                size: BLOCK_TEXT,
                weight: NORMAL,
                color: kit.painter().c("text"),
                centred: false,
                pad: 7.0,
            });
            let control = cx.new(|cx| {
                let mut control = StitchControl::new(spec, kit, window, cx);
                control.bare = bare;
                control
            });
            let choices = input.choices.clone();
            let sub = cx.subscribe(&control, move |this, control, event: &ControlEvent, cx| {
                let text = match event {
                    ControlEvent::EditingFinished | ControlEvent::Accepted => {
                        control.read(cx).text()
                    }
                    ControlEvent::Selected(index) => choices.get(*index).map(|c| c.value.clone()),
                    _ => None,
                };
                if let Some(text) = text {
                    this.dialog.edit_reporter_leaf(key.0, &key.1, &text);
                    cx.notify();
                }
            });
            Overlay {
                control,
                _subs: vec![sub],
            }
        });
        let (_, _, w, h) = input.bounds;
        reporter
            .control
            .update(cx, |control, _| control.size = Some((w, h)));
        reporter.control.clone()
    }

    /// Gives the opening field the keyboard, as the QML's `onOpened` does.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opened = true;
        window.focus(&self.focus, cx);
        let Some(part) = self.dialog.opening_focus() else {
            return;
        };
        let Some(c) = self.control(part) else { return };
        let rename = matches!(&self.dialog.kind, Kind::Name { rename, .. } if !rename.is_empty());
        let read_only = matches!(
            self.dialog.kind,
            Kind::Text {
                read_only: true,
                ..
            }
        );
        c.update(cx, |c, cx| {
            window.focus(&c.focus_handle(cx), cx);
            if rename {
                c.edit(EditAction::SelectAll, cx);
            } else if read_only {
                c.home(cx);
            }
        });
    }
}

fn focused_part(d: &StitchDialog, window: &Window) -> Option<Part> {
    d.focus_part.filter(|_| d.focus.is_focused(window))
}

impl StitchDialog {
    /// Nodes for the painted buttons, checkboxes and close button, named by
    /// the text painted in each.
    fn part_spots(
        &self,
        panel: &DialogPanel,
        focused: Option<Part>,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        let mut seen = vec![];
        let mut out = vec![];
        for (rect, part, _) in &panel.hits {
            let (role, key) = match part {
                Part::Close => (Role::Button, 0),
                Part::Button(i) => (Role::Button, 1 + i),
                Part::Check(i) => (Role::CheckBox, 1000 + i),
                _ => continue,
            };
            if seen.contains(part) {
                continue;
            }
            seen.push(*part);
            let (words, faded, ticked) = crate::access::painted_in(&panel.items, *rect);
            let name = if *part == Part::Close {
                "Close".to_owned()
            } else {
                words
            };
            let mut node = AccessNode::new(role, name);
            node.disabled = faded;
            if role == Role::CheckBox {
                node.toggled = Some(ticked);
            }
            let part = *part;
            let this = cx.entity().downgrade();
            let mut el = node
                .apply(crate::access::spot(("dialog-part", key), *rect))
                .when(focused == Some(part), |e| e.aria_active_descendant());
            if !faded {
                el = el.on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                    let _ = this.update(cx, |d, cx| {
                        let s = d.dialog.click(part);
                        d.send(s, cx);
                    });
                });
            }
            out.push(el);
        }
        out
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

impl Render for StitchDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ww, wh) = self.size;
        if !self.dialog.visible {
            self.overlays.clear();
            self.reporters.clear();
            return div().w(px(ww as f32)).h(px(wh as f32)).into_any_element();
        }
        let panel = self.paint(window, cx);
        // Overlays in the scrolling form are clipped to it.
        let clipped = |part: Part| panel.hits.iter().any(|h| h.1 == part && h.2.is_some());
        let view = panel.scroll_view.unwrap_or_default();
        let (mut kids, mut inner) = (vec![], vec![]);
        let mut used = vec![];
        for ((x, y, w, h), part, c) in &panel.controls {
            if !matches!(c, Control::Field(_) | Control::Combo(_)) {
                continue;
            }
            let e = self.sync(*part, (*w, *h), Some(c), None, window, cx);
            used.push(*part);
            if clipped(*part) {
                inner.push(place(x - view.0, y - view.1, *w, *h).child(e));
            } else {
                kids.push(place(*x, *y, *w, *h).child(e));
            }
        }
        for ((x, y, w, h), part, style) in &panel.areas {
            let e = self.sync(*part, (*w, *h), None, Some(style), window, cx);
            used.push(*part);
            if clipped(*part) {
                inner.push(place(x - view.0, y - view.1, *w, *h).child(e));
            } else {
                kids.push(place(*x, *y, *w, *h).child(e));
            }
        }
        for input in &panel.reporter_controls {
            let (x, y, w, h) = input.bounds;
            let control = self.sync_reporter(input, window, cx);
            inner.push(place(x - view.0, y - view.1, w, h).child(control));
        }
        self.reporters.retain(|(field, path), _| {
            panel
                .reporter_controls
                .iter()
                .any(|input| input.field == *field && input.path == *path)
        });
        if !inner.is_empty() {
            kids.push(
                place(view.0, view.1, view.2, view.3)
                    .overflow_hidden()
                    .children(inner),
            );
        }
        self.overlays.retain(|k, _| used.contains(k));
        if !self.opened {
            let entity = cx.entity();
            window.defer(cx, move |window, cx| {
                entity.update(cx, |this, cx| this.open(window, cx));
            });
        }
        let spots = self.part_spots(&panel, focused_part(self, window), cx);
        let mut node = AccessNode::new(Role::Dialog, self.dialog.title());
        node.modal = true;
        let items = panel.items.clone();
        node.apply(div().id("block-dialog"))
            .children(spots)
            .relative()
            .w(px(ww as f32))
            .h(px(wh as f32))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(
                cx.listener(|this, ev: &ScrollEvent, window, cx| this.on_scroll(ev, window, cx)),
            )
            .child(place(0.0, 0.0, ww, wh).child(surface(
                items,
                cx.entity(),
                true,
                None,
                move |this: &mut Self, p, window, cx| this.pointer(p, &panel, window, cx),
            )))
            .children(kids)
            .into_any_element()
    }
}
