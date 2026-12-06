//! Holds Make a Block's model to the real `BlockDefinitionEditor`:
//! `tests/parity/definition.sh` runs scripted edits and records the editor
//! after each, and the Rust model must end up in the same state.

use std::collections::HashMap;

use blockstitch_view::definition::{Config, Definition, Sent, js_string};
use serde_json::{Value, json};

fn state(d: &Definition, step: &Value) -> Value {
    let pieces: Vec<Value> = d
        .pieces
        .iter()
        .map(|p| {
            json!({
                "component": p.component, "kind": p.kind, "name": p.name, "valueType": p.value_type,
                "id": p.id, "defaultKind": p.default_kind, "defaultText": p.default_text,
                "json": p.json.clone().map(Value::Object), "multiline": p.multiline,
            })
        })
        .collect();
    let sent: Vec<Value> = d
        .sent
        .iter()
        .map(|s| match s {
            Sent::Create(draft) => json!({"kind": "create", "draft": draft}),
            Sent::Edit(id, draft) => json!({"kind": "edit", "blockId": id, "draft": draft}),
            Sent::Cancel => json!({"kind": "cancel"}),
        })
        .collect();
    json!({
        "step": step, "pieces": pieces, "selected": d.selected, "editing": d.editing,
        "editorText": d.editor_text, "shape": d.shape, "color": d.color, "icon": d.icon,
        "identifier": d.identifier, "description": d.description,
        "branches": d.branches(), "groups": d.groups(), "separators": d.separators,
        "custom": {"open": d.custom_open, "hue": d.hue, "saturation": d.saturation, "value": d.value},
        "validation": d.validation_error, "validate": d.validate(), "draft": d.draft(),
        "defaultsValid": d.defaults_valid(), "sent": sent,
    })
}

fn configure(c: &mut Config, set: &Value) {
    for (k, v) in set.as_object().into_iter().flatten() {
        let strings = || -> Vec<String> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect()
        };
        match k.as_str() {
            "allowBranches" => c.allow_branches = v.as_bool().unwrap(),
            "allowReporterBranches" => c.allow_reporter_branches = v.as_bool().unwrap(),
            "allowDefaults" => c.allow_defaults = v.as_bool().unwrap(),
            "allowCustomColor" => c.allow_custom_color = v.as_bool().unwrap(),
            "shapes" => c.shapes = strings(),
            "colorPresets" => c.color_presets = strings(),
            _ => panic!("unknown config {k}"),
        }
    }
}

fn run(d: &mut Definition, s: &Value) {
    let n = |k: &str| s[k].as_i64().unwrap();
    let u = |k: &str| s[k].as_u64().unwrap() as usize;
    let t = |k: &str| s[k].as_str().unwrap().to_string();
    match s["op"].as_str().unwrap() {
        "load" => d.load(&s["def"]),
        "reset" => d.reset(),
        "config" => configure(&mut d.config, &s["set"]),
        "add" => d.add_piece(&t("kind"), &t("valueType")),
        "addComponent" => d.add_component(),
        "edit" => {
            d.begin_edit(u("piece"));
            if let Some(text) = s["text"].as_str() {
                d.type_piece(text);
            }
        }
        "type" => d.type_piece(&t("text")),
        "commit" => d.commit_piece(),
        "escape" => d.cancel_edit(),
        "canvas" => d.click_canvas(),
        "move" => d.move_selected(n("delta")),
        "remove" => d.remove_selected(),
        "moveBranch" => d.move_branch(n("ordinal"), n("delta")),
        "removeBranch" => d.remove_branch(u("ordinal")),
        "sepType" => d.type_separator(u("ordinal"), &t("text")),
        "sepFocus" => d.focus_separator(),
        "sepCommit" => {
            let text = d.separators[u("ordinal")].clone();
            d.commit_separator(u("ordinal"), &text);
        }
        "default" => d.set_input_default(u("piece"), &t("kind"), &js_string(&s["text"])),
        "choices" => d.set_choices(u("piece"), &t("text")),
        "ui" => d.update_piece_ui(u("piece"), &s["patch"]),
        "button" => d.update_button(u("piece"), s["patch"].clone()),
        "multiline" => d.set_multiline(u("piece"), s["on"].as_bool().unwrap()),
        "shape" => d.shape = t("shape"),
        "returns" => d.set_returns_value(s["on"].as_bool().unwrap()),
        "color" => d.pick_preset(&t("color")),
        "custom" => d.toggle_custom(),
        "pickField" => d.pick_field(s["s"].as_f64().unwrap(), s["v"].as_f64().unwrap()),
        "pickHue" => d.pick_hue(s["h"].as_f64().unwrap()),
        "hex" => d.enter_hex(&t("text")),
        "icon" => d.icon = t("name"),
        "details" => {
            d.identifier = t("identifier");
            d.description = t("description");
        }
        "submit" => {
            d.submit();
        }
        "fail" => d.fail(&t("message")),
        op => panic!("unknown op {op}"),
    }
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Generated ids named by when they first show up.
fn normalise(v: &mut Value, names: &mut HashMap<String, String>) {
    match v {
        Value::String(s) if is_uuid(s) => {
            let n = names.len();
            *s = names
                .entry(s.clone())
                .or_insert_with(|| format!("#{n}"))
                .clone();
        }
        Value::Array(a) => a.iter_mut().for_each(|v| normalise(v, names)),
        Value::Object(m) => m.values_mut().for_each(|v| normalise(v, names)),
        _ => {}
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-9
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

#[test]
fn definition_editor_edits_as_qml_does() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/definition/trace.json"
    );
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut steps = 0;
    // One editor for every case, as the harness keeps one.
    let mut d = Definition::new(Config::default(), 7);
    for c in &cases {
        let mut config = Config::default();
        configure(&mut config, &c["config"]);
        d.config = config;
        d.close_popups();
        d.sent.clear();
        if c["def"].is_null() {
            d.reset();
        } else {
            d.load(&c["def"]);
        }
        let mut got = vec![state(&d, &Value::Null)];
        for st in c["states"].as_array().unwrap().iter().skip(1) {
            run(&mut d, &st["step"]);
            got.push(state(&d, &st["step"]));
        }
        let (mut a, mut b) = (HashMap::new(), HashMap::new());
        for (i, (mut r, q)) in got
            .into_iter()
            .zip(c["states"].as_array().unwrap())
            .enumerate()
        {
            let mut q = q.clone();
            normalise(&mut r, &mut a);
            normalise(&mut q, &mut b);
            for key in q.as_object().unwrap().keys() {
                assert!(
                    same(&r[key], &q[key]),
                    "{} step {i} {}: {key}\nrust {}\nqml  {}",
                    c["name"],
                    q["step"],
                    r[key],
                    q[key]
                );
            }
            steps += 1;
        }
    }
    assert!(steps >= 296, "{steps} steps");
}
