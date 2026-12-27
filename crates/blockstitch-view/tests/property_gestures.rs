//! Holds the property form's edits to the real `PropertyForm`:
//! `tests/parity/property-gestures.sh` types, toggles, picks and clicks
//! through it, and the model must report the same records and show the same
//! rows and texts after each step.

use blockstitch_view::controls::Control;
use blockstitch_view::icons::Icons;
use blockstitch_view::measure::{Measured, Table, TextMeasure};
use blockstitch_view::paint::{FontMetrics, Painter};
use blockstitch_view::property_form::{
    FormLook, FormPaint, Input, PropertyForm, Target, What, Widget,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Shown {
    fonts: Vec<FontMetrics>,
    measures: Vec<Measured>,
}

/// Recorded widths where Qt measured them, a rough 7 px a character where it
/// didn't: only what an edit reports is held here, not where things are.
struct Loose(Table);

impl TextMeasure for Loose {
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.0
            .lookup("text", text, size, weight)
            .unwrap_or((7.0 * text.chars().count() as f64, 16.0))
    }
    fn advance(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.text(text, size, weight).0
    }
    fn input(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.text(text, size, weight).0
    }
    fn edit(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        (self.text(text, size, weight).0, 1.0)
    }
    fn line_height(&self, _: f64, _: u16) -> f64 {
        16.0
    }
    fn wrap(&self, text: &str, _: f64, _: u16, _: f64) -> Vec<usize> {
        text.char_indices()
            .filter(|(_, c)| *c == '\n')
            .map(|(i, _)| text[..i].chars().count() + 1)
            .collect()
    }
}

fn fixture(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/parity/");
    std::fs::read_to_string(format!("{dir}{name}")).unwrap()
}

/// The script's `obj` as the control it names.
fn matches(obj: &str, what: &What) -> bool {
    matches!(
        (obj, what),
        ("property-number", What::Number)
            | ("property-text", What::Text)
            | ("property-multiline", What::Multiline)
            | ("property-json", What::Json)
            | ("property-switch", What::Bool)
            | ("property-optional", What::Optional)
            | ("property-choice", What::Choice)
            | ("property-variant", What::Variant)
            | ("property-slider", What::Slider)
            | ("property-add", What::Add)
            | ("property-remove", What::Remove(_))
            | ("property-vec3", What::Vec3(_))
    )
}

fn find(paint: &FormPaint, t: &Value) -> (usize, Target) {
    let rows: Vec<String> = t["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap().into())
        .collect();
    let obj = t["obj"].as_str().unwrap();
    let idx = t.get("idx").and_then(Value::as_u64).unwrap_or(0) as usize;
    paint
        .controls
        .iter()
        .enumerate()
        .filter(|(_, (_, c, _))| matches(obj, &c.what) && c.names().starts_with(&rows))
        .nth(idx)
        .map(|(i, (_, c, _))| (i, c.clone()))
        .unwrap_or_else(|| panic!("no {t}"))
}

/// A field with keyboard focus: which control, and its text.
struct Focus {
    key: String,
    text: String,
}

struct Run {
    form: PropertyForm,
    focus: Option<Focus>,
    emitted: usize,
    last: Option<Value>,
}

impl Run {
    fn paint(&mut self, p: &Painter) -> FormPaint {
        self.form
            .paint(p, (10.0, 10.0), 400.0, &FormLook::default())
    }
    fn commit(&mut self, t: &Target, input: Input) {
        if let Some(next) = self.form.input(t, input) {
            self.emitted += 1;
            self.last = Some(next.clone());
            self.form.value = next;
        }
    }
    /// The focused field's editingFinished, then its text as shown after.
    fn finish(&mut self, p: &Painter) {
        let Some(f) = &self.focus else { return };
        let key = f.key.clone();
        let text = f.text.clone();
        let paint = self.paint(p);
        if let Some((_, t, _)) = paint.controls.iter().find(|(_, t, _)| t.key() == key) {
            let t = t.clone();
            self.commit(&t, Input::Text(text));
            let paint = self.paint(p);
            let now = paint.controls.iter().find(|(_, t, _)| t.key() == key);
            if let (Some(f), Some((_, t, _))) = (&mut self.focus, now) {
                f.text = PropertyForm::shown_text(t);
            }
        }
    }
    /// A click on a control that takes focus: the field that had it finishes.
    fn take_focus(&mut self, p: &Painter, t: &Target) {
        if let Some(f) = &self.focus
            && f.key != t.key()
        {
            self.finish(p);
            self.focus = None;
        }
    }
    fn texts(&mut self, p: &Painter) -> Vec<String> {
        let paint = self.paint(p);
        paint
            .controls
            .iter()
            .filter_map(|(_, t, w)| {
                let own = match w {
                    Widget::Control(Control::Field(f)) => f.text.clone(),
                    Widget::Area(text) => text.clone(),
                    _ => return None,
                };
                Some(match &self.focus {
                    Some(f) if f.key == t.key() => f.text.clone(),
                    _ => own,
                })
            })
            .collect()
    }
}

#[test]
fn every_step_edits_like_qml() {
    let shown: Vec<Shown> =
        serde_json::from_str(&fixture("fixtures/property-paint/paint.json")).unwrap();
    let all: Vec<Measured> = shown.iter().flat_map(|s| s.measures.clone()).collect();
    let mut fonts: Vec<FontMetrics> = vec![];
    for f in shown.iter().flat_map(|s| s.fonts.clone()) {
        if !fonts
            .iter()
            .any(|g| g.size == f.size && g.weight == f.weight)
        {
            fonts.push(f);
        }
    }
    let measure = Loose(Table::new(&all));
    let icons = Icons::default();
    let p = Painter {
        dark: false,
        registry: None,
        measure: &measure,
        fonts: &fonts,
        icons: &icons,
    };
    let fields: Value = serde_json::from_str(&fixture("property-paint/fields.json")).unwrap();
    let script: Vec<Value> =
        serde_json::from_str(&fixture("property-gestures/script.json")).unwrap();
    let trace: Vec<Value> =
        serde_json::from_str(&fixture("fixtures/property-gestures/trace.json")).unwrap();
    let mut report = vec![];
    let mut at = 0;
    for case in &script {
        let f = fields[case["fields"].as_str().unwrap()]
            .as_array()
            .unwrap()
            .clone();
        let mut run = Run {
            form: PropertyForm::new(f, case["value"].clone()),
            focus: None,
            emitted: 0,
            last: None,
        };
        for (n, s) in case["steps"].as_array().unwrap().iter().enumerate() {
            let before = run.emitted;
            run.last = None;
            let paint = run.paint(&p);
            if let Some(t) = s.get("type") {
                let (_, c) = find(&paint, t);
                run.take_focus(&p, &c);
                let mut text: String = s["text"].as_str().unwrap().into();
                if let Some(m) = PropertyForm::max_length(&c) {
                    text = text.chars().take(m).collect();
                }
                run.focus = Some(Focus { key: c.key(), text });
                if c.what != What::Multiline {
                    run.finish(&p);
                }
            } else if let Some(t) = s.get("toggle") {
                let (_, c) = find(&paint, t);
                run.take_focus(&p, &c);
                let on = !matches!(&c.value, Value::Bool(true))
                    && !(c.what == What::Optional && !c.value.is_null());
                run.commit(&c, Input::Toggle(on));
            } else if let Some(t) = s.get("pick") {
                let (_, c) = find(&paint, t);
                run.commit(&c, Input::Pick(s["index"].as_u64().unwrap() as usize));
            } else if let Some(t) = s.get("slide") {
                let (i, c) = find(&paint, t);
                run.take_focus(&p, &c);
                let (r, _, w) = &paint.controls[i];
                let Widget::Control(Control::Slider(sl)) = w else {
                    panic!()
                };
                let mut sl = sl.clone();
                let x = 14.0 + s["at"].as_f64().unwrap() * (r.2 - 28.0);
                sl.drag_to(x, r.2);
                run.commit(&c, Input::Slide(sl.value));
            } else if let Some(t) = s.get("click") {
                let (_, c) = find(&paint, t);
                run.take_focus(&p, &c);
                run.commit(&c, Input::Click);
            } else if let Some(h) = s.get("heading") {
                let names: Vec<String> = h
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r.as_str().unwrap().into())
                    .collect();
                let (_, t) = paint
                    .headings
                    .iter()
                    .find(|(_, t)| matches!(t.what, What::Nest(_)) && t.names() == names)
                    .unwrap();
                let t = t.clone();
                run.commit(&t, Input::Click);
            } else if let Some(l) = s.get("section") {
                let (_, t) = paint
                    .headings
                    .iter()
                    .find(|(_, t)| matches!(&t.what, What::Flip { label, .. } if label == l))
                    .unwrap();
                let t = t.clone();
                run.commit(&t, Input::Click);
            }
            let q = &trace[at];
            at += 1;
            let rows = run.paint(&p).rows;
            let ours = serde_json::json!({
                "changed": if run.emitted > before { run.last.clone().unwrap_or(Value::Null) } else { Value::Null },
                "emitted": run.emitted - before,
                "value": run.form.value,
                "rows": rows,
                "texts": run.texts(&p),
            });
            for k in ["changed", "emitted", "value", "rows", "texts"] {
                if !same(&ours[k], &q[k]) {
                    report.push(format!(
                        "{} step {n} {s}: {k}\n  qml  {}\n  rust {}",
                        case["case"], q[k], ours[k]
                    ));
                }
            }
        }
    }
    assert_eq!(at, trace.len(), "the trace has {} steps", trace.len());
    assert!(report.is_empty(), "{}", report.join("\n"));
}

/// JSON equal, numbers within a rounding.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-9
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
fn friendly_option_names_are_used_only_for_display() {
    use serde_json::json;
    let measure = Loose(Table::new(&[]));
    let icons = Icons::default();
    let painter = Painter {
        dark: false,
        registry: None,
        measure: &measure,
        fonts: &[FontMetrics {
            size: 12.,
            weight: 400,
            ascent: 11.,
            height: 16.,
            mono: false,
        }],
        icons: &icons,
    };
    for schema in [
        json!({"type":"choice","options":["Front","ThirdPerson"]}),
        json!({"type":"enum","variants":[{"name":"Front"},{"name":"ThirdPerson"}]}),
    ] {
        let mut field = schema;
        field["name"] = json!("view");
        field["ui"] = json!({"option_labels":{"ThirdPerson":"Third person"}});
        let mut form = PropertyForm::new(vec![field], json!({"view":"Front","other":17}));
        let paint = form.paint(&painter, (0., 0.), 400., &FormLook::default());
        let (_, target, widget) = &paint.controls[0];
        let Widget::Control(Control::Combo(c)) = widget else {
            panic!("missing menu")
        };
        assert_eq!(c.model, ["Front", "Third person"]);
        assert_eq!(c.current_index, 0);
        assert_eq!(
            form.input(target, Input::Pick(1)),
            Some(json!({"view":"ThirdPerson","other":17}))
        );
    }
}
