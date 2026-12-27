//! Form dropdowns share the canvas menu, without changing the host's index
//! or keyboard model. Long lists scroll independently of the surrounding form.
use super::{Control, Item, Kit, StitchControl};
use crate::{access::AccessNode, dropdown};
use blockstitch_view::controls::Combo;
use gpui::{prelude::*, *};

pub(super) fn style(kit: &Kit, combo: &Combo, items: &mut [Item]) {
    let paint = kit.painter();
    for item in items {
        match item {
            Item::Rect { color, border, .. } if !combo.part_style => {
                *color = paint.c(if combo.state.hovered && !combo.open {
                    "panelRaised"
                } else {
                    "field"
                });
                if combo.open || combo.state.visual_focus {
                    *border = Some(paint.c("accent"));
                }
            }
            Item::Icon { name, color, .. } if name == "chevron-down" => {
                *color = paint.c(if combo.open {
                    "accent"
                } else if combo.state.hovered {
                    "text"
                } else {
                    "textDim"
                });
            }
            _ => {}
        }
    }
}

impl StitchControl {
    fn combo_row(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let Control::Combo(c) = &self.control else {
            return div().into_any_element();
        };
        let Some(title) = c.model.get(index) else {
            return div().into_any_element();
        };
        let enabled = c.choosable(index);
        let mut node = AccessNode::new(Role::ListBoxOption, title.clone());
        node.selected = Some(enabled && c.current_index == index);
        node.position = Some((index + 1, c.model.len()));
        node.disabled = !enabled;
        let active = self.list == Some(Some(index));
        let row = dropdown::row(&self.kit, node, index, title.clone(), active, None);
        if !enabled {
            return row.into_any_element();
        }
        let this = cx.entity().downgrade();
        row.on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
            let _ = this.update(cx, |view, cx| view.choose(index, cx));
        })
        .on_click(cx.listener(move |view, _, _, cx| {
            view.choose(index, cx);
            cx.stop_propagation();
        }))
        .into_any_element()
    }

    pub(super) fn combo_popup(
        &self,
        c: &Combo,
        rect: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (w, h) = rect;
        let viewport = window.viewport_size();
        let (.., natural, _) = self.kit.painter().combo_list_box(c, 0., 0., w, h);
        let width = ((natural as f32 + 22.).min(420.).max(w as f32).max(132.))
            .min(f32::from(viewport.width) - 8.)
            .max(1.);
        let height = (c.model.len().clamp(1, 9) as f32 * dropdown::ROW + dropdown::FRAME)
            .min(f32::from(viewport.height) - 8.)
            .max(1.);
        let mut body = dropdown::panel(&self.kit, width, height)
            .id("combo-popup")
            .debug_selector(|| "combo-popup".into())
            .role(Role::ListBox)
            .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                if !view.hovered {
                    view.close_list(cx);
                }
            }));
        if c.model.is_empty() {
            body = body.child(
                div()
                    .p_2()
                    .text_color(self.kit.c("textDim"))
                    .child("No choices available"),
            );
        } else {
            let rows = uniform_list(
                "combo-options",
                c.model.len(),
                cx.processor(|view, range: std::ops::Range<usize>, _, cx| {
                    range.map(|i| view.combo_row(i, cx)).collect()
                }),
            );
            body = body.child(dropdown::list(
                rows,
                &self.menu_scroll,
                c.model.len(),
                height - dropdown::FRAME,
                &self.kit,
                window,
                cx,
            ));
        }
        let trigger = Bounds::new(Point::default(), size(px(w as f32), px(h as f32)));
        // Attach to the top-left of the field, regardless of the size
        // of the preceding canvas in this control's layout.
        div()
            .absolute()
            .left_0()
            .top_0()
            .child(dropdown::popup(body, trigger, true))
            .into_any_element()
    }
}
