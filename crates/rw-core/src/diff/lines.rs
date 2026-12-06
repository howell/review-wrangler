//! The pinned line diff (D-12; Specifications → Hunk identity).
//!
//! Everything here is part of hunk format `h1`: changing any constant, the
//! algorithm, or how lines are split changes hunk IDs.

use imara_diff::{Algorithm, Diff, InternedInput};
use rw_protocol::LineKind;

/// Unchanged lines shown on each side of a hunk.
pub const CONTEXT_LINES: u32 = 3;

/// Two blocks of changed lines belong to one hunk when at most this many
/// unchanged lines lie between them. As in git, it is twice the context: the
/// blocks' context would touch or overlap.
pub const MERGE_DISTANCE: u32 = 2 * CONTEXT_LINES;

/// A file is binary when a NUL byte appears in this many leading bytes, as in git.
pub const BINARY_SNIFF_LEN: usize = 8000;

/// A file with more bytes than this on either side is not diffed line by line,
/// and is not read at all: 50 MiB.
pub const MAX_DIFF_BYTES: u64 = 50 * 1024 * 1024;

/// A file with more lines than this on either side is not diffed line by line.
pub const MAX_DIFF_LINES: usize = 500_000;

/// One hunk of a text diff, before it has an ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextHunk<'a> {
    /// How many base lines come before the hunk.
    pub old_offset: u32,
    /// How many base lines the hunk spans, counting context.
    pub old_lines: u32,
    /// How many head lines come before the hunk.
    pub new_offset: u32,
    /// How many head lines the hunk spans, counting context.
    pub new_lines: u32,
    pub lines: Vec<TextLine<'a>>,
}

/// One line of a hunk. `content` keeps the line's terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLine<'a> {
    pub kind: LineKind,
    /// The 1-based line number at base, for context and removed lines.
    pub old_number: Option<u32>,
    /// The 1-based line number at head, for context and added lines.
    pub new_number: Option<u32>,
    pub content: &'a [u8],
}

/// Whether content is binary: a NUL byte in its first [`BINARY_SNIFF_LEN`] bytes.
pub fn is_binary(content: &[u8]) -> bool {
    content[..content.len().min(BINARY_SNIFF_LEN)].contains(&0)
}

/// Whether content has more lines than RW diffs: over [`MAX_DIFF_LINES`].
pub fn has_too_many_lines(content: &[u8]) -> bool {
    split_lines(content).nth(MAX_DIFF_LINES).is_some()
}

/// Splits content into lines. Each line keeps its `\n`; the last line has none
/// when the content does not end in one. `\r` is an ordinary byte.
pub fn split_lines(content: &[u8]) -> impl Iterator<Item = &[u8]> {
    content.split_inclusive(|&byte| byte == b'\n')
}

/// Diffs two texts into hunks.
///
/// Lines are compared byte for byte, terminator included, with imara-diff's
/// histogram algorithm followed by its indent heuristic, which settles where a
/// change sits when it could slide up or down. Whitespace is never ignored.
pub fn diff_lines<'a>(old: &'a [u8], new: &'a [u8]) -> Vec<TextHunk<'a>> {
    let input = InternedInput::new(old, new);
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);

    let old_lines: Vec<&'a [u8]> =
        input.before.iter().map(|&token| input.interner[token]).collect();
    let new_lines: Vec<&'a [u8]> = input.after.iter().map(|&token| input.interner[token]).collect();
    let old_total = old_lines.len() as u32;

    // Group blocks of changed lines that sit close enough to share a hunk.
    let mut groups: Vec<Vec<imara_diff::Hunk>> = Vec::new();
    for block in diff.hunks() {
        match groups.last_mut() {
            Some(group)
                if block.before.start
                    - group.last().expect("groups are never empty").before.end
                    <= MERGE_DISTANCE =>
            {
                group.push(block);
            }
            _ => groups.push(vec![block]),
        }
    }

    groups
        .into_iter()
        .map(|group| {
            let first = group.first().expect("groups are never empty");
            let last = group.last().expect("groups are never empty");

            let leading = CONTEXT_LINES.min(first.before.start);
            let old_offset = first.before.start - leading;
            let new_offset = first.after.start - leading;
            let old_end = (last.before.end + CONTEXT_LINES).min(old_total);
            let trailing = old_end - last.before.end;
            let new_end = last.after.end + trailing;

            let mut lines = Vec::new();
            let mut old_at = old_offset;
            let mut new_at = new_offset;
            let context_until =
                |target: u32, lines: &mut Vec<TextLine<'a>>, old_at: &mut u32, new_at: &mut u32| {
                    while *old_at < target {
                        lines.push(TextLine {
                            kind: LineKind::Context,
                            old_number: Some(*old_at + 1),
                            new_number: Some(*new_at + 1),
                            content: old_lines[*old_at as usize],
                        });
                        *old_at += 1;
                        *new_at += 1;
                    }
                };
            for block in &group {
                context_until(block.before.start, &mut lines, &mut old_at, &mut new_at);
                for index in block.before.clone() {
                    lines.push(TextLine {
                        kind: LineKind::Removed,
                        old_number: Some(index + 1),
                        new_number: None,
                        content: old_lines[index as usize],
                    });
                }
                for index in block.after.clone() {
                    lines.push(TextLine {
                        kind: LineKind::Added,
                        old_number: None,
                        new_number: Some(index + 1),
                        content: new_lines[index as usize],
                    });
                }
                old_at = block.before.end;
                new_at = block.after.end;
            }
            context_until(old_end, &mut lines, &mut old_at, &mut new_at);

            TextHunk {
                old_offset,
                old_lines: old_end - old_offset,
                new_offset,
                new_lines: new_end - new_offset,
                lines,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Renders hunks the way a unified diff would, for readable assertions.
    fn render(old: &str, new: &str) -> String {
        let mut out = String::new();
        for hunk in diff_lines(old.as_bytes(), new.as_bytes()) {
            out.push_str(&format!(
                "@@ -{},{} +{},{} @@\n",
                hunk.old_offset, hunk.old_lines, hunk.new_offset, hunk.new_lines
            ));
            for line in hunk.lines {
                let sign = match line.kind {
                    LineKind::Context => ' ',
                    LineKind::Removed => '-',
                    LineKind::Added => '+',
                };
                let text =
                    String::from_utf8_lossy(line.content).replace('\r', "\\r").replace('\n', "\\n");
                out.push_str(&format!("{sign}{text}\n"));
            }
        }
        out
    }

    fn numbered(count: usize) -> Vec<String> {
        (1..=count).map(|n| format!("line {n}\n")).collect()
    }

    #[test]
    fn identical_texts_have_no_hunks() {
        assert!(diff_lines(b"a\nb\n", b"a\nb\n").is_empty());
        assert!(diff_lines(b"", b"").is_empty());
    }

    #[test]
    fn a_change_gets_three_lines_of_context_each_side() {
        let old = numbered(10).concat();
        let mut lines = numbered(10);
        lines[4] = "line five\n".into();
        let new = lines.concat();
        assert_eq!(
            render(&old, &new),
            "@@ -1,7 +1,7 @@\n line 2\\n\n line 3\\n\n line 4\\n\n-line 5\\n\n+line five\\n\n line 6\\n\n line 7\\n\n line 8\\n\n"
        );
    }

    #[test]
    fn context_stops_at_the_ends_of_the_file() {
        assert_eq!(render("a\nb\n", "A\nb\n"), "@@ -0,2 +0,2 @@\n-a\\n\n+A\\n\n b\\n\n");
        assert_eq!(render("a\nb\n", "a\nB\n"), "@@ -0,2 +0,2 @@\n a\\n\n-b\\n\n+B\\n\n");
    }

    #[test]
    fn added_and_emptied_files_are_one_hunk() {
        assert_eq!(render("", "a\nb\n"), "@@ -0,0 +0,2 @@\n+a\\n\n+b\\n\n");
        assert_eq!(render("a\nb\n", ""), "@@ -0,2 +0,0 @@\n-a\\n\n-b\\n\n");
    }

    /// Two one-line changes with `gap` unchanged lines between them.
    fn two_changes(gap: usize) -> (String, String) {
        let old = numbered(gap + 12);
        let mut new = old.clone();
        let first = 5;
        let second = first + gap + 1;
        new[first] = "first change\n".into();
        new[second] = "second change\n".into();
        (old.concat(), new.concat())
    }

    #[test]
    fn changes_six_lines_apart_share_a_hunk() {
        let (old, new) = two_changes(6);
        let hunks = diff_lines(old.as_bytes(), new.as_bytes());
        assert_eq!(hunks.len(), 1, "a gap of 6 is merged, as in git");
        let hunk = &hunks[0];
        assert_eq!((hunk.old_offset, hunk.old_lines), (2, 3 + 1 + 6 + 1 + 3));
        let context = hunk.lines.iter().filter(|line| line.kind == LineKind::Context).count();
        assert_eq!(context, 3 + 6 + 3);
    }

    #[test]
    fn changes_seven_lines_apart_are_two_hunks() {
        let (old, new) = two_changes(7);
        let hunks = diff_lines(old.as_bytes(), new.as_bytes());
        assert_eq!(hunks.len(), 2, "a gap of 7 leaves one line that neither hunk shows");
        assert_eq!((hunks[0].old_offset, hunks[0].old_lines), (2, 7));
        assert_eq!((hunks[1].old_offset, hunks[1].old_lines), (10, 7));
    }

    #[test]
    fn line_endings_are_compared_byte_for_byte() {
        // Converting LF to CRLF changes every line.
        assert_eq!(
            render("a\nb\n", "a\r\nb\r\n"),
            "@@ -0,2 +0,2 @@\n-a\\n\n-b\\n\n+a\\r\\n\n+b\\r\\n\n"
        );
        // Removing the final newline changes the last line only.
        assert_eq!(render("a\nb\n", "a\nb"), "@@ -0,2 +0,2 @@\n a\\n\n-b\\n\n+b\n");
    }

    #[test]
    fn whitespace_is_never_ignored() {
        assert_eq!(
            render("if x {\n  y\n}\n", "if x {\n    y\n}\n"),
            "@@ -0,3 +0,3 @@\n if x {\\n\n-  y\\n\n+    y\\n\n }\\n\n"
        );
        assert_eq!(render("a\n", "a \n"), "@@ -0,1 +0,1 @@\n-a\\n\n+a \\n\n");
    }

    #[test]
    fn line_numbers_are_one_based_and_per_side() {
        let hunks = diff_lines(b"a\nb\nc\n", b"a\nX\nY\nc\n");
        let numbers: Vec<_> = hunks[0]
            .lines
            .iter()
            .map(|line| (line.kind, line.old_number, line.new_number))
            .collect();
        assert_eq!(
            numbers,
            vec![
                (LineKind::Context, Some(1), Some(1)),
                (LineKind::Removed, Some(2), None),
                (LineKind::Added, None, Some(2)),
                (LineKind::Added, None, Some(3)),
                (LineKind::Context, Some(3), Some(4)),
            ]
        );
    }

    #[test]
    fn an_inserted_block_sits_where_the_indent_heuristic_puts_it() {
        // The new function could be shown starting at either blank line.
        // The heuristic keeps the whole function together.
        let old = "fn a() {\n    1\n}\n\nfn c() {\n    3\n}\n";
        let new = "fn a() {\n    1\n}\n\nfn b() {\n    2\n}\n\nfn c() {\n    3\n}\n";
        let hunks = diff_lines(old.as_bytes(), new.as_bytes());
        assert_eq!(hunks.len(), 1);
        let added: Vec<_> = hunks[0]
            .lines
            .iter()
            .filter(|line| line.kind == LineKind::Added)
            .map(|line| String::from_utf8_lossy(line.content).into_owned())
            .collect();
        assert_eq!(added, vec!["fn b() {\n", "    2\n", "}\n", "\n"]);
    }

    /// Before RW carried its own copy of the diff library, the time to diff a
    /// large file made of a few repeated lines grew with the square of its
    /// length. This one took 25 seconds in a test build, against 1.5 now, and a few
    /// megabytes would have taken hours (see `vendor/imara-diff/README.md`).
    #[test]
    fn a_large_file_of_repeated_lines_is_diffed_in_seconds() {
        let text = |mut state: u64, lines: [&str; 4]| -> String {
            let mut text = String::new();
            for _ in 0..60_000 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                text.push_str(lines[(state % 4) as usize]);
            }
            text
        };
        let old = text(0x9E37_79B9_7F4A_7C15, ["a\n", "b\n", "c\n", "d\n"]);
        let new = text(0xD1B5_4A32_D192_ED03, ["a\n", "b\n", "c\n", "e\n"]);

        let started = std::time::Instant::now();
        let hunks = diff_lines(old.as_bytes(), new.as_bytes());
        let took = started.elapsed();

        assert!(!hunks.is_empty());
        assert!(
            took < std::time::Duration::from_secs(10),
            "diffing 60,000 repeated lines took {took:?}"
        );
    }

    #[test]
    fn the_line_limit_is_500_000_lines_and_a_last_line_without_a_newline_counts() {
        let at_the_limit = "x\n".repeat(MAX_DIFF_LINES);
        assert!(!has_too_many_lines(at_the_limit.as_bytes()));
        assert!(has_too_many_lines(format!("{at_the_limit}x\n").as_bytes()));
        assert!(has_too_many_lines(format!("{at_the_limit}x").as_bytes()));
        assert!(!has_too_many_lines(b""));
        assert_eq!(MAX_DIFF_BYTES, 52_428_800);
    }

    #[test]
    fn binary_is_a_nul_in_the_first_8000_bytes() {
        assert!(!is_binary(b""));
        assert!(!is_binary(b"plain text\n"));
        assert!(is_binary(b"\0"));
        assert!(is_binary(b"PNG\r\n\x1a\n\0\0\0"));

        let mut late_nul = vec![b'a'; BINARY_SNIFF_LEN];
        late_nul.push(0);
        assert!(!is_binary(&late_nul), "a NUL after the first 8000 bytes does not count");
        late_nul[BINARY_SNIFF_LEN - 1] = 0;
        assert!(is_binary(&late_nul));
    }
}
