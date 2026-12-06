//! The palette panel, live. Usage: palette <palette-paint fixture.json> [state]
//! Opens the fixture's config in one of its recorded states (an index into
//! `states`, default 0) and prints "PARITY-READY" once painted. Drags and
//! actions are printed as "PARITY-PALETTE" lines.

use std::rc::Rc;

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::load_fonts;
use blockstitch_gpui::palette::{PaletteEvent, StitchPalette};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::palette::Config;
use blockstitch_view::palette_panel::Trash;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Dump {
    states: Vec<Shown>,
    document: Document,
}
#[derive(Deserialize)]
struct Shown {
    state: Value,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}
#[derive(Deserialize)]
struct Document {
    config: Config,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("usage: palette <palette-paint fixture.json> [state]"))?;
    let index: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(0);
    let dump: Dump = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let st = dump.states[index].state.clone();
    let s = |k: &str| st.get(k).and_then(Value::as_str).map(str::to_string);
    let dark = s("mode").as_deref() == Some("dark");
    let (layout, category, search, trash) = (s("layout"), s("category"), s("search"), s("trash"));
    let flyout_open = st.get("flyoutOpen").and_then(Value::as_bool) == Some(true);
    let mut registry = Registry::default();
    registry.register_rows(dump.document.rows.clone());
    registry.register_operators(dump.document.operators.clone());
    let registry = Rc::new(registry);
    let measures: Vec<Measured> = dump
        .states
        .iter()
        .flat_map(|s| s.measures.clone())
        .collect();
    let mut fonts: Vec<FontMetrics> = vec![];
    for f in dump.states.iter().flat_map(|s| s.fonts.iter()) {
        if !fonts
            .iter()
            .any(|g| g.size == f.size && g.weight == f.weight)
        {
            fonts.push(*f);
        }
    }
    let config = dump.document.config.clone();
    let w = st.get("width").and_then(Value::as_f64).unwrap_or(318.0);
    let h = st.get("height").and_then(Value::as_f64).unwrap_or(700.0);
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(w as f32), px(h as f32)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui palette".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&measures)), fonts));
                let palette = cx.new(|cx| {
                    let mut p = StitchPalette::new(kit, registry, config, window, cx);
                    p.set_layout(layout.as_deref().unwrap_or("rail"), cx);
                    p.state.width = w;
                    p.state.height = h;
                    p.state.flyout_open = flyout_open;
                    if let Some(c) = &category {
                        p.set_category(c, cx);
                    }
                    if let Some(q) = &search {
                        p.set_search(q, cx);
                    }
                    p.set_trash(
                        match trash.as_deref() {
                            Some("active") => Trash::Active,
                            Some("armed") => Trash::Armed,
                            _ => Trash::Off,
                        },
                        cx,
                    );
                    p
                });
                cx.subscribe(&palette, |_, ev: &PaletteEvent, _| match ev {
                    PaletteEvent::DragStarted {
                        spec, at, offset, ..
                    } => {
                        println!("PARITY-PALETTE drag {spec} at {at:?} offset {offset:?}")
                    }
                    PaletteEvent::DragMoved(_) => {}
                    other => println!("PARITY-PALETTE {other:?}"),
                })
                .detach();
                window.on_next_frame(|window, _| {
                    window.on_next_frame(|_, _| println!("PARITY-READY"));
                });
                palette
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
