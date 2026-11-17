//! Re-editing text already in the text field (pure, no I/O)
//!
//! The reedit key takes the line with the text cursor from the surrounding
//! text the application reports, and Neovim edits it. Committing replaces
//! the line: `delete_surrounding_text` removes it around the cursor and
//! `commit_string` inserts the edited text in the same commit.
//!
//! Applications differ in how much text they report (Firefox: about the
//! paragraph, sometimes only the line; Chrome: several lines), so only the
//! line is taken, the same in every application: from the newline before
//! the cursor to the one after it, or to the end of the reported text.

use serde::{Deserialize, Serialize};

/// Reported text this long may have been cut short (Firefox stops at 3999
/// bytes), so its ends are not known to be line ends
const MAX_TRUSTED_BYTES: usize = 3900;

/// The line being re-edited, as it is in the text field
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reedit {
    /// The line's text
    pub text: String,
    /// Bytes of the line before the text cursor
    pub before: usize,
    /// Bytes of the line after the text cursor
    pub after: usize,
}

impl Reedit {
    /// The line with the cursor, from `surrounding_text` (byte offsets).
    /// None when it can't be taken safely: a selection, offsets that don't
    /// fit the text, text that may have been cut short on a side without a
    /// newline, or an empty line (nothing to edit).
    pub fn from_surrounding(text: &str, cursor: u32, anchor: u32) -> Option<Self> {
        if cursor != anchor {
            return None;
        }
        let cursor = cursor as usize;
        if !text.is_char_boundary(cursor) {
            return None;
        }
        let (head, tail) = text.split_at(cursor);
        let start = head.rfind('\n').map(|i| i + 1);
        let end = tail.find('\n').map(|i| cursor + i);
        let cut_short = text.len() >= MAX_TRUSTED_BYTES;
        if cut_short && (start.is_none() || end.is_none()) {
            return None;
        }
        let start = start.unwrap_or(0);
        let end = end.unwrap_or(text.len());
        if start == end {
            return None;
        }
        Some(Self {
            text: text[start..end].to_string(),
            before: cursor - start,
            after: end - cursor,
        })
    }

    /// The text as buffer lines
    pub fn lines(&self) -> Vec<String> {
        self.text.split('\n').map(str::to_string).collect()
    }

    /// Where the text cursor is: (0-based line, byte column)
    pub fn cursor(&self) -> (usize, usize) {
        let head = &self.text[..self.before];
        match head.rfind('\n') {
            Some(i) => (head.matches('\n').count(), self.before - i - 1),
            None => (0, self.before),
        }
    }

    /// The text that replaces the line when `text` is committed, or None
    /// when nothing should be sent: unchanged, or emptied (emptying cancels
    /// the re-edit and leaves the line as it is)
    pub fn replacement<'a>(&self, text: &'a str) -> Option<&'a str> {
        (!text.is_empty() && text != self.text).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reedit(text: &str, before: usize) -> Option<Reedit> {
        Some(Reedit {
            text: text.into(),
            before,
            after: text.len() - before,
        })
    }

    #[test]
    fn whole_text_without_newlines_is_the_line() {
        assert_eq!(Reedit::from_surrounding("abcあ", 3, 3), reedit("abcあ", 3));
        assert_eq!(Reedit::from_surrounding("abc", 0, 0), reedit("abc", 0));
        assert_eq!(Reedit::from_surrounding("abc", 3, 3), reedit("abc", 3));
    }

    #[test]
    fn line_between_newlines() {
        let text = "one\ntwo three\nfour";
        assert_eq!(Reedit::from_surrounding(text, 7, 7), reedit("two three", 3));
        // Right after a newline: the start of the next line
        assert_eq!(Reedit::from_surrounding(text, 4, 4), reedit("two three", 0));
        // Right before a newline: the end of the line
        assert_eq!(Reedit::from_surrounding(text, 3, 3), reedit("one", 3));
        assert_eq!(Reedit::from_surrounding("abc\n", 3, 3), reedit("abc", 3));
    }

    #[test]
    fn nothing_to_take() {
        // Empty text or an empty line
        assert_eq!(Reedit::from_surrounding("", 0, 0), None);
        assert_eq!(Reedit::from_surrounding("abc\n", 4, 4), None);
        assert_eq!(Reedit::from_surrounding("a\n\nb", 2, 2), None);
        // A selection
        assert_eq!(Reedit::from_surrounding("abc", 1, 2), None);
        // Offsets past the end or inside a character
        assert_eq!(Reedit::from_surrounding("abc", 4, 4), None);
        assert_eq!(Reedit::from_surrounding("あ", 1, 1), None);
    }

    #[test]
    fn long_text_needs_newlines_on_both_sides() {
        let long = "x".repeat(MAX_TRUSTED_BYTES);
        assert_eq!(Reedit::from_surrounding(&long, 10, 10), None);
        let text = format!("{long}\nline\n{long}");
        let cursor = (long.len() + 3) as u32;
        assert_eq!(
            Reedit::from_surrounding(&text, cursor, cursor),
            reedit("line", 2)
        );
        let text = format!("{long}\nline");
        assert_eq!(Reedit::from_surrounding(&text, cursor, cursor), None);
    }

    #[test]
    fn lines_and_cursor() {
        let r = reedit("abあc", 5).unwrap();
        assert_eq!(r.lines(), ["abあc"]);
        assert_eq!(r.cursor(), (0, 5));
        // A text with newlines (not taken from the field, but supported)
        let r = reedit("one\nあいう", 7).unwrap();
        assert_eq!(r.lines(), ["one", "あいう"]);
        assert_eq!(r.cursor(), (1, 3));
    }

    #[test]
    fn replacement_skips_unchanged_and_empty() {
        let r = reedit("abc", 1).unwrap();
        assert_eq!(r.replacement("abd"), Some("abd"));
        assert_eq!(r.replacement("abc\ndef"), Some("abc\ndef"));
        assert_eq!(r.replacement("abc"), None);
        assert_eq!(r.replacement(""), None);
    }
}
