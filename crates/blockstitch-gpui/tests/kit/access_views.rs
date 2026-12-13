//! Menus, lists, tabs, dialogs and labels in GPUI's accessibility tree.

use std::rc::Rc;

use blockstitch_gpui::controls::{Kit, StitchControl};
use blockstitch_gpui::dock::{DockTab, Edge, StitchDock};
use blockstitch_gpui::label::StitchLabel;
use blockstitch_gpui::list::{ListRow, StitchList};
use blockstitch_gpui::popups::{StitchDialog, StitchMenu};
use blockstitch_view::controls::Control;
use blockstitch_view::popups::{Dialog, MenuItem};
use gpui::{
    Context, Focusable, IntoElement, ParentElement, Render, TestAppContext, Window, div, point,
    prelude::*, px, size,
};

use crate::access::{focused, named, tree};

fn rows(t: &serde_json::Value, role: &str) -> Vec<serde_json::Value> {
    t["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter(|n| n["aria"]["role"] == role)
        .map(|n| n["aria"].clone())
        .collect()
}

#[gpui::test]
fn a_menu_announces_the_row_the_arrows_light(cx: &mut TestAppContext) {
    let items = vec![
        MenuItem {
            text: "Copy".into(),
            shortcut_text: "Ctrl+C".into(),
            enabled: true,
            ..Default::default()
        },
        MenuItem::separator(),
        MenuItem {
            text: "Delete".into(),
            enabled: false,
            ..Default::default()
        },
        MenuItem {
            text: "Rename".into(),
            enabled: true,
            ..Default::default()
        },
    ];
    let (_menu, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let mut m = StitchMenu::new(kit, items, point(px(10.0), px(10.0)), window, cx);
        m.accessible_name = Some("Block menu".into());
        m
    });
    cx.simulate_accessibility_activation();
    let t = tree(cx);
    assert_eq!(focused(&t)["role"], "Menu");
    assert_eq!(focused(&t)["label"], "Block menu");
    let items = rows(&t, "MenuItem");
    assert_eq!(items.len(), 3, "a divider is no row");
    assert_eq!(items[0]["keyboard_shortcut"], "Ctrl+C");
    assert_eq!(items[0]["size_of_set"], 3);
    let delete = named(&t, "MenuItem", "Delete").unwrap();
    assert!(delete["aria"].get("on_action").is_none());
    cx.simulate_keystrokes("down");
    assert_eq!(focused(&tree(cx))["label"], "Copy");
    cx.simulate_keystrokes("down");
    assert_eq!(
        focused(&tree(cx))["label"],
        "Rename",
        "the arrows skip Delete"
    );
}

#[gpui::test]
fn a_list_reads_its_current_row(cx: &mut TestAppContext) {
    let (list, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let mut l = StitchList::new(
            kit,
            vec![
                ListRow::placeholder("Pick a language"),
                ListRow {
                    detail: "92.0%".into(),
                    ..ListRow::new("Deutsch")
                },
            ],
            (300.0, 210.0),
            cx,
        );
        l.accessible_name = Some("Language".into());
        l
    });
    cx.simulate_accessibility_activation();
    list.update_in(cx, |l, window, cx| l.focus(window, cx));
    let t = tree(cx);
    assert_eq!(focused(&t)["role"], "ListBox");
    assert_eq!(focused(&t)["label"], "Language");
    cx.simulate_keystrokes("down");
    let f = focused(&tree(cx));
    assert_eq!(f["role"], "ListBoxOption");
    assert_eq!(f["label"], "Deutsch");
    assert_eq!(f["description"], "92.0%");
    assert_eq!(f["selected"], true);
}

struct Panel;

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui::test]
fn dock_tabs_are_tabs(cx: &mut TestAppContext) {
    let (_dock, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, false, None, vec![]));
        let tabs = ["Assets", "Log"]
            .into_iter()
            .map(|t| DockTab {
                title: t.into(),
                icon: "folder".into(),
                badge: None,
                panel: cx.new(|_| Panel).into(),
            })
            .collect();
        StitchDock::new(kit, Edge::Bottom, tabs)
    });
    cx.simulate_resize(size(px(600.0), px(400.0)));
    cx.simulate_accessibility_activation();
    let t = tree(cx);
    assert_eq!(rows(&t, "TabList").len(), 1);
    let assets = named(&t, "Tab", "Assets").unwrap();
    assert_eq!(assets["aria"]["selected"], true);
    assert_eq!(named(&t, "Tab", "Log").unwrap()["aria"]["selected"], false);
}

#[gpui::test]
fn a_dialog_is_named_by_its_title(cx: &mut TestAppContext) {
    let (dialog, cx) = cx.add_window_view(|window, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let control: Control = serde_json::from_value(
            serde_json::json!({"type": "field", "props": {"placeholderText": "Title"}}),
        )
        .unwrap();
        let k = kit.clone();
        let c = cx.new(|cx| StitchControl::new(control, k, window, cx));
        let spec = Dialog {
            title: "New macro".into(),
            show_close: true,
            width: 380.0,
            content_height: 34.0,
            buttons: vec![("Create".into(), true), ("Cancel".into(), false)],
        };
        StitchDialog::new(kit, spec, c.into(), window, cx)
    });
    cx.simulate_accessibility_activation();
    dialog.update(cx, |d, cx| d.set_button_enabled(0, false, cx));
    let t = tree(cx);
    assert_eq!(focused(&t)["role"], "Dialog");
    assert_eq!(focused(&t)["label"], "New macro");
    assert!(named(&t, "Heading", "New macro").is_some());
    assert!(named(&t, "Button", "Close").is_some());
    assert!(named(&t, "TextInput", "Title").is_some());
    let create = named(&t, "Button", "Create").unwrap();
    assert!(
        create["aria"].get("on_action").is_none_or(|a| !a
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "Click"))
    );
    let close = dialog.read_with(cx, |d, _| d.close_button()).unwrap();
    close.update(cx, |c, cx| {
        c.set_accessible_name(Some("Schliessen".into()), cx)
    });
    assert!(named(&tree(cx), "Button", "Schliessen").is_some());
    let _ = dialog.read_with(cx, |d, cx| d.focus_handle(cx));
}

struct Labels {
    kit: Kit,
}

impl Render for Labels {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(StitchLabel::new(&self.kit, "General").heading("title", 2))
            .child(StitchLabel::new(&self.kit, "Runs at login").id("hint"))
            .child(StitchLabel::new(&self.kit, "Not exposed"))
    }
}

#[gpui::test]
fn labels_with_an_id_are_text_and_headings(cx: &mut TestAppContext) {
    let (_view, cx) = cx.add_window_view(|_, cx| Labels {
        kit: Kit::new(cx, true, None, vec![]),
    });
    cx.simulate_accessibility_activation();
    let t = tree(cx);
    let h = named(&t, "Heading", "General").unwrap();
    assert_eq!(h["aria"]["level"], 2);
    assert!(named(&t, "Label", "Runs at login").is_some());
    assert!(named(&t, "Label", "Not exposed").is_none());
}

#[gpui::test]
fn a_progress_bar_reports_its_percent(cx: &mut TestAppContext) {
    let (bar, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let mut p = blockstitch_gpui::progress::StitchProgress::new(kit, Some(0.25), 100.0);
        p.accessible_name = Some("Downloading".into());
        p.duration_scale = 0.0;
        p
    });
    cx.simulate_accessibility_activation();
    let t = tree(cx);
    let p = named(&t, "ProgressIndicator", "Downloading").unwrap();
    assert_eq!(p["aria"]["numeric_value"], 25.0);
    bar.update(cx, |b, cx| b.set_value(None, cx));
    let t = tree(cx);
    let p = named(&t, "ProgressIndicator", "Downloading").unwrap();
    assert!(p["aria"].get("numeric_value").is_none());
}

#[gpui::test]
fn block_dialogs_expose_their_painted_buttons(cx: &mut TestAppContext) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");
    let states: Vec<serde_json::Value> = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/dialogs-paint/states.json")).unwrap(),
    )
    .unwrap();
    #[derive(serde::Deserialize)]
    struct Shown {
        fonts: Vec<blockstitch_view::paint::FontMetrics>,
        measures: Vec<blockstitch_view::measure::Measured>,
    }
    let shown: Vec<Shown> = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/fixtures/dialogs-paint/paint.json")).unwrap(),
    )
    .unwrap();
    let (mut measures, mut fonts) = (vec![], vec![]);
    for s in shown {
        measures.extend(s.measures);
        fonts.extend(s.fonts);
    }
    let mut buttons = 0;
    for st in &states {
        let (ww, wh) = (900.0, 700.0);
        let st = st.clone();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let table = blockstitch_view::measure::Table::new(&measures);
            let kit = Rc::new(Kit::new(cx, true, Some(table), fonts.clone()));
            blockstitch_gpui::dialog::StitchDialog::new(
                kit,
                crate::dialog_state::dialog(&st),
                (ww, wh),
                cx,
            )
        });
        cx.simulate_resize(size(px(ww as f32), px(wh as f32)));
        cx.simulate_accessibility_activation();
        let t = tree(cx);
        if !view.read_with(cx, |d, _| d.dialog.visible) {
            continue;
        }
        assert_eq!(rows(&t, "Dialog").len(), 1, "{st}");
        for b in rows(&t, "Button") {
            assert!(
                !b["label"].as_str().unwrap_or_default().is_empty(),
                "every button has a name: {st}"
            );
            buttons += 1;
        }
    }
    assert!(buttons > 0);
}

#[gpui::test]
fn the_canvas_reads_strands_and_blocks(cx: &mut TestAppContext) {
    use crate::host::ToyHost;
    cx.update(|cx| blockstitch_gpui::load_fonts(cx).unwrap());
    let (root, cx) = cx.add_window_view(|window, cx| ToyHost::new(false, window, cx));
    cx.simulate_resize(size(px(1120.0), px(640.0)));
    cx.update(|window, _| window.activate_window());
    cx.simulate_accessibility_activation();
    let canvas = cx.update(|_, cx| root.read(cx).editor.read(cx).canvas.clone());
    let entries = canvas.read_with(cx, |c, _| c.block_entries());
    let labels: Vec<(&str, usize)> = entries
        .iter()
        .map(|e| (e.label.as_str(), e.level))
        .collect();
    assert_eq!(
        labels,
        [("when started", 1), ("repeat 3", 1), ("say Hello!", 2)]
    );
    let t = tree(cx);
    let list = named(&t, "List", "when started").expect("the strand is a list");
    assert_eq!(list["children"].as_array().unwrap().len(), 3);
    let say = rows(&t, "ListItem")
        .into_iter()
        .filter(|n| n["label"] == "say Hello!")
        .map(|n| n["level"].clone())
        .collect::<Vec<_>>();
    assert!(say.contains(&serde_json::json!(2)), "{say:?}");
    assert!(named(&t, "Group", "Blocks").is_some());
    // The palette's entries are there too, by their text.
    assert!(rows(&t, "ListItem").len() > 3);

    // Down walks the blocks in reading order and reports each as focused.
    cx.update(|window, cx| window.focus(&canvas.focus_handle(cx), cx));
    cx.simulate_keystrokes("down");
    assert_eq!(focused(&tree(cx))["label"], "when started");
    cx.simulate_keystrokes("down down");
    let f = focused(&tree(cx));
    assert_eq!(f["label"], "say Hello!");
    assert_eq!(f["selected"], true);
    cx.simulate_keystrokes("home");
    assert_eq!(
        canvas.read_with(cx, |c, _| c.current_block().map(str::to_owned)),
        Some(entries[0].id.clone())
    );
    // The keyboard's block shows a ring; a press doesn't.
    let ring = |cx: &mut gpui::VisualTestContext| {
        canvas.read_with(cx, |c, _| {
            c.items().iter().any(|i| matches!(i, blockstitch_view::scene::Item::Rect { border_width, .. } if *border_width == 2.0))
        })
    };
    assert!(ring(cx));
    canvas.update(cx, |c, cx| c.set_current_block(Some(&entries[2].id), cx));
    assert_eq!(
        canvas.read_with(cx, |c, _| c.current_block().map(str::to_owned)),
        Some(entries[2].id.clone())
    );
}

#[gpui::test]
fn palette_headings_are_read_before_their_blocks(cx: &mut TestAppContext) {
    use crate::host::ToyHost;
    cx.update(|cx| blockstitch_gpui::load_fonts(cx).unwrap());
    let (_root, cx) = cx.add_window_view(|window, cx| ToyHost::new(false, window, cx));
    cx.simulate_resize(size(px(1120.0), px(640.0)));
    cx.simulate_accessibility_activation();
    let t = tree(cx);
    let heads: Vec<(String, i64)> = rows(&t, "Heading")
        .into_iter()
        .map(|h| {
            (
                h["label"].as_str().unwrap_or_default().to_owned(),
                h["level"].as_i64().unwrap_or(0),
            )
        })
        .collect();
    assert!(heads.contains(&("Events".into(), 1)), "{heads:?}");
    assert!(heads.contains(&("Variables".into(), 2)), "{heads:?}");
    // In the palette's children, "Events" comes before the first block.
    let nodes = t["nodes"].as_object().unwrap();
    let palette = nodes
        .values()
        .find(|n| {
            n["children"].as_array().is_some_and(|c| {
                c.iter()
                    .any(|k| nodes[k.as_str().unwrap()]["aria"]["label"] == "Events")
            })
        })
        .expect("a node holds the headings");
    let roles: Vec<(String, String)> = palette["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            let a = &nodes[k.as_str().unwrap()]["aria"];
            (
                a["role"].as_str().unwrap_or_default().to_owned(),
                a["label"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    let events = roles.iter().position(|(_, l)| l == "Events").unwrap();
    let first_block = roles.iter().position(|(r, _)| r == "ListItem").unwrap();
    assert!(events < first_block, "{roles:?}");
}

#[gpui::test]
fn block_slots_are_read_inside_their_block(cx: &mut TestAppContext) {
    use crate::host::ToyHost;
    cx.update(|cx| blockstitch_gpui::load_fonts(cx).unwrap());
    let (root, cx) = cx.add_window_view(|window, cx| ToyHost::new(false, window, cx));
    cx.simulate_resize(size(px(1120.0), px(640.0)));
    cx.simulate_accessibility_activation();
    let canvas = cx.update(|_, cx| root.read(cx).editor.read(cx).canvas.clone());
    let entries = canvas.read_with(cx, |c, _| c.block_entries());
    let say = entries.iter().find(|e| e.label == "say Hello!").unwrap();
    let slots: Vec<(String, String)> = say
        .slots
        .iter()
        .map(|s| (s.name.clone(), s.value.clone()))
        .collect();
    assert_eq!(slots, [("say".to_owned(), "Hello!".to_owned())]);
    let repeat = entries.iter().find(|e| e.label == "repeat 3").unwrap();
    assert_eq!(repeat.slots.len(), 1, "the say block's slot stays its own");
    let t = tree(cx);
    let nodes = t["nodes"].as_object().unwrap();
    let (_, block) = nodes
        .iter()
        .find(|(_, n)| {
            n["aria"]["role"] == "ListItem"
                && n["aria"]["label"] == "say Hello!"
                && n["aria"]["level"] == 2
        })
        .expect("the canvas's say block, not the palette's");
    let kids: Vec<&serde_json::Value> = block["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| &nodes[k.as_str().unwrap()]["aria"])
        .collect();
    assert_eq!(kids.len(), 1);
    assert_eq!(kids[0]["label"], "say");
    assert_eq!(kids[0]["value"], "Hello!");

    // Enter on the keyboard's block edits its first slot.
    cx.update(|window, _| window.activate_window());
    cx.update(|window, cx| window.focus(&canvas.focus_handle(cx), cx));
    cx.simulate_keystrokes("down down down");
    assert_eq!(
        canvas.read_with(cx, |c, _| c.current_block().map(str::to_owned)),
        Some(say.id.clone())
    );
    assert!(canvas.read_with(cx, |c, _| c.typing_state()).is_none());
    cx.simulate_keystrokes("enter");
    let typing = canvas.read_with(cx, |c, _| c.typing_state());
    assert_eq!(typing.map(|t| t.2), Some("Hello!".to_owned()));
}
