//! Plain-text output for `rw diff` and `rw hunks`.
//!
//! `rw diff` prints what looks like a git patch, with each hunk's ID after its
//! `@@` header. Lines are written as the exact bytes in the repository. The
//! format is for reading; `--json` is the one to parse.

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
    if hunk.lines.is_empty() {
        // Not something a patch tool understands, but every hunk has an ID
        // and this keeps them all in one greppable place.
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
        out.write_all(&line.content)?;
        if !line.content.ends_with(b"\n") {
            out.write_all(b"\n\\ No newline at end of file\n")?;
        }
    }
    Ok(())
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
    match (change.status, &change.old, &change.new) {
        (FileStatus::Renamed, _, _) => "renamed without changes",
        (FileStatus::Copied, _, _) => "copied without changes",
        (FileStatus::Added, _, _) => "empty file added",
        (FileStatus::Deleted, _, _) => "empty file deleted",
        (FileStatus::Modified, Some(old), Some(new)) if old.mode != new.mode => "mode changed",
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
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}

/// Writes a path, quoted the way git quotes one when it holds a control
/// character, a double quote or a backslash. Other bytes are written as they are.
fn write_path(out: &mut impl Write, prefix: &[u8], path: &[u8]) -> io::Result<()> {
    let needs_quoting =
        path.iter().any(|&byte| byte < 0x20 || byte == 0x7f || byte == b'"' || byte == b'\\');
    if !needs_quoting {
        out.write_all(prefix)?;
        return out.write_all(path);
    }
    out.write_all(b"\"")?;
    out.write_all(prefix)?;
    for &byte in path {
        match byte {
            b'"' => out.write_all(b"\\\"")?,
            b'\\' => out.write_all(b"\\\\")?,
            b'\n' => out.write_all(b"\\n")?,
            b'\t' => out.write_all(b"\\t")?,
            byte if byte < 0x20 || byte == 0x7f => write!(out, "\\{byte:03o}")?,
            byte => out.write_all(&[byte])?,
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
}
