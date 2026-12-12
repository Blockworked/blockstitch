use std::cell::RefCell;
use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::dock::{DockEvent, DockTab, Edge, StitchDock};
use gpui::{
    AppContext, Context, Modifiers, MouseButton, Render, TestAppContext, Window, div, point, px,
    size,
};
use serde_json::{Value, json};

struct Panel;

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
    }
}

#[gpui::test]
fn dock_gestures_replay_the_qt_event_log(cx: &mut TestAppContext) {
    let trials: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../tests/parity/fixtures/dock/trace.json"
    ))
    .unwrap();
    for trial in trials {
        let props = &trial["props"];
        let (dock, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, false, None, vec![]));
            let tab = |cx: &mut Context<StitchDock>, title: &str, icon: &str| DockTab {
                title: title.into(),
                icon: icon.into(),
                badge: None,
                panel: cx.new(|_| Panel).into(),
            };
            let mut tabs = vec![tab(cx, "Assets", "folder")];
            if !props["hideSingleTab"].as_bool().unwrap_or(false) {
                tabs.push(tab(cx, "Log", "list"));
            }
            let edge = match props["edge"].as_str().unwrap() {
                "left" => Edge::Left,
                "right" => Edge::Right,
                "bottom" => Edge::Bottom,
                other => panic!("unknown edge {other}"),
            };
            let mut dock = StitchDock::new(kit, edge, tabs);
            dock.open = props["open"].as_bool().unwrap_or(dock.open);
            dock.hide_single_tab = props["hideSingleTab"].as_bool().unwrap_or(false);
            dock.size = props["size"].as_f64().unwrap_or(dock.size);
            dock.min_size = props["minSize"].as_f64().unwrap_or(dock.min_size);
            dock.max_size = props["maxSize"].as_f64().unwrap_or(dock.max_size);
            dock
        });
        cx.simulate_resize(size(px(600.0), px(400.0)));
        cx.run_until_parked();
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let events = events.clone();
            app.subscribe(&dock, move |_, e: &DockEvent, _| {
                events.borrow_mut().push(match e {
                    DockEvent::TabRequested(index) => json!({ "tabRequested": index }),
                    DockEvent::OpenRequested(open) => json!({ "openRequested": open }),
                    DockEvent::ResizeRequested(size) => json!({ "resizeRequested": *size as i32 }),
                });
            })
            .detach();
        });
        let read_state = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, app| {
                let dock = dock.read(app);
                let panel = dock
                    .active_panel()
                    .and_then(|active| dock.tabs.iter().find(|t| &t.panel == active))
                    .map(|t| t.title.to_ascii_lowercase());
                json!({
                    "open": dock.open,
                    "selected": dock.current_index,
                    "strip": dock.strip_shown(),
                    "extent": dock.extent() as i32,
                    "panel": panel,
                    "edits": std::mem::take(&mut *events.borrow_mut()),
                })
            })
        };
        assert_eq!(read_state(cx), trial["initial"], "{props}");
        let at = |p: &Value| {
            point(
                px(p[0].as_f64().unwrap() as f32),
                px(p[1].as_f64().unwrap() as f32),
            )
        };
        for step in trial["steps"].as_array().unwrap() {
            let input = &step["input"];
            let none = Modifiers::none();
            if let Some(p) = input.get("click") {
                cx.simulate_click(at(p), none);
            } else if let Some(positions) = input.get("drag") {
                let from = at(&positions[0]);
                let to = at(&positions[1]);
                cx.simulate_mouse_move(from, None, none);
                cx.simulate_mouse_down(from, MouseButton::Left, none);
                cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
                cx.simulate_mouse_up(to, MouseButton::Left, none);
            } else {
                cx.update(|_, app| {
                    dock.update(app, |d, cx| {
                        d.open = false;
                        cx.notify();
                    })
                });
            }
            cx.run_until_parked();
            assert_eq!(read_state(cx), step["state"], "{props} {input}");
        }
    }
}
