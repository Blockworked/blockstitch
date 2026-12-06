//! A multi-line text area's editing, as Qt Quick's TextEdit and TextArea
//! move through text: the one-line editing of `LineEdit`, plus visual lines,
//! Up and Down with a remembered x, line-wise Home and End, and Enter for a
//! new line. Positions are UTF-16 offsets. Held to Qt by `tests/parity/area/`.

use crate::edit::{Key, LineEdit};

/// Where each visual line starts, in UTF-16 units.
#[derive(Debug, Clone, PartialEq)]
pub struct Lines {
    text: Vec<u16>,
    starts: Vec<usize>,
}

impl Lines {
    /// `text` broken after each newline and at `breaks`, which count chars
    /// (`TextMeasure::wrap`).
    pub fn new(text: &str, breaks: &[usize]) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let utf16 = |c: usize| -> usize {
            chars[..c.min(chars.len())]
                .iter()
                .map(|c| c.len_utf16())
                .sum()
        };
        let mut starts = vec![0];
        let mut at = 0;
        for c in &chars {
            at += c.len_utf16();
            if *c == '\n' {
                starts.push(at);
            }
        }
        starts.extend(breaks.iter().map(|&b| utf16(b)));
        starts.sort_unstable();
        starts.dedup();
        Lines {
            text: text.encode_utf16().collect(),
            starts,
        }
    }

    pub fn count(&self) -> usize {
        self.starts.len()
    }

    /// The line `pos` shows on: a wrap point starts the next line.
    pub fn line_of(&self, pos: usize) -> usize {
        self.starts.iter().rposition(|&s| s <= pos).unwrap_or(0)
    }

    pub fn start(&self, line: usize) -> usize {
        self.starts[line]
    }

    /// Where the cursor stops at the line's end: before its newline, or
    /// before the space a wrap left at its end.
    pub fn end(&self, line: usize) -> usize {
        match self.starts.get(line + 1) {
            None => self.text.len(),
            Some(&next) => {
                let last = self.text.get(next - 1).copied();
                let space = last.and_then(|u| char::from_u32(u32::from(u)));
                if space.is_some_and(char::is_whitespace) {
                    next - 1
                } else {
                    next
                }
            }
        }
    }

    /// The text of `line` up to `pos`.
    pub fn prefix(&self, line: usize, pos: usize) -> String {
        String::from_utf16_lossy(&self.text[self.start(line)..pos.max(self.start(line))])
    }

    /// The position on `line` nearest `x`, given each prefix's width.
    pub fn at_x(&self, line: usize, x: f64, width: &dyn Fn(&str) -> f64) -> usize {
        let (start, end) = (self.start(line), self.end(line));
        let mut best = (start, f64::INFINITY);
        let mut pos = start;
        loop {
            let d = (width(&self.prefix(line, pos)) - x).abs();
            if d < best.1 {
                best = (pos, d);
            }
            if pos >= end {
                break;
            }
            pos += 1;
            // Never stop inside a surrogate pair.
            if pos < end && (0xDC00..0xE000).contains(&self.text[pos]) {
                pos += 1;
            }
        }
        best.0
    }
}

/// A key a text area takes beyond a line edit's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaKey {
    Line(Key),
    Up,
    Down,
    /// Ctrl+Home and Ctrl+End.
    Start,
    End,
    /// Enter.
    Newline,
}

#[derive(Debug, Clone, Default)]
pub struct Area {
    pub edit: LineEdit,
    /// The x Up and Down keep to, from the first of a run of them.
    goal: Option<f64>,
}

impl Area {
    pub fn new(text: &str) -> Self {
        Area {
            edit: LineEdit::new(text),
            goal: None,
        }
    }

    /// A click on `line` at `x`.
    pub fn press(
        &mut self,
        lines: &Lines,
        line: usize,
        x: f64,
        width: &dyn Fn(&str) -> f64,
        mark: bool,
    ) {
        let line = line.min(lines.count() - 1);
        self.goal = None;
        self.edit.move_cursor(lines.at_x(line, x, width), mark);
    }

    pub fn key(&mut self, key: AreaKey, shift: bool, lines: &Lines, width: &dyn Fn(&str) -> f64) {
        let c = self.edit.cursor().min(self.edit.len());
        let line = lines.line_of(c);
        match key {
            AreaKey::Up | AreaKey::Down => {
                let x = *self
                    .goal
                    .get_or_insert_with(|| width(&lines.prefix(line, c)));
                let to = if key == AreaKey::Up {
                    // Up on the first line goes nowhere.
                    line.checked_sub(1).map(|l| lines.at_x(l, x, width))
                } else if line + 1 < lines.count() {
                    Some(lines.at_x(line + 1, x, width))
                } else {
                    // Down on the last line goes to the end.
                    Some(self.edit.len())
                };
                if let Some(to) = to {
                    self.edit.move_cursor(to, shift);
                }
                return;
            }
            AreaKey::Line(Key::Home) => self.edit.move_cursor(lines.start(line), shift),
            AreaKey::Line(Key::End) => self.edit.move_cursor(lines.end(line), shift),
            AreaKey::Start => self.edit.move_cursor(0, shift),
            AreaKey::End => self.edit.move_cursor(self.edit.len(), shift),
            AreaKey::Newline => {
                if !self.edit.read_only {
                    self.edit.insert("\n");
                }
            }
            AreaKey::Line(k) => self.edit.key(k, shift),
        }
        self.goal = None;
    }
}
