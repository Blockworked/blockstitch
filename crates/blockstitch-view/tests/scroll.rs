//! Holds the Rust scroll and zoom motion to the real `SmoothScroll` and
//! `CanvasZoom`: `tests/parity/scroll.sh` plays each script through them and
//! records the state after every step.

use blockstitch_view::scroll::{Glide, SmoothScroll, View, Zoom};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Dump {
    #[serde(rename = "wheelLines")]
    wheel_lines: f64,
    steps: Vec<Value>,
    states: Vec<Value>,
}

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}

fn glide(g: &Option<Glide>) -> Value {
    match g {
        Some(g) => {
            serde_json::json!({"from": g.from, "to": g.to, "m": g.m, "time": g.time, "start": g.start})
        }
        None => Value::Null,
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => {
            let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (x - y).abs() <= 1e-6 * 1f64.max(x.abs())
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w))
        }
        _ => a == b,
    }
}

#[test]
fn every_script_matches_qml() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/scroll"
    );
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut bad = vec![];
    for p in &paths {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let dump: Dump = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let mut view = View {
            width: 400.0,
            height: 300.0,
            content_width: 2000.0,
            content_height: 1500.0,
            ..View::default()
        };
        let mut smooth = SmoothScroll {
            wheel_lines: dump.wheel_lines,
            windows: false,
            ..SmoothScroll::default()
        };
        let mut zoom = Zoom::default();
        for (i, (st, want)) in dump.steps.iter().zip(&dump.states).enumerate() {
            let mut result = Value::Null;
            match st["op"].as_str().unwrap() {
                "view" => {
                    view.width = f(st, "width");
                    view.height = f(st, "height");
                    view.content_width = f(st, "contentWidth");
                    view.content_height = f(st, "contentHeight");
                    view.content_x = f(st, "x");
                    view.content_y = f(st, "y");
                }
                "speed" => smooth.speed = f(st, "scale"),
                "windows" => smooth.windows = st["on"].as_bool().unwrap(),
                "scrollBy" => smooth.scroll_by(
                    &mut view,
                    f(st, "dx"),
                    f(st, "dy"),
                    st["smooth"].as_bool().unwrap(),
                ),
                "scrollTo" => {
                    let v = |k| st[k].as_f64().unwrap_or(0.0);
                    smooth.scroll_to(
                        &mut view,
                        f(st, "x"),
                        f(st, "y"),
                        st["smooth"].as_bool().unwrap(),
                        v("vx"),
                        v("vy"),
                    )
                }
                "follow" => smooth.follow(&mut view, f(st, "dx"), f(st, "dy")),
                "stop" => smooth.stop(),
                "frame" => smooth.tick(&mut view, f(st, "dt")),
                "wheel" => {
                    result = smooth
                        .wheel_step(
                            f(st, "angle"),
                            f(st, "pixel"),
                            st["touchpad"].as_bool().unwrap(),
                            f(st, "base"),
                        )
                        .into()
                }
                "zoomAt" => zoom.zoom_at(
                    &mut view,
                    &mut smooth,
                    (f(st, "vx"), f(st, "vy")),
                    f(st, "zoom"),
                    st["smooth"].as_bool().unwrap(),
                    st["ms"].as_f64(),
                ),
                "zoomApply" => {
                    zoom.glide = None;
                    zoom.apply(&mut view, f(st, "t"));
                }
                op => panic!("unknown step {op}"),
            }
            let ours = serde_json::json!({
                "cx": view.content_x, "cy": view.content_y, "tx": smooth.target_x, "ty": smooth.target_y,
                "gx": glide(&smooth.gx), "gy": glide(&smooth.gy), "vx": smooth.velocity_x(), "vy": smooth.velocity_y(),
                "following": smooth.following, "fx": smooth.follow_x, "fy": smooth.follow_y, "clock": smooth.clock,
                "zoom": zoom.zoom, "zoomTarget": zoom.target(), "zoomGlide": zoom.glide,
                "anchor": [zoom.anchor_x, zoom.anchor_y], "fromView": [zoom.from_view_x, zoom.from_view_y],
                "view": [zoom.view_x, zoom.view_y], "fromZoom": zoom.from_zoom, "toZoom": zoom.to_zoom,
                "result": result,
            });
            if !same(want, &ours) {
                bad.push(format!(
                    "{name} step {i} {st}\n  qml  {want}\n  rust {ours}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} of the steps differ:\n{}",
        bad.len(),
        bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n")
    );
}
