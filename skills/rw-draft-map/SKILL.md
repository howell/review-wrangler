---
name: rw-draft-map
description: Write a Review Wrangler map of a change you made, so that a person can review it chapter by chapter. Use after committing a change on a branch, or after `rw snapshot`, and before asking for review. Needs the `rw` binary.
---

# Draft a map of your change

A map is your explanation of a change, in a form Review Wrangler (RW) can check: a tree of chapters with citations of the code, which accounts for every changed hunk. The reviewer reads it from an overview down to the source. RW verifies it and stores it. It does not write it for you.

Write the map after the code is committed, when the change is finished. You know why each part of it exists. The reviewer does not.

## Before you start

1. **Commit the work**, or run `rw snapshot` and use the name it prints, such as `snapshot:3`. The working tree itself cannot have a map.
2. **Name the subject.** `HEAD` means the branch you are on, against where it left the default branch. The steps below use `HEAD`. Use the same subject in every command.
3. **Check that the subject is your change:** `rw hunks HEAD` lists every hunk, with its ID, file and lines. If it lists work that is not yours, the base is wrong. Name it with `--base <branch>`.

## Steps

1. **Start from the starting map.** `rw map init HEAD --output <file>` writes a valid map with every hunk listed under `unmapped`. Write it outside the working tree, in a temporary directory.
2. **Read your change as a reviewer would.** `rw diff HEAD` prints it with each hunk's ID after its `@@` line.
3. **Plan the chapters** before writing any (see "Grouping" below).
4. **Write the chapters** into the file: move each hunk ID out of `unmapped` and into the `covers` of the chapter it belongs to.
5. **Cite as you write.** For every statement about the code, get a citation with `rw map cite --subject HEAD <file>:<first>-<last>` and put the line it prints into the chapter's `cites`. Refer to it in the prose as `[[c1]]`, `[[c2]]`, in the order of `cites`.
6. **Add yourself as an author** (see "Authors").
7. **Check it:** `rw map validate HEAD --from <file>`. Fix every problem it lists, and run it again until it says the map is valid. Checking stores nothing and can be run as often as you like.
8. **Store it:** `rw map draft HEAD --from <file>`. Do this once, when `validate` passes. Every `draft` is counted, so do not use it to find out whether the map is valid.
9. **Tell the reviewer** the command that opens it: `rw review <your branch>`.

## Never type these by hand

- **Hunk IDs.** Copy them from `rw hunks` or from the starting map.
- **Blob IDs and quotes.** `rw map cite` prints a complete citation. Paste the whole line.
- **Tree IDs.** They are already in the starting map's `subject`. Leave them alone.

## Grouping

- **One purpose to a chapter.** A chapter is a set of hunks that exist for the same reason: "retry failed fetches", "rename `Config` to `Settings`", "tests for the limiter".
- **Order chapters for reading**, not by file name: the idea the change turns on first, then what uses it, then tests, then mechanical edits.
- **Most changes need two to six chapters.** Divide a chapter into chapters of its own when it has parts worth explaining apart, and one of those again only when the change is large enough to need it. A map may be as deep as its change needs, and two levels of chapters suit most changes: every level is one more page for the reviewer to read. RW warns about a map deeper than level 3 and refuses one deeper than level 8.
- **A change with one purpose can be the overview alone.** Put its hunks in the `covers` of `root`, give `root` a citation, and write no chapter.
- **Do not make a level of one.** A chapter that is the only one under its parent divides nothing. Put its text and hunks on its parent. RW warns about it.
- **Keep mechanical edits together and say they are mechanical:** renames, moves, formatting, generated files, lockfiles.
- **Do not hide a risky hunk in a housekeeping chapter.** If a reviewer must look closely at something, give it a chapter of its own and say what to look at.
- **Every hunk goes in exactly one place:** the `covers` of one leaf, or `unmapped`. A leaf is a chapter that holds no chapters. A chapter that holds chapters covers nothing itself, so dividing a chapter means placing every one of its hunks in the chapters under it.
- **Use `unmapped` honestly.** A hunk you cannot explain belongs there, not in a vague chapter. An empty `unmapped` is the aim, not a rule.

## Writing

- **The overview** (`root`, level 0) says what the change does and why, in two to four sentences. It covers no hunks, unless the map is the overview alone.
- **A chapter** says what this part does and what the reviewer should check. Keep its title under 80 characters.
- **A chapter under a chapter** (level 2 or deeper) explains one part of the chapter above it in under about 120 words.
- **Say what the code does, not what you did.** "A fetch is tried three times before it fails `[[c1]]`", not "I added a retry loop".
- **Every chapter needs at least one citation**, at whatever level, and so does an overview that covers hunks. Cite the lines that carry the point, not the whole file. You may cite unchanged lines the change relies on, and lines as they were before the change with `--side base`.
- **Set `risk`** to `low`, `medium` or `high` where you can judge it. `high` means a mistake here could lose data, break callers or weaken security. The reviewer is asked to read high-risk chapters with care.
- **Prose is plain text.** A blank line starts a paragraph and backticks mark code. Nothing else is markup.
- **Do not claim what you did not check.** If you did not run the tests, do not say they pass.

## The shape of a map

The starting map already has `format`, `hunkFormat`, `subject`, `provenance` and `unmapped` filled in. You add to `root` and edit `provenance.authors`.

```json
{
  "root": {
    "id": "root", "level": 0, "kind": "summary",
    "title": "Retry failed fetches",
    "body": [{ "prose": "A fetch is now tried three times before it fails [[c1]]." }],
    "cites": [ <a line printed by rw map cite> ],
    "covers": [],
    "children": [
      {
        "id": "retry", "level": 1, "kind": "chapter",
        "title": "Retry logic",
        "risk": "high",
        "body": [{ "prose": "Fetching goes through a new `retry` helper [[c1]]. Check the loop's exit [[c2]]." }],
        "cites": [ <citation>, <citation> ],
        "covers": ["h1_…", "h1_…"],
        "children": []
      }
    ]
  },
  "unmapped": [],
  "claims": []
}
```

- **`id`** is a short name you choose, unique in the map, such as `retry`. Keep the same IDs when you revise a map.
- **`level`** is 1 for a chapter under `root`, and one more than its parent's for a chapter under a chapter.
- **`kind`** is `chapter`, or `pattern` for one edit repeated in many places.
- **`body`** is a list. Each item is `{ "prose": "…" }`. That is all most maps need. A snippet can go there too (see "Snippets").
- **`claims`** may list statements about behaviour for RW to check later, each as `{ "text": "…", "source": "map", "evidence": [], "status": "untested" }`.

The full format is `spec/map-v0.schema.json` in the Review Wrangler repository, and `spec/conformance/maps/full.json` there is a map that uses every part of it.

## Snippets

A snippet puts one piece of evidence or context beside the prose. Use one when showing is clearer than telling, and not otherwise. Each is an item of `body`, `{ "snippet": { … } }`, with these members:

```json
{ "id": "the-call", "kind": "rw/diff", "kindVersion": 1, "provider": "rw",
  "anchors": [{ "node": "retry" }],
  "data": { "hunk": "h1_…" },
  "fallback": { "text": "src/fetch.rs: the request now goes through retry." },
  "trust": "derived", "visibility": "shareable" }
```

| `kind` | Shows | `data` | `trust` | `anchors` |
| --- | --- | --- | --- | --- |
| `rw/diff` | One hunk of your change, in place | `{ "hunk": "<a hunk ID>" }` | `derived` | The node it is in, as above |
| `rw/context` | Unchanged code the change relies on | `{ "note": "<why it matters>" }` | `derived` | A citation from `rw map cite`: its lines are the code shown |
| `rw/test` | A test that covers this part | `{ "name": "<the test>", "command": "<how to run it>" }` | `derived` | A citation of the test's lines |
| `rw/example` | An example you wrote | `{ "text": "<the example>", "title": "<what it shows>" }` | `illustrative` | The node it is in |
| `rw/finding` | What another tool reported | `{ "tool": "<the tool>", "message": "<what it said>" }` | `reported` | A citation of the lines it is about |

- **`fallback.text`** is the snippet in one plain sentence. It is what a terminal and an exported comment show.
- **Never write `"trust": "executed"`.** Only RW gives that label, to what it ran itself. An `rw/test` snippet says a test exists, not that it passes.
- **`id`** is unique among the map's snippets.

## Authors

`provenance.authors` lists everyone who wrote part of the map, oldest first. The starting map lists RW. Keep that entry, and add yourself after it:

```json
"authors": [
  { "kind": "rw" },
  { "kind": "agent", "model": "<the model you are>", "name": "<the tool you run in>" }
]
```

The last author must be you. Never add an `rw` entry yourself.

## When validation fails

`rw map validate` lists each problem with the rule it breaks, where it is in the map, what is wrong and usually how to fix it.

| It says | Do this |
| --- | --- |
| A hunk is in no chapter and not in `unmapped` | Add its ID to the `covers` of the leaf it belongs to, or to `unmapped`. The message names its file and lines. |
| A hunk is already accounted for elsewhere | It is in two places. Keep it in one. To mention it in a second chapter, list it under that chapter's `seeAlso`. |
| An ID is not a hunk of this subject | The code changed after the map was written, or the ID was mistyped. Copy IDs again from `rw hunks`. |
| The quote is not the text of those lines, or the blob differs | Run `rw map cite` again for those lines and replace the whole citation. |
| A marker names a citation the node does not have | `[[c1]]` is the first entry of that node's own `cites`. Add the citation or correct the number. |
| A chapter cites nothing | Give it a citation of the lines it describes. |
| The map is for another change | You resolved a different subject from the one the map was made for. Use the same subject in every command. |
| The change already has a map, and this draft does not say it replaces it | See "Revising a map". |

Fix what the report says, not more. If the map still fails after two rounds of fixes, stop and tell the person what the report says.

## Revising a map

- **The code changed after you stored a map.** The new commit is a new change, with new hunk IDs. Start again from `rw map init`, and reuse your chapters: keep their `id`s, titles and prose where they still hold, and update `covers` and `cites`.
- **Only the map needs to change.** Print the stored map with `rw map show HEAD --json`, edit it, and set `provenance.replaces` to its revision ID, which `rw map log HEAD` lists. A draft that does not name the revision it replaces is refused, so that one edit cannot silently overwrite another. Make sure you are the last author.
- **Change as little as you can.** A reviewer is shown what changed in a map. Rewording chapters whose code did not change makes them read everything again.

## Answering review comments

The reviewer may hand you comments as markdown from `rw comments export`. Each says which file and lines, or which chapter, it is about, and quotes the code as it was when it was written. Fix the code or the map, then tell the reviewer what you did about each one, by the ID at the end of the comment.
