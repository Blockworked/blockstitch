//! Run and debug marks on GPUI's test platform: `tests/parity/marks.sh` puts
//! each block running, paused, on a breakpoint, under a marker and flashed,
//! dark and light, and records what QML painted beyond the plain canvas and
//! what a click on a bar or marker sent; the canvas must paint and send the
//! same, then light the same under a hover grid with every mark at once.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use blockstitch_core::diagnostics::CanvasMarks;
use blockstitch_gpui::canvas::{CanvasEvent, Document, StitchCanvas};
use blockstitch_gpui::controls::Kit;
use blockstitch_view::measure::{Measured, Table};
use blockstitch_view::paint::FontMetrics;
use blockstitch_view::rows::{Operator, Registry, Row};
use blockstitch_view::scene::Item;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/fixtures");

#[derive(Deserialize)]
struct Run {
    doc: String,
    mode: String,
    origin: (f64, f64),
    rest: Vec<Value>,
    cases: Vec<Case>,
    lit: Vec<Vec<Value>>,
    points: Vec<Point>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

#[derive(Deserialize, Default, Clone)]
struct Case {
    #[serde(default)]
    running: Vec<String>,
    #[serde(default)]
    paused: Vec<String>,
    #[serde(default)]
    breakpoints: Vec<String>,
    #[serde(default)]
    marks: Vec<String>,
    #[serde(default)]
    flash: Option<String>,
    #[serde(default)]
    click: Option<Click>,
}

#[derive(Deserialize, Clone)]
struct Click {
    at: (f64, f64),
    sent: Vec<Vec<Value>>,
}

#[derive(Deserialize)]
struct Point {
    at: (f64, f64),
    #[serde(default)]
    lit: Vec<Value>,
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
    lists: Vec<String>,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
    #[serde(default)]
    definitions: Vec<Value>,
}

/// A path's extent, from its points, to drop what lies off the canvas.
fn extent(svg: &str) -> (f64, f64) {
    let nums: Vec<f64> = svg
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter_map(|t| t.parse().ok())
        .collect();
    let (mut w, mut h) = (0.0_f64, 0.0_f64);
    for p in nums.chunks(2) {
        if let [x, y] = p {
            w = w.max(*x);
            h = h.max(*y);
        }
    }
    (w, h)
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// What shows, as the trace records it: silhouettes, other paths,
/// rectangles and texts, without the zoom buttons (outside the workspace).
fn painted(items: &[Item]) -> Vec<Value> {
    items
        .iter()
        .filter_map(|i| {
            let (v, (x, y, w, h)) = match i {
                Item::Path {
                    x,
                    y,
                    stroke,
                    stroke_width,
                    surface: Some(s),
                    ..
                } => (
                    json!(["s", x, y, s.width, s.height, stroke, r2(*stroke_width)]),
                    (*x, *y, s.width, s.height),
                ),
                Item::Path {
                    x,
                    y,
                    svg,
                    stroke,
                    stroke_width,
                    fill,
                    ..
                } => {
                    let (w, h) = extent(svg);
                    (
                        json!(["p", x, y, stroke, r2(*stroke_width), fill]),
                        (*x, *y, w, h),
                    )
                }
                Item::Rect {
                    x,
                    y,
                    w,
                    h,
                    color,
                    radius,
                    border,
                    border_width,
                    ..
                } if !(*w == 40.0 && *h == 40.0 && *radius == 20.0) => (
                    json!(["r", x, y, w, h, color, radius, border, border_width]),
                    (*x, *y, *w, *h),
                ),
                Item::Text(t) => (
                    json!([
                        "t",
                        t.x,
                        t.y,
                        t.w,
                        t.h,
                        t.text,
                        t.color,
                        t.size,
                        t.weight,
                        r2(t.baseline)
                    ]),
                    (t.x, t.y, t.w, t.h),
                ),
                _ => return None,
            };
            (x < 900.0 && y < 560.0 && x + w > 0.0 && y + h > 0.0).then_some(v)
        })
        .collect()
}

/// A QML entry as ours: a shape's box isn't kept.
fn ours(v: &Value) -> Value {
    let a = v.as_array().unwrap();
    if a[0] == "p" {
        let mut out = vec![a[0].clone(), a[1].clone(), a[2].clone()];
        out.extend(a[5..].iter().cloned());
        Value::Array(out)
    } else {
        v.clone()
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(p), Value::Number(q)) => {
            (p.as_f64().unwrap() - q.as_f64().unwrap()).abs() < 0.01
        }
        (Value::Array(p), Value::Array(q)) => {
            p.len() == q.len() && p.iter().zip(q).all(|(x, y)| same(x, y))
        }
        _ => a == b,
    }
}

/// What isn't painted at rest, each with its place in paint order.
fn diff(now: &[Value], rest: &[Value]) -> Vec<Value> {
    let mut still: Vec<Option<&Value>> = rest.iter().map(Some).collect();
    let mut out = vec![];
    for (i, s) in now.iter().enumerate() {
        if let Some(k) = still.iter().position(|r| r.is_some_and(|r| same(r, s))) {
            still[k] = None;
        } else {
            let mut v = s.as_array().unwrap().clone();
            v.push(json!(i));
            out.push(Value::Array(v));
        }
    }
    out
}

/// What the hover grid compares: silhouettes and outlines, not the hover
/// backgrounds of controls on blocks.
fn outline(v: &Value) -> bool {
    v[0] != "r"
}

fn all_same(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| same(p, q))
}

fn set(view: &Entity<StitchCanvas>, cx: &mut VisualTestContext, c: &Case) {
    view.update(cx, |v, cx| {
        let marks = CanvasMarks {
            running_ids: c.running.clone(),
            paused_ids: c.paused.clone(),
            block_marks: c
                .marks
                .iter()
                .map(|id| (id.clone(), "Stopped here".to_string()))
                .collect::<BTreeMap<_, _>>(),
        };
        v.set_run_marks(&marks, cx);
        v.set_breakpoints(c.breakpoints.iter().cloned().collect::<HashSet<_>>(), cx);
        match &c.flash {
            Some(id) => v.flash(id, cx),
            None => v.clear_flash(cx),
        }
    });
}

#[gpui::test]
fn marks_paint_and_click_as_qml(cx: &mut TestAppContext) {
    let runs: Vec<Run> =
        serde_json::from_str(&std::fs::read_to_string(format!("{ROOT}/marks/trace.json")).unwrap())
            .unwrap();
    let mut bad = vec![];
    for run in &runs {
        let geo: Geometry = serde_json::from_str(
            &std::fs::read_to_string(format!("{ROOT}/geometry/{}.json", run.doc)).unwrap(),
        )
        .unwrap();
        let mut registry = Registry::default();
        registry.register_rows(geo.document.rows.clone());
        registry.register_operators(geo.document.operators.clone());
        let mut all = geo.measures.clone();
        all.extend(geo.scene.measures.iter().cloned());
        all.extend(run.measures.iter().cloned());
        let doc = Document {
            strands: geo.document.strands.clone(),
            variables: geo.document.variables.clone(),
            lists: geo.document.lists.clone(),
            definitions: geo.document.definitions.clone(),
            ..Default::default()
        };
        let mut fonts = run.fonts.clone();
        fonts.extend(geo.scene.fonts.iter().cloned());
        let dark = run.mode == "dark";
        let (view, cx) = cx.add_window_view(|_, cx| {
            let kit = Rc::new(Kit::new(cx, dark, Some(Table::new(&all)), fonts));
            StitchCanvas::new(kit, Rc::new(registry), doc, (900.0, 560.0), run.origin, cx)
        });
        cx.simulate_resize(size(px(900.0), px(560.0)));
        let sent = Rc::new(RefCell::new(vec![]));
        let s = sent.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, ev: &CanvasEvent, _| {
                s.borrow_mut().push(match ev {
                    CanvasEvent::BreakpointClicked(id) => json!(["breakpointClicked", id]),
                    CanvasEvent::MarkClicked(id) => json!(["markClicked", id]),
                    other => json!(["other", format!("{other:?}")]),
                });
            })
            .detach();
        });
        let none = Modifiers::none();
        let away = point(px(950.0), px(300.0));
        cx.simulate_mouse_move(away, None, none);
        cx.run_until_parked();
        let paint =
            |cx: &mut VisualTestContext| cx.update(|_, app| painted(&view.read(app).items()));
        let rest = paint(cx);
        let want: Vec<Value> = run.rest.iter().map(ours).collect();
        if !all_same(&rest, &want) {
            let first = rest.iter().zip(&want).position(|(a, b)| !same(a, b));
            bad.push(format!(
                "{} {} at rest: {} vs {} items, first differs at {first:?}: qml {:?} gpui {:?}",
                run.doc,
                run.mode,
                want.len(),
                rest.len(),
                first.and_then(|i| want.get(i)),
                first.map(|i| &rest[i..]).or(rest.get(want.len()..)),
            ));
            continue;
        }
        for (c, lit) in run.cases.iter().zip(&run.lit) {
            set(&view, cx, c);
            let now = diff(&paint(cx), &rest);
            let want: Vec<Value> = lit.iter().map(ours).collect();
            let label = format!(
                "{} {} running {:?} paused {:?} breakpoints {:?} marks {:?} flash {:?}",
                run.doc, run.mode, c.running, c.paused, c.breakpoints, c.marks, c.flash
            );
            if !all_same(&now, &want) {
                bad.push(format!("{label}\n  qml  {want:?}\n  gpui {now:?}"));
            }
            if let Some(click) = &c.click {
                sent.borrow_mut().clear();
                let at = point(px(click.at.0 as f32), px(click.at.1 as f32));
                cx.simulate_mouse_move(at, None, none);
                cx.simulate_mouse_down(at, MouseButton::Left, none);
                cx.simulate_mouse_up(at, MouseButton::Left, none);
                cx.simulate_mouse_move(away, None, none);
                cx.run_until_parked();
                let got: Vec<Value> = sent.borrow().clone();
                let want: Vec<Value> = click.sent.iter().map(|v| json!(v)).collect();
                if got != want {
                    bad.push(format!(
                        "{label} click {:?}\n  qml  {want:?}\n  gpui {got:?}",
                        click.at
                    ));
                }
            }
        }
        // Everything at once, then the hover grid against that.
        let every = run.cases.last().unwrap();
        set(&view, cx, every);
        let still = paint(cx);
        for p in &run.points {
            cx.simulate_mouse_move(point(px(p.at.0 as f32), px(p.at.1 as f32)), None, none);
            let now: Vec<Value> = diff(&paint(cx), &still)
                .into_iter()
                .filter(outline)
                .collect();
            let want: Vec<Value> = p.lit.iter().filter(|v| outline(v)).map(ours).collect();
            if !all_same(&now, &want) {
                bad.push(format!(
                    "{} {} hover {:?}\n  qml  {want:?}\n  gpui {now:?}",
                    run.doc, run.mode, p.at
                ));
            }
        }
        cx.simulate_mouse_move(away, None, none);
        set(&view, cx, &Case::default());
    }
    let shown: Vec<_> = bad.iter().take(25).cloned().collect();
    assert!(
        bad.is_empty(),
        "{} marks differ:\n{}",
        bad.len(),
        shown.join("\n")
    );
}

/// The basic document's canvas, for marks the trace doesn't cover.
fn basic(cx: &mut TestAppContext) -> (Entity<StitchCanvas>, Vec<Value>, &mut VisualTestContext) {
    let geo: Geometry = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/geometry/basic.json")).unwrap(),
    )
    .unwrap();
    let mut registry = Registry::default();
    registry.register_rows(geo.document.rows.clone());
    registry.register_operators(geo.document.operators.clone());
    let mut all = geo.measures.clone();
    all.extend(geo.scene.measures.iter().cloned());
    let strands = geo.document.strands.clone();
    let doc = Document {
        strands: strands.clone(),
        variables: geo.document.variables.clone(),
        lists: geo.document.lists.clone(),
        definitions: geo.document.definitions.clone(),
        ..Default::default()
    };
    let fonts = geo.scene.fonts.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, Some(Table::new(&all)), fonts));
        StitchCanvas::new(
            kit,
            Rc::new(registry),
            doc,
            (900.0, 560.0),
            (450.0, 280.0),
            cx,
        )
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    (view, strands, cx)
}

#[gpui::test]
fn a_marked_strand_badges_its_first_block(cx: &mut TestAppContext) {
    use blockstitch_gpui::canvas::StrandMark;
    let (view, strands, cx) = basic(cx);
    let paint = |cx: &mut VisualTestContext| cx.update(|_, app| view.read(app).items());
    let rest = paint(cx);
    let strand = strands[0]["id"].as_str().unwrap().to_string();
    let first = strands[0]["instructions"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    view.update(cx, |v, cx| {
        v.set_marked_strand(
            Some(StrandMark {
                strand: strand.clone(),
                text: "Recording target".into(),
                color: None,
            }),
            cx,
        )
    });
    let now = paint(cx);
    assert_eq!(now.len(), rest.len() + 1, "one badge");
    let kit = cx.update(|_, cx| Kit::new(cx, true, None, vec![]));
    let (danger, block) = (kit.painter().c("danger"), kit.painter().c("block"));
    let badge = now.iter().find(|i| !rest.contains(i)).expect("a new item");
    let Item::Rect {
        w,
        h,
        radius,
        color,
        border,
        border_width,
        x,
        y,
        ..
    } = badge
    else {
        panic!("the badge is a circle: {badge:?}")
    };
    assert_eq!((*w, *h, *radius, *border_width), (10.0, 10.0, 5.0, 2.0));
    assert_eq!((color, border.as_deref()), (&danger, Some(block.as_str())));
    // On the first block's row icon: 12 right of it and 8 above.
    let state = view.read_with(cx, |v, _| v.run_state().clone());
    assert_eq!(
        state.strand_mark.as_ref().map(|m| m.strand.as_str()),
        Some(strand.as_str())
    );
    let icon = view.read_with(cx, |v, _| v.block_icon(&first));
    let (ix, iy) = icon.expect("the first block has a row icon");
    assert_eq!((r2(*x), r2(*y)), (r2(ix + 12.0), r2(iy - 8.0)));
    // A host color, then cleared.
    view.update(cx, |v, cx| {
        v.set_marked_strand(
            Some(StrandMark {
                strand: strand.clone(),
                text: String::new(),
                color: Some("#3ccf6e".into()),
            }),
            cx,
        )
    });
    assert!(
        paint(cx)
            .iter()
            .any(|i| matches!(i, Item::Rect { color, w, .. } if color == "#3ccf6e" && *w == 10.0))
    );
    view.update(cx, |v, cx| v.set_marked_strand(None, cx));
    assert_eq!(paint(cx), rest);
}
