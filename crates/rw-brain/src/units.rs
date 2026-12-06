//! What a reviewer accepts: each changed line, and each hunk with no lines.
//!
//! A line is described by what stays true of it when the code around it
//! moves: its file, whether it was added or removed, its text, and the three
//! lines before and after it on its own side of the change. Line numbers are
//! no part of it.

use rw_core::diff::{FileChange, Hunk};
use rw_protocol::brain::{AcceptedKind, LineContext};
use rw_protocol::{HunkId, LineKind};
use sha2::{Digest, Sha256};

/// How many lines of context are kept on each side of an accepted line.
pub const CONTEXT_LINES: usize = 3;

/// Text as a brain holds it. A brain is JSON, so bytes that are not UTF-8
/// are held with replacement characters, and two different texts could then
/// look equal. Beside any such text is a hash of the real bytes, and where
/// one is present matching compares the hash.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Held {
    pub text: String,
    /// SHA-256 of the bytes, in hex, when they are not valid UTF-8.
    pub hash: Option<String>,
}

impl Held {
    pub fn of(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self { text: text.to_owned(), hash: None },
            Err(_) => Self {
                text: String::from_utf8_lossy(bytes).into_owned(),
                hash: Some(
                    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect(),
                ),
            },
        }
    }
}

/// One changed line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineUnit {
    /// The path on the line's own side.
    pub file: Held,
    pub kind: AcceptedKind,
    /// The line without its line ending.
    pub text: Held,
    pub context: LineContext,
}

/// One hunk that has no lines.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HunkUnit {
    pub old_file: Held,
    pub new_file: Held,
    pub old_blob: String,
    pub new_blob: String,
    pub old_mode: String,
    pub new_mode: String,
    /// Whether this is the hunk for the file's change of mode.
    pub mode_change: bool,
}

/// Something a reviewer accepts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Unit {
    Line(LineUnit),
    Hunk(HunkUnit),
}

/// A line without its ending: a line feed, and the carriage return before it.
fn body(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// The units of every hunk of a subject, in the diff's order.
pub fn units_of(files: &[FileChange]) -> Vec<(HunkId, Vec<Unit>)> {
    files
        .iter()
        .flat_map(|file| {
            file.hunks.iter().map(move |hunk| (hunk.id.clone(), units_of_hunk(file, hunk)))
        })
        .collect()
}

fn units_of_hunk(file: &FileChange, hunk: &Hunk) -> Vec<Unit> {
    let path = |side: &Option<rw_core::diff::FileSide>| {
        Held::of(side.as_ref().map_or(&[][..], |side| &side.path))
    };
    if hunk.lines.is_empty() {
        let mode = |side: &Option<rw_core::diff::FileSide>| {
            side.as_ref().map_or_else(String::new, |side| format!("{:06o}", side.mode))
        };
        let blob = |side: &Option<rw_core::diff::FileSide>| {
            side.as_ref().map_or_else(String::new, |side| side.blob.clone())
        };
        return vec![Unit::Hunk(HunkUnit {
            old_file: path(&file.old),
            new_file: path(&file.new),
            old_blob: blob(&file.old),
            new_blob: blob(&file.new),
            old_mode: mode(&file.old),
            new_mode: mode(&file.new),
            mode_change: hunk.mode_change.is_some(),
        })];
    }

    // Each side of the hunk as that file has it: the unchanged lines, and the
    // lines this side alone holds. A changed line's context is its neighbours
    // there, which the hunk always includes, three lines deep.
    let side_of = |kind: LineKind| -> Vec<usize> {
        hunk.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.kind == LineKind::Context || line.kind == kind)
            .map(|(index, _)| index)
            .collect()
    };
    let (base_side, head_side) = (side_of(LineKind::Removed), side_of(LineKind::Added));
    let text_at =
        |index: usize| String::from_utf8_lossy(body(&hunk.lines[index].content)).into_owned();

    hunk.lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let (kind, side, file) = match line.kind {
                LineKind::Context => return None,
                LineKind::Added => (AcceptedKind::Added, &head_side, path(&file.new)),
                LineKind::Removed => (AcceptedKind::Removed, &base_side, path(&file.old)),
            };
            let at = side.iter().position(|other| *other == index)?;
            let before =
                side[at.saturating_sub(CONTEXT_LINES)..at].iter().map(|i| text_at(*i)).collect();
            let after = side[at + 1..(at + 1 + CONTEXT_LINES).min(side.len())]
                .iter()
                .map(|i| text_at(*i))
                .collect();
            Some(Unit::Line(LineUnit {
                file,
                kind,
                text: Held::of(body(&line.content)),
                context: LineContext { before, after },
            }))
        })
        .collect()
}
