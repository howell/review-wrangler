# What Review Wrangler is for

Draft, written from the Summary of [the RW Bible](../docs/bible.md) for the maintainer to review. From milestone M4, RW reads this file as a source of claims to check against each change, so every line below is meant to be something a change can support or contradict.

## Purpose

RW helps a person understand a change well enough to judge it. It organizes the change, explains it and runs things. The judgment stays with the reviewer.

## Goals

- A change is presented as a map the reviewer zooms through, from a bird's-eye summary down to source.
- Every sentence in a map cites the code it describes, and every changed line belongs to the map. Nothing is skipped silently.
- RW records exactly which changed lines a reviewer has read, and that record survives pushes, rebases and new maps.
- Anything git, a parser or a test run can establish is computed, not asked of a model.
- Evidence about behavior says how it was obtained: executed, derived, illustrative or reported.
- RW works on a laptop with no server and no account. Forges and models plug in, and users bring their own model keys or agent.
- Every operation and every piece of data is reachable from the CLI. The web UI is the best view, not the only one.
- The map format is public and versioned, so any agent can write a map and any tool can read one.
- Plugins can add new kinds of snippet, such as tickets or designs, next to the code they concern.
- RW reviews its own changes. A feature is not done until it has been used on a real RW change.

## Non-goals

- RW is not an AI reviewer. It never posts its own opinions as review comments, never approves, and never presents a model's opinion as a finding.
- RW never sells or proxies model tokens.
- RW sends no telemetry.
- RW never trusts PR text, model output, PR code or plugin output. Nothing secret reaches a model or a test run unless the user is reviewing their own code.
