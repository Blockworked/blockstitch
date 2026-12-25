//! Every integration test in one binary: each test file linking GPUI on its
//! own made a 60 MB executable apiece.

#[path = "../../../blockstitch-view/tests/support/dialog_state.rs"]
mod dialog_state;
#[path = "../../examples/toy_host/host.rs"]
mod host;

mod access;
mod access_views;
mod area;
#[cfg(target_os = "linux")]
mod atspi_states;
mod branches;
mod buttons;
mod canvas;
mod collections;
mod controls;
mod definition;
mod dialog;
mod dock;
mod editor;
mod expand;
mod header_drag;
mod hover;
mod key_move;
mod list_scroll;
mod marks;
mod menus;
mod notes;
mod palette;
mod picks;
mod popups;
mod property_form;
mod row_buttons;
mod scroll_view;
mod toy_host;
mod widgets;

/// Linux and Windows shortcuts as this platform presses them: macOS moves and
/// deletes by word with Option and does the rest with Command.
fn keys(strokes: &str) -> String {
    if !cfg!(target_os = "macos") {
        return strokes.into();
    }
    let word = ["left", "right", "backspace", "delete"];
    let stroke = |s: &str| match s.strip_prefix("ctrl-") {
        Some(rest) if word.iter().any(|w| rest.ends_with(w)) => format!("alt-{rest}"),
        Some(rest) => format!("cmd-{rest}"),
        None => s.into(),
    };
    strokes.split(' ').map(stroke).collect::<Vec<_>>().join(" ")
}
