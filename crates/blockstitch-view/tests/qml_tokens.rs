//! Theme.qml and Motion.qml carry generated copies of the Rust tokens.
//! `BLESS=1 cargo test -p blockstitch-view --test qml_tokens` rewrites them.

use blockstitch_view::tokens::{motion_qml, replace_generated, theme_qml};

fn check(file: &str, begin: &str, end: &str, block: &str) {
    let path = format!(
        "{}/../../qml/Blockstitch/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let next = replace_generated(&text, begin, end, block).expect("generated markers");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, &next).unwrap();
    } else {
        assert!(next == text, "{file} is stale; rerun with BLESS=1");
    }
}

#[test]
fn theme_qml_carries_the_tokens() {
    check(
        "Theme.qml",
        "// BEGIN GENERATED tokens",
        "// END GENERATED tokens",
        &theme_qml(),
    );
}

#[test]
fn motion_qml_carries_the_timing() {
    check(
        "Motion.qml",
        "// BEGIN GENERATED timing",
        "// END GENERATED timing",
        &motion_qml(),
    );
}
