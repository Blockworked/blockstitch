//! How a frontend measures text for layout. Qt and GPUI each answer from
//! their own font stack; tests answer from widths Qt recorded.

use std::collections::HashMap;

use serde::Deserialize;

/// Font weights the blocks use, as Qt numbers them.
pub const NORMAL: u16 = 400;
pub const DEMI_BOLD: u16 = 600;

pub trait TextMeasure {
    /// A `Text` item's implicit width and height.
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64);
    /// `TextMetrics.advanceWidth`, what combo boxes size themselves by.
    fn advance(&self, text: &str, size: f64, weight: u16) -> f64;
    /// A text field's `contentWidth`.
    fn input(&self, text: &str, size: f64, weight: u16) -> f64;
    /// A wrapping-free text area's `contentWidth` and line count.
    fn edit(&self, text: &str, size: f64, weight: u16) -> (f64, f64);
    /// Width, lines and line height of an unwrapped block text box.
    fn text_box(&self, text: &str, size: f64, weight: u16, _mono: bool) -> (f64, f64, f64) {
        let (width, lines) = self.edit(text, size, weight);
        (width, lines, self.line_height(size, weight))
    }
    /// `FontMetrics.height`.
    fn line_height(&self, size: f64, weight: u16) -> f64;
    /// A word-wrapping `Text` `width` wide: its contentWidth and height, and
    /// where each line past the first starts.
    fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> (f64, f64, Vec<usize>) {
        let breaks = self.wrap(text, size, weight, width);
        if breaks.is_empty() {
            let (w, h) = self.text(text, size, weight);
            return (w.min(width), h, breaks);
        }
        let chars: Vec<char> = text.chars().collect();
        let mut starts = vec![0];
        starts.extend(&breaks);
        starts.push(chars.len());
        let widest = starts
            .windows(2)
            .map(|p| {
                let line: String = chars[p[0]..p[1]].iter().collect();
                self.advance(line.trim_end(), size, weight)
            })
            .fold(0.0, f64::max);
        let lines = (breaks.len() + 1) as f64;
        (
            widest,
            lines * self.line_height(size, weight).ceil(),
            breaks,
        )
    }
    /// Where a text area `width` wide (padding taken off) starts each line
    /// past the first, in chars: after each newline, and where words wrap,
    /// breaking a word only when it can't fit a line of its own.
    fn wrap(&self, text: &str, size: f64, weight: u16, width: f64) -> Vec<usize> {
        let chars: Vec<char> = text.chars().collect();
        let fits = |a: usize, b: usize| {
            let s: String = chars[a..b].iter().collect();
            self.advance(s.trim_end(), size, weight) <= width
        };
        let mut out = vec![];
        let mut start = 0;
        while start < chars.len() {
            let end = chars[start..]
                .iter()
                .position(|&c| c == '\n')
                .map_or(chars.len(), |i| start + i);
            let mut line = start;
            let mut i = start;
            while i < end {
                // The next word, with the spaces after it.
                let mut j = i;
                while j < end && chars[j] != ' ' {
                    j += 1;
                }
                while j < end && chars[j] == ' ' {
                    j += 1;
                }
                if !fits(line, j) {
                    if line < i {
                        out.push(i);
                        line = i;
                    }
                    // A word too long for a line breaks where it must.
                    while !fits(line, j) {
                        let mut k = line + 1;
                        while k < j && fits(line, k + 1) {
                            k += 1;
                        }
                        out.push(k);
                        line = k;
                    }
                }
                i = j;
            }
            if end < chars.len() {
                out.push(end + 1);
            }
            start = end + 1;
        }
        out
    }
}

/// One measurement as `tests/parity/dump.js` records it.
#[derive(Debug, Clone, Deserialize)]
pub struct Measured {
    pub kind: String,
    pub text: String,
    pub size: f64,
    pub weight: u16,
    pub w: f64,
    #[serde(default)]
    pub h: f64,
    /// For `wrap`: where a text area started each line past the first.
    #[serde(default)]
    pub breaks: Vec<usize>,
}

/// Answers from a fixed list of measurements, and panics on anything else,
/// so a test notices a string the fixture never measured.
#[derive(Debug, Default)]
pub struct Table(
    HashMap<(String, String, u64, u16), (f64, f64)>,
    HashMap<(String, u64, u16), Vec<usize>>,
);

impl Table {
    pub fn new(list: &[Measured]) -> Self {
        Self(
            list.iter()
                .map(|m| {
                    let key = (m.kind.clone(), m.text.clone(), m.size.to_bits(), m.weight);
                    (key, (m.w, m.h))
                })
                .collect(),
            list.iter()
                .filter(|m| m.kind == "wrap")
                .map(|m| {
                    (
                        (m.text.clone(), m.size.to_bits(), m.weight),
                        m.breaks.clone(),
                    )
                })
                .collect(),
        )
    }

    /// A recorded measurement, if there is one.
    pub fn lookup(&self, kind: &str, text: &str, size: f64, weight: u16) -> Option<(f64, f64)> {
        self.0
            .get(&(kind.into(), text.into(), size.to_bits(), weight))
            .copied()
    }

    /// Where Qt wrapped `text`, if it was recorded wrapping.
    pub fn breaks(&self, text: &str, size: f64, weight: u16) -> Option<Vec<usize>> {
        self.1.get(&(text.into(), size.to_bits(), weight)).cloned()
    }

    fn get(&self, kind: &str, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.lookup(kind, text, size, weight).unwrap_or_else(|| {
            panic!("no {kind} measurement for {text:?} at {size}px weight {weight}")
        })
    }
}

impl TextMeasure for Table {
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.get("text", text, size, weight)
    }
    fn advance(&self, text: &str, size: f64, weight: u16) -> f64 {
        self.get("advance", text, size, weight).0
    }
    fn input(&self, text: &str, size: f64, weight: u16) -> f64 {
        // An empty field has no content, measured or not.
        if text.is_empty() {
            return self
                .lookup("input", text, size, weight)
                .map_or(0.0, |m| m.0);
        }
        self.get("input", text, size, weight).0
    }
    fn edit(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.get("edit", text, size, weight)
    }
    fn line_height(&self, size: f64, weight: u16) -> f64 {
        self.get("lineHeight", "", size, weight).0
    }
    fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> (f64, f64, Vec<usize>) {
        match self.lookup("wrap", text, size, weight) {
            Some((w, h)) => (w, h, self.wrap(text, size, weight, width)),
            None => {
                let (w, h) = self.text(text, size, weight);
                (w.min(width), h, vec![])
            }
        }
    }
    /// Only texts Qt wrapped were recorded; any other is one line.
    fn wrap(&self, text: &str, size: f64, weight: u16, _: f64) -> Vec<usize> {
        self.breaks(text, size, weight).unwrap_or_default()
    }
}
