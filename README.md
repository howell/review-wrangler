# Review Wrangler

Review Wrangler (RW) is a local-first, open-source code review workbench. It turns a change into a map you zoom through, from a bird's-eye summary down to source, and it tracks exactly which changed lines you have read, across pushes and rebases.

RW is not an AI reviewer. It doesn't hunt for bugs. It organizes, explains and runs things, and leaves judgment with the person reviewing.

## Status

Early development. Milestone M0 (Foundations) is built: one `rw` binary, diffs RW computes itself, and hunk IDs that come out the same on every machine. Milestone M1 (maps written by the agent or person who made the change) is under way: the map format, its checks, stored revisions, the map view, review state and comments are in. A coding agent learns to write a map from [`skills/rw-draft-map/`](skills/rw-draft-map/SKILL.md). The page follows what is done elsewhere: a map an agent stores, or lines accepted in a terminal, show without a reload. The plan is in [the RW Bible](docs/bible.md).

What works today:

| Command | Does |
| --- | --- |
| `rw diff [subject]` | Prints the subject's diff, with a hunk ID after each hunk header. `--json` prints files, hunks, IDs and lines. |
| `rw hunks [subject]` | Lists the subject's hunks and their IDs. `--json` prints them without their lines. |
| `rw review [subject]` | Opens the subject in your browser, through its map: an overview, chapters as deep as the change needs, and the source, with every hunk accounted for. With no map yet, it shows the files. |
| `rw serve [subject]` | Starts the same server on 127.0.0.1 and prints its one-time link, without opening a browser. |
| `rw doctor` | Checks the setup `rw` depends on. `--bundle <file>` writes the report to a file; nothing is sent anywhere. |
| `rw snapshot` | Records the working tree as a commit under `refs/rw/`, without touching your index, HEAD or branches, and prints its name. A map needs a head that stays put, so this is how uncommitted work gets one. |
| `rw map init <subject>` | Writes the starting map of a change: valid, with every hunk listed as unmapped, for a person or an agent to edit. |
| `rw map validate <subject> --from <file>` | Checks a map against the change: its format, that every hunk is placed exactly once, and that every citation quotes the file as it is. `--json` prints the report for a program. |
| `rw map cite --subject <subject> <file>:<lines>` | Prints a citation of those lines, with the blob ID and the quote filled in. |
| `rw map draft <subject> --from <file>` | Checks a map the same way and, if it is valid, stores it as the map of the change. A later draft says which revision it replaces. |
| `rw map show <subject>`, `rw map log <subject>` | Print the map RW holds for the change, as an outline or as JSON, and list its revisions. |
| `rw map export <subject>` | Prints the map for sharing, without the data of snippets marked private. |
| `rw brain status`, `accept`, `forget` | Shows and changes what you have accepted on a subject. What you accepted is kept as the lines themselves, so it carries to the next commit wherever nothing about a line changed. |
| `rw comments add`, `list`, `reply`, `resolve`, `export` | Writes and reads your comments on a subject. `rw comments export --format md` prints the open ones as markdown, with the code each is about, to paste into the author's agent. |
| `rw note "<text>"` | Adds a note to RW's local log in `.git/rw/`. Nothing is sent anywhere. |

A subject is what you are reviewing:

| You type | RW compares |
| --- | --- |
| nothing | The working tree against HEAD, including untracked files that are not ignored |
| `main..feature` | `feature` against its merge base with `main` |
| `feature` | That branch against its merge base with the default branch |
| `42` or `--pr 42` | Pull request 42, fetched read-only from the remote |
| `snapshot:3` | The working tree as `rw snapshot` recorded it, against the HEAD it was taken from |

`--base <rev>` compares against another branch instead of the default one.

## Building from source

You need `git` 2.39 or later, [rustup](https://rustup.rs/) and [mise](https://mise.jdx.dev/). The Rust toolchain, Node and pnpm are pinned and installed for you.

```sh
mise install       # Node, pnpm, cargo-nextest, cargo-insta
pnpm install       # the web app's dependencies
mise run install   # builds the web app, then installs rw with it embedded
```

`mise run build` builds `target/release/rw` without installing it. Plain `cargo build` also works and needs no Node; that binary serves a placeholder page instead of the web app.

## Design docs

| File | What it is |
| --- | --- |
| [`docs/bible.md`](docs/bible.md) | The source of truth: principles, milestones, design decisions D-01 to D-37 and specifications. |
| [`docs/research-and-architecture.md`](docs/research-and-architecture.md) | The analysis behind the Bible. Background only. |
| [`docs/mockups/`](docs/mockups/) | UI mockups. |
| [`spec/`](spec/) | The map format: its JSON Schema, and a conformance suite other tools can run. |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Commits are signed off under the DCO, and changes cite the design decision they implement.

## License

[Apache-2.0](LICENSE).
