//! Holds the Stitch popups to the real QML: `tests/parity/popups.sh` dumps
//! Popups.qml with each one open, and the Rust side must paint the same list
//! with the same content laid in the box it hands back.

use blockstitch_view::controls::{Combo, Control, Field};
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{Measured, Table, TextMeasure};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::popups::{Dialog, MenuItem, Page};
use blockstitch_view::scene::Item;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Dump {
    mode: String,
    items: Vec<Value>,
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

/// Qt's widths, with a text's width standing in for its advance (no dump
/// records advances, and no list here is wider than its combo).
struct Measure(Table);
impl TextMeasure for Measure {
    fn text(&self, t: &str, s: f64, w: u16) -> (f64, f64) {
        self.0.text(t, s, w)
    }
    fn advance(&self, t: &str, s: f64, w: u16) -> f64 {
        self.0.text(t, s, w).0
    }
    fn input(&self, t: &str, s: f64, w: u16) -> f64 {
        self.0.input(t, s, w)
    }
    fn edit(&self, t: &str, s: f64, w: u16) -> (f64, f64) {
        self.0.edit(t, s, w)
    }
    fn line_height(&self, s: f64, w: u16) -> f64 {
        self.0.line_height(s, w)
    }
}

fn same(rust: &Value, qml: &Value) -> bool {
    match (rust, qml) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(w) => same(v, w),
            None => v.is_null() || v == &Value::Bool(false),
        }),
        _ => rust == qml,
    }
}

fn short(v: &Value) -> String {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for k in ["body", "family"] {
            o.remove(k);
        }
    }
    v.to_string()
}

fn paint(which: &str, p: &Painter, out: &mut Vec<Item>) {
    let control = |v: Value| -> Control { serde_json::from_value(v).unwrap() };
    match which {
        "combo" => {
            let c: Combo = serde_json::from_value(
                json!({"model": ["Linear", "Ease in", "Ease out", "Step"], "currentIndex": 1, "open": true}),
            )
            .unwrap();
            p.paint_control(&Control::Combo(c.clone()), 20.0, 20.0, 160.0, 34.0, out);
            let b = p.combo_list_box(&c, 20.0, 20.0, 160.0, 34.0);
            p.paint_combo_list(&c, b, Some(1), 0.0, out);
        }
        "menu" => {
            let items: Vec<MenuItem> = serde_json::from_value(json!([
                {"text": "Copy", "iconName": "copy", "shortcutText": "Ctrl+C"},
                {"text": "Paste", "iconName": "clipboard", "shortcutText": "Ctrl+V", "enabled": false},
                {"text": "Rename"},
                {"text": "Delete block", "iconName": "trash-2", "danger": true, "shortcutText": "Del"}
            ]))
            .unwrap();
            let b = p.menu_box(&items, 40.0, 40.0);
            p.paint_menu(&items, b, Some(0), out);
        }
        "dialog" => {
            let d = Dialog {
                title: "Rename block".into(),
                show_close: true,
                width: 380.0,
                content_height: 34.0,
                buttons: vec![("OK".into(), true), ("Cancel".into(), false)],
            };
            let (x, y, w, h) = p.paint_dialog_back(&d, 900.0, 600.0, out);
            let f: Field = serde_json::from_value(json!({"text": "Move forward"})).unwrap();
            p.paint_control(&Control::Field(f), x, y, w, h, out);
            p.paint_dialog_front(&d, 900.0, 600.0, out);
        }
        "page" => {
            let page = Page {
                title: "Settings".into(),
                description: "How the canvas looks and behaves.".into(),
            };
            let b = (0.0, 0.0, 420.0, 320.0);
            let (x, y, w, _) = p.paint_page_back(&page, b, out);
            let s = control(
                json!({"type": "switch", "props": {"name": "Snap to grid", "checked": true}}),
            );
            let (sw, sh) = p.implicit_size(&s);
            p.paint_control(&s, x, y, sw, sh, out);
            let f = control(json!({"type": "field", "props": {"text": "Untitled"}}));
            p.paint_control(&f, x, y + sh + 12.0, w, 34.0, out);
            p.paint_page_front(&page, b, out);
        }
        _ => unreachable!(),
    }
}

#[test]
fn every_popup_paints_like_qml() {
    let mut report = vec![];
    for which in ["combo", "menu", "dialog", "page"] {
        for mode in ["dark", "light"] {
            let path = format!(
                "{}/../../tests/parity/fixtures/popups/{which}-{mode}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let dump: Dump = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            let measure = Measure(Table::new(&dump.measures));
            let icons = Icons::default();
            let painter = Painter {
                dark: dump.mode == "dark",
                registry: None,
                measure: &measure,
                fonts: &dump.fonts,
                icons: &icons,
            };
            let mut ours = vec![];
            paint(which, &painter, &mut ours);
            let ours: Vec<Value> = ours
                .iter()
                .map(|i| serde_json::to_value(i).unwrap())
                .collect();
            let bad: Vec<String> = ours
                .iter()
                .zip(&dump.items)
                .filter(|(r, q)| !same(r, q))
                .map(|(r, q)| format!("  qml  {}\n  rust {}", short(q), short(r)))
                .collect();
            if !bad.is_empty() || ours.len() != dump.items.len() {
                report.push(format!(
                    "{which} {mode}: QML {} items, Rust {}\n{}",
                    dump.items.len(),
                    ours.len(),
                    bad.join("\n")
                ));
            }
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
