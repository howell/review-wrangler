# The map format

A map is RW's reviewable explanation of a change: a tree of chapters at several levels of detail, with citations of the code and a ledger that accounts for every hunk. Anyone can write one: a person, a coding agent, or RW itself. This directory is the public contract for tools that write maps or check them.

| Path | What it is |
| --- | --- |
| [`map-v0.schema.json`](map-v0.schema.json) | The JSON Schema of map format `rw-map/0`. Generated from the Rust types in `crates/rw-protocol`; don't edit it. |
| [`snippets/`](snippets/) | The JSON Schema of the `data` of each of RW's five snippet kinds, such as `rw-diff-v1.schema.json` for version 1 of `rw/diff`. Generated too. |
| [`conformance/`](conformance/) | Maps with the verdict a validator must reach for each, and a script that builds the repository they describe. |

The format is version 0 and is not frozen. It is frozen as version 1 at the public alpha (the Bible, D-14).

## What makes a map valid

The schema is the first of eight rules. Six more need the repository the map describes: every hunk of the change is placed exactly once, every citation quotes the file as it is, and so on. The eighth is about revisions: once someone has written a map of a change, a new one names the revision it replaces. It depends on the maps a tool already holds, so the conformance suite leaves it out. The rules are listed in [the Bible](../docs/bible.md) under Specifications → Map format v0, which also gives the exact encoding of a map's revision ID.

`rw` checks them all:

```sh
rw map init <subject> --output map.json   # a valid map to start from: every hunk unmapped
rw map cite --subject <subject> src/main.rs:10-14   # a citation with its blob ID and quote filled in
rw map validate <subject> --from map.json # every problem, with the rule it breaks and where it is
rw map draft <subject> --from map.json    # the same check, then store the map as a revision
rw map show <subject> --json              # the map RW holds, to edit and hand back
```

`rw map validate --json` prints the same report for a program to read. Each problem carries the number of the rule it breaks, a short name, a JSON Pointer to the place in the map, a message and, where RW can tell, what to do about it.
