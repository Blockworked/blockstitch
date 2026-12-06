//! Block silhouettes, ported line for line from `BlockSurface.qml`'s `trace()`.
//! Emits the same SVG path text, so the two can be compared byte for byte.
//! Moves to `blockstitch-view` in G1.

use serde::Deserialize;

/// What `BlockSurface` is given: its shape and, for a wrap block, its bars and mouths.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Surface {
    pub shape: String,
    pub width: f64,
    pub height: f64,
    #[serde(default = "head")]
    pub head_height: f64,
    #[serde(default = "mid")]
    pub mid_height: f64,
    #[serde(default = "foot")]
    pub foot_height: f64,
    #[serde(default = "spine")]
    pub spine: f64,
    #[serde(default)]
    pub mouth_heights: Vec<f64>,
    #[serde(default = "yes")]
    pub head_notch: bool,
    #[serde(default = "yes")]
    pub foot_tab: bool,
    #[serde(default)]
    pub flat_ends: Vec<bool>,
    #[serde(default)]
    pub part_tab: bool,
    #[serde(default)]
    pub part_mouths: Vec<bool>,
}

fn head() -> f64 {
    50.0
}
fn mid() -> f64 {
    34.0
}
fn foot() -> f64 {
    26.0
}
fn spine() -> f64 {
    20.0
}
fn yes() -> bool {
    true
}

/// How far a connector tab sticks out below a block.
pub const TAB: f64 = 8.0;
const PROFILE: [[f64; 2]; 4] = [[0.0, 0.0], [8.0, 8.0], [22.0, 8.0], [30.0, 0.0]];
const SQUARE: [[f64; 2]; 4] = [[2.0, 0.0], [2.0, 8.0], [28.0, 8.0], [28.0, 0.0]];

/// One path command, in the surface's own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cmd {
    Move(f64, f64),
    Line(f64, f64),
    /// Control point, then end point.
    Quad(f64, f64, f64, f64),
    Close,
}

#[derive(Default)]
struct Writer(Vec<Cmd>);

impl Writer {
    fn move_to(&mut self, x: f64, y: f64) {
        self.0.push(Cmd::Move(x, y));
    }
    fn line_to(&mut self, x: f64, y: f64) {
        self.0.push(Cmd::Line(x, y));
    }
    fn quad(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        self.0.push(Cmd::Quad(cx, cy, x, y));
    }
    fn close(&mut self) {
        self.0.push(Cmd::Close);
    }

    fn connector(&mut self, x0: f64, y: f64, reverse: bool, square: bool) {
        let rounding = 1.5;
        let shape = if square { SQUARE } else { PROFILE };
        let mut points = shape.to_vec();
        if reverse {
            points.reverse();
        }
        let direction = if reverse { -1.0 } else { 1.0 };
        for i in 0..points.len() {
            let p = points[i];
            let before = if i > 0 {
                points[i - 1]
            } else {
                [p[0] - direction, p[1]]
            };
            let after = if i + 1 < points.len() {
                points[i + 1]
            } else {
                [p[0] + direction, p[1]]
            };
            let incoming = (before[0] - p[0]).hypot(before[1] - p[1]);
            let outgoing = (after[0] - p[0]).hypot(after[1] - p[1]);
            self.line_to(
                x0 + p[0] + (before[0] - p[0]) * rounding / incoming,
                y + p[1] + (before[1] - p[1]) * rounding / incoming,
            );
            self.quad(
                x0 + p[0],
                y + p[1],
                x0 + p[0] + (after[0] - p[0]) * rounding / outgoing,
                y + p[1] + (after[1] - p[1]) * rounding / outgoing,
            );
        }
    }
    fn notch(&mut self, x0: f64, y: f64, square: bool) {
        self.connector(x0, y, false, square);
    }
    fn tab_to(&mut self, x0: f64, y: f64, square: bool) {
        self.connector(x0, y, true, square);
    }
}

/// The outline `BlockSurface` draws for `s`.
pub fn outline(s: &Surface) -> Vec<Cmd> {
    let mut c = Writer::default();
    let (ins, r, w, h) = (0.6, 5.0, s.width, s.height);
    if w <= 0.0 || h <= 0.0 {
        return c.0;
    }
    let (l, rr, t) = (ins, w - ins, 0.0);
    if s.shape != "wrap" {
        let top_notch = s.shape != "header";
        let bottom_tab = s.shape != "cap";
        let base = if bottom_tab { h - TAB } else { h };
        c.move_to(l + r, t);
        if top_notch {
            c.notch(13.0, t, s.part_tab);
        }
        c.line_to(rr - r, t);
        c.quad(rr, t, rr, t + r);
        c.line_to(rr, base - r);
        c.quad(rr, base, rr - r, base);
        if bottom_tab {
            c.tab_to(13.0, base, s.part_tab);
        }
        c.line_to(l + r, base);
        c.quad(l, base, l, base - r);
        c.line_to(l, t + r);
        c.quad(l, t, l + r, t);
        c.close();
        return c.0;
    }
    let sp = s.spine;
    let mouth_left = sp + ins;
    let part = |k: usize| s.part_mouths.get(k).copied().unwrap_or(false);
    c.move_to(l + r, t);
    if s.head_notch {
        c.notch(13.0, t, s.part_tab);
    }
    c.line_to(rr - r, t);
    c.quad(rr, t, rr, t + r);
    let mut y = s.head_height;
    c.line_to(rr, y - r);
    c.quad(rr, y, rr - r, y);
    c.tab_to(sp + 13.0, y, part(0));
    c.line_to(mouth_left + r, y);
    c.quad(mouth_left, y, mouth_left, y + r);
    let n = s.mouth_heights.len();
    for k in 0..n {
        let foot = k == n - 1;
        y += s.mouth_heights[k];
        c.line_to(mouth_left, y - r);
        c.quad(mouth_left, y, mouth_left + r, y);
        if !s.flat_ends.get(k).copied().unwrap_or(false) {
            c.notch(sp + 13.0, y, part(k));
        }
        c.line_to(rr - r, y);
        c.quad(rr, y, rr, y + r);
        y += if foot { s.foot_height } else { s.mid_height };
        c.line_to(rr, y - r);
        c.quad(rr, y, rr - r, y);
        if foot {
            if s.foot_tab {
                c.tab_to(13.0, y, s.part_tab);
            }
            c.line_to(l + r, y);
            c.quad(l, y, l, y - r);
        } else {
            c.tab_to(sp + 13.0, y, part(k + 1));
            c.line_to(mouth_left + r, y);
            c.quad(mouth_left, y, mouth_left, y + r);
        }
    }
    c.line_to(l, t + r);
    c.quad(l, t, l + r, t);
    c.close();
    c.0
}

/// JavaScript's `Math.round(v * 100) / 100`, printed the way JS prints numbers.
fn js(v: f64) -> String {
    let rounded = (v * 100.0 + 0.5).floor() / 100.0;
    let text = format!("{rounded}");
    if text == "-0" { "0".into() } else { text }
}

/// The path as `BlockSurface.outlinePath` spells it.
pub fn to_svg(cmds: &[Cmd]) -> String {
    cmds.iter()
        .map(|c| match *c {
            Cmd::Move(x, y) => format!("M{} {}", js(x), js(y)),
            Cmd::Line(x, y) => format!("L{} {}", js(x), js(y)),
            Cmd::Quad(cx, cy, x, y) => format!("Q{} {} {} {}", js(cx), js(cy), js(x), js(y)),
            Cmd::Close => "Z".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads the M/L/Q/C/Z path text QML shapes use (absolute commands only).
pub fn parse_svg(text: &str) -> Vec<Cmd> {
    let mut out = Vec::new();
    let mut nums = Vec::new();
    let mut cmd = ' ';
    let flush = |cmd: char, nums: &mut Vec<f64>, out: &mut Vec<Cmd>| {
        match cmd {
            'M' => {
                for (i, p) in nums.as_chunks::<2>().0.iter().enumerate() {
                    out.push(if i == 0 {
                        Cmd::Move(p[0], p[1])
                    } else {
                        Cmd::Line(p[0], p[1])
                    });
                }
            }
            'L' => nums
                .as_chunks::<2>()
                .0
                .iter()
                .for_each(|p| out.push(Cmd::Line(p[0], p[1]))),
            'Q' => nums
                .as_chunks::<4>()
                .0
                .iter()
                .for_each(|p| out.push(Cmd::Quad(p[0], p[1], p[2], p[3]))),
            'H' | 'V' => {}
            'Z' | 'z' => out.push(Cmd::Close),
            _ => {}
        }
        nums.clear();
    };
    let mut token = String::new();
    for ch in text.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_alphabetic() && ch != 'e' && ch != 'E' {
            if !token.is_empty() {
                nums.push(token.parse().unwrap_or(0.0));
                token.clear();
            }
            flush(cmd, &mut nums, &mut out);
            cmd = ch;
            if ch == 'Z' || ch == 'z' {
                flush(cmd, &mut nums, &mut out);
                cmd = ' ';
            }
        } else if ch == ' '
            || ch == ','
            || (ch == '-' && !token.is_empty() && !token.ends_with('e'))
        {
            if !token.is_empty() {
                nums.push(token.parse().unwrap_or(0.0));
                token.clear();
            }
            if ch == '-' {
                token.push(ch);
            }
        } else {
            token.push(ch);
        }
    }
    flush(cmd, &mut nums, &mut out);
    out
}
