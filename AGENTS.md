# Working on Review Wrangler

Review Wrangler (RW) is a local-first, open-source code review workbench: a Rust core and CLI shipped as one `rw` binary, a TypeScript web UI served locally, and a public JSON map format.

## The Bible is the source of truth

[`docs/bible.md`](docs/bible.md) holds RW's principles, milestones, dogfood gates, design decisions D-01 to D-37 and specifications. Read the parts that bear on your task before you change anything.

- **Cite what you implement.** Every commit message and pull request names the Bible section or decision it implements, for example "per D-12" or "Specifications → Hunk identity".
- **Stop and ask on a conflict.** If a change would contradict a decision, or a library can't do what the Bible assumes, stop and tell the maintainer. Don't work around it.
- **Keep the Bible current.** When code and the Bible's specifications differ, update `docs/bible.md` in the same commit. Change a decision by editing its entry, never by adding a note elsewhere.
- **Stay inside the current milestone.** The Bible's Milestones section says what each one includes and defers. Don't create crates or features that belong to a later milestone.
- [`docs/research-and-architecture.md`](docs/research-and-architecture.md) is background. Where it disagrees with the Bible, the Bible wins.

When the Bible is ambiguous, pick the simplest reading that keeps later milestones possible, and say which reading you picked.

## Layout

| Path | Contents |
| --- | --- |
| `crates/rw-core` | Subjects, git access, diff engine, hunks, config |
| `crates/rw-protocol` | Protocol and map types; JSON Schema export |
| `crates/rw-server` | axum server, JSON-RPC, embedded UI, auth |
| `crates/rw-map` | Map validation, coverage ledger, citations, the starting map |
| `crates/rw-brain` | What a reviewer has accepted, kept as lines, and how it is matched to a new revision |
| `crates/rw-comments` | Local comments, their anchors, and the markdown export |
| `crates/rw-snippets` | The snippet provider interface, and RW's five built-in kinds |
| `crates/rw-cli` | The `rw` binary and its commands |
| `web/` | React app, embedded in the binary at build time |
| `fixtures/` | Scripts that build small git repositories, and their golden hunks |
| `spec/` | The published map schema, and the map conformance suite |
| `fuzz/` | The fuzzer of what RW does with a map. A workspace of its own |
| `skills/` | Skills for coding agents. `rw-draft-map` teaches one to write a map |
| `vendor/imara-diff` | RW's own copy of the diff library. Not to be edited (D-12) |

The full table, including crates that arrive in later milestones, is in the Bible under Specifications → Repository layout.

## Commands

Tools are pinned: Rust by `rust-toolchain.toml`; Node, pnpm, cargo-nextest and cargo-insta by `mise.toml`; cargo-fuzz and its nightly compiler by `scripts/fuzz.sh`, and cargo-mutants by `scripts/mutants.sh`. Run `mise install`, `pnpm install` and `mise run e2e:install` once.

| Command | Does |
| --- | --- |
| `mise run check` | Every check CI makes of the code. Run it before each commit. |
| `mise run test` | Rust tests under cargo-nextest |
| `mise run e2e` | Browser tests: the built `rw` and the page it serves |
| `mise run golden` | Only the golden hunk-ID corpus |
| `mise run gen` | Regenerate the JSON Schemas, the published map schema included, and the TypeScript types |
| `mise run build` | Build the web app, then the `rw` binary with the app embedded |
| `mise run install` | The same, installed as `rw` |
| `mise run mutants` | The mutation report CI makes of a pull request: which alterations of the Rust code a branch changed no test notices. Give the branch to compare with; `main` when not given. Needs a clean working tree |
| `mise run fuzz` | Fuzz what RW does with a map, for a minute or for the seconds given. The first run installs a nightly compiler beside the pinned one |

Snapshots of CLI output are reviewed with `cargo insta review`. To write the golden file for a new fixture, see `fixtures/README.md`.

## Tests

The Bible's "Testing RW itself" says how RW is tested. In short: correctness rests on a few harnesses, and a fix or a feature adds a case to one as data. Don't write a new one-off test where a case would do.

| To cover | Add |
| --- | --- |
| A change RW must diff or display correctly | A scenario to a fixture's `build.sh`, or a new fixture and a line in `fixtures/corpus.json`. Every surface's tests then run over it: JSON, text, RPC and the page in a browser. |
| A state a repository can be in | A row to the table in `crates/rw-cli/tests/states.rs` |
| A map RW must accept or refuse | A case in `spec/conformance/cases.json`: a patch on a valid map, and the rule it breaks (see `spec/conformance/README.md`) |
| An input the fuzzer broke RW with | The same: a case in `spec/conformance/cases.json` that names the input as its `file` |
| A kind of change the fixtures lack and a real project has | A real pull request, pinned in `fixtures/real/manifest.json` (see `fixtures/README.md`) |
| A rule that holds for any input | An invariant: state it in the Bible, then check it in `crates/rw-core/tests/invariants.rs` or `web/src/invariants.test.ts` |

- **Every fix lands with the case that fails without it.**
- **Don't stand in for a part of RW inside a test.** A page test that replaces the renderer says nothing about what is drawn.
- **Don't regenerate a snapshot or a golden file to make a test pass.**

## Rules that are easy to break

- **Hunk IDs are a contract** (D-12). The same change must give the same ID on every machine. The diff library in `vendor/imara-diff` is part of that contract: don't edit it. Changing anything that alters an ID in `fixtures/*/golden/` means a new hunk format, which needs a Bible decision first. Never regenerate goldens just to make a test pass.
- **Types are written once, in Rust** (D-08). `web/src/protocol/` and `spec/map-v0.schema.json` are generated from `crates/rw-protocol`. Edit the Rust types and run `mise run gen`.
- **RW computes diffs itself** (D-12). Use the `git` binary for plumbing (D-11), never for diff content, and never let user git config change what a diff contains.
- **The page draws RW's hunks** (D-12). The web app hands the renderer RW's hunks as a patch and never lets it diff two files itself.
- **A map is checked against the subject RW resolves** (D-15), never against a base or head the map names. A map's revision ID is a contract like a hunk ID: changing how it is computed needs a new prefix and a Bible decision.
- **Untrusted by default** (D-26, D-27). The local server checks Host, Origin and a session cookie on every request. Don't add a route that skips them, and don't loosen the Content Security Policy without a decision in the Bible.
- **State under `.git/rw/` is written through `rw_core::kept`.** A file is written whole with `write_whole`, and whatever reads a file, changes it and writes it back holds it with `hold` meanwhile. A store that does either by hand loses changes made at the same moment (the Bible, Specifications → Storage).
- **No telemetry** (D-05). RW contacts nothing but the forge and model the user configured.
- **Check library APIs before using them.** Read the current docs on docs.rs or npm; several of RW's dependencies changed their APIs recently.

## Commits and pull requests

- Small commits, each reviewable in one sitting.
- Sign off every commit with `git commit -s` (DCO, D-03).
- Run `mise run check` before committing.
- Every change reaches `main` through a pull request whose checks pass, edits to the Bible included (D-37). Never commit to `main` or push to it.
- Don't push, create remotes or change GitHub settings without asking the maintainer.

## Draft maps

Every change an agent makes here comes with a draft map, and the maintainer reviews it in RW before it is merged (gate D1). A person may write or edit a map too (D-35).

1. **Commit the change on a branch.** A map needs a head that stays put.
2. **Write the map** by following [`skills/rw-draft-map/SKILL.md`](skills/rw-draft-map/SKILL.md). It says how to group hunks, cite code and fix what validation reports.
3. **Check with `rw map validate`** as often as you need. It stores nothing.
4. **Store it with `rw map draft`, once**, when `validate` passes. Every `rw map draft` is counted: the gate asks that a draft pass after no more than two retries, with no hand edits.
5. **Say how to open it:** `rw review <branch>`.
6. **When comments come back** as markdown from `rw comments export`, fix the code or the map, and say what you did about each comment by its ID. New commits need a new map, which reuses the chapters that still hold.

Which `rw` to use: the one built from `main` and installed with `mise run install`, so that a broken branch cannot hide its own bugs. Use the branch's own build only for a command `main` does not have yet, and say so.

The counts come from RW's local log, which the maintainer keeps on in their own settings. Don't turn it on or off yourself. `node scripts/gate-d1.mjs` prints where the gate stands.
