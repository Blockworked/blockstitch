//! Make a Block, live. Usage: definition <popups fixture.json> [state]
//! Opens the editor 760x620 in a 1000x800 window in one of the fixture's
//! states (an index, default 0), its popup open, and prints "PARITY-READY"
//! once painted. What it sends is printed as "PARITY-DEFINITION" lines.

use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::definition::{DefinitionEvent, StitchDefinition};
use blockstitch_gpui::load_fonts;
use blockstitch_view::definition::{Config, Definition, Popup};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    state: Value,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

fn text(st: &Value, k: &str) -> Option<String> {
    st.get(k).and_then(Value::as_str).map(str::to_string)
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("usage: definition <popups fixture.json> [state]"))?;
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
    let dark = text(&st, "mode").as_deref() == Some("dark");
    let (ww, wh) = (
        st.get("width").and_then(Value::as_f64).unwrap_or(1000.0),
        st.get("height").and_then(Value::as_f64).unwrap_or(800.0),
    );
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(ww as f32), px(wh as f32)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui make a block".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&measures)), fonts));
                let s = |k: &str| text(&st, k);
                let flag = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(true);
                let config = Config {
                    allow_defaults: flag("allowDefaults"),
                    allow_custom_color: flag("allowCustomColor"),
                    ..Config::default()
                };
                let mut d = Definition::new(config, 7);
                if let Some(def) = st.get("def") {
                    d.load(def);
                }
                if let Some(c) = s("color") {
                    d.color = c;
                }
                if let Some(i) = s("icon") {
                    d.icon = i;
                }
                if let Some(v) = s("identifier") {
                    d.identifier = v;
                }
                if let Some(v) = s("description") {
                    d.description = v;
                }
                let view = cx.new(|cx| {
                    let mut v = StitchDefinition::new(kit, d, (760.0, 620.0), (ww, wh), cx);
                    v.backdrop = Some(gpui::white());
                    match s("popup").as_deref() {
                        Some("appearance") => {
                            v.open_popup(Popup::Appearance);
                            if st.get("custom") == Some(&Value::Bool(true)) {
                                v.d.toggle_custom();
                            }
                        }
                        Some("icon") => {
                            v.open_popup(Popup::Icon);
                            v.d.icon_search = s("search").unwrap_or_default();
                        }
                        Some("inputs") => v.open_popup(Popup::Inputs),
                        Some("details") => v.open_popup(Popup::Details),
                        _ => {}
                    }
                    v
                });
                cx.subscribe(&view, |_, ev: &DefinitionEvent, _| {
                    println!("PARITY-DEFINITION {ev:?}")
                })
                .detach();
                window.on_next_frame(|window, _| {
                    window.on_next_frame(|_, _| println!("PARITY-READY"));
                });
                view
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
