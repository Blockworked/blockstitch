//! What the kit tells assistive technology: each control's AccessKit role,
//! name, value and state, the GPUI side of Qt's `Accessible.*`.

use blockstitch_view::controls::Control;
use gpui::{Div, Role, SharedString, Stateful, Toggled, div, prelude::*, px};

/// One node: its role, name, value and state.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessNode {
    pub role: Role,
    pub name: String,
    pub description: Option<String>,
    pub value: Option<String>,
    pub placeholder: Option<String>,
    pub toggled: Option<bool>,
    /// A slider's value, minimum, maximum and step.
    pub range: Option<(f64, f64, f64, f64)>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    /// Heading level, or a block's depth in its strand.
    pub level: Option<usize>,
    /// 1-based position and the size of its set.
    pub position: Option<(usize, usize)>,
    pub disabled: bool,
    pub read_only: bool,
    /// A host's stable id for automation (`accessibility_id`).
    pub id: Option<String>,
}

impl AccessNode {
    pub fn new(role: Role, name: impl Into<String>) -> Self {
        AccessNode {
            role,
            name: name.into(),
            description: None,
            value: None,
            placeholder: None,
            toggled: None,
            range: None,
            expanded: None,
            selected: None,
            level: None,
            position: None,
            disabled: false,
            read_only: false,
            id: None,
        }
    }

    /// Writes it onto `el`, which must already have an id.
    pub fn apply(&self, mut el: Stateful<Div>) -> Stateful<Div> {
        el = el.role(self.role);
        if !self.name.is_empty() {
            el = el.aria_label(SharedString::from(self.name.clone()));
        }
        if let Some(d) = self.description.as_ref().filter(|d| !d.is_empty()) {
            el = el.aria_description(SharedString::from(d.clone()));
        }
        if let Some(v) = &self.value {
            el = el.aria_value(SharedString::from(v.clone()));
        }
        if let Some(p) = self.placeholder.as_ref().filter(|p| !p.is_empty()) {
            el = el.aria_placeholder(SharedString::from(p.clone()));
        }
        if let Some(on) = self.toggled {
            el = el.aria_toggled(if on { Toggled::True } else { Toggled::False });
        }
        if let Some((value, from, to, step)) = self.range {
            el = el
                .aria_numeric_value(value)
                .aria_min_numeric_value(from)
                .aria_max_numeric_value(to);
            if step > 0.0 {
                el = el.aria_numeric_value_step(step);
            }
        }
        if let Some(e) = self.expanded {
            el = el.aria_expanded(e);
        }
        if let Some(s) = self.selected {
            el = el.aria_selected(s);
        }
        if let Some(l) = self.level {
            el = el.aria_level(l);
        }
        if let Some((at, of)) = self.position {
            el = el.aria_position_in_set(at).aria_size_of_set(of);
        }
        if let Some(id) = &self.id {
            el = el.accessibility_id(SharedString::from(id.clone()));
        }
        // GPUI has no setter for these states, but the node itself does.
        let (disabled, read_only) = (self.disabled, self.read_only);
        if disabled || read_only {
            el = el.a11y_synthetic_children(move |b| {
                let node = b.parent_node();
                if disabled {
                    node.set_disabled();
                }
                if read_only {
                    node.set_read_only();
                }
            });
        }
        el
    }
}

/// A control's node: `name` is the host's (`Accessible.name`), else the
/// control's own text, else its tooltip, as StitchButton does.
pub fn control_node(
    control: &Control,
    name: Option<&str>,
    tooltip: Option<&str>,
    open: Option<&str>,
) -> AccessNode {
    let given = name.filter(|n| !n.is_empty());
    let pick = |own: &str| {
        given
            .map(str::to_owned)
            .or_else(|| (!own.is_empty()).then(|| own.to_owned()))
            .or_else(|| tooltip.filter(|t| !t.is_empty()).map(str::to_owned))
            .unwrap_or_default()
    };
    let mut n = AccessNode::new(Role::Button, "");
    match control {
        Control::Button(b) => {
            n.name = pick(&b.text);
            n.disabled = !b.enabled;
            // A tooltip that isn't the name says more about the button.
            n.description = tooltip
                .filter(|t| !t.is_empty() && *t != n.name)
                .map(str::to_owned);
        }
        Control::Check(c) => {
            n.role = Role::CheckBox;
            n.name = pick(&c.text);
            n.toggled = Some(c.checked);
            n.disabled = !c.enabled;
        }
        Control::Switch(s) => {
            n.role = Role::Switch;
            n.name = pick(&s.name);
            n.toggled = Some(s.checked);
            n.disabled = !s.enabled;
        }
        Control::Slider(s) => {
            n.role = Role::Slider;
            n.name = pick("");
            n.range = Some((s.value, s.from, s.to, s.step_size));
            n.disabled = !s.enabled;
        }
        Control::Combo(c) => {
            n.role = Role::ComboBox;
            n.name = pick("");
            // While open, the lit row is what the arrows announce.
            n.value = Some(open.unwrap_or(c.display_text()).to_owned());
            n.placeholder = Some(c.placeholder_text.clone());
            n.expanded = Some(open.is_some() || c.open);
            n.disabled = !c.enabled;
        }
        Control::Field(f) => {
            n.role = if f.password {
                Role::PasswordInput
            } else if f.multiline {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            };
            n.name = given
                .map(str::to_owned)
                .unwrap_or_else(|| f.placeholder_text.clone());
            n.placeholder = Some(f.placeholder_text.clone());
            // A secret never goes on the accessibility bus.
            n.value = (!f.password).then(|| f.text.clone());
            n.disabled = !f.enabled;
            n.read_only = f.read_only;
        }
    }
    n
}

/// A node over part of a painted surface (a menu row, a block), placed at
/// `(x, y, w, h)` in its parent's box. It takes no pointer events.
pub fn spot(key: impl Into<SharedString>, (x, y, w, h): (f64, f64, f64, f64)) -> Stateful<Div> {
    div()
        .id(key.into())
        .absolute()
        .left(px(x as f32))
        .top(px(y as f32))
        .w(px(w.max(0.0) as f32))
        .h(px(h.max(0.0) as f32))
}
