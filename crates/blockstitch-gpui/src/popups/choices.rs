//! Search long block input menus without changing the host's choice indices.
use super::{ControlEvent, Kit, MenuItem, StitchControl, StitchMenu};
use blockstitch_view::controls::{Control, Field};
use gpui::{prelude::*, *};
use std::rc::Rc;

pub(super) struct Options {
    keycap: bool,
    recording: bool,
    search: Entity<StitchControl>,
    matches: Vec<usize>,
    scroll: UniformListScrollHandle,
    _events: Subscription,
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

fn key_name(key: &str) -> &str {
    match key {
        "left" => "left arrow",
        "right" => "right arrow",
        "up" => "up arrow",
        "down" => "down arrow",
        "return" => "enter",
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
        let field = Control::Field(Field {
            placeholder_text: "Search choices".into(),
            enabled: true,
            ..Default::default()
        });
        let search = cx.new(|cx| StitchControl::new(field, kit, window, cx));
        search.update(cx, |view, cx| {
            view.size = Some(((menu.width - 14.).max(1.), 34.));
            view.set_accessible_name(Some("Search choices".into()), cx)
        });
        window.focus(&search.focus_handle(cx), cx);
        let events = cx.subscribe(&search, |this: &mut Self, _, ev, cx| {
            if let ControlEvent::Edited(query) = ev
                && let Some(list) = &mut this.options
            {
                list.matches = matches(&this.items, query);
                this.highlighted = list.matches.first().copied();
                list.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        menu.options = Some(Options {
            keycap,
            recording: false,
            search,
            matches: (0..menu.items.len()).collect(),
            scroll: Default::default(),
            _events: events,
        });
        menu.highlighted = Some(0);
        menu
    }

    fn choice_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = &self.options else {
            return;
        };
        if list.recording {
            let key = ev.keystroke.key.as_str();
            if key == "escape" {
                self.options.as_mut().unwrap().recording = false;
            } else if let Some(i) = self
                .items
                .iter()
                .position(|item| item.text.eq_ignore_ascii_case(key_name(key)))
            {
                self.trigger(i, cx);
            } else {
                self.options.as_mut().unwrap().recording = false;
            }
            cx.stop_propagation();
            cx.notify();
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
            .aria_label("Choose a value")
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
            .child(div().h(px(34.)).flex_none().child(options.search.clone()));
        if options.keycap {
            let hover = self.kit.c("hover");
            let button = div()
                .id("record-key")
                .role(Role::Button)
                .aria_label("Record a key")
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
                .child(if options.recording {
                    "Press a key (Esc to cancel)"
                } else {
                    "Record a key"
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if let Some(list) = &mut this.options {
                            list.recording = !list.recording;
                            window.focus(&list.search.focus_handle(cx), cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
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
                    .child("No matching choices"),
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
    use super::{MenuItem, matches, swatch};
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
