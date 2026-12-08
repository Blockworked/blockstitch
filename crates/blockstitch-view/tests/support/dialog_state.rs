//! A dialog opened as `tests/parity/dialogs-paint/states.json` describes it.

use blockstitch_view::dialogs::{Dialog, Kind, SettingsField};
use serde_json::Value;

pub fn dialog(st: &Value) -> Dialog {
    let s = |k: &str| st.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
    match s("dialog").as_str() {
        "name" => {
            let mut d = Dialog::name(&s("noun"), &s("rename"), &s("placeholder"));
            if !s("error").is_empty() {
                d.fail(&s("error"));
            }
            d
        }
        "text" => Dialog::text(&s("text"), b("monospace"), b("readOnly")),
        "settings" => {
            let fields = st["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(SettingsField::from_json)
                .collect();
            let mut d = Dialog::settings(fields, st["values"].as_object().unwrap().clone());
            if let Kind::Settings { error, .. } = &mut d.kind {
                *error = s("error");
            }
            d
        }
        _ => Dialog::new(Kind::Screen {
            title: s("title"),
            description: s("description"),
            fields: (1..=st["fields"].as_u64().unwrap_or(0))
                .map(|i| format!("Field {i}"))
                .collect(),
        }),
    }
}
