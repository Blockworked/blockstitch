//! Colors, sizes and animation timing. `Theme.qml` and `Motion.qml` carry
//! generated copies of these tables (`BLESS=1 cargo test -p blockstitch-view`).

/// A color for each theme, as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub dark: &'static str,
    pub light: &'static str,
}

impl Pair {
    pub fn pick(&self, dark: bool) -> &'static str {
        if dark { self.dark } else { self.light }
    }
}

/// One named color, with the comment Theme.qml shows above it.
#[derive(Debug, Clone, Copy)]
pub struct ColorToken {
    pub name: &'static str,
    pub pair: Pair,
    pub note: Option<&'static str>,
    /// Theme.qml spells this one as another token's name.
    pub alias: Option<&'static str>,
}

const fn c(name: &'static str, dark: &'static str, light: &'static str) -> ColorToken {
    ColorToken {
        name,
        pair: Pair { dark, light },
        note: None,
        alias: None,
    }
}
const fn alias(name: &'static str, of: ColorToken) -> ColorToken {
    ColorToken {
        name,
        alias: Some(of.name),
        note: None,
        ..of
    }
}
const fn n(note: &'static str, t: ColorToken) -> ColorToken {
    ColorToken {
        note: Some(note),
        ..t
    }
}

/// Theme.qml's colors, in its order.
pub const COLORS: &[ColorToken] = &[
    c("window", "#1d1e20", "#f3f4f6"),
    c("panel", "#242527", "#ffffff"),
    c("panelRaised", "#303134", "#e9ecf0"),
    c("canvas", "#27282b", "#f5f6f8"),
    c("field", "#292a2d", "#f0f2f5"),
    c("border", "#4a4b50", "#aeb5c0"),
    c("borderSoft", "#36373a", "#d7dce3"),
    c("text", "#dedee0", "#202631"),
    c("textDim", "#96979c", "#616b79"),
    c("accent", "#1597ff", "#006fc9"),
    c("accentHover", "#32a5ff", "#005eae"),
    c("danger", "#ff4848", "#c62828"),
    c("warning", "#f5b942", "#8a5900"),
    c("running", "#3ccf6e", "#18743b"),
    c("block", "#3b3c40", "#e1e5eb"),
    n(
        "Square-tab part blocks.",
        c("partBlock", "#373345", "#eee8f6"),
    ),
    c("partBlockOutline", "#8e81a5", "#857695"),
    c("partField", "#2d293a", "#f9f6fd"),
    c("partFieldBorder", "#655b77", "#a595b5"),
    c("partFieldHover", "#41394f", "#e4daef"),
    c("partFieldReference", "#8cbcff", "#285994"),
    c("blockTop", "#44454a", "#d5dbe4"),
    alias("menu", c("panelRaised", "#303134", "#e9ecf0")),
    c("hover", "#3b3c40", "#dbe1e9"),
    c("selection", "#1d3a55", "#d9eaff"),
    c("grid", "#46474d", "#c7cdd6"),
    c("warningBackground", "#33291a", "#fff3d6"),
    c("warningBorder", "#5a4220", "#d0aa53"),
    c("successBackground", "#1c2a21", "#e5f5e9"),
    c("successBorder", "#2b4a35", "#89bd98"),
    c("dangerBackground", "#4b2225", "#fde8e8"),
    c("dangerBorder", "#5c2a2c", "#dda2a2"),
];

/// The color named `name` (Theme.qml's property name) for a theme.
pub fn color(name: &str, dark: bool) -> Option<&'static str> {
    COLORS
        .iter()
        .find(|t| t.name == name)
        .map(|t| t.pair.pick(dark))
}

/// Text inside blocks: labels, fields and dropdowns. Header captions are one smaller.
pub const BLOCK_TEXT: f64 = 13.0;
pub const RADIUS: f64 = 6.0;
pub const SPACING: f64 = 12.0;

/// Animation durations in ms at speed 1 (Motion.qml). The app's animation
/// speed multiplies them; 0 turns animation off.
pub mod motion {
    /// Hover and press feedback.
    pub const QUICK: f64 = 110.0;
    /// Menus, popups, toggles and other small state changes.
    pub const NORMAL: f64 = 170.0;
    /// Dialogs and page changes.
    pub const SLOW: f64 = 240.0;
    /// Easing a mouse wheel notch to its scroll target.
    pub const SCROLL: f64 = 180.0;

    /// `Motion.dur`: a duration scaled by the speed setting, rounded like JS.
    pub fn dur(ms: f64, scale: f64) -> f64 {
        (ms * scale + 0.5).floor()
    }
}

/// Theme.qml's generated block.
pub fn theme_qml() -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "    readonly property int blockText: {}\n",
        BLOCK_TEXT
    ));
    out.push_str("    readonly property bool dark: mode === \"dark\" || (mode !== \"light\" && Qt.styleHints.colorScheme === Qt.Dark)\n");
    for t in COLORS {
        if let Some(note) = t.note {
            out.push_str(&format!("    // {note}\n"));
        }
        match t.alias {
            Some(of) => out.push_str(&format!("    readonly property color {}: {of}\n", t.name)),
            None => out.push_str(&format!(
                "    readonly property color {}: dark ? \"{}\" : \"{}\"\n",
                t.name, t.pair.dark, t.pair.light
            )),
        }
    }
    out.push_str(&format!("    readonly property int radius: {RADIUS}\n"));
    out.push_str(&format!("    readonly property int spacing: {SPACING}\n"));
    out
}

/// Motion.qml's generated block.
pub fn motion_qml() -> String {
    use motion::*;
    [
        ("Hover and press feedback.", "quick", QUICK),
        (
            "Menus, popups, toggles and other small state changes.",
            "normal",
            NORMAL,
        ),
        ("Dialogs and page changes.", "slow", SLOW),
        (
            "Easing a mouse wheel notch to its scroll target.",
            "scroll",
            SCROLL,
        ),
    ]
    .iter()
    .map(|(note, name, ms)| format!("    // {note}\n    readonly property int {name}: dur({ms})\n"))
    .collect::<Vec<_>>()
    .join("")
}

/// Swaps the text between two marker lines, keeping the markers.
pub fn replace_generated(text: &str, begin: &str, end: &str, block: &str) -> Option<String> {
    let start = text.find(begin)?;
    let after_begin = start + text[start..].find('\n')? + 1;
    let stop = after_begin + text[after_begin..].find(end)?;
    let line_start = text[..stop].rfind('\n').map_or(0, |i| i + 1);
    Some(format!(
        "{}{}{}",
        &text[..after_begin],
        block,
        &text[line_start..]
    ))
}
