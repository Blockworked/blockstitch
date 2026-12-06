//! The Rust silhouettes must spell exactly the path QML's BlockSurface drew.

use blockstitch_view::silhouette::{Surface, outline, parse_svg, to_svg};

fn surfaces() -> Vec<(Surface, String)> {
    let text = include_str!("../../../tests/parity/fixtures/g0-dark-1x.json");
    let scene: serde_json::Value = serde_json::from_str(text).unwrap();
    scene["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "path" && i["surface"].is_object())
        .map(|i| {
            let surface = serde_json::from_value(i["surface"].clone()).unwrap();
            (surface, i["svg"].as_str().unwrap().to_owned())
        })
        .collect()
}

#[test]
fn every_dumped_surface_matches_qml() {
    let all = surfaces();
    assert!(
        all.len() >= 8,
        "only {} block surfaces in the fixture",
        all.len()
    );
    for (surface, svg) in all {
        assert_eq!(to_svg(&outline(&surface)), svg, "{} block", surface.shape);
    }
}

#[test]
fn parsing_the_qml_path_round_trips() {
    for (_, svg) in surfaces() {
        assert_eq!(to_svg(&parse_svg(&svg)), svg);
    }
}
