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
        "../../../tests/parity/fixtures/scroll-view/trace.json"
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
