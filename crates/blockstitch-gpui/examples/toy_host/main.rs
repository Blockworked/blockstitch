//! hosting.md's toy host on GPUI: a palette and a canvas over a real
//! `blockstitch-core` document. Ctrl+Z undoes, Ctrl+Shift+Z or Ctrl+Y redoes.
//! Run: cargo run --example toy_host [light] [ready]

mod host;

use blockstitch_gpui::load_fonts;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

use host::ToyHost;

fn main() {
    let dark = !std::env::args().any(|a| a == "light");
    // For tests/parity/capture.sh: say when the first frame is up.
    let ready = std::env::args().any(|a| a == "ready");
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(1120.0), px(640.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch toy host".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                if ready {
                    window.on_next_frame(|window, _| {
                        window.on_next_frame(|_, _| println!("PARITY-READY"));
                    });
                }
                cx.new(|cx| ToyHost::new(dark, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
