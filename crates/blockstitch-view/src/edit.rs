//! A one-line text field's editing, as Qt Quick's TextInput does it: the
//! cursor, selection and undo history of `QQuickTextInputPrivate`, ported
//! command for command so undo groups edits the way Qt does. Positions are
//! UTF-16 offsets, like Qt's. Held to Qt by `tests/parity/text/`.

use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd)]
enum Kind {
    Separator,
    Insert,
    Remove,
    Delete,
    RemoveSelection,
    DeleteSelection,
    SetSelection,
}

#[derive(Debug, Clone, Copy)]
struct Command {
    kind: Kind,
    pos: usize,
    unit: u16,
    sel_start: isize,
    sel_end: isize,
}

/// A key a text field handles, after the platform's key bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    Backspace,
    Delete,
    /// Ctrl+Backspace.
    DeleteWordBack,
    /// Ctrl+Delete.
    DeleteWordForward,
    SelectAll,
    Undo,
    Redo,
}

#[derive(Debug, Clone, Default)]
pub struct LineEdit {
    text: Vec<u16>,
    cursor: usize,
    // Signed like Qt's: a redone DeleteSelection leaves -1..1 selected.
    sel_start: isize,
    sel_end: isize,
    history: Vec<Command>,
    undo_state: usize,
    separator: bool,
    pub read_only: bool,
    /// `maximumLength` in UTF-16 units: typing past it is cut off.
    pub max_length: Option<usize>,
    /// `echoMode: TextInput.Password`: no copy or cut, and words and
    /// graphemes are read off the mask, one bullet per UTF-16 unit.
    pub password: bool,
}

/// The password mask character (Qt's default `passwordMaskCharacter`).
pub const MASK: char = '\u{25cf}';

/// QTextEngine's word separators, which Ctrl+arrows stop at.
fn word_separator(u: u16) -> bool {
    matches!(
        char::from_u32(u32::from(u)),
        Some(
            '.' | ','
                | '?'
                | '!'
                | '@'
                | '#'
                | '$'
                | ':'
                | ';'
                | '-'
                | '<'
                | '>'
                | '['
                | ']'
                | '('
                | ')'
                | '{'
                | '}'
                | '='
                | '/'
                | '+'
                | '%'
                | '&'
                | '^'
                | '*'
                | '\''
                | '"'
                | '`'
                | '~'
                | '|'
                | '\\'
        )
    )
}

fn white_space(u: u16) -> bool {
    char::from_u32(u32::from(u)).is_some_and(char::is_whitespace)
}

impl LineEdit {
    pub fn new(text: &str) -> Self {
        let text: Vec<u16> = text.encode_utf16().collect();
        LineEdit {
            cursor: text.len(),
            text,
            ..Self::default()
        }
    }

    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.text)
    }
    pub fn len(&self) -> usize {
        self.text.len()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    /// The cursor, in UTF-16 units. Like Qt's, a redo can leave it one past
    /// the end; draw it at `cursor().min(len())`.
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    /// The selection, empty when there is none.
    pub fn selection(&self) -> std::ops::Range<usize> {
        if self.has_selection() {
            let len = self.text.len();
            (self.sel_start.max(0) as usize).min(len)..(self.sel_end.max(0) as usize).min(len)
        } else {
            let c = self.cursor.min(self.text.len());
            c..c
        }
    }
    pub fn selected_text(&self) -> String {
        String::from_utf16_lossy(&self.text[self.selection()])
    }
    pub fn can_undo(&self) -> bool {
        !self.read_only && self.undo_state > 0
    }
    pub fn can_redo(&self) -> bool {
        !self.read_only && self.undo_state < self.history.len()
    }
    fn has_selection(&self) -> bool {
        !self.text.is_empty() && self.sel_end > self.sel_start
    }

    /// The unit the layout sees at `i`: a bullet in password mode.
    fn unit(&self, i: usize) -> u16 {
        if self.password {
            MASK as u16
        } else {
            self.text[i]
        }
    }

    /// Grapheme boundaries in UTF-16 units, both ends included.
    fn boundaries(&self) -> Vec<usize> {
        if self.password {
            return (0..=self.text.len()).collect();
        }
        let s = self.text();
        let mut out = vec![0];
        let mut at = 0;
        for g in s.graphemes(true) {
            at += g.encode_utf16().count();
            out.push(at);
        }
        out
    }
    pub fn next_position(&self, pos: usize) -> usize {
        self.boundaries()
            .into_iter()
            .find(|&b| b > pos)
            .unwrap_or(pos.max(self.text.len()))
    }
    pub fn previous_position(&self, pos: usize) -> usize {
        self.boundaries()
            .into_iter()
            .rev()
            .find(|&b| b < pos)
            .unwrap_or(0)
    }
    /// QTextLayout::nextCursorPosition with SkipWords.
    pub fn next_word(&self, mut pos: usize) -> usize {
        let len = self.text.len();
        if pos >= len {
            return pos;
        }
        if word_separator(self.unit(pos)) {
            pos += 1;
            while pos < len && word_separator(self.unit(pos)) {
                pos += 1;
            }
        } else {
            while pos < len && !white_space(self.unit(pos)) && !word_separator(self.unit(pos)) {
                pos += 1;
            }
        }
        while pos < len && white_space(self.unit(pos)) {
            pos += 1;
        }
        pos
    }
    /// QTextLayout::previousCursorPosition with SkipWords.
    pub fn previous_word(&self, mut pos: usize) -> usize {
        if pos == 0 || pos > self.text.len() {
            return pos;
        }
        while pos > 0 && white_space(self.unit(pos - 1)) {
            pos -= 1;
        }
        if pos > 0 && word_separator(self.unit(pos - 1)) {
            pos -= 1;
            while pos > 0 && word_separator(self.unit(pos - 1)) {
                pos -= 1;
            }
        } else {
            while pos > 0 && !white_space(self.unit(pos - 1)) && !word_separator(self.unit(pos - 1))
            {
                pos -= 1;
            }
        }
        pos
    }

    fn separate(&mut self) {
        self.separator = true;
    }
    fn add(&mut self, kind: Kind, pos: usize, unit: u16, sel_start: isize, sel_end: isize) {
        self.history.truncate(self.undo_state);
        if self.separator
            && self.undo_state > 0
            && self.history[self.undo_state - 1].kind != Kind::Separator
        {
            self.history.push(Command {
                kind: Kind::Separator,
                pos: self.cursor,
                unit: 0,
                sel_start: self.sel_start,
                sel_end: self.sel_end,
            });
        }
        self.separator = false;
        self.history.push(Command {
            kind,
            pos,
            unit,
            sel_start,
            sel_end,
        });
        self.undo_state = self.history.len();
    }
    fn deselect(&mut self) {
        self.sel_start = 0;
        self.sel_end = 0;
    }

    /// Puts the cursor at `pos`, extending the selection with `mark`.
    pub fn move_cursor(&mut self, pos: usize, mark: bool) {
        let pos = pos.min(self.text.len());
        if pos != self.cursor {
            self.separate();
        }
        if mark {
            let (c, p) = (self.cursor as isize, pos as isize);
            let anchor = if self.sel_end > self.sel_start && c == self.sel_start {
                self.sel_end
            } else if self.sel_end > self.sel_start && c == self.sel_end {
                self.sel_start
            } else {
                c
            };
            self.sel_start = anchor.min(p);
            self.sel_end = anchor.max(p);
        } else {
            self.deselect();
        }
        self.cursor = pos;
    }

    /// Selects `start..end` with the cursor at `end` (a drag, a double click).
    pub fn select(&mut self, start: usize, end: usize) {
        let len = self.text.len();
        let (start, end) = (start.min(len), end.min(len));
        self.move_cursor(start, false);
        self.move_cursor(end, true);
    }

    /// A double click: the word at `cursor`, less trailing spaces
    /// (`selectWordAtPos`).
    pub fn select_word_at(&mut self, cursor: usize) {
        let cursor = cursor.min(self.text.len());
        let next = if cursor + 1 > self.text.len() {
            cursor
        } else {
            cursor + 1
        };
        let c = self.previous_word(next);
        self.move_cursor(c, false);
        let mut end = self.next_word(c);
        while end > cursor && end > 0 && white_space(self.unit(end - 1)) {
            end -= 1;
        }
        self.move_cursor(end, true);
    }

    fn separate_selection(&mut self) -> bool {
        if self.has_selection() {
            self.separate();
            self.add(
                Kind::SetSelection,
                self.cursor,
                0,
                self.sel_start,
                self.sel_end,
            );
            true
        } else {
            false
        }
    }

    fn remove_selected(&mut self) {
        // Callers have already pushed the separator and the selection.
        if self.sel_start < self.sel_end && self.sel_end <= self.text.len() as isize {
            let r = self.selection();
            let (s, e, c) = (r.start, r.end, self.cursor);
            if s <= c && c < e {
                // Split so undo puts the cursor back inside the selection.
                for i in (s..=c).rev() {
                    self.add(Kind::DeleteSelection, i, self.text[i], -1, 1);
                }
                for i in (c + 1..e).rev() {
                    self.add(Kind::DeleteSelection, i - c + s - 1, self.text[i], -1, -1);
                }
            } else {
                for i in (s..e).rev() {
                    self.add(Kind::RemoveSelection, i, self.text[i], -1, -1);
                }
            }
            self.text.drain(s..e);
            if self.cursor > s {
                self.cursor -= self.cursor.min(e) - s;
            }
            self.deselect();
        }
    }

    fn internal_insert(&mut self, s: &[u16]) {
        let at = self.cursor;
        // A redo can leave Qt's cursor past the end; QString pads with spaces.
        if at > self.text.len() {
            self.text.resize(at, u16::from(b' '));
        }
        self.text.splice(at..at, s.iter().copied());
        for &u in s {
            // Qt's `Command(Insert, m_cursor++, ...)` moves the cursor before
            // addCommand records a separator, so that one stores it moved.
            self.cursor += 1;
            self.add(Kind::Insert, self.cursor - 1, u, -1, -1);
        }
    }

    fn internal_delete(&mut self, backspace: bool) {
        if self.cursor < self.text.len() {
            let kind = if backspace {
                Kind::Remove
            } else {
                Kind::Delete
            };
            self.add(kind, self.cursor, self.text[self.cursor], -1, -1);
            self.text.remove(self.cursor);
        }
    }

    /// Typed text (or an input method's commit), replacing the selection.
    pub fn insert(&mut self, s: &str) {
        if self.read_only {
            return;
        }
        if self.separate_selection() {
            self.remove_selected();
        }
        let mut units: Vec<u16> = s.encode_utf16().collect();
        if let Some(m) = self.max_length {
            units.truncate(m.saturating_sub(self.text.len()));
        }
        self.internal_insert(&units);
    }

    /// TextInput.insert(position, text): leaves the cursor and selection
    /// where they were (shifted), and records them so undo restores them.
    pub fn insert_at(&mut self, pos: usize, s: &str) {
        if pos > self.text.len() {
            return;
        }
        if self.has_selection() {
            self.add(
                Kind::SetSelection,
                self.cursor,
                0,
                self.sel_start,
                self.sel_end,
            );
        }
        let units: Vec<u16> = s.encode_utf16().collect();
        self.text.splice(pos..pos, units.iter().copied());
        for (i, &u) in units.iter().enumerate() {
            self.add(Kind::Insert, pos + i, u, -1, -1);
        }
        let n = units.len();
        if self.cursor >= pos {
            self.cursor += n;
        }
        if self.sel_start >= pos as isize {
            self.sel_start += n as isize;
        }
        if self.sel_end >= pos as isize {
            self.sel_end += n as isize;
        }
        self.add(
            Kind::SetSelection,
            self.cursor,
            0,
            self.sel_start,
            self.sel_end,
        );
    }

    fn backspace(&mut self) {
        if self.separate_selection() {
            self.remove_selected();
        } else if self.cursor > 0 {
            self.cursor -= 1;
            // The low half of a surrogate pair takes its high half with it.
            if self.cursor > 0
                && (0xDC00..0xE000).contains(&self.text[self.cursor])
                && (0xD800..0xDC00).contains(&self.text[self.cursor - 1])
            {
                self.internal_delete(true);
                self.cursor -= 1;
            }
            self.internal_delete(true);
        }
    }

    fn delete(&mut self) {
        if self.separate_selection() {
            self.remove_selected();
        } else {
            let n = self.next_position(self.cursor) - self.cursor;
            for _ in 0..n {
                self.internal_delete(false);
            }
        }
    }

    /// Ctrl+Backspace.
    fn delete_start_of_word(&mut self) {
        if !self.separate_selection() {
            let (pos, s, e) = (self.cursor, self.sel_start, self.sel_end);
            self.separate();
            self.move_cursor(self.previous_word(self.cursor), true);
            self.add(Kind::SetSelection, pos, 0, s, e);
        }
        self.remove_selected();
    }

    /// Ctrl+Delete, which unlike Ctrl+Backspace ignores a selection.
    fn delete_end_of_word(&mut self) {
        let (pos, s, e) = (self.cursor, self.sel_start, self.sel_end);
        self.separate();
        self.move_cursor(self.next_word(self.cursor), true);
        self.add(Kind::SetSelection, pos, 0, s, e);
        self.remove_selected();
    }

    fn undo(&mut self) {
        if !self.can_undo() {
            return;
        }
        self.deselect();
        while self.undo_state > 0 {
            self.undo_state -= 1;
            let cmd = self.history[self.undo_state];
            match cmd.kind {
                Kind::Insert => {
                    self.text.remove(cmd.pos);
                    self.cursor = cmd.pos;
                }
                Kind::SetSelection => {
                    self.sel_start = cmd.sel_start;
                    self.sel_end = cmd.sel_end;
                    self.cursor = cmd.pos;
                }
                Kind::Remove | Kind::RemoveSelection => {
                    self.text.insert(cmd.pos, cmd.unit);
                    self.cursor = cmd.pos + 1;
                }
                Kind::Delete | Kind::DeleteSelection => {
                    self.text.insert(cmd.pos, cmd.unit);
                    self.cursor = cmd.pos;
                }
                Kind::Separator => continue,
            }
            if self.undo_state > 0 {
                let next = self.history[self.undo_state - 1].kind;
                if next != cmd.kind
                    && next < Kind::RemoveSelection
                    && (cmd.kind < Kind::RemoveSelection || next == Kind::Separator)
                {
                    break;
                }
            }
        }
        self.separate();
    }

    fn redo(&mut self) {
        if !self.can_redo() {
            return;
        }
        self.deselect();
        while self.undo_state < self.history.len() {
            let cmd = self.history[self.undo_state];
            self.undo_state += 1;
            match cmd.kind {
                Kind::Insert => {
                    self.text.insert(cmd.pos, cmd.unit);
                    self.cursor = cmd.pos + 1;
                }
                Kind::SetSelection | Kind::Separator => {
                    self.sel_start = cmd.sel_start;
                    self.sel_end = cmd.sel_end;
                    self.cursor = cmd.pos;
                }
                Kind::Remove | Kind::Delete | Kind::RemoveSelection | Kind::DeleteSelection => {
                    self.text.remove(cmd.pos);
                    self.sel_start = cmd.sel_start;
                    self.sel_end = cmd.sel_end;
                    self.cursor = cmd.pos;
                }
            }
            if self.undo_state < self.history.len() {
                let next = self.history[self.undo_state].kind;
                if next != cmd.kind
                    && cmd.kind < Kind::RemoveSelection
                    && next != Kind::Separator
                    && (next < Kind::RemoveSelection || cmd.kind == Kind::Separator)
                {
                    break;
                }
            }
        }
    }

    /// Ctrl+V: its own undo step.
    pub fn paste(&mut self, clip: &str) {
        if self.read_only {
            return;
        }
        if !clip.is_empty() || self.has_selection() {
            self.separate();
            self.insert(clip);
            self.separate();
        }
    }

    /// Ctrl+X: returns what goes on the clipboard, if anything.
    pub fn cut(&mut self) -> Option<String> {
        if self.read_only || self.password {
            return None;
        }
        let copied = self.copy();
        self.delete();
        copied
    }

    /// Ctrl+C.
    pub fn copy(&self) -> Option<String> {
        (self.has_selection() && !self.password).then(|| self.selected_text())
    }

    pub fn key(&mut self, key: Key, shift: bool) {
        let editable = !self.read_only;
        // TextInput ignores moving off either end unless that deselects.
        if !self.has_selection()
            && ((key == Key::Left && self.cursor == 0)
                || (key == Key::Right && self.cursor == self.text.len()))
        {
            return;
        }
        match key {
            Key::Left if shift => self.move_cursor(self.previous_position(self.cursor), true),
            Key::Right if shift => self.move_cursor(self.next_position(self.cursor), true),
            Key::Left if self.has_selection() => self.move_cursor(self.selection().start, false),
            Key::Right if self.has_selection() => self.move_cursor(self.selection().end, false),
            Key::Left => self.move_cursor(self.previous_position(self.cursor), false),
            Key::Right => self.move_cursor(self.next_position(self.cursor), false),
            Key::WordLeft => self.move_cursor(self.previous_word(self.cursor), shift),
            Key::WordRight => self.move_cursor(self.next_word(self.cursor), shift),
            Key::Home => self.move_cursor(0, shift),
            Key::End => self.move_cursor(self.text.len(), shift),
            Key::SelectAll => {
                self.sel_start = 0;
                self.sel_end = 0;
                self.cursor = 0;
                self.move_cursor(self.text.len(), true);
            }
            Key::Backspace if editable => self.backspace(),
            Key::Delete if editable => self.delete(),
            Key::DeleteWordBack if editable => self.delete_start_of_word(),
            Key::DeleteWordForward if editable => self.delete_end_of_word(),
            Key::Undo => self.undo(),
            Key::Redo => self.redo(),
            _ => {}
        }
    }
}
