//! G4: an editable canvas. Opens a geometry fixture (tests/parity/fixtures/
//! geometry) and plays the host: every edit the canvas sends is applied to
//! the JSON document and handed back.
//! Usage: editor <fixture.json> [light] [drag=fx,fy,tx,ty] [type=x,y,text]
//!        [menu=x,y]
//! `drag=` presses at (fx, fy) and moves to (tx, ty) without letting go, then
//! prints "PARITY-READY", for a screenshot mid-drag. `type=` clicks the field
//! at (x, y), selects all and types `text` without committing, for a shot.
//! `menu=` right-clicks at (x, y) and leaves the menu open.

use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::load_fonts;
use blockstitch_gpui::popups::Pointer;
use blockstitch_view::collections::CollectionEdit;
use blockstitch_view::comments::NoteEdit;
use blockstitch_view::drag::{self, Edit};
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::menus::{HostItem, MenuSetup};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::value_drag;
use gpui::EntityInputHandler;
use gpui::{
    App, Bounds, MouseButton, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Fixture {
    strands: Vec<StrandAt>,
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Doc,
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
struct Doc {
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
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: editor <geometry fixture.json> [light]"))?;
    let f: Fixture = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let dark = !std::env::args().any(|a| a == "light");
    let mut registry = Registry::default();
    registry.register_rows(f.document.rows.clone());
    registry.register_operators(f.document.operators.clone());
    let registry = Rc::new(registry);
    let mut measures = f.measures.clone();
    measures.extend(f.scene.measures.iter().cloned());
    let origin = (
        f.strands[0].x - f.strands[0].sx,
        f.strands[0].y - f.strands[0].sy,
    );
    let doc = Document {
        strands: f.document.strands,
        variables: f.document.variables,
        lists: f.document.lists,
        definitions: f.document.definitions,
        ..Default::default()
    };
    let fonts = f.scene.fonts;
    let held: Option<Vec<f64>> = std::env::args().find_map(|a| {
        a.strip_prefix("drag=")
            .map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect())
    });
    let typed: Option<(f64, f64, String)> = std::env::args().find_map(|a| {
        let mut parts = a.strip_prefix("type=")?.splitn(3, ',');
        let x = parts.next()?.parse().ok()?;
        let y = parts.next()?.parse().ok()?;
        Some((x, y, parts.next()?.to_string()))
    });
    let menu_at: Option<Vec<f64>> = std::env::args().find_map(|a| {
        a.strip_prefix("menu=")
            .map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect())
    });
    gpui_platform::application().run(move |cx: &mut App| {
        load_fonts(cx).expect("bundled fonts");
        let bounds = Bounds::centered(None, size(px(900.0), px(560.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("blockstitch-gpui editor".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&measures)), fonts));
                let canvas = cx.new(|cx| {
                    let mut c = StitchCanvas::new(kit, registry, doc, (900.0, 560.0), origin, cx);
                    // A host entry, as Blockwork adds its own.
                    c.set_menu_setup(MenuSetup {
                        block_menu: vec![HostItem {
                            id: "run".into(),
                            icon: "play".into(),
                            text: "Run strand".into(),
                            danger: false,
                        }],
                        ..Default::default()
                    });
                    c
                });
                let mut next = 0;
                cx.subscribe(&canvas, move |canvas, ev: &CanvasEvent, cx| {
                    let edit = match ev {
                        CanvasEvent::Palette(edit) => {
                            println!(
                                "PARITY-PALETTE-EDIT {}",
                                serde_json::to_string(edit).unwrap()
                            );
                            return;
                        }
                        CanvasEvent::Edit(edit) => edit,
                        CanvasEvent::BreakpointClicked(_) | CanvasEvent::MarkClicked(_)
                        | CanvasEvent::PaletteDragStarted { .. }
                        | CanvasEvent::PaletteDragMoved(_)
                        | CanvasEvent::PaletteDragEnded(_)
                        | CanvasEvent::PaletteDragCanceled
                        | CanvasEvent::RunBranchRequested { .. }
            | CanvasEvent::PieceActionRequested { .. }
            | CanvasEvent::PickRequested(_) => return,
                        CanvasEvent::Trash(edit) => {
                            println!("PARITY-TRASH {}", serde_json::to_string(edit).unwrap());
                            return;
                        }
                        CanvasEvent::KeyCaptureRequested(location) => {
                            println!("PARITY-KEY-CAPTURE {}", serde_json::to_string(location).unwrap());
                            return;
                        }
                        CanvasEvent::InstructionEdited(edit) => {
                            println!("PARITY-INSTRUCTION-EDIT {}", serde_json::json!({
                                "strand": edit.strand, "path": edit.path, "instruction": edit.instruction,
                            }));
                            return;
                        }
                        CanvasEvent::Collection(edit) => {
                            println!("PARITY-COLLECTION {}", serde_json::to_string(edit).unwrap());
                            let edit = edit.clone();
                            canvas.update(cx, |c, cx| {
                                let mut doc = c.document().clone();
                                apply_collection(&mut doc, edit);
                                c.set_document(doc);
                                cx.notify();
                            });
                            return;
                        }
                        CanvasEvent::Note(edit) => {
                            println!("PARITY-NOTE {}", serde_json::to_string(edit).unwrap());
                            let edit = edit.clone();
                            canvas.update(cx, |c, cx| {
                                let mut doc = c.document().clone();
                                for n in &mut doc.comments {
                                    match &edit {
                                        NoteEdit::CommentMoved { comment, x, y }
                                            if &n.id == comment =>
                                        {
                                            (n.x, n.y) = (*x, *y);
                                        }
                                        NoteEdit::CommentCollapseChanged { comment, collapsed }
                                            if &n.id == comment =>
                                        {
                                            n.collapsed = *collapsed;
                                        }
                                        NoteEdit::CommentEdited { comment, text }
                                            if &n.id == comment =>
                                        {
                                            n.text = text.clone();
                                        }
                                        _ => {}
                                    }
                                }
                                c.set_document(doc);
                                cx.notify();
                            });
                            return;
                        }
                        CanvasEvent::Menu(sent) => {
                            println!("PARITY-MENU {}", serde_json::to_string(sent).unwrap());
                            return;
                        }
                        CanvasEvent::Value(edit) => {
                            println!("PARITY-VALUE-EDIT {}", serde_json::to_string(edit).unwrap());
                            let edit = edit.clone();
                            canvas.update(cx, |c, cx| {
                                let mut doc = c.document().clone();
                                if value_drag::apply(&c.layout(), &mut doc.strands, &edit) {
                                    c.set_document(doc);
                                }
                                cx.notify();
                            });
                            return;
                        }
                    };
                    println!("PARITY-EDIT {}", serde_json::to_string(edit).unwrap());
                    if matches!(edit, Edit::Outside { .. }) {
                        return;
                    }
                    canvas.update(cx, |c, cx| {
                        let mut doc = c.document().clone();
                        next += 1;
                        let applied =
                            drag::apply(&c.layout(), &mut doc.strands, edit, || format!("s{next}"));
                        if applied {
                            c.set_document(doc);
                        }
                        cx.notify();
                    });
                })
                .detach();
                if let Some(&[x, y]) = menu_at.as_deref() {
                    let c = canvas.clone();
                    window.on_next_frame(move |window, cx| {
                        c.update(cx, |c, cx| {
                            for p in [
                                Pointer::Down {
                                    at: (x, y),
                                    inside: true,
                                    count: 1,
                                    button: MouseButton::Right,
                                },
                                Pointer::Up {
                                    at: (x, y),
                                    inside: true,
                                    button: MouseButton::Right,
                                },
                            ] {
                                c.pointer(&p, window, cx);
                            }
                        });
                        window.on_next_frame(|window, _| {
                            window.on_next_frame(|_, _| println!("PARITY-READY"));
                        });
                    });
                }
                if let Some((x, y, text)) = typed.clone() {
                    let c = canvas.clone();
                    window.on_next_frame(move |window, cx| {
                        c.update(cx, |c, cx| {
                            // A triple click selects all, then the text replaces it.
                            let down = Pointer::Down {
                                at: (x, y),
                                inside: true,
                                count: 3,
                                button: MouseButton::Left,
                            };
                            c.pointer(&down, window, cx);
                            let up = Pointer::Up {
                                at: (x, y),
                                inside: true,
                                button: MouseButton::Left,
                            };
                            c.pointer(&up, window, cx);
                            c.replace_text_in_range(None, &text, window, cx);
                        });
                        window.on_next_frame(|window, _| {
                            window.on_next_frame(|_, _| println!("PARITY-READY"));
                        });
                    });
                }
                if let Some(&[fx, fy, tx, ty]) = held.as_deref() {
                    let c = canvas.clone();
                    window.on_next_frame(move |window, cx| {
                        c.update(cx, |c, cx| {
                            // The shot shows where the gap ends up.
                            c.set_duration_scale(0.0);
                            let down = Pointer::Down {
                                at: (fx, fy),
                                inside: true,
                                count: 1,
                                button: MouseButton::Left,
                            };
                            c.pointer(&down, window, cx);
                            for i in 1..=8 {
                                let t = f64::from(i) / 8.0;
                                let at = (fx + (tx - fx) * t, fy + (ty - fy) * t);
                                c.pointer(&Pointer::Move { at, inside: true }, window, cx);
                            }
                        });
                        window.on_next_frame(|window, _| {
                            window.on_next_frame(|_, _| println!("PARITY-READY"));
                        });
                    });
                }
                canvas
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

/// A host's side of a card's edit.
fn apply_collection(doc: &mut Document, edit: CollectionEdit) {
    match edit {
        CollectionEdit::ListItemsEdited { name, items } => {
            if let Some(l) = doc.list_editors.iter_mut().find(|l| l.name == name) {
                l.items = items;
            }
        }
        CollectionEdit::DictEntriesEdited { name, entries } => {
            if let Some(d) = doc.dict_editors.iter_mut().find(|d| d.name == name) {
                d.entries = entries;
            }
        }
        CollectionEdit::ListEditorStateChanged {
            name,
            visible,
            x,
            y,
        } => {
            if let Some(l) = doc.list_editors.iter_mut().find(|l| l.name == name) {
                (l.editor_visible, l.editor_x, l.editor_y) = (visible, Some(x), Some(y));
            }
        }
        CollectionEdit::DictEditorStateChanged {
            name,
            visible,
            x,
            y,
        } => {
            if let Some(d) = doc.dict_editors.iter_mut().find(|d| d.name == name) {
                (d.editor_visible, d.editor_x, d.editor_y) = (visible, Some(x), Some(y));
            }
        }
    }
}
