//! StitchLabel: one line of text from the tokens, in Atkinson or the
//! design language's monospace, elided at the end or in the middle (paths).

use std::sync::OnceLock;

use gpui::{
    App, ElementId, Font, FontFeatures, FontStyle, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, RenderOnce, Role, SharedString, Styled, TextRun, Window, div, px,
};

use crate::FONT_FAMILY;
use crate::access::AccessNode;
use crate::controls::Kit;

/// The design language's code stack, first installed wins; the CSS-only
/// `ui-monospace` is left out and fontconfig's `monospace` ends it.
pub const MONO_STACK: &[&str] = &[
    "SF Mono",
    "Cascadia Code",
    "JetBrains Mono",
    "Menlo",
    "Consolas",
    // GPUI on Linux can require a concrete family instead of the fontconfig alias.
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "monospace",
];

static MONO: OnceLock<SharedString> = OnceLock::new();

/// Picks the monospace family once, from the fonts this platform has.
pub(crate) fn resolve_mono(cx: &App) {
    MONO.get_or_init(|| {
        let names = cx.text_system().all_font_names();
        MONO_STACK
            .iter()
            .find(|f| names.iter().any(|n| n == *f))
            .copied()
            .unwrap_or(if cfg!(target_family = "wasm") {
                FONT_FAMILY
            } else {
                "monospace"
            })
            .to_string()
            .into()
    });
}

/// The monospace family code and identifiers use.
pub fn mono_family() -> SharedString {
    MONO.get().cloned().unwrap_or_else(|| "monospace".into())
}

/// A font in the monospace family at `weight`.
pub fn mono_font(weight: u16) -> Font {
    Font {
        family: mono_family(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight(f32::from(weight)),
        style: FontStyle::Normal,
    }
}

/// Where a label too long for its width loses text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Elide {
    /// Clipped, as a Text without `elide`.
    #[default]
    None,
    /// `Text.ElideRight`.
    Right,
    /// `Text.ElideMiddle`: keeps both ends, for paths and file names.
    Middle,
}

const ELLIPSIS: char = '\u{2026}';

/// `text` cut to fit `room` (as `width` measures) the way `how` cuts it.
pub fn elide(text: &str, room: f64, how: Elide, width: impl Fn(&str) -> f64) -> String {
    if how == Elide::None || width(text) <= room {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |keep: usize| -> String {
        match how {
            Elide::Middle => {
                // The odd character goes to the start, as Qt's does.
                let tail = keep / 2;
                let head = keep - tail;
                let mut s: String = chars[..head].iter().collect();
                s.push(ELLIPSIS);
                s.extend(&chars[chars.len() - tail..]);
                s
            }
            _ => {
                let mut s: String = chars[..keep].iter().collect();
                s.push(ELLIPSIS);
                s
            }
        }
    };
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&cut(mid)) <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    cut(lo)
}

/// One line of text in a Stitch host's page or dialog.
#[derive(IntoElement)]
pub struct StitchLabel {
    text: SharedString,
    size: f64,
    weight: u16,
    color: Hsla,
    mono: bool,
    elide: Elide,
    width: Option<f64>,
    /// Its accessibility id, and a heading level when it is one.
    access: Option<(ElementId, Option<usize>)>,
}

impl StitchLabel {
    /// 13 px regular `text`, as a block's or button's label.
    pub fn new(kit: &Kit, text: impl Into<SharedString>) -> Self {
        StitchLabel {
            text: text.into(),
            size: 13.0,
            weight: 400,
            color: kit.c("text"),
            mono: false,
            elide: Elide::None,
            width: None,
            access: None,
        }
    }
    pub fn size(mut self, size: f64) -> Self {
        self.size = size;
        self
    }
    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = weight;
        self
    }
    /// A theme color by token name (`textDim`, `danger`...).
    pub fn tone(mut self, kit: &Kit, token: &str) -> Self {
        self.color = kit.c(token);
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }
    /// In the monospace family, for code, keys and identifiers.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    /// Elides to `width` the way `how` says.
    pub fn elide(mut self, how: Elide, width: f64) -> Self {
        self.elide = how;
        self.width = Some(width);
        self
    }
    /// Exposes it to assistive technology as text, under `id` (unique
    /// among its siblings and stable across frames).
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        let level = self.access.take().and_then(|a| a.1);
        self.access = Some((id.into(), level));
        self
    }
    /// Exposes it as a heading at `level` (1 for a page title), under `id`.
    pub fn heading(mut self, id: impl Into<ElementId>, level: usize) -> Self {
        self.access = Some((id.into(), Some(level)));
        self
    }
    /// A fixed width without eliding.
    pub fn width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self
    }

    fn font(&self) -> Font {
        if self.mono {
            mono_font(self.weight)
        } else {
            Font {
                family: FONT_FAMILY.into(),
                features: FontFeatures::default(),
                fallbacks: None,
                weight: FontWeight(f32::from(self.weight)),
                style: FontStyle::Normal,
            }
        }
    }

    /// The text as it shows at its width, measured by `window`'s text system.
    pub fn shown(&self, window: &Window) -> String {
        let Some(room) = self.width.filter(|_| self.elide != Elide::None) else {
            return self.text.to_string();
        };
        let font = self.font();
        let size = px(self.size as f32);
        let width = |s: &str| {
            let run = TextRun {
                len: s.len(),
                font: font.clone(),
                color: self.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f64::from(
                window
                    .text_system()
                    .layout_line(s, size, &[run], None)
                    .width,
            )
        };
        elide(&self.text, room, self.elide, width)
    }
}

impl RenderOnce for StitchLabel {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let shown = self.shown(window);
        let font = self.font();
        let mut d = div()
            .flex_none()
            .whitespace_nowrap()
            .overflow_hidden()
            .font_family(font.family)
            .font_weight(font.weight)
            .text_size(px(self.size as f32))
            .text_color(self.color);
        if let Some(w) = self.width {
            d = d.w(px(w as f32));
        }
        match self.access {
            Some((id, level)) => {
                let mut node = AccessNode::new(
                    if level.is_some() {
                        Role::Heading
                    } else {
                        Role::Label
                    },
                    self.text.to_string(),
                );
                node.level = level;
                node.apply(d.id(id)).child(shown).into_any_element()
            }
            None => d.child(shown).into_any_element(),
        }
    }
}
