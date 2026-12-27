//! Search long block input menus without changing the host's choice indices.
use super::{ControlEvent, Kit, MenuItem, StitchControl, StitchMenu};
use crate::dropdown;
use blockstitch_view::controls::{Control, Field};
use gpui::{prelude::*, *};
use std::rc::Rc;

pub(crate) struct Trigger {
    pub keycap: bool,
    pub selected: Option<usize>,
    pub size: Size<Pixels>,
}

impl Trigger {
    pub fn from_control(control: &blockstitch_view::value_drag::RowControlAt, scale: f64) -> Self {
        Self {
            selected: control.selected,
            keycap: control.keycap,
            size: size(
                px((control.width * scale) as f32),
                px(((control.bottom - control.y) * scale) as f32),
            ),
        }
    }
}

pub(super) struct Options {
    trigger: Trigger,
    recording: Recording,
    search: Option<Entity<StitchControl>>,
    matches: Vec<usize>,
    scroll: UniformListScrollHandle,
    _events: Option<Subscription>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Recording {
    Off,
    Waiting,
    Unsupported,
}

impl Recording {
    fn label(self) -> &'static str {
        match self {
            Self::Off => "Record a key",
            Self::Waiting => "Press a key (Esc to cancel)",
            Self::Unsupported => "Unavailable. Press another key.",
        }
    }
}

fn matches(items: &[MenuItem], query: &str, keys: bool) -> Vec<usize> {
    let query = if keys {
        key_search(query)
    } else {
        query.trim().to_lowercase()
    };
    let mut result: Vec<_> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let name = item.text.to_lowercase();
            let label = (keys && query.len() > 1).then(|| key_label(&name).to_ascii_lowercase());
            let shown = label.as_deref().unwrap_or(&name);
            (item.selectable() && query.split_whitespace().all(|word| shown.contains(word)))
                .then_some((
                    (name != query && shown != query, !shown.starts_with(&query)),
                    index,
                ))
        })
        .collect();
    result.sort_by_key(|entry| entry.0);
    result.into_iter().map(|(_, i)| i).collect()
}

fn swatch(label: &str) -> Option<u32> {
    let value = label.split_whitespace().last()?.strip_prefix('#')?;
    if value.len() != 6 {
        return None;
    }
    u32::from_str_radix(value, 16).ok()
}

// Only key menus accept these aliases. A project can have assets called
// "Return" or "Control", and those menus must keep their own labels.
fn key_search(query: &str) -> String {
    let query = query.trim().to_ascii_lowercase();
    match query.as_str() {
        "ctrl" => "control",
        "return" => "enter",
        "esc" => "escape",
        "spacebar" | "space bar" => "space",
        "option" => "alt",
        "arrows" | "arrow keys" => "arrow",
        "↑" => "up arrow",
        "↓" => "down arrow",
        "←" => "left arrow",
        "→" => "right arrow",
        _ => return query,
    }
    .to_string()
}

fn key_name(key: &str) -> &str {
    match key {
        "left" => "left arrow",
        "right" => "right arrow",
        "up" => "up arrow",
        "down" => "down arrow",
        "return" => "enter",
        "ctrl" => "control",
        "option" => "alt",
        " " => "space",
        other => other,
    }
}

impl StitchMenu {
    pub(crate) fn for_choices(
        kit: Rc<Kit>,
        items: Vec<MenuItem>,
        at: Point<Pixels>,
        guided: bool,
        trigger: Trigger,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut menu = Self::new(kit.clone(), items, at, window, cx);
        let keycap = trigger.keycap;
        if (!guided && !keycap)
            || menu
                .items
                .iter()
                .any(|i| i.separator || !i.enabled || !i.icon_name.is_empty())
        {
            return menu;
        }
        let long = keycap
            || menu.items.len() >= 10
            || (menu.items.len() as f32 * dropdown::ROW + dropdown::FRAME)
                > f32::from(window.viewport_size().height) - 8.;
        let label_width = menu
            .items
            .iter()
            .map(|i| {
                let extra = if swatch(&i.text).is_some() { 24. } else { 0. };
                kit.painter().measure.advance(&i.text, 13., 400) + extra
            })
            .fold(0., f64::max);
        menu.width = (label_width + 58.)
            .max(f64::from(trigger.size.width))
            .clamp(if long { 264. } else { 136. }, 420.)
            .min(f64::from(window.viewport_size().width) - 8.)
            .max(1.);
        let search = long.then(|| {
            let prompt = if keycap {
                "Search keys"
            } else {
                "Search choices"
            };
            let field = Control::Field(Field {
                placeholder_text: prompt.into(),
                left_padding: Some(32.),
                enabled: true,
                ..Default::default()
            });
            let search = cx.new(|cx| StitchControl::new(field, kit, window, cx));
            search.update(cx, |view, cx| {
                view.size = Some(((menu.width - f64::from(dropdown::FRAME)).max(1.), 34.));
                view.set_accessible_name(Some(prompt.into()), cx)
            });
            window.focus(&search.focus_handle(cx), cx);
            search
        });
        let events = search.as_ref().map(|search| {
            cx.subscribe(search, |this: &mut Self, _, ev, cx| {
                if let ControlEvent::Edited(query) = ev
                    && let Some(list) = &mut this.options
                {
                    list.matches = matches(&this.items, query, list.trigger.keycap);
                    let current = list
                        .trigger
                        .selected
                        .filter(|i| query.trim().is_empty() && list.matches.contains(i));
                    this.highlighted = current.or_else(|| list.matches.first().copied());
                    list.scroll.scroll_to_item(
                        current.unwrap_or(0),
                        if current.is_some() {
                            ScrollStrategy::Nearest
                        } else {
                            ScrollStrategy::Top
                        },
                    );
                    cx.notify();
                }
            })
        });
        let scroll = UniformListScrollHandle::default();
        menu.highlighted = trigger.selected.or(Some(0));
        if let Some(i) = trigger.selected {
            scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        menu.options = Some(Options {
            trigger,
            recording: Recording::Off,
            search,
            matches: (0..menu.items.len()).collect(),
            scroll,
            _events: events,
        });
        menu
    }

    fn toggle_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = &mut self.options {
            list.recording = match list.recording {
                Recording::Off => Recording::Waiting,
                _ => Recording::Off,
            };
            if let Some(search) = &list.search {
                window.focus(&search.focus_handle(cx), cx);
            }
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn record(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(list) = &mut self.options else {
            return;
        };
        if key == "escape" {
            list.recording = Recording::Off;
        } else if let Some(i) = self
            .items
            .iter()
            .position(|item| item.text.eq_ignore_ascii_case(key_name(key)))
        {
            list.recording = Recording::Off;
            self.trigger(i, cx);
        } else {
            list.recording = Recording::Unsupported;
        }
        cx.stop_propagation();
        cx.notify();
    }

    // Desktop backends can report a bare Shift, Control or Alt press as
    // a modifier change without sending a matching key-down event.
    fn modifier_key(&mut self, ev: &ModifiersChangedEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self
            .options
            .as_ref()
            .is_some_and(|list| list.recording != Recording::Off)
        {
            return;
        }
        let m = &ev.modifiers;
        if m.control {
            self.record("control", cx);
        } else if m.alt {
            self.record("alt", cx);
        } else if m.shift {
            self.record("shift", cx);
        }
    }

    fn choice_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = &self.options else { return };
        if list.recording != Recording::Off {
            self.record(&ev.keystroke.key, cx);
            return;
        }
        let len = list.matches.len();
        match ev.keystroke.key.as_str() {
            "escape" | "tab" => self.close(cx),
            "enter" | "space" if ev.keystroke.key == "enter" || list.search.is_none() => {
                if let Some(i) = self.highlighted {
                    self.trigger(i, cx);
                }
            }
            "home" | "end" if len > 0 && list.search.is_none() => {
                let pos = if ev.keystroke.key == "home" {
                    0
                } else {
                    len - 1
                };
                self.highlighted = Some(list.matches[pos]);
                list.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
            }
            "up" | "down" if len > 0 => {
                let current = list
                    .matches
                    .iter()
                    .position(|i| Some(*i) == self.highlighted)
                    .unwrap_or_default();
                let pos = if ev.keystroke.key == "up" {
                    (current + len - 1) % len
                } else {
                    (current + 1) % len
                };
                self.highlighted = Some(list.matches[pos]);
                list.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn option_row(&self, pos: usize, cx: &Context<Self>) -> impl IntoElement {
        let list = self.options.as_ref().unwrap();
        let index = list.matches[pos];
        let item = &self.items[index];
        let (label, trailing) = if list.trigger.keycap {
            let (label, cap) = key_face(&self.kit, &item.text);
            (label, Some(cap))
        } else {
            let patch = swatch(&item.text).map(|color| {
                div()
                    .size(px(17.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(self.kit.c("border"))
                    .flex_none()
                    .bg(rgb(color))
                    .into_any_element()
            });
            (item.text.clone(), patch)
        };
        let mut node = crate::access::AccessNode::new(Role::ListBoxOption, label.clone());
        node.position = Some((pos + 1, list.matches.len()));
        node.selected = Some(list.trigger.selected == Some(index));
        let this = cx.entity().downgrade();
        dropdown::row(
            &self.kit,
            node,
            index,
            label,
            self.highlighted == Some(index),
            trailing,
        )
        .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
            let _ = this.update(cx, |m, cx| m.trigger(index, cx));
        })
        .on_click(cx.listener(move |this, _, _, cx| this.trigger(index, cx)))
    }

    pub(super) fn render_options(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let opts = self.options.as_ref().unwrap();
        let viewport = window.viewport_size();
        let width = (self.width as f32)
            .min(f32::from(viewport.width) - 8.)
            .max(1.);
        let keys = opts.trigger.keycap;
        let header = if opts.search.is_some() { 39. } else { 0. }
            + if keys { 37. } else { 0. }
            + if opts.search.is_some() { 6. } else { 0. };
        let height =
            (opts.matches.len().clamp(1, 9) as f32 * dropdown::ROW + dropdown::FRAME + header)
                .min(f32::from(viewport.height) - 8.)
                .max(1.);
        let mut body = dropdown::panel(&self.kit, width, height)
            .id("stitch-choices")
            .debug_selector(|| "stitch-choices".into())
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(if keys {
                "Choose a key"
            } else {
                "Choose a value"
            })
            .gap(px(5.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
            .capture_key_down(cx.listener(Self::choice_key))
            .on_modifiers_changed(cx.listener(Self::modifier_key));
        if let Some(search) = &opts.search {
            body = body.child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(34.))
                    .child(search.clone())
                    .child(
                        div()
                            .absolute()
                            .left(px(10.))
                            .top(px(10.))
                            .child(dropdown::icon(&self.kit, "search", "textDim", 14.)),
                    ),
            );
        }
        if keys {
            let label = opts.recording.label();
            let listening = opts.recording != Recording::Off;
            let tone = if opts.recording == Recording::Unsupported {
                "danger"
            } else {
                "accent"
            };
            let accent = self.kit.c(tone);
            let this = cx.entity().downgrade();
            let button = div()
                .id("record-key")
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(7.))
                .h(px(32.))
                .rounded(px(5.))
                .border_1()
                .border_color(accent.opacity(if listening { 0.85 } else { 0.35 }))
                .bg(accent.opacity(if listening { 0.18 } else { 0.08 }))
                .font_weight(FontWeight::MEDIUM)
                .hover(move |s| {
                    s.bg(accent.opacity(0.17))
                        .border_color(accent.opacity(0.65))
                })
                .child(dropdown::icon(&self.kit, "keyboard", tone, 16.))
                .child(label)
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    let _ = this.update(cx, |m, cx| m.toggle_recording(window, cx));
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.toggle_recording(window, cx)),
                );
            body = body.child(button);
        }
        if opts.search.is_some() {
            body = body.child(
                div()
                    .h(px(1.))
                    .flex_none()
                    .bg(self.kit.c("border").opacity(0.6)),
            );
        }
        if opts.matches.is_empty() {
            body = body.child(
                div()
                    .px_2()
                    .flex()
                    .items_center()
                    .h(px(dropdown::ROW))
                    .text_color(self.kit.c("textDim"))
                    .child(if keys {
                        "No matching keys"
                    } else {
                        "No matching choices"
                    }),
            );
        } else {
            let rows = uniform_list(
                "stitch-choice-list",
                opts.matches.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|i| this.option_row(i, cx).into_any_element())
                        .collect()
                }),
            );
            let list = dropdown::list(
                rows,
                &opts.scroll,
                opts.matches.len(),
                height - dropdown::FRAME - header,
                &self.kit,
                window,
                cx,
            );
            body = body.child(
                div()
                    .id("choice-results")
                    .role(Role::ListBox)
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(list),
            );
        }
        let top = self.at - point(px(0.), opts.trigger.size.height);
        dropdown::popup(body, Bounds::new(top, opts.trigger.size), false)
    }
}

// The menu explains the compact keycap. The original key names are
// kept for search, recording, and the value written into the block.
fn key_label(raw: &str) -> String {
    match raw {
        "space" => "Space bar".to_owned(),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() => format!("Number {s}"),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() => {
            format!("Letter {}", s.to_ascii_uppercase())
        }
        s => {
            let mut chars = s.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        }
    }
}

fn key_face(kit: &Kit, value: &str) -> (String, AnyElement) {
    let raw = value.to_ascii_lowercase();
    let name = key_label(&raw);
    let mut cap = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w(px(25.))
        .h(px(21.))
        .px(px(6.))
        .rounded(px(4.))
        .border_1()
        .border_color(kit.c("border"))
        .bg(kit.c("field"))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(kit.c("text"));
    if let Some(arrow) = raw.strip_suffix(" arrow") {
        cap = cap.child(dropdown::icon(kit, &format!("arrow-{arrow}"), "text", 13.));
    } else {
        let short = match raw.as_str() {
            "space" => "Space".into(),
            "control" => "Ctrl".into(),
            "escape" => "Esc".into(),
            _ if raw.len() == 1 => raw.to_ascii_uppercase(),
            _ => name.clone(),
        };
        cap = cap.child(short);
    }
    (name, cap.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::{MenuItem, key_name, key_search, matches, swatch};

    #[gpui::test]
    fn recording_can_retry_or_cancel_without_changing_the_requested_key(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::{Kit, Recording, StitchMenu};
        use crate::popups::MenuEvent;
        use gpui::{Modifiers, point, px};
        use std::{cell::RefCell, rc::Rc};
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let kit = Rc::new(Kit::new(cx, false, None, vec![]));
            let items = ["space", "control", "right arrow"]
                .into_iter()
                .map(|key| MenuItem {
                    text: key.into(),
                    enabled: true,
                    ..Default::default()
                })
                .collect();
            StitchMenu::for_choices(
                kit,
                items,
                point(px(10.), px(10.)),
                true,
                super::Trigger {
                    keycap: true,
                    selected: Some(2),
                    size: Default::default(),
                },
                window,
                cx,
            )
        });
        let events = Rc::new(RefCell::new(vec![]));
        let seen = events.clone();
        cx.update(|_, cx| {
            cx.subscribe(&menu, move |_, ev: &MenuEvent, _| {
                seen.borrow_mut().push(ev.clone())
            })
            .detach();
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, app| menu.read(app).highlighted), Some(2));
        let record = point(px(110.), px(74.));
        cx.simulate_click(record, Modifiers::none());
        cx.simulate_keystrokes("f2");
        cx.run_until_parked();
        assert!(
            cx.update(|_, app| menu.read(app).options.as_ref().unwrap().recording
                == Recording::Unsupported)
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(events.borrow().is_empty());
        cx.simulate_input("Ctrl");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, app| menu.read(app).highlighted), Some(1));
        cx.simulate_click(record, Modifiers::none());
        cx.simulate_keystrokes("f2 right");
        cx.run_until_parked();
        assert_eq!(
            *events.borrow(),
            [MenuEvent::Triggered(2), MenuEvent::Closed]
        );
    }

    #[gpui::test]
    fn short_list_flips_above_a_field_near_the_bottom_and_stays_in_view(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::{Kit, StitchMenu, Trigger};
        use gpui::{point, px, size};
        use std::rc::Rc;
        let (_menu, cx) = cx.add_window_view(|window, cx| {
            let kit = Rc::new(Kit::new(cx, true, None, vec![]));
            let items = ["Left", "Right"]
                .into_iter()
                .map(|label| MenuItem {
                    text: label.into(),
                    enabled: true,
                    ..Default::default()
                })
                .collect();
            let trigger = Trigger {
                keycap: false,
                selected: Some(1),
                size: size(px(64.), px(26.)),
            };
            StitchMenu::for_choices(
                kit,
                items,
                point(px(211.), px(162.)),
                true,
                trigger,
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(280.), px(172.)));
        cx.run_until_parked();
        let bounds = cx.debug_bounds("stitch-choices").unwrap();
        assert_eq!(bounds.bottom(), px(132.));
        assert!(bounds.left() >= px(4.) && bounds.right() <= px(276.));
        assert_eq!(bounds.size.height, px(76.));
        assert!(cx.debug_bounds("dropdown-scrollbar").is_none());
    }

    #[test]
    fn common_keyboard_names_resolve_to_the_hosts_original_choice() {
        for (search, pressed, label) in [
            ("Ctrl", "ctrl", "control"),
            (" space bar ", " ", "space"),
            ("Spacebar", "space", "space"),
            ("Return", "return", "enter"),
            ("Option", "alt", "alt"),
            ("→", "right", "right arrow"),
            ("Q", "q", "q"),
        ] {
            assert_eq!(key_search(search), label);
            assert_eq!(key_name(pressed), label);
        }
    }

    #[test]
    fn words_match_in_any_order_and_keep_original_indices() {
        let choices: Vec<_> = [
            "New slot",
            "Music cue",
            "Gamepad left stick",
            "Left stick X",
            "x ray",
            "x",
        ]
        .iter()
        .map(|s| MenuItem {
            text: s.to_string(),
            enabled: true,
            ..Default::default()
        })
        .collect();
        assert_eq!(matches(&choices, "LEFT stick", false), [3, 2]);
        assert_eq!(matches(&choices, "stick gamepad", false), [2]);
        assert!(matches(&choices, "right", false).is_empty());
        assert_eq!(matches(&choices, "X", false), [5, 4, 3]);
        assert_eq!(matches(&choices, "Letter X", true), [5]);
        assert!(matches(&choices, "Letter X", false).is_empty());
        assert_eq!(swatch("Sky  #11aaff"), Some(0x11aaff));
        assert_eq!(swatch("Stage #1"), None);
    }
}
