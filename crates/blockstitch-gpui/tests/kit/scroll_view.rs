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
            delta: ScrollDelta::Lines(point(dx / 40.0, dy / 40.0)),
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
        delta: ScrollDelta::Lines(point(0.0, -3.0)),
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
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    };
    for compositor in ["Wayland", "X11", ""] {
        assert_eq!(
            scroll_pixels(&ev, LINE_HEIGHT, compositor),
            point(px(0.), px(-72.))
        );
    }
    ev.delta = ScrollDelta::Lines(point(0.25, -0.5));
    assert_eq!(
        scroll_pixels(&ev, LINE_HEIGHT, "X11"),
        point(px(38.25), px(-81.))
    );
    assert_eq!(
        scroll_pixels(&ev, LINE_HEIGHT, "Wayland"),
        point(px(6.), px(-12.))
    );
    ev.modifiers.control = true;
    assert_eq!(
        scroll_pixels(&ev, LINE_HEIGHT, "X11"),
        point(px(6.), px(-12.))
    );
    ev.modifiers.control = false;
    let native = point(px(0.75), px(-9.));
    ev.delta = ScrollDelta::Pixels(native);
    assert_eq!(
        scroll_pixels(&ev, LINE_HEIGHT, "Wayland"),
        point(px(1.59375), px(-31.5))
    );
    for compositor in ["X11", ""] {
        assert_eq!(scroll_pixels(&ev, LINE_HEIGHT, compositor), native);
    }
    ev.source = ScrollSource::Touch;
    assert_eq!(scroll_pixels(&ev, LINE_HEIGHT, "Wayland"), native);
}

#[test]
fn lists_use_qmls_gentler_touchpad_base() {
    use blockstitch_gpui::scroll::{
        LINE_HEIGHT, LIST_TOUCHPAD_BASE, scroll_pixels_with_base,
    };
    let mut ev = ScrollEvent {
        delta: ScrollDelta::Pixels(point(px(0.75), px(-9.))),
        source: ScrollSource::Pointer,
        ..Default::default()
    };
    assert_eq!(
        scroll_pixels_with_base(&ev, LINE_HEIGHT, "Wayland", LIST_TOUCHPAD_BASE),
        point(px(0.84375), px(-22.5))
    );
    ev.delta = ScrollDelta::Lines(point(0.25, -0.5));
    assert_eq!(
        scroll_pixels_with_base(&ev, LINE_HEIGHT, "X11", LIST_TOUCHPAD_BASE),
        point(px(20.25), px(-45.))
    );
}

#[test]
fn touchpad_pans_accelerate_and_coast_after_release() {
    use blockstitch_gpui::scroll::is_touchpad;
    use blockstitch_view::scroll::{SmoothScroll, View};

    let touchpad = ScrollEvent {
        delta: ScrollDelta::Pixels(point(px(0.75), px(-9.))),
        source: ScrollSource::Pointer,
        ..Default::default()
    };
    assert!(is_touchpad(&touchpad, "Wayland"));
    assert!(!is_touchpad(&touchpad, "X11"));
    assert!(!is_touchpad(&touchpad, ""));
    assert!(!is_touchpad(
        &ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.75), px(-9.))),
            source: ScrollSource::Touch,
            ..Default::default()
        },
        "Wayland"
    ));
    assert!(is_touchpad(
        &ScrollEvent {
            delta: ScrollDelta::Lines(point(0.25, -0.5)),
            source: ScrollSource::Pointer,
            ..Default::default()
        },
        "X11"
    ));

    let mut scroll = SmoothScroll::default();
    let mut view = View {
        content_width: 4000.,
        content_height: 4000.,
        width: 600.,
        height: 400.,
        ..View::default()
    };
    let mut now = 0.0;
    for _ in 0..6 {
        scroll.touch(&mut view, 0., -10., now);
        assert!(scroll.running());
        now += 0.008;
    }
    assert_eq!(view.content_y, 60.);
    scroll.tick(&mut view, 0.01);
    assert_eq!(view.content_y, 60.);
    assert!(scroll.running());
    scroll.tick(&mut view, 0.04);
    assert!(view.content_y > 60., "fling starts when the touch stream stops");
    let before = view.content_y;
    scroll.tick(&mut view, 0.1);
    let after = view.content_y;
    assert!(after > before);
    let mut last = after;
    let mut moving = true;
    while moving {
        scroll.tick(&mut view, 0.016);
        assert!(view.content_y >= last);
        last = view.content_y;
        moving = scroll.running();
    }
    assert!(view.content_y > after);
    let settled = view.content_y;
    scroll.tick(&mut view, 0.1);
    assert_eq!(view.content_y, settled);

    scroll.touch(&mut view, 0., -10., now + 1.0);
    assert!(scroll.running());
    scroll.stop();
    assert!(!scroll.running());
    let stopped_at = view.content_y;
    scroll.tick(&mut view, 0.1);
    assert_eq!(view.content_y, stopped_at);
}

#[test]
fn a_wheel_notch_glides_and_fine_diagonals_keep_every_fraction() {
    use blockstitch_gpui::scroll::scroll_canvas;
    use blockstitch_view::scroll::{SmoothScroll, View, Zoom};

    let mut scroll = SmoothScroll::default();
    let mut zoom = Zoom::default();
    let mut view = View {
        content_x: 300.,
        content_y: 400.,
        content_width: 2000.,
        content_height: 2000.,
        width: 800.,
        height: 600.,
        ..View::default()
    };
    let at = (130., 75.);
    let mut event = ScrollEvent {
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    };
    for _ in 0..2 {
        assert!(scroll_canvas(
            &mut scroll,
            &mut zoom,
            &mut view,
            &event,
            at,
            "Wayland"
        ));
        scroll.tick(&mut view, 0.01);
        assert!(scroll.gliding());
    }
    assert_eq!(scroll.target_y, 544.);
    scroll.tick(&mut view, 0.3);
    assert_eq!(view.content_y, 544.);
    event.delta = ScrollDelta::Pixels(point(px(0.75), px(1.5)));
    for _ in 0..32 {
        assert!(scroll_canvas(
            &mut scroll,
            &mut zoom,
            &mut view,
            &event,
            at,
            "Wayland"
        ));
    }
    assert_eq!((view.content_x, view.content_y), (249., 436.));
    event.delta = ScrollDelta::Lines(point(-0.25, 0.125));
    assert!(scroll_canvas(
        &mut scroll,
        &mut zoom,
        &mut view,
        &event,
        at,
        "X11"
    ));
    assert_eq!((view.content_x, view.content_y), (287.25, 417.4375));
    assert!(scroll.running());
    scroll.stop();
    assert!(!scroll.running());
    event.modifiers.shift = true;
    event.delta = ScrollDelta::Lines(point(-3., 0.));
    assert!(scroll_canvas(
        &mut scroll,
        &mut zoom,
        &mut view,
        &event,
        at,
        "X11"
    ));
    scroll.tick(&mut view, 0.3);
    assert_eq!((view.content_x, view.content_y), (359.25, 417.4375));

    let anchor = (
        (view.content_x + at.0) / zoom.zoom,
        (view.content_y + at.1) / zoom.zoom,
    );
    event.modifiers = Modifiers {
        control: true,
        ..Modifiers::none()
    };
    event.delta = ScrollDelta::Pixels(point(px(0.), px(60.)));
    assert!(scroll_canvas(
        &mut scroll,
        &mut zoom,
        &mut view,
        &event,
        at,
        "Wayland"
    ));
    assert!((zoom.zoom - 1.12).abs() < 1e-6);
    assert!(((view.content_x + at.0) / zoom.zoom - anchor.0).abs() < 1e-6);
    assert!(((view.content_y + at.1) / zoom.zoom - anchor.1).abs() < 1e-6);
    event.delta = ScrollDelta::Lines(point(0., -3.));
    scroll_canvas(&mut scroll, &mut zoom, &mut view, &event, at, "X11");
    event.modifiers = Modifiers::none();
    event.delta = ScrollDelta::Pixels(point(px(0.), px(0.)));
    assert!(!scroll_canvas(
        &mut scroll,
        &mut zoom,
        &mut view,
        &event,
        at,
        "X11"
    ));
    zoom.tick(&mut view, 1000.);
    assert!(
        (zoom.zoom - 1.).abs() < 1e-6,
        "an empty phase must not cancel zoom"
    );
}

#[gpui::test]
fn nested_scroll_view_consumes_a_precise_diagonal_once(cx: &mut TestAppContext) {
    use gpui::prelude::*;
    struct Host {
        child: gpui::Entity<StitchScroll>,
        bubbled: bool,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .on_scroll(cx.listener(|this, _, _, _| this.bubbled = true))
                .child(self.child.clone())
        }
    }
    let (host, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let content = cx.new(|_| Content);
        let child = cx.new(|cx| {
            let mut view = StitchScroll::new(kit, content.into(), (200., 150.), 600.);
            view.set_content_width(900., cx);
            view
        });
        Host {
            child,
            bubbled: false,
        }
    });
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.run_until_parked();
    let position = point(px(60.), px(60.));
    cx.simulate_mouse_move(position, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(-4.25), px(-6.5))),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|_, app| {
        let host = host.read(app);
        assert!(!host.bubbled);
        assert_eq!(host.child.read(app).offsets(), (4.25, 6.5));
    });
}

#[test]
fn a_reverse_notch_cancels_queued_motion_even_at_the_edge() {
    use blockstitch_gpui::scroll::scroll_canvas;
    use blockstitch_view::scroll::{SmoothScroll, View, Zoom};

    let mut scroll = SmoothScroll::default();
    let mut view = View {
        content_width: 2000.,
        content_height: 2000.,
        width: 800.,
        height: 600.,
        ..View::default()
    };
    let mut zoom = Zoom::default();
    let mut wheel = |scroll: &mut SmoothScroll, view: &mut View, lines| {
        let event = ScrollEvent {
            delta: ScrollDelta::Lines(point(0., lines)),
            ..Default::default()
        };
        scroll_canvas(scroll, &mut zoom, view, &event, (0., 0.), "X11");
    };
    for _ in 0..3 {
        wheel(&mut scroll, &mut view, -3.);
    }
    assert_eq!(scroll.target_y, 216.);
    wheel(&mut scroll, &mut view, 3.);
    assert!(!scroll.running());
    scroll.tick(&mut view, 0.3);
    assert_eq!(view.content_y, 0.);

    view.content_y = 500.;
    for _ in 0..3 {
        wheel(&mut scroll, &mut view, -3.);
    }
    scroll.tick(&mut view, 0.02);
    let start = view.content_y;
    wheel(&mut scroll, &mut view, 3.);
    assert_eq!(scroll.target_y, start - 72.);
    scroll.tick(&mut view, 0.02);
    assert!(view.content_y < start);
    let current = view.content_y;
    wheel(&mut scroll, &mut view, 0.125);
    assert_eq!(view.content_y, current - 18.5625);
    assert!(scroll.running());
    scroll.tick(&mut view, 0.05);
    assert!(!scroll.running());
}
