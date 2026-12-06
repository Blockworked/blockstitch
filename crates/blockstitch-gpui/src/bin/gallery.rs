//! G3: every Stitch control, laid out the way tests/parity/Gallery.qml lays
//! them out, and live. Usage: gallery <controls fixture.json> [live], from
//! tests/parity/fixtures/controls. The fixture's text widths and font metrics
//! are Qt's, so sizes match the QML; `live` measures with GPUI instead.
//! Prints "PARITY-READY" after its first frame.

use std::rc::Rc;

use blockstitch_gpui::controls::{ControlEvent, Kit, StitchControl};
use blockstitch_gpui::{color, load_fonts};
use blockstitch_view::controls::Control;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, theme};
use gpui::{
    App, Bounds, Context, Entity, KeyDownEvent, Render, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Fixture {
    mode: String,
    controls: Vec<Placed>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}
#[derive(Deserialize)]
struct Placed {
    spec: Value,
    x: f64,
    y: f64,
}

const WIDTH: f64 = 900.0;
const HEIGHT: f64 = 600.0;

struct Gallery {
    dark: bool,
    controls: Vec<(Entity<StitchControl>, f64, f64)>,
    ready: bool,
}

/// QQuickFlow, left to right: wraps when the next item would cross the
/// right edge, each row as tall as its tallest item.
fn flow(sizes: &[(f64, f64)], width: f64, spacing: f64) -> Vec<(f64, f64)> {
    let (mut x, mut y, mut row) = (0.0, 0.0, 0.0_f64);
    sizes
        .iter()
        .map(|&(w, h)| {
            if x > 0.0 && x + w > width {
                x = 0.0;
                y += row + spacing;
                row = 0.0;
            }
            let at = (x, y);
            x += w + spacing;
            row = row.max(h);
            at
        })
        .collect()
}

impl Gallery {
    fn new(f: Fixture, live: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dark = f.mode == "dark";
        let (table, fonts) = if live {
            (None, vec![])
        } else {
            (Some(Table::new(&f.measures)), f.fonts.clone())
        };
        let kit = Rc::new(Kit::new(cx, dark, table, fonts));
        let mut made = vec![];
        for p in &f.controls {
            let control: Control =
                serde_json::from_value(p.spec.clone()).expect("a Gallery.qml spec");
            let props = &p.spec["props"];
            let k = kit.clone();
            let e = cx.new(|cx| {
                let mut c = StitchControl::new(control, k, window, cx);
                let (iw, ih) = c.implicit_size();
                c.size = Some((
                    props["width"].as_f64().unwrap_or(iw),
                    props["height"].as_f64().unwrap_or(ih),
                ));
                c
            });
            cx.subscribe(&e, |_, _, ev: &ControlEvent, _| {
                println!("PARITY-EVENT {ev:?}");
            })
            .detach();
            made.push(e);
        }
        let sizes: Vec<(f64, f64)> = made
            .iter()
            .map(|e| e.read(cx).size.expect("set above"))
            .collect();
        let at = flow(&sizes, WIDTH - 40.0, 16.0);
        for (i, (p, (x, y))) in f.controls.iter().zip(&at).enumerate() {
            let (x, y) = (x + 20.0, y + 20.0);
            if !live && ((x - p.x).abs() > 1e-6 || (y - p.y).abs() > 1e-6) {
                eprintln!("control {i} at ({x}, {y}), QML ({}, {})", p.x, p.y);
            }
        }
        Gallery {
            dark,
            controls: made
                .into_iter()
                .zip(at)
                .map(|(e, (x, y))| (e, x + 20.0, y + 20.0))
                .collect(),
            ready: false,
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if !std::mem::replace(&mut self.ready, true) {
            // capture.sh waits a moment after this for the frame to land.
            println!("PARITY-READY");
        }
        div()
            .size_full()
            .relative()
            .bg(color(theme("window", self.dark), 1.0))
            .on_key_down(|ev: &KeyDownEvent, window, cx| {
                // Tab order is the gallery's order, as in a QML Flow.
                if ev.keystroke.key == "tab" {
                    if ev.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                }
            })
            .children(self.controls.iter().map(|(e, x, y)| {
                div()
                    .absolute()
                    .left(px(*x as f32))
                    .top(px(*y as f32))
                    .child(e.clone())
            }))
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: gallery <controls fixture.json> [live]"))?;
    let fixture: Fixture = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let live = std::env::args().any(|a| a == "live");
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(WIDTH as f32), px(HEIGHT as f32)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui gallery".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Gallery::new(fixture, live, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
