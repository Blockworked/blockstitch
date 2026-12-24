//! What blockstitch's frontends draw, decided once for both: theme tokens,
//! block silhouettes, layout, snapping and drag rules. No UI toolkit, and it
//! builds for wasm, so the QML canvas, the GPUI canvas and the website share it.

pub mod area;
pub mod collections;
pub mod comments;
pub mod controls;
pub mod definition;
pub mod definition_panel;
pub mod definition_popups;
pub mod dialogs;
pub mod drag;
pub mod edit;
pub mod icons;
pub mod layout;
pub mod lookup;
pub mod marks;
pub mod measure;
pub mod menus;
pub mod motion;
pub mod paint;
pub mod palette;
pub mod palette_drag;
pub mod palette_panel;
pub mod picture;
pub mod popups;
pub mod property_form;
pub mod qlayout;
pub mod rows;
pub mod scene;
pub mod scroll;
pub mod silhouette;
pub mod snap;
pub mod tips;
pub mod tokens;
pub mod value_drag;
