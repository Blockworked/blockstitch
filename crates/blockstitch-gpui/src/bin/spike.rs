//! G0 spike: paints a scene dumped from the QML canvas with GPUI.
//! Usage: spike <scene.json>. Prints "PARITY-READY" after its first frame.

use std::sync::atomic::{AtomicBool, Ordering};

use blockstitch_gpui::{color, load_fonts, paint_scene, scene::Scene};
use gpui::{
    App, Bounds, Context, Render, TitlebarOptions, Window, WindowBounds, WindowOptions, canvas,
    div, prelude::*, px, size,
};

static READY: AtomicBool = AtomicBool::new(false);

struct Spike {
    scene: Scene,
}

impl Render for Spike {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let scene = self.scene.clone();
        div().size_full().bg(color(&scene.background, 1.0)).child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    paint_scene(&scene, bounds.origin, window, cx);
                    if !READY.swap(true, Ordering::SeqCst) {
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
        .ok_or_else(|| anyhow::anyhow!("usage: spike <scene.json>"))?;
    let scene: Scene = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(
            None,
            size(px(scene.width as f32), px(scene.height as f32)),
            cx,
        );
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui parity".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |_, cx| cx.new(|_| Spike { scene }),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
