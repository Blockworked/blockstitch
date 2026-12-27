//! Search long block input menus without changing the host's choice indices.
use super::{ControlEvent, Kit, MenuItem, StitchControl, StitchMenu};
use blockstitch_view::controls::{Control, Field};
use gpui::{prelude::*, *};
use std::rc::Rc;

pub(super) struct Options {
    keycap: bool,
    recording: Recording,
    search: Entity<StitchControl>,
    matches: Vec<usize>,
    scroll: UniformListScrollHandle,
    _events: Subscription,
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
            Self::Unsupported => "Key unavailable. Try another key.",
        }
    }
}

fn matches(items: &[MenuItem], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut result: Vec<_> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let name = item.text.to_lowercase();
            (item.selectable() && query.split_whitespace().all(|word| name.contains(word)))
                .then_some(((name != query, !name.starts_with(&query)), index))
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
        keycap: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut menu = Self::new(kit.clone(), items, at, window, cx);
        if (!guided && !keycap)
            || menu
                .items
                .iter()
                .any(|i| i.separator || !i.enabled || !i.icon_name.is_empty())
        {
            return menu;
        }
        let height = f64::from(window.viewport_size().height);
        let width = menu
            .items
            .iter()
            .map(|i| kit.painter().measure.advance(&i.text, 13., 400))
            .fold(0., f64::max);
        menu.width = (width + 40.)
            .clamp(menu.width, 420.)
            .min(f64::from(window.viewport_size().width) - 8.)
            .max(1.);
        if !keycap && menu.items.len() < 10 && menu.items.len() as f64 * 34. + 18. <= height {
            return menu;
        }
        menu.width = menu
            .width
            .max(245.)
            .min(f64::from(window.viewport_size().width) - 8.)
            .max(1.);
        let prompt = if keycap {
            "Search keys"
        } else {
            "Search choices"
        };
        let field = Control::Field(Field {
            placeholder_text: prompt.into(),
            enabled: true,
            ..Default::default()
        });
        let search = cx.new(|cx| StitchControl::new(field, kit, window, cx));
        search.update(cx, |view, cx| {
            view.size = Some(((menu.width - 14.).max(1.), 34.));
            view.set_accessible_name(Some(prompt.into()), cx)
        });
        window.focus(&search.focus_handle(cx), cx);
        let events = cx.subscribe(&search, |this: &mut Self, _, ev, cx| {
            if let ControlEvent::Edited(query) = ev
                && let Some(list) = &mut this.options
            {
                list.matches = if list.keycap {
                    matches(&this.items, &key_search(query))
                } else {
                    matches(&this.items, query)
                };
                this.highlighted = list.matches.first().copied();
                list.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        menu.options = Some(Options {
            keycap,
            recording: Recording::Off,
            search,
            matches: (0..menu.items.len()).collect(),
            scroll: Default::default(),
            _events: events,
        });
        menu.highlighted = Some(0);
        menu
    }

    fn toggle_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = &mut self.options {
            list.recording = match list.recording {
                Recording::Off => Recording::Waiting,
                _ => Recording::Off,
            };
            window.focus(&list.search.focus_handle(cx), cx);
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
            "enter" => {
                if let Some(i) = self.highlighted {
                    self.trigger(i, cx);
                }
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
        let selected = self.highlighted == Some(index);
        let hover = self.kit.c("hover");
        let mut node = crate::access::AccessNode::new(Role::MenuItem, item.text.clone());
        node.position = Some((pos + 1, list.matches.len()));
        let this = cx.entity().downgrade();
        node.apply(div().id(("stitch-choice", index)))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .h(px(32.))
            .px_2()
            .rounded(px(5.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(self.kit.c("text"))
            .when(selected, |el| {
                el.bg(self.kit.c("accent").opacity(0.19))
                    .aria_active_descendant()
            })
            .hover(move |s| s.bg(hover))
            .when_some(swatch(&item.text), |el, rgb_value| {
                el.child(
                    div()
                        .size(px(16.))
                        .flex_none()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(self.kit.c("border"))
                        .bg(rgb(rgb_value)),
                )
            })
            .child(div().min_w_0().flex_1().truncate().child(item.text.clone()))
            .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                let _ = this.update(cx, |m, cx| m.trigger(index, cx));
            })
            .on_click(cx.listener(move |this, _, _, cx| this.trigger(index, cx)))
    }

    pub(super) fn render_options(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let options = self.options.as_ref().unwrap();
        let size = window.viewport_size();
        let width = (self.width as f32)
            .max(245.)
            .min(f32::from(size.width) - 8.)
            .max(1.);
        let extra = if options.keycap { 36. } else { 0. };
        let height = (options.matches.len().clamp(1, 9) as f32 * 32. + 54. + extra)
            .min(f32::from(size.height) - 12.)
            .max(80.);
        let mut body = div()
            .id("stitch-choices")
            .role(Role::Menu)
            .aria_label(if options.keycap {
                "Choose a key"
            } else {
                "Choose a value"
            })
            .flex()
            .flex_col()
            .gap_1()
            .p(px(6.))
            .w(px(width))
            .h(px(height))
            .bg(self.kit.c("panelRaised"))
            .border_1()
            .border_color(self.kit.c("border"))
            .rounded(px(8.))
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
            .capture_key_down(cx.listener(Self::choice_key))
            .on_modifiers_changed(cx.listener(Self::modifier_key))
            .child(div().h(px(34.)).flex_none().child(options.search.clone()));
        if options.keycap {
            let hover = self.kit.c("hover");
            let label = options.recording.label();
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
                .h(px(32.))
                .rounded(px(5.))
                .bg(self.kit.c("field"))
                .text_color(self.kit.c("text"))
                .text_size(px(13.))
                .hover(move |s| s.bg(hover))
                .child(label)
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    let _ = this.update(cx, |m, cx| m.toggle_recording(window, cx));
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.toggle_recording(window, cx);
                    }),
                );
            body = body.child(button);
        }
        if options.matches.is_empty() {
            body = body.child(
                div()
                    .p_2()
                    .text_size(px(13.))
                    .text_color(self.kit.c("textDim"))
                    .child(if options.keycap {
                        "No matching keys"
                    } else {
                        "No matching choices"
                    }),
            );
        } else {
            let rows = uniform_list(
                "stitch-choice-list",
                options.matches.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|i| this.option_row(i, cx).into_any_element())
                        .collect()
                }),
            );
            let list = crate::list_scroll::vertical_list(rows, &options.scroll, window, cx);
            body = body.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(list.size_full()),
            );
        }
        deferred(anchored().position(self.at).snap_to_window().child(body))
            .with_priority(2)
            .into_any_element()
    }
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
            StitchMenu::for_choices(kit, items, point(px(10.), px(10.)), true, true, window, cx)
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
        assert_eq!(matches(&choices, "LEFT stick"), [3, 2]);
        assert_eq!(matches(&choices, "stick gamepad"), [2]);
        assert!(matches(&choices, "right").is_empty());
        assert_eq!(matches(&choices, "X"), [5, 4, 3]);
        assert_eq!(swatch("Sky  #11aaff"), Some(0x11aaff));
        assert_eq!(swatch("Stage #1"), None);
    }
}
