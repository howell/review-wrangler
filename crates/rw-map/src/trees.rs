//! The two trees of a subject, as citations need them: which blob is at a
//! path, and the lines of a blob.

use std::collections::HashMap;
use std::rc::Rc;

use rw_core::Result;
use rw_core::diff::lines::{MAX_DIFF_BYTES, is_binary};
use rw_core::git::{Git, MODE_GITLINK, ObjectReader, TreeEntry};
use rw_protocol::map::Side;

/// A text file's bytes, with where each line starts.
#[derive(Debug)]
pub struct Text {
    bytes: Vec<u8>,
    /// The offset of each line's first byte.
    starts: Vec<usize>,
}

impl Text {
    /// Splits after each `\n`, as hunks are (Specifications → Hunk identity).
    pub fn new(bytes: Vec<u8>) -> Self {
        let mut starts = Vec::new();
        if !bytes.is_empty() {
            starts.push(0);
        }
        for (offset, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' && offset + 1 < bytes.len() {
                starts.push(offset + 1);
            }
        }
        Self { bytes, starts }
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// The bytes of lines `first` to `last`, 1-based and inclusive, with their
    /// line endings. `None` when the file has no such lines.
    pub fn lines(&self, first: usize, last: usize) -> Option<&[u8]> {
        if first == 0 || first > last || last > self.starts.len() {
            return None;
        }
        let end = self.starts.get(last).copied().unwrap_or(self.bytes.len());
        Some(&self.bytes[self.starts[first - 1]..end])
    }
}

/// What a blob holds, as far as citing it goes.
#[derive(Debug, Clone)]
pub enum Content {
    Text(Rc<Text>),
    /// A NUL byte in the first 8,000 bytes, as for hunks.
    Binary,
    /// Over the size limit for diffing, so it is not read.
    TooLarge,
}

/// Read access to the base and head trees of one subject.
pub trait Trees {
    /// The entry at `path` in one side's tree, or `None` when it has no such path.
    fn entry(&mut self, side: Side, path: &str) -> Result<Option<TreeEntry>>;

    /// What a blob holds.
    fn content(&mut self, blob: &str) -> Result<Content>;
}

/// The trees of a subject in a repository. Each tree is listed once, the
/// first time a citation names a file in it, and each blob is read once.
#[derive(Debug)]
pub struct GitTrees<'a> {
    git: &'a Git,
    base_tree: String,
    head_tree: String,
    base: Option<HashMap<Vec<u8>, TreeEntry>>,
    head: Option<HashMap<Vec<u8>, TreeEntry>>,
    objects: Option<ObjectReader>,
    contents: HashMap<String, Content>,
}

impl<'a> GitTrees<'a> {
    pub fn new(git: &'a Git, base_tree: &str, head_tree: &str) -> Self {
        Self {
            git,
            base_tree: base_tree.to_owned(),
            head_tree: head_tree.to_owned(),
            base: None,
            head: None,
            objects: None,
            contents: HashMap::new(),
        }
    }
}

impl Trees for GitTrees<'_> {
    fn entry(&mut self, side: Side, path: &str) -> Result<Option<TreeEntry>> {
        let (listing, tree) = match side {
            Side::Base => (&mut self.base, &self.base_tree),
            Side::Head => (&mut self.head, &self.head_tree),
        };
        if listing.is_none() {
            *listing = Some(self.git.tree_files(tree)?.into_iter().collect());
        }
        Ok(listing.as_ref().and_then(|files| files.get(path.as_bytes())).cloned())
    }

    fn content(&mut self, blob: &str) -> Result<Content> {
        if let Some(known) = self.contents.get(blob) {
            return Ok(known.clone());
        }
        if self.objects.is_none() {
            self.objects = Some(self.git.objects()?);
        }
        let objects = self.objects.as_mut().expect("the reader was just started");
        let content = if objects.size(blob)? > MAX_DIFF_BYTES {
            Content::TooLarge
        } else {
            let bytes = objects.blob(blob)?;
            if is_binary(&bytes) {
                Content::Binary
            } else {
                Content::Text(Rc::new(Text::new(bytes)))
            }
        };
        self.contents.insert(blob.to_owned(), content.clone());
        Ok(content)
    }
}

/// Why lines of a file cannot be cited, or why a citation does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// The side's tree has no file at that path.
    NoSuchFile {
        /// Whether the other side's tree has one.
        on_other_side: bool,
    },
    /// The path is a submodule.
    Submodule,
    Binary,
    TooLarge,
    /// The range is not inside the file, which has this many lines.
    OutsideFile {
        lines: usize,
    },
    /// The blob at the path is this one, not the one the citation names.
    OtherBlob {
        actual: String,
    },
    /// The lines' text is not what the citation quotes. It is this, when it
    /// is short enough to show.
    OtherText {
        actual: Option<String>,
    },
}

/// The file at a path, ready to be cited.
#[derive(Debug)]
pub struct Located {
    pub blob: String,
    pub text: Rc<Text>,
}

/// Finds the text file at `path` on one side.
pub fn locate(
    trees: &mut dyn Trees,
    side: Side,
    path: &str,
) -> Result<std::result::Result<Located, Fault>> {
    let Some(entry) = trees.entry(side, path)? else {
        let other = match side {
            Side::Base => Side::Head,
            Side::Head => Side::Base,
        };
        let on_other_side = trees.entry(other, path)?.is_some();
        return Ok(Err(Fault::NoSuchFile { on_other_side }));
    };
    if entry.mode == MODE_GITLINK {
        return Ok(Err(Fault::Submodule));
    }
    Ok(match trees.content(&entry.id)? {
        Content::Text(text) => Ok(Located { blob: entry.id, text }),
        Content::Binary => Err(Fault::Binary),
        Content::TooLarge => Err(Fault::TooLarge),
    })
}

/// The text of lines `first` to `last` as a citation quotes it: each line
/// with its line ending, except the last. Bytes that are not UTF-8 are
/// written as RW's JSON writes them, with replacement characters; the blob ID
/// beside the quote is what pins the bytes.
pub fn quote_of(text: &Text, first: u32, last: u32) -> Option<String> {
    let lines = String::from_utf8_lossy(text.lines(first as usize, last as usize)?);
    Some(without_last_ending(&lines).to_owned())
}

/// Whether a quote is the text of lines `first` to `last`. It may be written
/// with the last line's ending, as the file has it, or without. `None` when
/// the file has no such lines.
///
/// Only the lines are trimmed, never the quote. A range that ends in a blank
/// line is quoted as text ending in a line feed, and trimming that quote too
/// would take the blank line off.
pub fn quote_matches(text: &Text, first: u32, last: u32, quote: &str) -> Option<bool> {
    let bytes = text.lines(first as usize, last as usize)?;
    // A map can come from a stranger, and a citation can name a whole large
    // file. So the lines are read only when the quote is long enough to be
    // them: as text they are at least their own length less one line ending,
    // and at most three times it, when every byte needs a replacement
    // character. The work is then bounded by the size of the map itself.
    if quote.len() + 2 < bytes.len() || quote.len() > bytes.len().saturating_mul(3) {
        return Some(false);
    }
    let lines = String::from_utf8_lossy(bytes);
    Some(quote == lines || quote == without_last_ending(&lines))
}

/// As [`quote_of`], for telling an author what the file has: `None` when the
/// lines are too long to put in a message.
pub fn short_quote_of(text: &Text, first: u32, last: u32) -> Option<String> {
    const LONGEST: usize = 1500;
    let bytes = text.lines(first as usize, last as usize)?;
    (bytes.len() <= LONGEST).then(|| quote_of(text, first, last)).flatten()
}

/// Text without its last line ending: a line feed, and the carriage return
/// before it if there is one. A carriage return alone at the end is content
/// and stays.
pub fn without_last_ending(text: &str) -> &str {
    match text.strip_suffix('\n') {
        Some(rest) => rest.strip_suffix('\r').unwrap_or(rest),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_split_after_each_line_feed() {
        let text = Text::new(b"one\ntwo\r\nthree".to_vec());
        assert_eq!(text.line_count(), 3);
        assert_eq!(text.lines(1, 1), Some(&b"one\n"[..]));
        assert_eq!(text.lines(2, 3), Some(&b"two\r\nthree"[..]));
        assert_eq!(text.lines(1, 3), Some(&b"one\ntwo\r\nthree"[..]));
        assert_eq!(text.lines(0, 1), None);
        assert_eq!(text.lines(2, 1), None);
        assert_eq!(text.lines(3, 4), None);

        assert_eq!(Text::new(b"one\n".to_vec()).line_count(), 1);
        assert_eq!(Text::new(Vec::new()).line_count(), 0);
        assert_eq!(Text::new(b"\n\n".to_vec()).line_count(), 2);
    }

    #[test]
    fn a_quote_leaves_off_the_last_line_ending_only() {
        let text = Text::new(b"one\ntwo\r\nthree".to_vec());
        assert_eq!(quote_of(&text, 1, 1).as_deref(), Some("one"));
        assert_eq!(quote_of(&text, 1, 2).as_deref(), Some("one\ntwo"));
        assert_eq!(quote_of(&text, 2, 3).as_deref(), Some("two\r\nthree"));
        assert_eq!(quote_of(&text, 4, 4), None);

        assert_eq!(without_last_ending("a\n"), "a");
        assert_eq!(without_last_ending("a\r\n"), "a");
        assert_eq!(without_last_ending("a"), "a");
        // Alone, a carriage return is a byte of the line.
        assert_eq!(without_last_ending("a\r"), "a\r");
        assert_eq!(without_last_ending("a\n\n"), "a\n");
    }

    #[test]
    fn a_quote_is_the_lines_with_or_without_the_last_ending_and_nothing_else() {
        let text = Text::new(b"one\n\ntwo\r\n".to_vec());
        let matches = |first, last, quote: &str| quote_matches(&text, first, last, quote);
        assert_eq!(matches(1, 1, "one"), Some(true));
        assert_eq!(matches(1, 1, "one\n"), Some(true));
        assert_eq!(matches(1, 1, "one\n\n"), Some(false));
        // Lines 1 to 2 end in a blank line: its quote ends in a line feed.
        assert_eq!(matches(1, 2, "one\n"), Some(true));
        assert_eq!(matches(1, 2, "one\n\n"), Some(true));
        assert_eq!(matches(1, 2, "one"), Some(false));
        // The ending the file has, or none: not another.
        assert_eq!(matches(3, 3, "two"), Some(true));
        assert_eq!(matches(3, 3, "two\r\n"), Some(true));
        assert_eq!(matches(3, 3, "two\n"), Some(false));
        assert_eq!(matches(3, 4, "two"), None);
        // Far too short or far too long to be the lines: refused unread.
        assert_eq!(matches(1, 3, ""), Some(false));
        assert_eq!(matches(1, 1, &"x".repeat(100)), Some(false));
        // What `quote_of` gives always matches.
        for (first, last) in [(1, 1), (1, 2), (1, 3), (2, 2), (2, 3), (3, 3)] {
            let quote = quote_of(&text, first, last).expect("the lines exist");
            assert_eq!(matches(first, last, &quote), Some(true), "lines {first} to {last}");
        }
    }

    #[test]
    fn bytes_that_are_not_utf8_are_quoted_with_replacement_characters() {
        let text = Text::new(b"caf\xe9\n".to_vec());
        assert_eq!(quote_of(&text, 1, 1).as_deref(), Some("caf\u{fffd}"));
    }
}
