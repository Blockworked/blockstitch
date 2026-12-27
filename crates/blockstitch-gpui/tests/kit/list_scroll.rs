use blockstitch_gpui::list_scroll::{ListScroll, reveal_item, vertical_list};
use gpui::{
    Context, Modifiers, ScrollDelta, ScrollEvent, ScrollHandle, ScrollSource, TestAppContext,
    TouchPhase, UniformListScrollHandle, Window, div, point, prelude::*, px, size, uniform_list,
};

#[derive(Default)]
struct Nested {
    outer: ScrollHandle,
    inner: ScrollHandle,
    rows: UniformListScrollHandle,
}

impl Render for Nested {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = uniform_list(
            "rows",
            40,
            cx.processor(|_, range: std::ops::Range<usize>, _, _| {
                range.map(|_| div().h(px(32.)).w_full()).collect()
            }),
        );
        div()
            .flex()
            .size_full()
            .child(
                div()
                    .id("outer")
                    .w(px(240.))
                    .h(px(180.))
                    .tracked_list_scroll(window, cx, 0., Some(self.outer.clone()))
                    .child(
                        div()
                            .id("inner")
                            .w_full()
                            .h(px(100.))
                            .tracked_list_scroll(window, cx, 0., Some(self.inner.clone()))
                            .child(div().h(px(300.)).w_full()),
                    )
                    .child(div().h(px(460.)).w_full())
                    .child(div().h(px(40.)).w_full()),
            )
            .child(
                vertical_list(list, &self.rows, window, cx)
                    .w(px(180.))
                    .h(px(180.)),
            )
    }
}

#[gpui::test]
fn nested_lists_consume_one_delta_then_chain_at_the_boundary(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| Nested::default());
    cx.simulate_resize(size(px(520.), px(360.)));
    cx.run_until_parked();
    let (inner, outer, rows) = cx.update(|_, cx| {
        let v = view.read(cx);
        (
            v.inner.clone(),
            v.outer.clone(),
            v.rows.0.borrow().base_handle.clone(),
        )
    });
    let mut send = |x, delta| {
        let position = point(px(x), px(40.));
        cx.simulate_mouse_move(position, None, Modifiers::none());
        cx.simulate_event(ScrollEvent {
            position,
            delta,
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        cx.run_until_parked();
    };
    send(70., ScrollDelta::Lines(point(0., -3.)));
    assert_eq!(inner.offset().y, px(-72.));
    assert_eq!(outer.offset().y, px(0.));
    send(70., ScrollDelta::Pixels(point(px(0.), px(-0.75))));
    assert_eq!(inner.offset().y, px(-72.75));
    send(70., ScrollDelta::Pixels(point(px(0.), px(-400.))));
    assert_eq!(inner.offset().y, px(-200.));
    assert_eq!(outer.offset().y, px(0.));
    send(70., ScrollDelta::Pixels(point(px(0.), px(-18.))));
    assert_eq!(outer.offset().y, px(-18.));
    send(310., ScrollDelta::Pixels(point(px(0.), px(-19.5))));
    assert_eq!(rows.offset().y, px(-19.5));
    send(310., ScrollDelta::Pixels(point(px(50.), px(0.))));
    assert_eq!(rows.offset().y, px(-19.5));
}

#[gpui::test]
fn keyboard_reveals_rows_in_a_tracked_list(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| Nested::default());
    cx.simulate_resize(size(px(520.), px(360.)));
    cx.run_until_parked();
    let outer = cx.update(|_, cx| view.read(cx).outer.clone());
    reveal_item(&outer, 2);
    assert_eq!(outer.offset().y, px(-420.));
    reveal_item(&outer, 1);
    assert_eq!(outer.offset().y, px(-100.));
    outer.set_offset(point(px(0.), px(-3.)));
    reveal_item(&outer, 0);
    assert_eq!(outer.offset().y, px(0.));
}
