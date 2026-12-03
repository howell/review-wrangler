# Review Wrangler

Review Wrangler (RW) is a local-first, open-source code review workbench. It turns a change into a map you zoom through, from a bird's-eye summary down to source, and it tracks exactly which changed lines you have read, across pushes and rebases.

RW is not an AI reviewer. It doesn't hunt for bugs. It organizes, explains and runs things, and leaves judgment with the person reviewing.

## Status

Early development, at milestone M0 (Foundations). There is nothing to install yet. What exists so far is the groundwork every later feature depends on: one `rw` binary, pinned diffs, and hunk IDs that come out the same on every machine.

The plan, milestone by milestone, is in [the RW Bible](docs/bible.md).

## Design docs

| File | What it is |
| --- | --- |
| [`docs/bible.md`](docs/bible.md) | The source of truth: principles, milestones, design decisions D-01 to D-34 and specifications. |
| [`docs/research-and-architecture.md`](docs/research-and-architecture.md) | The analysis behind the Bible. Background only. |
| [`docs/mockups/`](docs/mockups/) | UI mockups. |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Commits are signed off under the DCO, and changes cite the design decision they implement.

## License

[Apache-2.0](LICENSE).
