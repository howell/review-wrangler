# Fixtures

Scripts that build small git repositories for tests, and the golden hunks RW must compute for them.

Each directory has a `build.sh`. It takes a destination directory and builds the same repository on any machine: same file bytes, same commit IDs. `lib.sh` gives the scripts a fixed author, fixed dates and a git configuration that ignores the machine's own.

| Fixture | Covers |
| --- | --- |
| `renames` | Pure renames, renames with edits, copies, a rewrite too different to pair, and moved code |
| `binary` | Binary files added, changed, renamed and deleted; text that becomes binary and back |
| `crlf` | CRLF line endings, converted endings, and a final newline added or removed |
| `identical-hunks` | The same change several times in one file, told apart by the occurrence index |
| `whitespace` | Indentation, tabs, trailing spaces and blank lines: whitespace is never ignored |
| `boundaries` | Hunk merging at 6 and 7 lines; empty files, mode changes, a symbolic link, text that is not UTF-8 |
| `worktree` | Uncommitted, staged, untracked and ignored files, for the working-tree subject |
| `subjects` | A branch, a range and a pull request, for subject resolution |

Tagged fixtures mark their two revisions with the tags `fixture-base` and `fixture-head`.

## Golden files

`<fixture>/golden/*.json` holds the full diff RW computes for the fixture, in the form `rw diff --json` prints: files, hunks, hunk IDs and lines. `crates/rw-core/tests/golden.rs` rebuilds each fixture and compares. CI runs it on Linux and macOS against the same files, which is what proves hunk IDs are identical across them.

**A golden file changes only when the hunk format changes**, and that needs a decision in the Bible first (D-12; Specifications → Hunk identity). Never regenerate goldens to make a test pass.

To add a fixture:

1. Write `fixtures/<name>/build.sh`. Use `printf` for file contents so the bytes are exact, and stay within bash 3.2.
2. Add a test for it in `crates/rw-core/tests/golden.rs`.
3. Write its golden file once with `RW_UPDATE_GOLDEN=1 mise run golden`, then read the file and check that every hunk is what you intended.
