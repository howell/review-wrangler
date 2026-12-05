# Review Wrangler

Review Wrangler (RW) is a local-first, open-source code review workbench. It turns a change into a map you zoom through, from a bird's-eye summary down to source, and it tracks exactly which changed lines you have read, across pushes and rebases.

RW is not an AI reviewer. It doesn't hunt for bugs. It organizes, explains and runs things, and leaves judgment with the person reviewing.

## Status

Early development. Milestone M0 (Foundations) is built: one `rw` binary, diffs RW computes itself, and hunk IDs that come out the same on every machine. Maps, review state and comments arrive in M1 and later; the plan is in [the RW Bible](docs/bible.md).

What works today:

| Command | Does |
| --- | --- |
| `rw diff [subject]` | Prints the subject's diff, with a hunk ID after each hunk header. `--json` prints files, hunks, IDs and lines. |
| `rw hunks [subject]` | Lists the subject's hunks and their IDs. `--json` prints them without their lines. |
| `rw serve [subject]` | Starts a server on 127.0.0.1 and prints a one-time link that shows the diff in your browser. |
| `rw doctor` | Checks the setup `rw` depends on. `--bundle <file>` writes the report to a file; nothing is sent anywhere. |

A subject is what you are reviewing:

| You type | RW compares |
| --- | --- |
| nothing | The working tree against HEAD, including untracked files that are not ignored |
| `main..feature` | `feature` against its merge base with `main` |
| `feature` | That branch against its merge base with the default branch |
| `42` or `--pr 42` | Pull request 42, fetched read-only from the remote |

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
| [`docs/bible.md`](docs/bible.md) | The source of truth: principles, milestones, design decisions D-01 to D-35 and specifications. |
| [`docs/research-and-architecture.md`](docs/research-and-architecture.md) | The analysis behind the Bible. Background only. |
| [`docs/mockups/`](docs/mockups/) | UI mockups. |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Commits are signed off under the DCO, and changes cite the design decision they implement.

## License

[Apache-2.0](LICENSE).
