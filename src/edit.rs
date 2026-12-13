// SPDX-License-Identifier: GPL-3.0-or-later
//! Ekrandaki yazı nesnesi ve paneldeki kutular için küçük metin düzenleyici.
use crate::platform::Key;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Edit { pub text: String, pub caret: usize, pub anchor: usize, pub multiline: bool }
pub enum Outcome { None, Changed, Submit, Copy(String), Paste }

/// Emoji birleştiricileri tek başına imleç durağı olmaz.
fn joins(c: char) -> bool { matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{300}'..='\u{36f}' | '\u{1f3fb}'..='\u{1f3ff}') }

impl Edit {
    pub fn new(text: &str, multiline: bool) -> Edit { Edit { text: text.into(), caret: text.len(), anchor: text.len(), multiline } }
    fn prev(&self, at: usize) -> usize {
        let mut i = at;
        loop {
            let Some((j, c)) = self.text[..i].char_indices().next_back() else { return 0 };
            i = j;
            if !joins(c) && !self.text[..i].ends_with('\u{200d}') { return i; }
        }
    }
    fn next(&self, at: usize) -> usize {
        let mut i = at;
        loop {
            let Some(c) = self.text[i..].chars().next() else { return i };
            i += c.len_utf8();
            if c != '\u{200d}' && !self.text[i..].chars().next().is_some_and(joins) { return i; }
        }
    }
    pub fn stops(&self, from: usize, to: usize) -> Vec<usize> {
        let mut out = vec![from];
        while *out.last().unwrap() < to { out.push(self.next(*out.last().unwrap())); }
        out
    }
    pub fn selection(&self) -> (usize, usize) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    pub fn insert(&mut self, s: &str) {
        let clean: String = s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || (*c == '\n' && self.multiline)).collect();
        let (a, b) = self.selection();
        if self.text.len() - (b - a) + clean.len() > 60_000 { return; }
        self.text.replace_range(a..b, &clean);
        self.caret = a + clean.len();
        self.anchor = self.caret;
    }
    fn line(&self, at: usize) -> (usize, usize) {
        (self.text[..at].rfind('\n').map_or(0, |i| i + 1), self.text[at..].find('\n').map_or(self.text.len(), |i| at + i))
    }
    pub fn key(&mut self, key: Key, ctrl: bool, shift: bool) -> Outcome {
        let (a, b) = self.selection();
        let to = match key {
            Key::Char('a') if ctrl => { self.anchor = 0; self.caret = self.text.len(); return Outcome::None; }
            Key::Char('c') if ctrl && a < b => return Outcome::Copy(self.text[a..b].into()),
            Key::Char('x') if ctrl && a < b => { let s = self.text[a..b].into(); self.insert(""); return Outcome::Copy(s); }
            Key::Char('v') if ctrl => return Outcome::Paste,
            Key::Enter if self.multiline => { self.insert("\n"); return Outcome::Changed; }
            Key::Enter => return Outcome::Submit,
            Key::Backspace | Key::Delete => {
                if a == b { self.anchor = if key == Key::Backspace { self.prev(self.caret) } else { self.next(self.caret) }; }
                self.insert("");
                return Outcome::Changed;
            }
            Key::Left => if a < b && !shift { a } else { self.prev(self.caret) },
            Key::Right => if a < b && !shift { b } else { self.next(self.caret) },
            Key::Home => self.line(self.caret).0,
            Key::End => self.line(self.caret).1,
            Key::Up | Key::Down => {
                let (start, end) = self.line(self.caret);
                let column = self.text[start..self.caret].chars().count();
                let (s, e) = if key == Key::Up { if start == 0 { (0, 0) } else { self.line(start - 1) } }
                    else if end == self.text.len() { (end, end) } else { self.line(end + 1) };
                self.text[s..e].char_indices().nth(column).map_or(e, |(i, _)| s + i)
            }
            _ => return Outcome::None,
        };
        self.caret = to;
        if !shift { self.anchor = to; }
        Outcome::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn turkce_ve_emoji_duzenlenir() {
        let mut e = Edit::new("Şık 👩‍🏫", true);
        e.key(Key::Backspace, false, false);
        assert_eq!(e.text, "Şık ");
        e.key(Key::Home, false, false);
        e.key(Key::Delete, false, false);
        e.insert("Ğ");
        assert_eq!((e.text.as_str(), e.caret), ("Ğık ", 2));
        e.key(Key::Enter, false, false);
        e.insert("ab");
        e.key(Key::Up, false, false);
        assert_eq!(e.caret, 0 + "Ğ".len());
        e.key(Key::Char('a'), true, false);
        e.insert("yeni");
        assert_eq!(e.text, "yeni");
    }
    #[test] fn tek_satirlik_kutuya_satir_girmez() {
        let mut e = Edit::new("", false);
        e.insert("a\r\nb\tc");
        assert_eq!(e.text, "abc");
        assert!(matches!(e.key(Key::Enter, false, false), Outcome::Submit));
    }
}
