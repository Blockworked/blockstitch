//! Comment text and text boxes on GPUI's test platform: every click and key
//! of `tests/parity/area.sh` must leave the cursor, selection and text where
//! Qt left them, and send what the QML canvas sent. Qt's cursor rectangles
//! stand in for text measuring, as in the view crate's area test.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::comments::Comment;
use blockstitch_view::measure::Table;
use blockstitch_view::measure::{Measured, NORMAL};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use gpui::{Focusable, Modifiers, TestAppContext, point, px, size};
use serde::Deserialize;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity");

#[derive(Deserialize)]
struct Step {
    gesture: Gesture,
    area: (f64, f64, f64, f64),
    rects: Vec<(f64, f64, f64)>,
    state: State,
    log: Vec<Value>,
}

#[derive(Deserialize)]
struct Gesture {
    target: String,
    at: (f64, f64),
    keys: Vec<String>,
    away: bool,
}

#[derive(Deserialize)]
struct State {
    cursor: usize,
    start: usize,
    end: usize,
    text: String,
    focus: bool,
    /// A text box's Flickable `contentY`.
    #[serde(default)]
    scroll: Option<f64>,
}

#[derive(Deserialize)]
struct Geometry {
    measures: Vec<Measured>,
    scene: SceneAt,
    document: Doc,
}

#[derive(Deserialize)]
struct SceneAt {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[derive(Deserialize)]
struct Doc {
    strands: Vec<Value>,
    variables: Vec<String>,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
    #[serde(default)]
    definitions: Vec<Value>,
}

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
}

fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => serde_json::json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        v => v.clone(),
    }
}

/// Every line prefix's width and where Qt wrapped, off its cursor rectangles.
fn measures(text: &str, rects: &[(f64, f64, f64)], size: f64, out: &mut Vec<Measured>) {
    let chars: Vec<char> = text.chars().collect();
    let mut starts = vec![0];
    let mut breaks = vec![];
    for i in 1..rects.len() {
        if rects[i].1 > rects[i - 1].1 {
            starts.push(i);
            if chars[i - 1] != '\n' {
                breaks.push(i);
            }
        }
    }
    let m = |kind: &str, text: String, w: f64| Measured {
        kind: kind.into(),
        text,
        size,
        weight: NORMAL,
        w,
        h: 0.0,
        breaks: vec![],
    };
    for (k, &st) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(chars.len());
        for i in st..=end {
            let p: String = chars[st..i].iter().collect();
            // A line's newline belongs to no prefix of it.
            if !p.ends_with('\n') {
                out.push(m("advance", p, rects[i].0 - rects[st].0));
            }
        }
    }
    if !breaks.is_empty() {
        out.push(Measured {
            kind: "wrap".into(),
            breaks,
            ..m("wrap", text.into(), 0.0)
        });
    }
}

#[gpui::test]
fn text_areas_edit_as_qt_edits(cx: &mut TestAppContext) {
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/{p}")).unwrap();
    let script: Value = serde_json::from_str(&read("area/script.json")).unwrap();
    let steps: Vec<Step> = serde_json::from_str(&read("fixtures/area/trace.json")).unwrap();
    let geo: Geometry = serde_json::from_str(&read("fixtures/geometry/custom.json")).unwrap();
    let shown: Vec<Shown> = serde_json::from_str(&read("fixtures/comments/paint.json")).unwrap();
    let (comment_text, box_text) = (
        script["comment"].as_str().unwrap(),
        script["box"].as_str().unwrap(),
    );
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
    for s in &steps {
        let (text, size) = if s.gesture.target == "comment" {
            (comment_text, 12.0)
        } else {
            (box_text, 13.0)
        };
        measures(text, &s.rects, size, &mut all);
    }
    let mut fonts = geo.scene.fonts.clone();
    for s in &shown {
        fonts.extend(s.fonts.iter().copied());
    }
    let mut registry = Registry::default();
    registry.register_rows(geo.document.rows.clone());
    registry.register_operators(geo.document.operators.clone());
    let strands: Vec<Value> = serde_json::from_str(
        &serde_json::to_string(&geo.document.strands)
            .unwrap()
            .replace(
                r#""value":"a\nb""#,
                &format!(r#""value":{}"#, serde_json::to_string(box_text).unwrap()),
            ),
    )
    .unwrap();
    let doc = Document {
        strands,
        variables: geo.document.variables.clone(),
        definitions: geo.document.definitions.clone(),
        comments: vec![Comment {
            id: "n1".into(),
            x: 100.0,
            y: -260.0,
            text: comment_text.into(),
            collapsed: false,
            attached_to: None,
        }],
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, Some(Table::new(&all)), fonts));
        StitchCanvas::new(
            kit,
            Rc::new(registry),
            doc.clone(),
            (900.0, 560.0),
            (450.0, 280.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.update(|window, _| window.activate_window());
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
            let v = match ev {
                CanvasEvent::Note(e) => serde_json::to_value(e).unwrap(),
                CanvasEvent::Value(e) => serde_json::to_value(e).unwrap(),
                _ => return,
            };
            s.borrow_mut().push(norm(&v));
        })
        .detach();
    });
    let none = Modifiers::none();
    let at = |x: f64, y: f64| point(px(x as f32), px(y as f32));
    let mut bad = vec![];
    for s in &steps {
        let g = &s.gesture;
        cx.update(|window, cx| {
            view.update(cx, |c, cx| {
                c.set_document(doc.clone());
                c.show_origin((450.0, 280.0));
                window.focus(&c.focus_handle(cx), cx);
            })
        });
        cx.run_until_parked();
        seen.borrow_mut().clear();
        // QtTest clicks whole pixels.
        let p = at((s.area.0 + g.at.0).round(), (s.area.1 + g.at.1).round());
        cx.simulate_mouse_move(p, None, none);
        cx.simulate_click(p, none);
        for k in &g.keys {
            if let Some(t) = k.strip_prefix("t:") {
                cx.simulate_input(t);
                continue;
            }
            cx.simulate_keystrokes(&crate::keys(match k.as_str() {
                "Up" => "up",
                "Down" => "down",
                "Left" => "left",
                "Right" => "right",
                "Home" => "home",
                "End" => "end",
                "CtrlHome" => "ctrl-home",
                "CtrlEnd" => "ctrl-end",
                "ShiftDown" => "shift-down",
                "ShiftUp" => "shift-up",
                "ShiftEnd" => "shift-end",
                "PageDown" => "pagedown",
                "PageUp" => "pageup",
                "CtrlRight" => "ctrl-right",
                "CtrlLeft" => "ctrl-left",
                "SelectAll" => "ctrl-a",
                "Undo" => "ctrl-z",
                "Redo" => "ctrl-shift-z",
                "Return" => "enter",
                "Backspace" => "backspace",
                "Delete" => "delete",
                "Escape" => "escape",
                k => panic!("no key {k}"),
            }));
        }
        let state = cx.update(|_, cx| view.read(cx).typing_state());
        let scroll = cx.update(|_, cx| view.read(cx).box_scroll());
        if s.state.focus
            && let Some(want) = s.state.scroll
            && scroll.is_none_or(|v| (v - want).abs() > 1e-6)
        {
            bad.push(format!(
                "{} {:?} {:?}: scroll qt {want} gpui {scroll:?}",
                g.target, g.at, g.keys
            ));
        }
        if s.state.focus {
            let theirs = (
                s.state.cursor,
                s.state.start..s.state.end,
                s.state.text.clone(),
            );
            if state.as_ref() != Some(&theirs) {
                bad.push(format!(
                    "{} {:?} {:?}\n  qt   {theirs:?}\n  gpui {state:?}",
                    g.target, g.at, g.keys
                ));
            }
        } else if state.is_some() && !g.keys.iter().any(|k| k == "Escape") {
            bad.push(format!("{} {:?}: typing, Qt wasn't", g.target, g.at));
        }
        if g.away {
            cx.simulate_mouse_move(at(450.0, 540.0), None, none);
            cx.simulate_click(at(450.0, 540.0), none);
        }
        cx.run_until_parked();
        let want: Vec<Value> = s.log.iter().map(norm).collect();
        if *seen.borrow() != want {
            bad.push(format!(
                "{} {:?} {:?}\n  qml  {}\n  gpui {}",
                g.target,
                g.at,
                g.keys,
                serde_json::to_string(&want).unwrap(),
                serde_json::to_string(&*seen.borrow()).unwrap()
            ));
        }
        // Whatever is still being typed into lets go before the next gesture.
        cx.update(|window, cx| {
            view.update(cx, |c, cx| {
                let _ = c;
                window.blur(cx);
            })
        });
        cx.run_until_parked();
        seen.borrow_mut().clear();
    }
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
