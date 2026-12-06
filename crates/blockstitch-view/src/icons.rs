//! Lucide icon bodies, read from `Icons.qml` so both canvases draw the same
//! set. A host adds its own with `Icons::add`; an unknown name draws "info".

use std::collections::HashMap;
use std::sync::OnceLock;

const SOURCE: &str = include_str!("../../../qml/Blockstitch/Icons.qml");

fn builtin() -> &'static HashMap<String, String> {
    static ICONS: OnceLock<HashMap<String, String>> = OnceLock::new();
    ICONS.get_or_init(|| {
        let start = SOURCE.find("paths: ({").expect("Icons.qml paths");
        SOURCE[start..]
            .lines()
            .skip(1)
            .map(str::trim)
            .take_while(|l| !l.starts_with('}'))
            .filter_map(|l| {
                let entry = format!("{{{}}}", l.trim_end_matches(','));
                serde_json::from_str::<HashMap<String, String>>(&entry).ok()
            })
            .flatten()
            .collect()
    })
}

#[derive(Debug, Clone, Default)]
pub struct Icons {
    extra: HashMap<String, String>,
}

impl Icons {
    /// A host's icons, for names the built-in set lacks.
    pub fn add(&mut self, extra: impl IntoIterator<Item = (String, String)>) {
        for (name, body) in extra {
            if !builtin().contains_key(&name) {
                self.extra.entry(name).or_insert(body);
            }
        }
    }
    /// The SVG body LucideIcon draws for `name`.
    pub fn body(&self, name: &str) -> &str {
        builtin()
            .get(name)
            .or_else(|| self.extra.get(name))
            .or_else(|| builtin().get("info"))
            .map_or("", String::as_str)
    }
    /// Every built-in name, sorted as `Object.keys(Icons.paths).sort()`.
    pub fn names() -> Vec<&'static str> {
        let mut out: Vec<&str> = builtin().keys().map(String::as_str).collect();
        out.sort_unstable();
        out
    }
    pub fn count() -> usize {
        builtin().len()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_every_icon() {
        let lines = super::SOURCE
            .lines()
            .filter(|l| l.trim_start().starts_with('"'))
            .count();
        assert_eq!(super::Icons::count(), lines);
        assert!(super::Icons::default().body("play").starts_with("<polygon"));
    }
}
