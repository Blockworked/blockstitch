//! G2: a read-only blockstitch canvas in GPUI. Lays a document out with the
//! shared layout, paints what the QML would, and pans and zooms with the
//! shared scroll maths. Usage: canvas <geometry fixture.json> [zoom=<z>], from
//! tests/parity/fixtures/geometry (the document plus Qt's text widths).
//! Prints "PARITY-READY" after its first frame.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use blockstitch_gpui::{
    color, load_fonts, paint_scene,
    scene::{Item, Scene, transform},
};
use blockstitch_view::icons::Icons;
use blockstitch_view::layout::Context as Layout;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::{FontMetrics, Painter, grid, theme, zoom_buttons};
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::scroll::{SmoothScroll, View, Wheel, Zoom, canvas_wheel};
use gpui::{
    App, Bounds, Context, Render, ScrollDelta, ScrollEvent, TitlebarOptions, Window, WindowBounds,
    WindowOptions, canvas, div, prelude::*, px, size,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Fixture {
    #[serde(default = "dark")]
    mode: String,
    strands: Vec<StrandAt>,
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Document,
}
fn dark() -> String {
    "dark".into()
}
#[derive(Deserialize)]
struct StrandAt {
    x: f64,
    y: f64,
    sx: f64,
    sy: f64,
}
#[derive(Deserialize)]
struct SceneAt {
    fonts: Vec<FontMetrics>,
    #[serde(default)]
    measures: Vec<Measured>,
}
#[derive(Deserialize)]
struct Document {
    strands: Vec<Value>,
    #[serde(default)]
    variables: Vec<String>,
    #[serde(default)]
    lists: Vec<String>,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
    #[serde(default)]
    definitions: Vec<Value>,
    width: Option<f64>,
    height: Option<f64>,
}

/// Room around the document, in world pixels, like the QML canvas pads it.
const WORLD_PAD: f64 = 2000.0;

struct Canvas {
    /// The grid alone; strands are in `strands`.
    scene: Scene,
    /// Each strand's paint items and its box in world pixels, for culling.
    strands: Vec<Strand>,
    view: View,
    scroll: SmoothScroll,
    zoom: Zoom,
    last_frame: Option<Instant>,
    ready: bool,
    dark: bool,
    /// `bench`: scroll down a little every frame and time each one.
    bench: Option<Rc<RefCell<Bench>>>,
}

struct Strand {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    items: Vec<Item>,
}

/// Glows and outlines reach a little past a strand's box.
const STRAND_BLEED: f64 = 12.0;

#[derive(Default)]
struct Bench {
    frames: Vec<Instant>,
    build_ms: Vec<f64>,
    paint_ms: Vec<f64>,
}

const BENCH_FRAMES: usize = 600;

impl Bench {
    fn report(&self) {
        let stats = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
            format!(
                "median {:.2} p95 {:.2} max {:.2}",
                at(0.5),
                at(0.95),
                at(1.0)
            )
        };
        let gaps = self
            .frames
            .windows(2)
            .map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0)
            .collect();
        println!(
            "PARITY-BENCH frames {} | interval ms {} | build ms {} | paint ms {}",
            self.frames.len(),
            stats(gaps),
            stats(self.build_ms.clone()),
            stats(self.paint_ms.clone())
        );
    }
}

impl Canvas {
    fn new(f: Fixture) -> anyhow::Result<Self> {
        let doc = &f.document;
        let mut registry = Registry::default();
        registry.register_rows(doc.rows.clone());
        registry.register_operators(doc.operators.clone());
        let mut all = f.measures.clone();
        all.extend(f.scene.measures.iter().cloned());
        let measure = Table::new(&all);
        let layout = Layout {
            registry: &registry,
            measure: &measure,
            variables: &doc.variables,
            lists: &doc.lists,
            dicts: &[],
            definitions: &doc.definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        };
        let dark = f.mode == "dark";
        let icons = Icons::default();
        let painter = Painter {
            dark,
            registry: Some(&registry),
            measure: &measure,
            fonts: &f.scene.fonts,
            icons: &icons,
        };
        let (w, h) = (doc.width.unwrap_or(900.0), doc.height.unwrap_or(560.0));
        // Where the QML put the document origin in the window.
        let pan = (
            f.strands[0].x - f.strands[0].sx,
            f.strands[0].y - f.strands[0].sy,
        );
        let (ox, oy) = (WORLD_PAD, WORLD_PAD);
        let mut strands = vec![];
        let mut far = (0.0_f64, 0.0_f64);
        for s in &doc.strands {
            let (sx, sy) = (
                s["x"].as_f64().unwrap_or(0.0),
                s["y"].as_f64().unwrap_or(0.0),
            );
            let id = s["id"].as_str().unwrap_or("");
            let node = layout
                .strand(
                    id,
                    ox + sx,
                    oy + sy,
                    s["instructions"]
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or_default(),
                )
                .map_err(|e| anyhow::anyhow!("can't lay out {}", e.0))?;
            far = (far.0.max(node.x + node.w), far.1.max(node.y + node.h));
            let mut items = vec![];
            painter.paint(&node, 0.0, 0.0, &mut items);
            strands.push(Strand {
                x: node.x,
                y: node.y,
                w: node.w,
                h: node.h,
                items,
            });
        }
        let world = (far.0 + WORLD_PAD, far.1 + WORLD_PAD);
        let scene = Scene {
            width: w,
            height: h,
            dpr: 1.0,
            background: theme("canvas", dark).into(),
            items: vec![grid((ox, oy), world.0, world.1, dark)],
        };
        let view = View {
            content_x: ox - pan.0,
            content_y: oy - pan.1,
            content_width: world.0,
            content_height: world.1,
            width: w,
            height: h,
            ..View::default()
        };
        Ok(Self {
            scene,
            strands,
            view,
            scroll: SmoothScroll::default(),
            zoom: Zoom {
                world: Some(world),
                ..Zoom::default()
            },
            last_frame: None,
            ready: false,
            dark,
            bench: None,
        })
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, origin: (f64, f64), cx: &mut Context<Self>) {
        let (angle, pixel, touchpad) = match ev.delta {
            ScrollDelta::Lines(d) => (
                (f64::from(d.x) * 120.0, f64::from(d.y) * 120.0),
                (0.0, 0.0),
                false,
            ),
            ScrollDelta::Pixels(d) => {
                let (x, y) = (f64::from(d.x), f64::from(d.y));
                ((x * 12.0, y * 12.0), (x, y), true)
            }
        };
        let at = (
            f64::from(ev.position.x) - origin.0,
            f64::from(ev.position.y) - origin.1,
        );
        let wheel = Wheel {
            angle,
            pixel,
            touchpad,
            ctrl: ev.modifiers.control,
            at,
        };
        canvas_wheel(&mut self.scroll, &mut self.zoom, &mut self.view, &wheel);
        self.last_frame = None;
        cx.notify();
    }

    /// Advances glides by the time since the last frame.
    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f64());
        self.last_frame = Some(now);
        let moving = self.scroll.running() || self.zoom.glide.is_some();
        if self.zoom.glide.is_some() {
            self.zoom.tick(&mut self.view, dt * 1000.0);
        }
        if self.scroll.running() {
            self.scroll.tick(&mut self.view, dt);
        }
        if !moving {
            self.last_frame = None;
        }
        moving
    }
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tick() {
            window.request_animation_frame();
        }
        if let Some(bench) = &self.bench {
            let mut b = bench.borrow_mut();
            if b.frames.len() == BENCH_FRAMES {
                b.report();
                cx.quit();
            }
            b.frames.push(Instant::now());
            let room = self.view.content_height - self.view.height;
            self.view.content_y = (self.view.content_y + 9.0) % room.max(1.0);
            window.request_animation_frame();
        }
        let built = Instant::now();
        let (k, cx0, cy0) = (self.zoom.zoom, self.view.content_x, self.view.content_y);
        let mut items = self.scene.transformed(k, -cx0, -cy0);
        let (vx0, vy0) = (cx0 / k, cy0 / k);
        let (vx1, vy1) = (vx0 + self.view.width / k, vy0 + self.view.height / k);
        for s in &self.strands {
            let b = STRAND_BLEED;
            if s.x - b < vx1 && s.x + s.w + b > vx0 && s.y - b < vy1 && s.y + s.h + b > vy0 {
                items.extend(transform(&s.items, k, -cx0, -cy0));
            }
        }
        let shown = Scene {
            items,
            ..self.scene.clone()
        };
        let bench = self.bench.clone();
        if let Some(b) = &bench {
            b.borrow_mut()
                .build_ms
                .push(built.elapsed().as_secs_f64() * 1000.0);
        }
        let ready = !std::mem::replace(&mut self.ready, true);
        let dark = self.dark;
        div()
            .size_full()
            .bg(color(&shown.background, 1.0))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                this.on_scroll(ev, (0.0, 0.0), cx);
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let painted = Instant::now();
                        paint_scene(&shown, bounds.origin, window, cx);
                        let controls = Scene {
                            items: zoom_buttons(
                                f64::from(bounds.size.width),
                                f64::from(bounds.size.height),
                                dark,
                            ),
                            ..shown.clone()
                        };
                        paint_scene(&controls, bounds.origin, window, cx);
                        if let Some(b) = &bench {
                            b.borrow_mut()
                                .paint_ms
                                .push(painted.elapsed().as_secs_f64() * 1000.0);
                        }
                        if ready {
                            println!("PARITY-READY");
                        }
                    },
                )
                .size_full(),
            )
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: canvas <geometry fixture.json>"))?;
    let fixture: Fixture = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let mut canvas = Canvas::new(fixture)?;
    // `zoom=<z>` zooms about the middle of the view, without a glide, as the
    // parity scene's argument does.
    if let Some(z) =
        std::env::args().find_map(|a| a.strip_prefix("zoom=").and_then(|z| z.parse().ok()))
    {
        let at = (canvas.view.width / 2.0, canvas.view.height / 2.0);
        canvas
            .zoom
            .zoom_at(&mut canvas.view, &mut canvas.scroll, at, z, false, None);
    }
    if std::env::args().any(|a| a == "bench") {
        canvas.bench = Some(Rc::default());
    }
    let (w, h) = (canvas.scene.width, canvas.scene.height);
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(w as f32), px(h as f32)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui canvas".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |_, cx| cx.new(|_| canvas),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
