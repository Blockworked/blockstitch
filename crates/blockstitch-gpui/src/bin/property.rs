//! The property form, live. Usage: property <paint fixture.json> <fields.json> [state]
//! Shows a state of the fixture (an index, default 0) at (10, 10) in a
//! 480x800 window on the panel color, and prints "PARITY-READY" once
//! painted. Each record it reports is printed as a "PARITY-PROPERTY" line
//! and taken, as a host would.

use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::load_fonts;
use blockstitch_gpui::property_form::{PropertyEvent, StitchPropertyForm};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::property_form::{Input, PropertyForm, What};
use gpui::{
    App, Bounds, Context, Entity, Render, TitlebarOptions, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, size,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

struct Host {
    form: Entity<StitchPropertyForm>,
    background: gpui::Hsla,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(self.background).child(
            div()
                .absolute()
                .left(px(10.0))
                .top(px(10.0))
                .child(self.form.clone()),
        )
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = || anyhow::anyhow!("usage: property <paint fixture.json> <fields.json> [state]");
    let path = args.next().ok_or_else(usage)?;
    let fields_path = args.next().ok_or_else(usage)?;
    let index: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(0);
    let shown: Vec<Shown> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let states: Vec<Value> = {
        let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        all.into_iter().map(|s| s["state"].clone()).collect()
    };
    let st = states[index].clone();
    let all_fields: Value = serde_json::from_str(&std::fs::read_to_string(&fields_path)?)?;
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
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(480.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui property form".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&measures)), fonts));
                let background = kit.c("panel");
                let fields = all_fields[st["fields"].as_str().unwrap_or("light")]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let mut f = PropertyForm::new(fields, st.get("value").cloned().unwrap_or_default());
                f.label_width = st.get("labelWidth").and_then(Value::as_f64).unwrap_or(78.0);
                f.groups = st
                    .get("groups")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for l in st
                    .get("flip")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    f.flip(l.as_str().unwrap_or(""));
                }
                let w = st.get("width").and_then(Value::as_f64).unwrap_or(400.0);
                let form = cx.new(|_| StitchPropertyForm::new(kit, f, w));
                form.update(cx, |v, _| {
                    for name in st
                        .get("closeNested")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        let key = format!("/{}", name.as_str().unwrap_or(""));
                        let paint = v.paint();
                        if let Some((_, t)) = paint
                            .headings
                            .iter()
                            .find(|(_, t)| t.what == What::Nest(key.clone()))
                        {
                            v.form.input(t, Input::Click);
                        }
                    }
                });
                cx.subscribe(&form, |v, ev: &PropertyEvent, cx| {
                    let PropertyEvent::Changed(next) = ev;
                    println!("PARITY-PROPERTY {next}");
                    v.update(cx, |v, cx| {
                        v.form.value = next.clone();
                        cx.notify();
                    });
                })
                .detach();
                window.on_next_frame(|window, _| {
                    window.on_next_frame(|_, _| println!("PARITY-READY"));
                });
                cx.new(|_| Host { form, background })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
