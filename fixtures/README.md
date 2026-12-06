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
| `hostile` | Content and names chosen to make a diff show something other than the change: code hidden after a thousand spaces, escape sequences, bidirectional controls, invisible characters, names that are not UTF-8, and changes of mode and type |
| `large` | Files at and past the size limit: 500,001 lines, exactly 500,000 lines, and one byte over 50 MiB |
| `long-lines` | Lines too long for a window, of the lengths prose, tables and code have: 220 to 1,500 characters. A page wraps them |
| `worktree` | Uncommitted, staged, untracked and ignored files, for the working-tree subject |
| `subjects` | A branch, a range and a pull request, for subject resolution |

Tagged fixtures mark their two revisions with the tags `fixture-base` and `fixture-head`.

## The corpus

[`corpus.json`](corpus.json) lists every case: a fixture, the repository inside it and a subject. Each surface's tests run over that one list, so a case added there is checked everywhere:

| Surface | Checked by | Against |
| --- | --- | --- |
| JSON | `crates/rw-core/tests/golden.rs` | The golden file |
| JSON | `crates/rw-core/tests/second_opinions.rs` | Three things that share no code with RW: the hunks applied to the old content, `git apply`, and a second implementation of the hunk-ID encoding (`scripts/hunk-id.mjs`) |
| Text (`rw diff`, `rw hunks`) | `crates/rw-cli/tests/surfaces.rs` | The JSON, line for line; and nothing a terminal would obey gets through |
| RPC | `crates/rw-cli/tests/serve.rs` | The JSON |
| The page, in a browser | `web/e2e/corpus.spec.ts` | The JSON, row for row, and every fact the JSON states about a file |

## Real pull requests

`real/manifest.json` lists pull requests pinned from other open-source projects, with why each was chosen. Their commits are kept in a mirror repository, <https://github.com/howell/review-wrangler-corpus>, under tags named `<project>/<pull request>/base`, `/head` and `/push-<n>`.

| Command | Does |
| --- | --- |
| `mise run corpus:fetch` | Downloads the mirror into `target/corpus/` (about 100 MB). Without it the tests that need it say so and are skipped; CI requires it. |
| `mise run test`, `mise run e2e` | Run the cases marked `smoke`, once the mirror is downloaded |
| `mise run corpus` | Runs every case, with the earlier pushes of each |

A real pull request has no expected output to compare with. Each one is held to the second opinions (`crates/rw-core/tests/real_corpus.rs`) and, for the smoke cases, to the page agreeing with the JSON (`web/e2e/real.spec.ts`). The manifest records only its hunk count and one digest of its hunk IDs.

To add a pull request from a project already listed:

1. `node scripts/corpus-add.mjs <project> <number> --why "<what it adds to the corpus>"`. It reads the pull request from GitHub with `gh`, fetches its commits into your local copy of the mirror and adds a case to the manifest.
2. `RW_UPDATE_CORPUS=1 mise run corpus` fills in the new case's hunk count and digest. It does not touch the cases that already have them.
3. The new tags have to reach the mirror before CI can pass, which needs write access to it: `git -C target/corpus/mirror.git push <mirror> --tags`.

A new project needs an entry under `projects` first. Use only projects under a permissive licence, and add them to the mirror's README. GitHub Actions is switched off on the mirror, so that the projects' own workflows do not run there.

## Golden files

`<fixture>/golden/*.json` holds the full diff RW computes for a case, in the form `rw diff --json` prints: files, hunks, hunk IDs and lines. `crates/rw-core/tests/golden.rs` rebuilds each fixture and compares. CI runs it on Linux and macOS, and under the oldest git RW supports, against the same files, which is what proves hunk IDs are identical across them.

**A golden file changes only when the hunk format changes**, and that needs a decision in the Bible first (D-12; Specifications → Hunk identity). Never regenerate goldens to make a test pass.

To add a fixture:

1. Write `fixtures/<name>/build.sh`. Use `printf` for file contents so the bytes are exact, and stay within bash 3.2. For anything a filesystem might refuse or alter as a file (a name that is not UTF-8, a symbolic link, a submodule, an exact mode), build the commit through the index with `fx_put`, `fx_gitlink`, `fx_drop` and `fx_commit_index` from `lib.sh`.
2. Add a case for it to `corpus.json`.
3. Write its golden file once with `RW_UPDATE_GOLDEN=1 mise run golden`, check with `git status` that no other golden file changed, then read the new file and check that every hunk is what you intended.
