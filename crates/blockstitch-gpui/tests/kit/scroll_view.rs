use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::popups::StitchScroll;
use gpui::{
    AppContext, Context, Modifiers, Render, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext,
    TouchPhase, Window, div, point, px, size,
};
use serde::Deserialize;

struct Content;

impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
    }
}

#[gpui::test]
fn scroll_view_keeps_both_qt_wheel_axes(cx: &mut TestAppContext) {
    #[derive(Deserialize)]
    struct Trace {
        wheel: Vec<(f32, f32)>,
        states: Vec<(f64, f64)>,
    }
    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/scroll-view/trace.json"
    ))
    .unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let content = cx.new(|_| Content);
        let mut view = StitchScroll::new(kit, content.into(), (200.0, 150.0), 600.0);
        view.set_content_width(900.0, cx);
        view.set_duration_scale(0.0);
        view
    });
    cx.simulate_resize(size(px(400.0), px(300.0)));
    cx.run_until_parked();
    let at = point(px(80.0), px(70.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    for ((dx, dy), expected) in trace.wheel.into_iter().zip(trace.states) {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Lines(point(dx / 120.0, dy / 120.0)),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, app| view.read(app).offsets()), expected);
    }
}

#[gpui::test]
fn page_replays_qt_scrolling_wrapping_and_focus_reveal(cx: &mut TestAppContext) {
    use std::cell::Cell;

    use blockstitch_gpui::controls::StitchControl;
    use blockstitch_gpui::popups::StitchPage;
    use blockstitch_view::controls::{Control, Field};
    use blockstitch_view::popups::Page;
    use gpui::{AnyView, Bounds, Entity, Focusable, Pixels, VisualTestContext, canvas, prelude::*};

    #[derive(Deserialize)]
    struct Trace {
        title: String,
        description: String,
        footer: f64,
        offset: f64,
        fixed: bool,
        wrapped: bool,
        revealed: bool,
    }

    struct MeasureView {
        bounds: Rc<Cell<Bounds<Pixels>>>,
        content: Option<AnyView>,
    }

    impl Render for MeasureView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let measured = self.bounds.clone();
            div()
                .relative()
                .size_full()
                .child(
                    canvas(|_, _, _| (), move |bounds, _, _, _| measured.set(bounds))
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                )
                .children(self.content.clone())
        }
    }

    let trace: Trace = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/scroll-view/page.json"
    ))
    .unwrap();
    let field_bounds = Rc::new(Cell::new(Bounds::default()));
    let footer_bounds = Rc::new(Cell::new(Bounds::default()));
    let mut field: Option<Entity<StitchControl>> = None;
    let mut kit = None;
    let (page, cx) = cx.add_window_view(|window, cx| {
        let page_kit = Rc::new(Kit::new(cx, false, None, vec![]));
        kit = Some(page_kit.clone());
        let content = cx.new(|_| Content);
        let text = cx.new(|cx| {
            StitchControl::new(
                Control::Field(Field {
                    enabled: true,
                    ..Default::default()
                }),
                page_kit.clone(),
                window,
                cx,
            )
        });
        field = Some(text.clone());
        let last = cx.new(|_| MeasureView {
            bounds: field_bounds.clone(),
            content: Some(text.into()),
        });
        let footer = cx.new(|_| MeasureView {
            bounds: footer_bounds.clone(),
            content: None,
        });
        let mut page = StitchPage::new(
            page_kit,
            Page {
                title: trace.title.clone(),
                description: trace.description.clone(),
            },
            (360.0, 260.0),
        );
        page.children = vec![(content.into(), None, 500.0), (last.into(), None, 34.0)];
        page.footer = Some((footer.into(), trace.footer));
        page.duration_scale = 0.0;
        page
    });
    cx.simulate_resize(size(px(400.0), px(300.0)));
    cx.update(|window, _| window.activate_window());
    let frame = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear(app);
        });
        cx.run_until_parked();
    };
    frame(cx);
    let body = |cx: &mut VisualTestContext| {
        cx.update(|_, app| {
            let page = page.read(app);
            kit.as_ref().unwrap().painter().paint_page_back(
                &page.page,
                (0.0, 0.0, page.size.0, page.size.1),
                &mut vec![],
            )
        })
    };
    let (_, top, _, _) = body(cx);
    let bottom = footer_bounds.get().origin.y;
    let at = point(px(80.0), px((top + 20.0) as f32));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0.0, -1.0)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    frame(cx);
    assert_eq!(
        cx.update(|_, app| page.read(app).scroll_offset(app)),
        trace.offset
    );
    assert_eq!(
        body(cx).1 == top && footer_bounds.get().origin.y == bottom,
        trace.fixed
    );
    cx.update(|_, app| {
        page.update(app, |page, cx| {
            page.size.0 = 220.0;
            cx.notify();
        })
    });
    frame(cx);
    let (_, narrow_top, _, height) = body(cx);
    assert_eq!(narrow_top > top, trace.wrapped);
    cx.update(|window, app| {
        let focus = field.as_ref().unwrap().read(app).focus_handle(app);
        window.focus(&focus, app);
    });
    frame(cx);
    let bounds = field_bounds.get();
    let revealed = f64::from(bounds.origin.y) >= narrow_top - 1.0
        && f64::from(bounds.origin.y + bounds.size.height)
            <= narrow_top + height - trace.footer + 1.0;
    assert_eq!(revealed, trace.revealed, "{bounds:?}");
}

#[test]
fn gpui_wheel_lines_and_native_pointer_pixels_are_converted_once() {
    use blockstitch_gpui::scroll::{LINE_HEIGHT, scroll_pixels};
    let mut ev = ScrollEvent {
        delta: ScrollDelta::Lines(point(0.25, -3.)),
        ..Default::default()
    };
    for compositor in ["Wayland", "X11", ""] {
        assert_eq!(
            scroll_pixels(&ev, LINE_HEIGHT, compositor),
            point(px(6.), px(-72.))
        );
    }
    let native = point(px(0.75), px(-9.));
    ev.delta = ScrollDelta::Pixels(native);
    assert_eq!(
        scroll_pixels(&ev, LINE_HEIGHT, "Wayland"),
        point(px(0.25), px(-3.))
    );
    for compositor in ["X11", ""] {
        assert_eq!(scroll_pixels(&ev, LINE_HEIGHT, compositor), native);
    }
    ev.source = ScrollSource::Touch;
    assert_eq!(scroll_pixels(&ev, LINE_HEIGHT, "Wayland"), native);
}
