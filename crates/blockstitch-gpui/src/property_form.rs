//! The property form as a GPUI view: `PropertyForm` painted from the shared
//! view crate with live controls laid over it. It only asks, as the QML
//! does: an edit is re-emitted as the whole next record, and the host sets
//! `form.value` if it takes it.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_view::controls::{Control, Field};
use blockstitch_view::property_form::{
    FormLook, FormPaint, Input, PropertyForm, Target, What, Widget,
};
use gpui::{
    Context, CursorStyle, Entity, EventEmitter, Focusable, Render, Subscription, Window, div,
    prelude::*, px,
};
use serde_json::Value;

use crate::controls::{ControlEvent, Kit, StitchControl};
use crate::popups::{Pointer, surface};

#[derive(Debug, Clone)]
pub enum PropertyEvent {
    /// The whole next record.
    Changed(Value),
}

struct Overlay {
    control: Entity<StitchControl>,
    /// Its field's text follows the value even while focused, once: set
    /// after it commits, as the QML assigns `text`.
    reset: bool,
    /// The text the value gave it last, as a binding holds it: a field only
    /// follows the value when that changes.
    bound: Option<String>,
    _subs: Vec<Subscription>,
}

pub struct StitchPropertyForm {
    kit: Rc<Kit>,
    pub form: PropertyForm,
    pub width: f64,
    overlays: HashMap<String, Overlay>,
    targets: HashMap<String, Target>,
    hovered_heading: bool,
}

impl EventEmitter<PropertyEvent> for StitchPropertyForm {}

impl StitchPropertyForm {
    pub fn new(kit: Rc<Kit>, form: PropertyForm, width: f64) -> Self {
        StitchPropertyForm {
            kit,
            form,
            width,
            overlays: HashMap::new(),
            targets: HashMap::new(),
            hovered_heading: false,
        }
    }

    /// What the form paints now, with every control left to its overlay.
    pub fn paint(&mut self) -> FormPaint {
        let kit = self.kit.clone();
        let p = kit.painter();
        let look = FormLook {
            all_bare: true,
            ..FormLook::default()
        };
        self.form.paint(&p, (0.0, 0.0), self.width, &look)
    }

    pub fn kit(&self) -> &Kit {
        &self.kit
    }

    /// The live control for `key`, as `Target::key` names it.
    pub fn control(&self, key: &str) -> Option<Entity<StitchControl>> {
        self.overlays.get(key).map(|o| o.control.clone())
    }

    fn send(&mut self, target: &Target, input: Input, cx: &mut Context<Self>) -> bool {
        let next = self.form.input(target, input);
        cx.notify();
        match next {
            Some(v) => {
                cx.emit(PropertyEvent::Changed(v));
                true
            }
            None => false,
        }
    }

    fn pointer(&mut self, p: &Pointer, paint: &FormPaint, cx: &mut Context<Self>) {
        let over = |at: (f64, f64)| {
            paint
                .headings
                .iter()
                .find(|((x, y, w, h), _)| at.0 >= *x && at.0 < x + w && at.1 >= *y && at.1 < y + h)
        };
        match *p {
            Pointer::Move { at, .. } => {
                let on = over(at).is_some();
                if on != self.hovered_heading {
                    self.hovered_heading = on;
                    cx.notify();
                }
            }
            Pointer::Down {
                at,
                inside: true,
                button: gpui::MouseButton::Left,
                ..
            } => {
                if let Some((_, t)) = over(at) {
                    let t = t.clone();
                    self.send(&t, Input::Click, cx);
                }
            }
            _ => {}
        }
    }

    fn control_event(&mut self, key: &str, ev: &ControlEvent, cx: &mut Context<Self>) {
        let Some(t) = self.targets.get(key).cloned() else {
            return;
        };
        let input = match ev {
            ControlEvent::Toggled(on) => Input::Toggle(*on),
            ControlEvent::Moved(v) => Input::Slide(*v),
            ControlEvent::Selected(i) => Input::Pick(*i),
            ControlEvent::Clicked => Input::Click,
            // Enter in a TextArea is a newline; it only finishes on focus out.
            ControlEvent::Accepted if t.what == What::Multiline => return,
            ControlEvent::Accepted | ControlEvent::EditingFinished => {
                let Some(text) = self
                    .overlays
                    .get(key)
                    .and_then(|o| o.control.read(cx).text())
                else {
                    return;
                };
                if let Some(o) = self.overlays.get_mut(key) {
                    o.reset = true;
                }
                Input::Text(text)
            }
            _ => return,
        };
        self.send(&t, input, cx);
    }

    fn spec(widget: &Widget) -> Control {
        match widget {
            Widget::Control(c) => c.clone(),
            Widget::Area(text) => Control::Field(Field {
                text: text.clone(),
                enabled: true,
                multiline: true,
                font_size: Some(12.0),
                ..Default::default()
            }),
        }
    }

    fn sync(
        &mut self,
        target: &Target,
        widget: &Widget,
        size: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StitchControl> {
        let key = target.key();
        let mut spec = Self::spec(widget);
        if let Control::Field(f) = &mut spec
            && matches!(
                target.what,
                What::Number | What::Vec3(_) | What::Json | What::Text | What::Multiline
            )
        {
            f.text = PropertyForm::shown_text(target);
        }
        self.targets.insert(key.clone(), target.clone());
        if !self.overlays.contains_key(&key) {
            let kit = self.kit.clone();
            let control = cx.new(|cx| StitchControl::new(spec.clone(), kit, window, cx));
            let k = key.clone();
            let subs = vec![cx.subscribe_in(
                &control,
                window,
                move |this: &mut Self, _, ev: &ControlEvent, _, cx| this.control_event(&k, ev, cx),
            )];
            self.overlays.insert(
                key.clone(),
                Overlay {
                    control,
                    reset: false,
                    bound: None,
                    _subs: subs,
                },
            );
        }
        let o = self.overlays.get_mut(&key).expect("just made");
        let reset = std::mem::take(&mut o.reset);
        let new_text = match &spec {
            Control::Field(f) => Some(f.text.clone()),
            _ => None,
        };
        let moved = o.bound != new_text;
        o.bound = new_text;
        let control = o.control.clone();
        control.update(cx, |c, cx| {
            let focused = c.focus_handle(cx).is_focused(window);
            c.size = Some(size);
            match (&mut c.control, &spec) {
                (Control::Field(_), Control::Field(new)) => {
                    if ((moved && !focused) || reset)
                        && c.text().as_deref() != Some(new.text.as_str())
                    {
                        c.set_text(&new.text, cx);
                    }
                }
                (old, new) => {
                    // Switches, sliders, combos and buttons show the value.
                    let state = match old {
                        Control::Switch(s) => s.state.clone(),
                        Control::Slider(s) => s.state.clone(),
                        Control::Combo(s) => s.state.clone(),
                        Control::Button(s) => s.state.clone(),
                        _ => Default::default(),
                    };
                    *old = new.clone();
                    match old {
                        Control::Switch(s) => s.state = state,
                        Control::Slider(s) => s.state = state,
                        Control::Combo(s) => s.state = state,
                        Control::Button(s) => s.state = state,
                        _ => {}
                    }
                }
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

impl Render for StitchPropertyForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = self.paint();
        let mut kids = vec![];
        let mut used = vec![];
        for ((x, y, w, h), t, widget) in &paint.controls {
            let c = self.sync(t, widget, (*w, *h), window, cx);
            used.push(t.key());
            kids.push(place(*x, *y, *w, *h).child(c));
        }
        self.overlays.retain(|k, _| used.contains(k));
        self.targets.retain(|k, _| used.contains(k));
        let cursor = if self.hovered_heading {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        };
        let height = paint.height;
        let items = paint.items.clone();
        div()
            .relative()
            .w(px(self.width as f32))
            .h(px(height as f32))
            .child(place(0.0, 0.0, self.width, height).child(surface(
                items,
                cx.entity(),
                false,
                Some(cursor),
                move |this: &mut Self, p, _, cx| this.pointer(p, &paint, cx),
            )))
            .children(kids)
    }
}
