//! Plain-text output for `rw diff` and `rw hunks`.
//!
//! `rw diff` prints what looks like a git patch, with each hunk's ID after its
//! `@@` header. The format is for reading; `--json` is the one to parse.
//!
//! Nothing a file or a file name contains reaches the terminal as a control
//! character, because a terminal obeys those: a line can erase the one before
//! it, and a right-to-left override can reorder what is read. They are written
//! in a visible form instead (Specifications → Showing unusual characters).

use std::io::{self, Write};

use rw_core::diff::{FileChange, FileSide, Hunk};
use rw_protocol::{FileStatus, LineKind};

const MODE_GITLINK: u32 = 0o160000;

/// Writes a subject's diff in patch form.
pub fn write_diff(out: &mut impl Write, changes: &[FileChange]) -> io::Result<()> {
    for change in changes {
        write_file(out, change)?;
    }
    Ok(())
}

fn write_file(out: &mut impl Write, change: &FileChange) -> io::Result<()> {
    let old = change.old.as_ref();
    let new = change.new.as_ref();
    // A patch header names both sides even when one does not exist.
    let old_path = old.or(new).map_or(&[][..], |side| &side.path);
    let new_path = new.or(old).map_or(&[][..], |side| &side.path);

    out.write_all(b"diff --git ")?;
    write_path(out, b"a/", old_path)?;
    out.write_all(b" ")?;
    write_path(out, b"b/", new_path)?;
    out.write_all(b"\n")?;

    match (change.status, old, new) {
        (FileStatus::Added, _, Some(new)) => writeln!(out, "new file mode {:06o}", new.mode)?,
        (FileStatus::Deleted, Some(old), _) => writeln!(out, "deleted file mode {:06o}", old.mode)?,
        (_, Some(old), Some(new)) if old.mode != new.mode => {
            writeln!(out, "old mode {:06o}", old.mode)?;
            writeln!(out, "new mode {:06o}", new.mode)?;
        }
        _ => {}
    }
    if let (FileStatus::Renamed | FileStatus::Copied, Some(old), Some(new)) =
        (change.status, old, new)
    {
        let verb = if change.status == FileStatus::Renamed { "rename" } else { "copy" };
        writeln!(out, "similarity index {}%", change.similarity.unwrap_or(0))?;
        write!(out, "{verb} from ")?;
        write_path(out, b"", &old.path)?;
        write!(out, "\n{verb} to ")?;
        write_path(out, b"", &new.path)?;
        out.write_all(b"\n")?;
    }

    let blob = |side: Option<&FileSide>| -> String {
        match side {
            Some(side) => side.blob.clone(),
            // An absent side is all zeros, as long as the other side's ID.
            None => "0".repeat(old.or(new).map_or(40, |side| side.blob.len())),
        }
    };
    if blob(old) != blob(new) {
        write!(out, "index {}..{}", blob(old), blob(new))?;
        match (old, new) {
            (Some(old), Some(new)) if old.mode == new.mode => writeln!(out, " {:06o}", new.mode)?,
            _ => out.write_all(b"\n")?,
        }
    }

    let has_lines = change.hunks.iter().any(|hunk| !hunk.lines.is_empty());
    if has_lines {
        out.write_all(b"--- ")?;
        match old {
            Some(old) => write_path(out, b"a/", &old.path)?,
            None => out.write_all(b"/dev/null")?,
        }
        out.write_all(b"\n+++ ")?;
        match new {
            Some(new) => write_path(out, b"b/", &new.path)?,
            None => out.write_all(b"/dev/null")?,
        }
        out.write_all(b"\n")?;
    } else if change.binary {
        out.write_all(b"Binary files ")?;
        write_path(out, b"a/", old_path)?;
        out.write_all(b" and ")?;
        write_path(out, b"b/", new_path)?;
        out.write_all(b" differ\n")?;
    }

    for hunk in &change.hunks {
        write_hunk(out, change, hunk)?;
    }
    Ok(())
}

fn write_hunk(out: &mut impl Write, change: &FileChange, hunk: &Hunk) -> io::Result<()> {
    // Not something a patch tool understands, but every hunk has an ID and
    // this keeps them all in one greppable place.
    if let Some((old, new)) = hunk.mode_change {
        return writeln!(out, "@@ -0,0 +0,0 @@ {} (mode {old:06o} to {new:06o})", hunk.id);
    }
    if hunk.lines.is_empty() {
        return writeln!(out, "@@ -0,0 +0,0 @@ {} ({})", hunk.id, why_no_lines(change));
    }

    let side = |start: u32, count: u32| {
        if count == 1 { start.to_string() } else { format!("{start},{count}") }
    };
    writeln!(
        out,
        "@@ -{} +{} @@ {}",
        side(hunk.old_start, hunk.old_lines),
        side(hunk.new_start, hunk.new_lines),
        hunk.id
    )?;
    for line in &hunk.lines {
        out.write_all(match line.kind {
            LineKind::Context => b" ",
            LineKind::Removed => b"-",
            LineKind::Added => b"+",
        })?;
        write_line(out, &line.content)?;
    }
    Ok(())
}

/// Writes one line of a file, with its terminator.
fn write_line(out: &mut impl Write, content: &[u8]) -> io::Result<()> {
    // A terminator moves to the next line and nothing else, so it is written
    // as it is. Any other carriage return or control character is shown.
    let (body, terminator): (&[u8], &[u8]) = if let Some(body) = content.strip_suffix(b"\r\n") {
        (body, b"\r\n")
    } else if let Some(body) = content.strip_suffix(b"\n") {
        (body, b"\n")
    } else {
        (content, b"\n\\ No newline at end of file\n")
    };
    for chunk in body.utf8_chunks() {
        for character in chunk.valid().chars() {
            match shown(character) {
                Some(visible) => out.write_all(visible.as_bytes())?,
                None => write!(out, "{character}")?,
            }
        }
        for byte in chunk.invalid() {
            write!(out, "<{byte:02X}>")?;
        }
    }
    out.write_all(terminator)
}

/// Text from a map or a repository, made safe to print: every character a
/// terminal would obey is in its visible form, a line break included, so that
/// what a stranger wrote stays on the line RW put it on.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match shown(character) {
            Some(shown) => out.push_str(&shown),
            None => out.push(character),
        }
    }
    out
}

/// The visible form of a character a terminal would obey or not draw, or
/// `None` for a character that is written as it is.
///
/// The page shows the same characters the same way (`web/src/display.ts`).
fn shown(character: char) -> Option<String> {
    let code = u32::from(character);
    match code {
        0x09 => None,
        // Control pictures: U+2400 is the picture of U+0000, and so on.
        0x00..=0x1F => char::from_u32(0x2400 + code).map(String::from),
        0x7F => Some('\u{2421}'.to_string()),
        // The second set of control characters; U+009B starts an escape sequence.
        0x80..=0x9F => Some(format!("<U+{code:04X}>")),
        // Characters that reorder the text around them.
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069 => {
            Some(format!("<U+{code:04X}>"))
        }
        // Characters with no width, and separators a terminal may break a line at.
        0x200B | 0x2060 | 0xFEFF | 0x2028 | 0x2029 => Some(format!("<U+{code:04X}>")),
        _ => None,
    }
}

/// Why a file change has one hunk with no lines.
fn why_no_lines(change: &FileChange) -> &'static str {
    let is_submodule =
        |side: &Option<FileSide>| side.as_ref().is_some_and(|side| side.mode == MODE_GITLINK);
    if is_submodule(&change.old) || is_submodule(&change.new) {
        return "submodule";
    }
    if change.binary {
        return "binary file";
    }
    if change.too_large {
        return "too large to diff";
    }
    match (change.status, &change.old, &change.new) {
        (FileStatus::Renamed, _, _) => "renamed without changes",
        (FileStatus::Copied, _, _) => "copied without changes",
        (FileStatus::Added, _, _) => "empty file added",
        (FileStatus::Deleted, _, _) => "empty file deleted",
        (FileStatus::Modified, _, _) => "no changed lines",
    }
}

/// Writes one line per hunk: its ID, the file's status, its ranges and its path.
pub fn write_hunk_list(out: &mut impl Write, changes: &[FileChange]) -> io::Result<()> {
    for change in changes {
        let letter = match change.status {
            FileStatus::Added => 'A',
            FileStatus::Deleted => 'D',
            FileStatus::Modified => 'M',
            FileStatus::Renamed => 'R',
            FileStatus::Copied => 'C',
        };
        for hunk in &change.hunks {
            write!(
                out,
                "{}  {letter}  -{},{} +{},{}  ",
                hunk.id, hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
            )?;
            match (change.status, &change.old, &change.new) {
                (FileStatus::Renamed | FileStatus::Copied, Some(old), Some(new)) => {
                    write_path(out, b"", &old.path)?;
                    out.write_all(b" -> ")?;
                    write_path(out, b"", &new.path)?;
                }
                (_, old, new) => {
                    let side = new.as_ref().or(old.as_ref());
                    write_path(out, b"", side.map_or(&[][..], |side| &side.path))?;
                }
            }
            if let Some((old, new)) = hunk.mode_change {
                write!(out, "  (mode {old:06o} to {new:06o})")?;
            }
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}

/// Writes a path, quoted the way git quotes one when it holds a double quote, a
/// backslash, a byte that is not UTF-8, or a character [`shown`] would not
/// write as it is. Inside the quotes those bytes are octal escapes, so the
/// exact name can be read back. Any other path is written as it is.
fn write_path(out: &mut impl Write, prefix: &[u8], path: &[u8]) -> io::Result<()> {
    let needs_quoting = path.utf8_chunks().any(|chunk| {
        !chunk.invalid().is_empty()
            || chunk.valid().chars().any(|character| {
                matches!(character, '"' | '\\' | '\t') || shown(character).is_some()
            })
    });
    if !needs_quoting {
        out.write_all(prefix)?;
        return out.write_all(path);
    }
    out.write_all(b"\"")?;
    out.write_all(prefix)?;
    for chunk in path.utf8_chunks() {
        for character in chunk.valid().chars() {
            match character {
                '"' => out.write_all(b"\\\"")?,
                '\\' => out.write_all(b"\\\\")?,
                '\n' => out.write_all(b"\\n")?,
                '\t' => out.write_all(b"\\t")?,
                character if shown(character).is_some() => {
                    let mut buffer = [0; 4];
                    for byte in character.encode_utf8(&mut buffer).bytes() {
                        write!(out, "\\{byte:03o}")?;
                    }
                }
                character => write!(out, "{character}")?,
            }
        }
        for byte in chunk.invalid() {
            write!(out, "\\{byte:03o}")?;
        }
    }
    out.write_all(b"\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quoted(path: &[u8]) -> String {
        let mut out = Vec::new();
        write_path(&mut out, b"a/", path).expect("writing to a Vec cannot fail");
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn ordinary_paths_are_written_as_they_are() {
        assert_eq!(quoted(b"src/main.rs"), "a/src/main.rs");
        assert_eq!(quoted(b"dir with spaces/file.txt"), "a/dir with spaces/file.txt");
        assert_eq!(quoted("unicode/h\u{e9}llo.txt".as_bytes()), "a/unicode/h\u{e9}llo.txt");
    }

    #[test]
    fn awkward_paths_are_quoted_like_git() {
        assert_eq!(quoted(b"tab\there"), "\"a/tab\\there\"");
        assert_eq!(quoted(b"quote\"d"), "\"a/quote\\\"d\"");
        assert_eq!(quoted(b"back\\slash"), "\"a/back\\\\slash\"");
        assert_eq!(quoted(b"bell\x07"), "\"a/bell\\007\"");
    }

    #[test]
    fn names_a_terminal_would_obey_or_cannot_show_are_quoted_byte_for_byte() {
        // An escape sequence, a right-to-left override, and bytes that are not UTF-8.
        assert_eq!(quoted(b"ctl\x1b[2Kname"), "\"a/ctl\\033[2Kname\"");
        assert_eq!(quoted("photo\u{202e}gnp.exe".as_bytes()), "\"a/photo\\342\\200\\256gnp.exe\"");
        assert_eq!(quoted(b"key\xff.rs"), "\"a/key\\377.rs\"");
        assert_eq!(quoted("csi\u{9b}".as_bytes()), "\"a/csi\\302\\233\"");
    }

    /// Whether text could change what a terminal shows around it: any control
    /// character but a tab and a line's own terminator, or a character that
    /// reorders or hides text. Written from the specification's ranges, not
    /// from `shown`.
    fn a_terminal_would_obey(text: &str) -> bool {
        let characters: Vec<char> = text.chars().collect();
        characters.iter().enumerate().any(|(index, character)| match u32::from(*character) {
            0x09 | 0x0A => false,
            0x0D => characters.get(index + 1) != Some(&'\n'),
            0x00..=0x1F | 0x7F..=0x9F => true,
            0x061C | 0x200E | 0x200F | 0x200B | 0x2060 | 0xFEFF | 0x2028 | 0x2029 => true,
            0x202A..=0x202E | 0x2066..=0x2069 => true,
            _ => false,
        })
    }

    proptest::proptest! {
        /// Invariant: whatever bytes a line holds, what is written for it is
        /// UTF-8 with nothing in it a terminal would obey.
        #[test]
        fn no_line_can_reach_the_terminal_as_control_characters(
            content in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..200),
        ) {
            let mut out = Vec::new();
            write_line(&mut out, &content).expect("writing to a Vec cannot fail");
            let text = String::from_utf8(out).expect("what is written to a terminal is UTF-8");
            proptest::prop_assert!(!a_terminal_would_obey(&text), "{:?}", text);
        }

        /// The same for a file name, which is also written without a line break.
        #[test]
        fn no_file_name_can_reach_the_terminal_as_control_characters(
            path in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..80),
        ) {
            let mut out = Vec::new();
            write_path(&mut out, b"a/", &path).expect("writing to a Vec cannot fail");
            let text = String::from_utf8(out).expect("what is written to a terminal is UTF-8");
            proptest::prop_assert!(!a_terminal_would_obey(&text), "{:?}", text);
            proptest::prop_assert!(!text.contains('\n') && !text.contains('\r'), "{:?}", text);
        }

        /// And for text printed inside a message, which may not break the line either.
        #[test]
        fn no_message_text_can_reach_the_terminal_as_control_characters(
            text in "[a-z \\x00-\\x1f\\x7f-\\u{a0}\\u{61c}\\u{200b}-\\u{200f}\\u{2028}-\\u{202e}\\u{2060}-\\u{2069}\\u{feff}]{0,60}",
        ) {
            let written = visible(&text);
            proptest::prop_assert!(!a_terminal_would_obey(&written), "{:?}", written);
            proptest::prop_assert!(!written.contains('\n') && !written.contains('\r'), "{:?}", written);
        }

        /// And for text: valid UTF-8 with those characters scattered through it.
        #[test]
        fn no_text_can_reach_the_terminal_as_control_characters(
            text in "[a-z \\x00-\\x1f\\x7f-\\u{a0}\\u{61c}\\u{200b}-\\u{200f}\\u{2028}-\\u{202e}\\u{2060}-\\u{2069}\\u{feff}]{0,60}",
        ) {
            let mut out = Vec::new();
            write_line(&mut out, text.as_bytes()).expect("writing to a Vec cannot fail");
            let written = String::from_utf8(out).expect("UTF-8");
            proptest::prop_assert!(!a_terminal_would_obey(&written), "{:?}", written);
        }
    }

    fn line(content: &[u8]) -> String {
        let mut out = Vec::new();
        write_line(&mut out, content).expect("writing to a Vec cannot fail");
        String::from_utf8(out).expect("what is written to a terminal is UTF-8")
    }

    #[test]
    fn ordinary_lines_are_written_as_they_are() {
        assert_eq!(line(b"let x = 1;\n"), "let x = 1;\n");
        assert_eq!(line(b"\tindented\n"), "\tindented\n");
        assert_eq!(line("h\u{e9}llo \u{1f600}\n".as_bytes()), "h\u{e9}llo \u{1f600}\n");
        assert_eq!(line(b"windows\r\n"), "windows\r\n");
        assert_eq!(line(b"no newline"), "no newline\n\\ No newline at end of file\n");
    }

    #[test]
    fn what_a_terminal_would_obey_is_shown_instead() {
        // Erase the line, move up, erase again: the attack from the M0 review.
        assert_eq!(line(b"\x1b[2K\x1b[1Ahidden\n"), "\u{241b}[2K\u{241b}[1Ahidden\n");
        assert_eq!(line(b"over\rwritten\n"), "over\u{240d}written\n");
        assert_eq!(
            line(b"nul\0 bell\x07 back\x08 del\x7f\n"),
            "nul\u{2400} bell\u{2407} back\u{2408} del\u{2421}\n"
        );
        assert_eq!(line("csi\u{9b}31m\n".as_bytes()), "csi<U+009B>31m\n");
        assert_eq!(
            line("a\u{202e}b\u{2066}c\u{200b}d\n".as_bytes()),
            "a<U+202E>b<U+2066>c<U+200B>d\n"
        );
        assert_eq!(line(b"caf\xe9\n"), "caf<E9>\n");
        // A carriage return that is not part of the terminator, with none after it.
        assert_eq!(line(b"last\r"), "last\u{240d}\n\\ No newline at end of file\n");
    }
}
