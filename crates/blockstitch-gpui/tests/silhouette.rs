//! The Rust silhouettes must spell exactly the path QML's BlockSurface drew.

use blockstitch_gpui::scene::{Item, Scene};
use blockstitch_gpui::silhouette::{outline, parse_svg, to_svg};

#[test]
fn every_dumped_surface_matches_qml() {
    let text = include_str!("../../../tests/parity/fixtures/g0-dark-1x.json");
    let scene: Scene = serde_json::from_str(text).unwrap();
    let mut checked = 0;
    for item in &scene.items {
        if let Item::Path {
            svg,
            surface: Some(surface),
            ..
        } = item
        {
            assert_eq!(&to_svg(&outline(surface)), svg, "{} block", surface.shape);
            checked += 1;
        }
    }
    assert!(checked >= 8, "only {checked} block surfaces in the fixture");
}

#[test]
fn parsing_the_qml_path_round_trips() {
    let text = include_str!("../../../tests/parity/fixtures/g0-dark-1x.json");
    let scene: Scene = serde_json::from_str(text).unwrap();
    for item in &scene.items {
        if let Item::Path {
            svg,
            surface: Some(_),
            ..
        } = item
        {
            assert_eq!(&to_svg(&parse_svg(svg)), svg);
        }
    }
}
