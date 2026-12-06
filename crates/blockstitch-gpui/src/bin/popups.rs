//! G3: each Stitch popup open, as tests/parity/Popups.qml opens it, and
//! live. Usage: popups <popups fixture.json>, from tests/parity/fixtures/popups
//! (its case, mode and Qt's text widths). Prints "PARITY-READY" once built.

use std::rc::Rc;

use blockstitch_gpui::controls::{Kit, StitchControl};
use blockstitch_gpui::popups::{
    DialogEvent, MenuEvent, StitchDialog, StitchMenu, StitchPage, StitchScroll,
};
use blockstitch_gpui::{color, load_fonts, paint_list};
use blockstitch_view::controls::Control;
use blockstitch_view::measure::TextMeasure;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, theme};
use blockstitch_view::popups::{Dialog, MenuItem, Page};
use blockstitch_view::scene::{Item, Text};
use gpui::{
    AnyView, App, Bounds, Context, Render, TitlebarOptions, Window, WindowBounds, WindowOptions,
    canvas, div, point, prelude::*, px, size,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Fixture {
    mode: String,
    which: String,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

struct Popups {
    dark: bool,
    views: Vec<(AnyView, f64, f64)>,
    ready: bool,
}

fn control(
    kit: &Rc<Kit>,
    spec: serde_json::Value,
    size: Option<(f64, f64)>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Entity<StitchControl> {
    let c: Control = serde_json::from_value(spec).expect("a control spec");
    let kit = kit.clone();
    cx.new(|cx| {
        let mut c = StitchControl::new(c, kit, window, cx);
        c.size = size;
        c
    })
}

impl Popups {
    fn new(f: Fixture, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dark = f.mode == "dark";
        let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&f.measures)), f.fonts));
        let mut views: Vec<(AnyView, f64, f64)> = vec![];
        match f.which.as_str() {
            "combo" => {
                let spec = json!({"type": "combo", "props": {"model": ["Linear", "Ease in", "Ease out", "Step"], "currentIndex": 1}});
                let c = control(&kit, spec, Some((160.0, 34.0)), window, cx);
                c.update(cx, |c, cx| c.open_list(cx));
                views.push((c.into(), 20.0, 20.0));
            }
            "menu" => {
                let items: Vec<MenuItem> = serde_json::from_value(json!([
                    {"text": "Copy", "iconName": "copy", "shortcutText": "Ctrl+C"},
                    {"text": "Paste", "iconName": "clipboard", "shortcutText": "Ctrl+V", "enabled": false},
                    {"text": "Rename"},
                    {"text": "Delete block", "iconName": "trash-2", "danger": true, "shortcutText": "Del"}
                ]))
                .expect("menu items");
                let k = kit.clone();
                let m = cx.new(|cx| {
                    let mut m = StitchMenu::new(k, items, point(px(40.0), px(40.0)), window, cx);
                    m.highlighted = Some(0);
                    m
                });
                cx.subscribe(&m, |_, _, ev: &MenuEvent, _| {
                    println!("PARITY-EVENT {ev:?}")
                })
                .detach();
                views.push((m.into(), 0.0, 0.0));
            }
            "dialog" => {
                let spec = Dialog {
                    title: "Rename block".into(),
                    show_close: true,
                    width: 380.0,
                    content_height: 34.0,
                    buttons: vec![("OK".into(), true), ("Cancel".into(), false)],
                };
                let field = control(
                    &kit,
                    json!({"type": "field", "props": {"text": "Move forward"}}),
                    Some((336.0, 34.0)),
                    window,
                    cx,
                );
                let k = kit.clone();
                let d = cx.new(|cx| StitchDialog::new(k, spec, field.into(), window, cx));
                cx.subscribe(&d, |_, _, ev: &DialogEvent, _| {
                    println!("PARITY-EVENT {ev:?}")
                })
                .detach();
                views.push((d.into(), 0.0, 0.0));
            }
            "scroll" => {
                let k = kit.clone();
                let rows = cx.new(|_| Rows { kit: k });
                let k = kit.clone();
                let s = cx.new(|cx| {
                    let mut s = StitchScroll::new(k, rows.into(), (200.0, 160.0), 640.0);
                    s.always_on = true;
                    s.scroll_to(100.0, false, cx);
                    s
                });
                views.push((s.into(), 20.0, 20.0));
            }
            _ => {
                let page = Page {
                    title: "Settings".into(),
                    description: "How the canvas looks and behaves.".into(),
                };
                let s = control(
                    &kit,
                    json!({"type": "switch", "props": {"name": "Snap to grid", "checked": true}}),
                    None,
                    window,
                    cx,
                );
                let sh = s.read(cx).implicit_size();
                let field = control(
                    &kit,
                    json!({"type": "field", "props": {"text": "Untitled"}}),
                    Some((376.0, 34.0)),
                    window,
                    cx,
                );
                let k = kit.clone();
                let p = cx.new(|_| {
                    let mut p = StitchPage::new(k, page, (420.0, 320.0));
                    p.children = vec![(s.into(), Some(sh.0), sh.1), (field.into(), None, 34.0)];
                    p
                });
                views.push((p.into(), 0.0, 0.0));
            }
        }
        Popups {
            dark,
            views,
            ready: false,
        }
    }
}

/// Twenty 32 px text rows, as the QML list's delegates draw them.
struct Rows {
    kit: Rc<Kit>,
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let fm = self
            .kit
            .fonts
            .iter()
            .find(|f| f.size == 13.0 && f.weight == 400)
            .copied();
        let fm = fm.expect("13 px metrics");
        let dark = self.kit.dark;
        let items: Vec<Item> = (0..20)
            .map(|i| {
                let text = format!("Row {i}");
                let w = self.kit.measure.text(&text, 13.0, 400).0;
                Item::Text(Text {
                    x: 0.0,
                    y: f64::from(i) * 32.0,
                    w: 200.0,
                    h: 32.0,
                    text,
                    color: theme("text", dark).into(),
                    opacity: 1.0,
                    size: 13.0,
                    weight: 400.0,
                    italic: false,
                    baseline: (32.0 - fm.height.ceil()) / 2.0 + fm.ascent,
                    h_align: 1,
                    left_padding: 0.0,
                    content_width: w,
                    elide: false,
                    line_height: 0.0,
                    breaks: vec![],
                    family: None,
                })
            })
            .collect();
        div().w(px(200.0)).h(px(640.0)).child(
            canvas(
                |_, _, _| {},
                move |b, _, window, cx| paint_list(&items, b.origin, window, cx),
            )
            .size_full(),
        )
    }
}

impl Render for Popups {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if !std::mem::replace(&mut self.ready, true) {
            println!("PARITY-READY");
        }
        div()
            .size_full()
            .relative()
            .bg(color(theme("window", self.dark), 1.0))
            .children(self.views.iter().map(|(v, x, y)| {
                div()
                    .absolute()
                    .left(px(*x as f32))
                    .top(px(*y as f32))
                    .child(v.clone())
            }))
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: popups <popups fixture.json>"))?;
    let fixture: Fixture = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(900.0), px(600.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui popups".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Popups::new(fixture, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
