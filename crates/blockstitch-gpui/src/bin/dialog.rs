//! A dialog, live. Usage: dialog <paint fixture.json> [state]
//! Opens a state of the fixture (an index, default 0) over the window color
//! and prints "PARITY-READY" once painted. Each signal it emits is printed
//! as a "PARITY-DIALOG" line.

use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::dialog::{DialogEvent, StitchDialog};
use blockstitch_gpui::load_fonts;
use blockstitch_view::dialogs::{Dialog, Kind, SettingsField};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use gpui::{
    App, Bounds, Context, Entity, Render, TitlebarOptions, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, size,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    state: Value,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

struct Host {
    dialog: Entity<StitchDialog>,
    background: gpui::Hsla,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(self.background)
            .child(self.dialog.clone())
    }
}

/// The dialog a state of `dialogs-paint/states.json` opens.
fn open(st: &Value) -> Dialog {
    let s = |k: &str| st.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
    match s("dialog").as_str() {
        "name" => {
            let mut d = Dialog::name(&s("noun"), &s("rename"), &s("placeholder"));
            if !s("error").is_empty() {
                d.fail(&s("error"));
            }
            d
        }
        "text" => Dialog::text(&s("text"), b("monospace"), b("readOnly")),
        "settings" => {
            let fields = st["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .map(SettingsField::from_json)
                .collect();
            let values = st["values"].as_object().cloned().unwrap_or_default();
            let mut d = Dialog::settings(fields, values);
            if let Kind::Settings { error, .. } = &mut d.kind {
                *error = s("error");
            }
            d
        }
        _ => Dialog::new(Kind::Screen {
            title: s("title"),
            description: s("description"),
            fields: (1..=st["fields"].as_u64().unwrap_or(0))
                .map(|i| format!("Field {i}"))
                .collect(),
        }),
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("usage: dialog <paint fixture.json> [state]"))?;
    let index: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(0);
    let shown: Vec<Shown> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let st = shown[index].state.clone();
    let measures: Vec<Measured> = shown.iter().flat_map(|s| s.measures.clone()).collect();
    let mut fonts: Vec<FontMetrics> = vec![];
    for f in shown.iter().flat_map(|s| s.fonts.iter()) {
        if !fonts
            .iter()
            .any(|g| g.size == f.size && g.weight == f.weight && g.mono == f.mono)
        {
            fonts.push(*f);
        }
    }
    let dark = st.get("mode").and_then(Value::as_str) == Some("dark");
    let ww = st.get("width").and_then(Value::as_f64).unwrap_or(900.0);
    let wh = st.get("height").and_then(Value::as_f64).unwrap_or(700.0);
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(ww as f32), px(wh as f32)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui dialog".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&measures)), fonts));
                let background = kit.c("window");
                let dialog = cx.new(|cx| StitchDialog::new(kit, open(&st), (ww, wh), cx));
                cx.subscribe(&dialog, |_, ev: &DialogEvent, _| {
                    let DialogEvent::Signal(s) = ev;
                    println!("PARITY-DIALOG {s:?}");
                })
                .detach();
                window.on_next_frame(|window, _| {
                    window.on_next_frame(|_, _| println!("PARITY-READY"));
                });
                cx.new(|_| Host { dialog, background })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
