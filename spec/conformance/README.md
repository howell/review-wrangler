# Map conformance

Maps of one small change, each with the verdict a validator must reach. RW's own validator is tested against every case, and another tool can be too.

| Path | What it is |
| --- | --- |
| [`repository.sh`](repository.sh) | Builds the repository the maps describe. It gives the same trees and blobs on any machine and needs only bash, git and POSIX tools. The change under review is from the tag `spec-base` to the tag `spec-head`. |
| [`maps/full.json`](maps/full.json) | A valid map that uses every part of the format: two levels of chapters, citations on both sides, snippets, a claim, a diagram, and members the format does not define. |
| [`maps/deep.json`](maps/deep.json) | The full map a level deeper: one of its chapters at level 2 is divided into two at level 3. A map is as deep as its change needs. Also valid. |
| [`maps/starting.json`](maps/starting.json) | The starting map RW computes, with every hunk unmapped, after a person has added their name. Also valid. |
| [`maps/snippets.json`](maps/snippets.json) | The full map with one snippet of each of RW's five kinds. The cases that start from it break one kind's rules each. |
| [`cases.json`](cases.json) | The cases. |
| [`raw/`](raw/) | Files for the few cases that are not JSON documents at all. |

## A case

```json
{ "name": "hunk-in-two-chapters", "map": "full",
  "patch": [{ "op": "copy", "from": "/root/children/1/covers/0", "path": "/root/children/2/covers/-" }],
  "valid": false, "rule": 2, "code": "hunk-placed-twice" }
```

| Member | Meaning |
| --- | --- |
| `map` | The map under `maps/` the case starts from, without `.json`. |
| `patch` | Changes to that map, as a JSON Patch (RFC 6902). The cases use `add`, `remove`, `replace`, `copy` and `move`. An empty patch leaves the map as it is. |
| `file` | In place of `map` and `patch`: a file under this directory to check as it is. |
| `valid` | Whether the result is a valid map of `spec-base..spec-head`. |
| `rule` | For an invalid map, the rule it breaks, by its number in the Bible's list (Specifications → Map format v0). Each case breaks one rule. |
| `code` | RW's own short name for the problem. Another tool need not use the same names. |
| `note` | Why the verdict is what it is, where that is not obvious. |

The repository's change has eleven hunks, chosen so that every rule has something to bite on: two hunks in one file, a file added, one deleted, one renamed and edited, a mode change, CRLF line endings, a line that is not UTF-8, a binary file, a file whose name is not UTF-8, and a submodule.

## Running it

To check another tool:

1. Run `bash repository.sh <directory>`.
2. For each case, apply its patch to its map, or take its file.
3. Validate the result against the change from `spec-base` to `spec-head` in that repository.
4. Compare with `valid`, and for an invalid map with `rule`.

RW runs the cases in `crates/rw-map/tests/conformance.rs`. It also holds each case to what it promises of any bytes at all that are handed to it as a map, which is what its fuzzer holds made-up input to (the Bible, Testing RW itself → Fuzzing). The same test holds the published schema to every case: the schema rejects a map exactly when the case breaks rule 1, except for three problems that the schema catches as well as a later rule (a snippet kind that is not namespaced, an empty list of authors, and `"subject": false`).

## Adding a case

Add a line to `cases.json`. Each case should break one rule in one way, and say which. An input RW's fuzzer found goes under `raw/` as it is, however malformed, and its case names it as `file`. `mise run test` then fails until RW's words for the new case are reviewed: run `cargo insta review` and read them as an agent would.
