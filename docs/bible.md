# The RW Bible: Design and Implementation Plan

Sam Caldwell · December 2, 2026 · exported from claude.ai on December 3, 2026

## Summary

RW will be built in ten milestones, ordered so that RW reviews its own branches from week 3 and its own GitHub pull requests from week 9. The shortcut that makes this possible: the first maps are drafted by the coding agent that wrote the change, following RW's published map format. RW needs no model integration of its own to start. It verifies those maps, renders them and records what you have read. RW's own synthesis engine comes later, once dogfooding has shown what a good map needs. A person can write or edit a map too, and RW checks it the same way, so RW is useful with no model at all.

- **What RW is:** a local-first, open-source review workbench. It turns a change into a map you zoom through, from a bird's-eye summary down to source. It tracks exactly which changed lines you have read, across pushes and rebases. Plugins can add their own kinds of snippet, such as tickets, designs or error reports, next to the code they concern.
- **What RW is not:** an AI reviewer. It doesn't hunt for bugs itself. It organizes, explains, runs tests, and imports findings from tools that do hunt for bugs.
- **First users:** open-source maintainers, and developers reviewing their own coding agents' changes. Users bring their own model keys or agent, or use neither and write maps by hand.
- **Shape of the system:** a Rust core and CLI shipped as one binary, a TypeScript web UI served locally, a public JSON map format, and snippet plugins that run as MCP servers.
- **Dogfood gates:** local review of RW's own branches at M1 (week 3); the agent loop with reviewer brains at M2 (week 7); RW's own GitHub PRs reviewed and commented on through RW at M3 (week 9); snippets from installed plugins in RW's own reviews at M6 (week 17).

This document is the source of truth for RW's design. When a decision changes, edit its entry under Design decisions rather than adding a note elsewhere. The analysis behind it, with full sources, is in [the research and architecture analysis](research-and-architecture.md).

Timing assumes one developer working with coding agents. Durations are focused weeks: a pace estimate, not a commitment.

## Principles

Every design decision below follows from these eight rules. When a new question comes up, answer it from these first.

1. **Augment the reviewer; never replace them.** RW organizes, explains and runs things. Judgment stays with the human, and RW never presents a model's opinion as a finding.
2. **Every claim is checkable.** Each sentence in a map cites the code it came from, every changed line belongs to the map, and every piece of evidence says whether it was executed.
3. **Deterministic before generative.** Anything git, a parser or a test run can establish is computed, not asked of a model. People and models name, group and explain on top of that.
4. **Review state is content, not pointers.** What a reviewer has read is stored as the lines themselves, so no push, rebase or new map can lose it.
5. **Local-first, forge-neutral, bring your own model.** RW works on a laptop with no server, no account and no model. Forges and models plug in.
6. **Untrusted by default.** PR text, maps, model output and PR code are all untrusted. Nothing secret reaches a model or a test run unless the user is reviewing their own code.
7. **Scriptable and extensible.** Every operation and every piece of data is reachable from the CLI, and anyone can add a new kind of snippet through a plugin. The web UI is the best view, not the only one.
8. **RW reviews RW.** A feature is not done until it has been used to review a real RW change.

## Background

The hardest part of code review is understanding the change, and coding agents now produce changes faster than people can understand them. Diff tools still present changes file by file in alphabetical order; review research has long shown that is a poor reading order, and that grouping related changes helps.

**What already exists.** By late 2026, grouped, AI-written PR walkthroughs are standard: Greptile, Graphite, Cursor Origin and CodeRabbit all ship one. Stage's hosted chapters product closed in July 2026, about three months after launch, though its open-source CLI lives on. GitHub made stacked pull requests generally available in October 2026. Years earlier, Jane Street's internal tool Iron showed how to keep a reviewer's progress intact across rebases by remembering what they had accepted.

**What RW does that they don't:**

- levels of detail you zoom through, instead of one flat tour
- proof of coverage: every changed line is mapped, and progress counts only code actually read
- line-level reviewer brains that survive pushes, rebases and new maps
- behavior evidence that ran on base and head, labeled by how it was obtained
- comments that link several snippets, translated for forges that can't hold them
- local-first and open, with a public map format that any agent or person can write, and snippet plugins that bring tickets, designs and other context next to the code

**Research it builds on:** change decomposition (ClusterChanges, SmartCommit), review ordering (Baum et al.), systematic-edit inspection (Critics), refactoring-aware diffs (RAID), test-to-code traceability (TCTracer), intent-aware behavioral diffs (Testora), mutation testing in review (Google), semantic zoom (Code Canvas), trust calibration (JetBrains and Lund University), and automation bias in LLM-assisted review (Tufano et al.). Each is covered, with sources, in [the research and architecture analysis](research-and-architecture.md). This plan cites them where they shape a decision.

## Glossary

These terms have one meaning throughout RW's code, docs and UI.

| Term | Meaning |
| --- | --- |
| Subject | What is being reviewed: a PR or MR, a branch against its base, a commit range, the working tree against HEAD, or a snapshot of the working tree. |
| Base / head | The two revisions a subject compares. For a PR, base is the merge base with the target branch, not the target's tip. |
| Hunk | A block of changed lines in one file, merged with any other block within 6 unchanged lines of it, as produced by RW's pinned diff settings. A file change with no changed lines, such as a pure rename, has one hunk with no lines. A change of file mode is a hunk of its own. |
| Hunk ID | A content hash that names a hunk. The same change gives the same ID on any machine, so maps and ledgers can refer to it. |
| Map | RW's reviewable explanation of a subject: a tree of chapters at several levels of detail, with citations and a coverage ledger. |
| Chapter | One map node below the overview. It groups hunks serving a single purpose, such as "retry logic" or "rename `Config` to `Settings`", and either covers them itself or is divided into chapters of its own (D-19). |
| Pattern chapter | A chapter for one edit repeated across many places. It shows a few examples and lists the rest, with outliers flagged. |
| Snippet | One piece of evidence or context in a map: a diff, surrounding context, a test, an example run, a finding from another tool, or anything a plugin provides, such as a ticket or a design. Each has a kind, its data, anchors and a text fallback. |
| Provider | Code that finds snippets for a review, either built into RW or supplied by a plugin. It receives only the context it has declared. |
| Renderer | What draws a snippet in the web UI: one of RW's standard views, or a plugin's own view in a sandboxed frame. |
| Fallback | The plain-text version every snippet carries, with a link, so the CLI, agents and forge comments can show any snippet. |
| Plugin | An installable package of providers, renderers and agent skills. Plugins run as MCP servers, never inside RW. |
| Level of detail | How deep a place is in a map. The overview is level 0, a chapter is one level below whatever holds it, and the source is below every place. A map is as deep as its change needs (D-19). |
| Coverage ledger | The record proving every hunk sits in exactly one leaf chapter or in Unmapped. |
| Citation | A link from a sentence in the map to the lines it describes. A citation that doesn't resolve fails validation. |
| Draft map | A map its author hands to RW: written by a person, by a coding agent, or by both. RW verifies it like any other claim. |
| Starting map | The map RW computes from the diff alone when nobody has written one. In M1 every hunk is in Unmapped; from M2 the deterministic pre-pass adds the groups it finds. |
| Map author | Whoever wrote part of a map: a person, a coding agent, or RW itself. Every map lists its authors. |
| Change | One pair of trees, base and head. Hunk IDs depend on nothing else, so a map belongs to a change: it survives an amend or a squash that leaves both trees alone. |
| Canonical map | The single map RW shows for a given change: the newest valid revision written for its two trees, whether a person wrote it, an agent drafted it or RW made it. |
| Map revision | One complete version of a change's map. Editing a map adds a revision and keeps the earlier ones. |
| Snapshot | The working tree recorded as a commit under `refs/rw/`, so that work can be reviewed with a map before it is committed. |
| Brain | One reviewer's record of what they have accepted on one subject, stored line by line, and hunk by hunk for hunks with no lines. |
| Accepted line | One added or removed line a reviewer has read at source level, with its file, symbol, context and revisions. |
| Withdrawn line | A line a reviewer accepted that is no longer part of the change, because its author took it back. RW reports it; it never disappears silently. |
| Diff of diffs | What RW shows when a line the reviewer accepted was later edited: the old change next to the new one. |
| Claim | A statement about behavior, taken from the PR text, a linked issue, the map or `.rw/goals.md`, which RW tries to support with evidence. |
| Evidence | A test result tied to a claim, recorded on both base and head, with its environment and the hunks it covers. |
| Trust label | How evidence was obtained: executed (it actually ran, under RW or in imported CI results), derived (computed without running), illustrative (written by a model, not run), or reported (fetched from an outside system, not checked by RW). |
| Recipe | Instructions for building a project's test environment, found in the repo or written by an agent. |
| Runner | The backend that runs tests: host plus OS sandbox, a container, a microVM, or imported CI results. |
| Overlay | Tests RW writes, kept outside the working tree and never committed unless the reviewer chooses to. |
| Sink | Where comments go: a local agent, a GitHub or GitLab review, or a pending batch. |
| Interdiff | The difference between two versions of the same PR, such as before and after a force-push. |
| Dogfood gate | A milestone checkpoint where RW must review its own changes in a new way before work moves on. |

## Roadmap

```mermaid
flowchart TD
  M0["M0 · Foundations · wk 1"] --> M1["M1 · Agent-drafted maps · wk 2–3"]
  M1 --> D1{{"D1 · Self-review"}} --> M2["M2 · Grouping, brains and the agent loop · wk 4–7"]
  M2 --> D2{{"D2 · Agent loop"}} --> M3["M3 · GitHub PRs · wk 8–9"]
  M3 --> D3{{"D3 · RW's own PRs"}} --> M4["M4 · RW synthesis · wk 10–11"]
  M4 --> D4{{"D4 · No-draft maps"}} --> M5["M5 · Tests and evidence · wk 12–14"]
  M5 --> D5{{"D5 · Evidence"}} --> M6["M6 · Snippet plugins · wk 15–17"]
  M6 --> D6{{"D6 · Plugins"}} --> M7["M7 · GitLab and public alpha · wk 18–19"]
  M7 --> A{{"Public alpha"}}
  A -.-> M8["M8 · Depth · after alpha"] -.-> M9["M9 · Team server · later"]
```

Read it top to bottom: each milestone leads to its gate, which RW must pass on its own code. The changes a gate counts may be the first changes of the next milestone (see Milestones). M8 and M9 have dotted links because their order and timing are still open.

## Milestones

Each milestone ends in something RW can do to its own code that it couldn't do before, and in a dogfood gate that proves it. Durations are in focused weeks, as stated in the summary. These milestones replace the five phases sketched in the analysis doc.

**How a gate is counted.** A gate is a number of changes reviewed in the new way, counted by RW's own log (see Dogfooding → Measuring it), not a stretch of calendar time. The first changes of the next milestone may be the ones a gate counts, so a gate is never short of real work to review. A milestone is not done until its gate has passed. A gate that fails stops work on the next milestone until the fix is in, and it points at a fix, not at a new feature. The counts are starting values.

**Every change goes through a pull request** (D-37), edits to this document included.

### M0 · Foundations (week 1)

**Goal:** a repository, one binary, and hunk IDs that every later feature can trust.

**Scope:**

- Cargo and pnpm workspaces. GitHub Actions CI on Linux and macOS. Apache-2.0 license, CONTRIBUTING with a DCO sign-off check, code of conduct.
- `rw` binary built on clap. TOML config loaded from `.rw/config.toml`, then the user's config directory.
- Subject resolution: working tree against HEAD, branch against its base, commit range, and a read-only `--pr N` that fetches `refs/pull/N/head`.
- Diff engine on imara-diff (histogram) with pinned settings; hunk model and hunk IDs (see Specifications); `rw diff --json` and `rw hunks --json`.
- `rw-protocol` crate: types defined with serde and schemars, exported as JSON Schema, and generated into TypeScript for the web app. It includes the open snippet envelope (D-32).
- Web scaffold: Vite, React and @pierre/diffs, embedded in the binary and served by `rw serve`, showing a plain diff of the subject.

**Exit:** a golden corpus produces identical hunk IDs on Linux and macOS. `rw serve` shows RW's own working-tree diff in the browser.

**Deferred:** maps, comments, anything that writes to a forge.

**Follow-up from its review.** An independent review of M0 led to six changes, decided on December 5, 2026 and made before M1's own work started. Each changed what M0 already did, so each came with its edit to Specifications:

- **Settings a repository cannot make** (D-10). The repository's `.rw/config.toml` never sets `default_branch`, `remote`, `serve.open` or `serve.port`. Those come only from flags, the environment and the user's own file, and RW reports any it ignored. A checked-out branch can then neither hide its own changes nor move the fetch elsewhere, and the base no longer depends on a file read from the base.
- **Fresh bases.** A pull request's target branch is fetched with its head, into a ref of RW's own. A branch is compared against whichever of the local default branch and its remote-tracking branch gives the merge base nearer to it; where those two have diverged, the local one, with a note.
- **RW's own copy of the diff library** (D-12). RW carries imara-diff 0.2.0 in its repository with one upstream fix that no release holds yet: common-line pruning looks back 100 lines, as it was meant to, and not to the start of the file (upstream commit `f02e46a`). Without it a large file of repeated lines takes time that grows with the square of its length. No ID in the golden corpus or the real pull requests changes.
- **A size limit, part of `h1`.** A file with more than 500,000 lines or 50 MiB on either side is not diffed line by line. It gets one hunk with no lines, labelled as too large, as a binary file does.
- **Mode changes, an amendment to `h1`.** A change of file mode is its own hunk with no lines, and its ID includes the old and the new mode. A file with edits and a mode change gets its content hunks plus that one, so coverage accounts for the mode change and a reviewer can accept it.
- **Numeric subjects.** A number is a pull request unless a branch or tag has exactly that name. RW then stops and names both spellings: `--pr N`, and a new `--rev <name>` for a revision.

### M1 · Agent-drafted maps (weeks 2–3)

**Goal:** review RW's own local branches through maps written by the coding agent that made the change.

**Scope:**

- Map spec v0: a versioned JSON format with its schema in `spec/`. `rw map validate` checks schema, coverage and citations, against the subject RW resolves itself and never against a base the map's author chose.
- Coverage ledger and citation verifier. An anchor resolves when its blob is the file at that path on that side, its range lies inside the file, and its quote matches.
- `rw map draft --from <file>` validates and stores a draft under `.git/rw/maps/`. Errors come back in a form an agent can act on, so it can fix and resubmit.
- `rw map cite <file>:<lines>` prints a ready-made citation, with the blob ID and the exact quote, so nobody types a hunk ID, a blob ID or a quote by hand.
- `rw map init` writes the starting map: valid, with every hunk in Unmapped. A person or an agent edits that file and hands it back with `rw map draft`. `rw review` shows the starting map when nobody has written one (D-35).
- Every map lists its authors: people, coding agents and RW. RW shows them, and only RW may name itself as one (D-35).
- Map revisions: storing a valid map for a change that already has one adds a revision. Earlier revisions are kept and listed by `rw map log`, and the newest is canonical (D-18). Once a person or an agent has written a map for a change, a draft that does not name the revision it replaces is refused.
- Snapshots, for reviewing work before it is committed: `rw snapshot` records the working tree as a commit under `refs/rw/snapshots/`, so git keeps it, without touching the index, HEAD or any branch. A snapshot is a subject like any commit, compared against the HEAD it was taken from. It does not follow later edits, and RW says when the working tree has moved on. Maps, acceptance and comments need a head that stays put, so they work on commits and snapshots; the plain working-tree subject keeps M0's diff with no map.
- Draft-map skill in `skills/rw-draft-map/` (Agent Skills format) and an AGENTS.md section, so Claude Code, Codex, Cursor and others can write maps. It teaches the agent to group by purpose, order chapters for reading, and write each level of detail.
- `rw review [subject]` resolves the subject, finds its map and opens the browser.
- Web UI: the overview, the chapters under it and their source via @pierre/diffs, the Unmapped chapter, a classic file-order toggle, keyboard navigation, a progress bar. Snippets go through an internal provider interface, with the five built-in kinds as its first providers, and a renderer registry with standard views. A snippet of unknown kind shows its fallback.
- Brain v0: exact matches only. Accepting is done where the source is shown, per hunk or per chapter. A hunk with no lines is accepted as a hunk (see Brain matching).
- Local comments with a single anchor, exported with `rw comments export --format md` for pasting into an agent.
- The dogfood log and `rw note` (see Dogfooding → Measuring it). It records every `rw map draft` attempt and whether it passed, which is what gate D1 counts.

**Exit (gate D1):** 10 agent-made RW changes in a row are reviewed in RW, as commits on a branch, before they are merged. For at least 8 of them the draft passes validation after no more than two agent retries, with no hand edits. RW's log supplies both counts. Hand edits are allowed (D-35); the figure measures the skill.

**Deferred:** fuzzy brain matching, editing maps in the web UI, MCP, GitHub, RW's own synthesis.

**Follow-up from its review.** The maintainer began reviewing M1's pull requests in RW on December 6, 2026. Those were the first maps of real size the page had shown: eight chapters, titles of eighty letters, thousands of changed lines. It was hard to read at length, and no milestone covered how the page looks and responds. So its presentation was reworked then, before the rest of that review, so that M1 and every later change is reviewed in the better page. Nothing was added that the page can do. The same things are shown and done, in other places and with another look, and each change came with its edit to Specifications → The map view:

- **The accessibility check** that Testing RW itself already named (D-28): axe scans every kind of page, in the light scheme and the dark one, on every pull request. Code is drawn in colours of the page's own, because the renderer's themes do not pass it.
- **A hunk is acted on where it is read.** Its row, with Accept and Comment, is beneath its last line and no longer in a list above the file. A comment is beneath the lines it is about, and is written, saved and left from the keyboard.
- **What stays in view** while a long page scrolls: the header with the progress, the outline with the reader's place in it, and the name of the file being read.
- **Long lines wrap**, so that a paragraph of a markdown file is read where it stands.
- **Layout.** A very wide window shows a page's words beside its parts. Up, Deeper, Previous and Next keep their places from page to page. A move lands at the top of the new page.
- **Controls and colour.** Every control has the same states, each group has one usual action, and low, medium and high risk are three looks.
- **Accepting a hunk or writing a comment draws no diff again.**

**A map of any depth.** One more change was decided on the same day, to the format itself: a map is as deep as its change needs (D-19). Writing M1's own maps had shown the three authored levels to be too few for a large change and one too many for a small one. They became a tree with a usual depth, two warnings and a bound. It was made before M2, which builds grouping and map editing on that tree, and while the format was still version 0. Every map that was valid before is valid still, with the revision ID it had.

### M2 · Grouping, brains and the agent loop (weeks 4–7)

**Goal:** RW groups what it can with no model, and after review feedback is applied, to the code or to the map, the second pass shows only what changed.

**Scope:**

- Deterministic pre-pass, built first because brain matching needs it: generated files (including `linguist-generated` in `.gitattributes` and `@generated` headers), lockfiles, formatting-only hunks, and moves and renames. With no model, the pre-pass alone gives the starting map a chapter for each of these groups and leaves everything else in Unmapped (D-35).
- `rw-graph`, first part: tree-sitter for Rust and TypeScript, giving the function or class that encloses each changed line, cached by blob hash. Matching tiers 2 and 4 use it.
- Brain v1: accepted lines with all five matching tiers, diffs of diffs, `rw brain forget`, and the four-way check that separates upstream changes from the author's.
- A "since your last review" view: carried lines collapsed, edited lines shown as diffs of diffs, new lines highlighted, and accepted lines the author has since withdrawn listed by file. It also lists what changed in the map: chapters added, removed or reworded, hunks moved and risk changed. Accepted code whose explanation changed stays accepted and is marked (D-36).
- Incremental draft refresh: the skill edits the existing map, for a new head or for the same one, and keeps chapter IDs stable where it can. `rw map draft` warns when a revision rewords chapters whose hunks did not change.
- Map editing in the web UI: move hunks between chapters; add, rename, reorder and remove chapters; write prose; cite lines by selecting them. Saving validates the map and adds the editor to its authors (D-35). The same edit can always be made in the file and handed back with `rw map draft`.
- Multi-anchor comments, re-anchored on each new revision by the same matcher brains use. Comments that can't be placed are flagged as orphaned, never dropped. A comment on a chapter follows it between map revisions, and a comment can be resolved by a map revision alone (D-36).
- `rw mcp`: an MCP server over stdio (rmcp) with `comments_list`, `comment_reply`, `comment_resolve`, `map_get` and `hunks_get`, plus a `/rw-resolve` skill that has the agent fetch, fix and reply.

**Exit (gate D2):** 5 full review → fix → re-review loops on RW changes, where each re-review shows only changed lines. The adversarial matching fixtures produce zero lines wrongly carried as already read. At least one agent draft is corrected by hand in the web UI instead of being sent back to the agent. A fix made only to the map shows the reviewer the reworded chapters and loses no accepted line.

**Deferred:** forges, synthesis.

### M3 · GitHub PRs (weeks 8–9)

**Goal:** RW's own GitHub PRs are reviewed in RW, with comments posted back to GitHub.

**Scope:**

- GitHub client in `rw-forge`, authenticating with `gh auth token` or a fine-grained token from the environment or keychain.
- PR subjects by URL or number, including forks. Base is the merge base. Head is tracked across pushes, with interdiffs after force-pushes and one canonical map per change (D-18).
- Draft-map lookup ladder: `.git/rw/maps/`, then `refs/rw/maps/<head>` fetched from the PR's head repository (forks included), then a collapsed comment from the PR author, then RW's own map. Until M4 that is the starting map: the groups the pre-pass finds, and every other hunk in Unmapped. A map found on any rung applies only if it was written for the trees RW resolved (D-17).
- The draft skill learns to push the map ref and to post the collapsed comment.
- Other people's review threads and comments imported and shown on their anchors. The first non-code provider is built in: GitHub issues linked from the PR, shown as snippets with their text and status.
- Sinks: post now, or add to a pending review submitted with a verdict. Translation rules and hidden `<!-- rw:v1 … -->` metadata (see Specifications), with reimport rebuilding multi-anchor comments.

**Exit (gate D3):** 10 RW PRs in a row reviewed and posted from RW. No comment lands on the wrong line, and every RW comment survives a round trip through GitHub.

**Deferred:** GitLab, RW synthesis.

### M4 · RW synthesis (weeks 10–11)

**Goal:** RW writes the rest of the map with a model when the user has set one up, and checks the author's claims. The grouping that needs no model arrived in M2.

**Scope:**

- Pattern clusters join M2's pre-pass, and the starting map gains a pattern chapter for each.
- `rw-graph`, second part: symbols defined and used in changed hunks, with one hop of callers and callees, cached by blob hash.
- `rw-synth`: provider adapters (Anthropic first, then any OpenAI-compatible endpoint) and an ACP client, so a user's own agent can do the synthesis. Models emit map nodes through schema-constrained tool calls. Synthesis is opt-in (D-35): RW calls no model until the user configures one. It then runs when asked for, on a whole map or on one chapter, and runs unasked for subjects that arrive without a map only if the user turns that on.
- The six synthesis steps from the analysis doc. Claims are extracted from the PR body, linked issues (including their acceptance criteria) and `.rw/goals.md`, and marked supported, contradicted or untested using derived evidence (executed evidence comes in M5).
- A cost estimate before every run, a per-run cap, versioned prompts in `prompts/`, and provenance recorded in each map.
- Eval harness in `evals/`, built from RW's merged PRs and their reviewed draft maps.

**Exit (gate D4):** with automatic synthesis turned on, 10 RW PRs without drafts are reviewed with RW-written maps. Every synthesized map passes validation, and eval scores are within an agreed margin of agent drafts.

**Deferred:** test execution.

### M5 · Tests and evidence (weeks 12–14)

**Goal:** claims about RW's behavior are backed by tests run on both base and head.

**Scope:**

- Runner interface with two backends: host with an OS sandbox (Anthropic's sandbox-runtime: Seatbelt on macOS, bubblewrap on Linux) and containers (Docker or Podman). CI results can be imported instead.
- The recipe ladder (see Design decisions, D-24).
- Ingestion of JUnit XML and TAP results and LCOV or Cobertura coverage, starting with cargo-nextest, cargo-llvm-cov and Vitest, then pytest and Go.
- Test selection: tests whose coverage touches changed hunks, plus tests named by claims.
- Overlay tests: an agent writes tests for untested claims; RW runs them on base and head and classifies each result.
- A claims report at level 0 and in each chapter.
- Policy: code from anyone other than the reviewer runs only in a container, with no secrets, and with network access only while the environment is set up.

**Exit (gate D5):** 10 RW PRs in a row show executed evidence for their claims, and RW's own suite runs in both backends.

**Deferred:** microVM backend, mutation testing.

### M6 · Snippet plugins (weeks 15–17)

**Goal:** other people can add new kinds of snippet to RW, and RW's own reviews use them.

**Scope:**

- Plugin host in `rw-plugin`: RW's MCP client, connecting to local plugins over stdio and to remote ones over HTTP.
- The snippet profile (see Specifications): how RW asks a plugin for snippets and what comes back.
- Manifests and permissions. Each plugin declares the context it needs, the hosts it contacts and the secrets it uses, and the user approves them at install.
- Local plugins run in the same OS sandbox as tests, limited to their declared hosts.
- `rw plugin install | list | remove | update` from npm, git or a local path, with a lockfile of versions and checksums.
- Renderers: RW's standard views, plus MCP Apps views hosted in sandboxed iframes.
- A plugin template with a TypeScript SDK generated from the same schemas, and two reference plugins: Linear, mapped onto Linear's hosted MCP server, and UI snapshots, which takes screenshots of changed web views on base and head through the runner.
- Plugins add snippets and claims only (D-32).

**Exit (gate D6):** 5 RW PRs in a row are reviewed with plugins installed from git, including UI snapshots on RW's own web changes. No plugin receives context it didn't declare.

**Deferred:** plugins as sinks or as authors of chapters; a plugin catalog; SDKs for other languages.

### M7 · GitLab and public alpha (weeks 18–19)

**Scope:** GitLab merge requests, discussions and draft notes (batched review). Packaging (dist if it is still maintained, otherwise a custom release workflow) for Homebrew, a curl installer, `cargo install` and npm. User docs. Map spec v1 frozen; the plugin interface ships marked experimental. A security review covering the threat model, server hardening and a prompt-injection corpus.

**Exit:** at least three outside maintainers review real changes with RW, across both forges.

### M8 · Depth (after alpha)

Not ordered; the dogfooding log decides what comes first. Candidates: diagrams in maps, refactoring-aware snippets, SARIF and reviewdog import, Agent Trace and Entire ingestion, stacked PRs, a ratatui TUI, mutation testing, local models, a microVM runner, Windows, plugins as sinks (for example posting a review summary to Linear), a plugin catalog.

### M9 · Team server (later)

Shared brains for teams that opt in, organization policies, a hosted runner. Whether any of this is paid is undecided (see D-03).

## Dogfooding

RW's first users are individual developers reviewing their own coding agents' changes, and that is exactly how RW itself will be built. So RW's own development is the first and best test. The plan is ordered so that the earliest milestones need no forge, no model integration and no test runner: the coding agent already understands the change and can write the map, and RW only has to verify and display it. That puts self-review at week 3.

### Setting up the RW repository

- From M4, `.rw/config.toml` with model settings. The reviewer's identity and the choice to keep a log are each person's own, and live in their own config file (D-10).
- `.rw/goals.md`, a short statement of what RW is for. It becomes a source of claims from M4.
- A section in `AGENTS.md`, which `CLAUDE.md` imports, that requires a draft map for every change an agent makes and points at the draft-map skill in `skills/rw-draft-map/`.
- A PR template with two checkboxes: "Map attached" and "Reviewed in RW".
- A `dogfood` label for issues that come from using RW on itself, and an issue template with an Acceptance criteria section, so RW's own issues feed claims from M4.

### Bootstrapping

M0 and the first half of M1 are reviewed the ordinary way, on GitHub. The first change reviewed in RW is the PR that adds the draft-map skill, which is fitting: its own map is the first one the skill writes.

Review with a known-good build, not the branch under review. A dogfood build is installed from `main` with `mise run install`, which builds the web app before the binary, and refreshed after each merge; a broken branch can't then hide its own bugs. When a change touches the UI, also look at it with the branch's build.

If RW is broken, fall back to GitHub and log the failure. Shipping RW is never blocked on RW.

### The loop at each gate

| Gate | From | How a change is reviewed | What to watch |
| --- | --- | --- | --- |
| D1 Self-review | week 3 | Agent makes the change on a branch, commits it and writes the draft map. `rw review` opens it; comments are exported and pasted back to the agent. | Drafts passing validation; Unmapped hunks; minutes per review |
| D2 Agent loop | week 7 | Agent reads comments over MCP, fixes the code or the map, replies and refreshes the map. The re-review shows only what changed, in either. | Lines re-read vs carried; any line wrongly carried; chapters reworded per map revision |
| D3 RW's own PRs | week 9 | The branch is pushed with its map ref. The PR is reviewed in RW and comments are posted to GitHub. | Comments on the wrong line; round-trip failures |
| D4 No-draft maps | week 11 | PRs that arrive without a map, from a person or a bot, get an RW-synthesized one. | Eval scores; cost per PR; edits a map needed |
| D5 Evidence | week 14 | RW runs the selected tests on base and head and shows the claims report. | Claims with executed evidence; run time; flaky tests |
| D6 Plugins | week 17 | Plugins installed from git add snippets to RW's reviews: linked issues and their acceptance criteria, and before-and-after screenshots of UI changes. | Snippets opened vs muted, per provider; plugin failures; context requested vs declared |

### Measuring it

RW keeps an opt-in local log in `.git/rw/log.jsonl`. It is never sent anywhere (see D-05). It is off until the user sets `log = true` in their own config file or `RW_LOG=1` in the environment; a repository's config file cannot turn it on. `rw note` is the exception: asking for a note is opting in to that note, so it is written whatever the setting. Each line of the file is one JSON object with the time (`at`), what happened (`event`), the version of RW that wrote it (`rw`) and that event's own members. The log holds what happened and never a map's words or a file's content. It records:

- time spent per review, and which snippets were opened or muted, per provider
- Unmapped hunks per map
- every draft handed to `rw map draft`, and whether it passed validation
- lines re-read vs carried by the brain
- defects found in review, and defects found after merge
- hand edits made to drafts
- map revisions per change, and the chapters each one reworded
- friction notes captured with `rw note "…"`

The log is also the only measure of whether maps help. Nothing in the plan compares a review made with a map against one made without (see Risks).

The events so far, with later milestones adding theirs:

| Event | Written by | Carries |
| --- | --- | --- |
| `map.draft` | Every `rw map draft` and `map.putDraft`, stored or refused | The subject, whether the map was valid and stored, its revision ID, its authors, the rule and short name of each problem, and the coverage counts |
| `review.opened` | `rw review` | The subject, whether its map was written, the starting map or none, and the map's revision ID |
| `brain.accept`, `brain.forget` | Accepting or forgetting hunks, from the page or `rw brain` | The subject, how many hunks, the scrutiny, and how much of the subject is accepted afterwards |
| `comment.add`, `comment.reply`, `comment.edit`, `comment.resolve`, `comment.reopen` | Writing or changing a comment, from the page or `rw comments` | The subject, the comment's ID, and whether it is about code, a chapter or a snippet, or is a reply. Never what it says |
| `note` | `rw note` | The text, and the branch and commit it was written on |

`scripts/gate-d1.mjs` reads the log and prints where gate D1 stands: for each change that had a draft, how many tries its draft took, whether a person edited it, and whether it was reviewed. A change counts as reviewed in RW when `rw review` was opened on it and every changed line was accepted.

A change that was replaced before anyone opened it is not counted. That is a change nobody opened `rw review` on, all of whose commits a change drafted later holds: the later one starts at or before its base and ends at or after its head. A branch drafted again after more commits is replaced this way, and so is a branch folded into another. A change stacked on another does not replace it, and a change somebody opened is counted whatever came after. The script lists a replaced change and says what replaced it. The tries its drafts took, and a hand edit, are counted with the change that replaced it, so that replacing a change cannot hide a draft that failed.

Once a week, a short look at the log picks the next week's top fix. Every bug found after merge that RW should have surfaced becomes an eval case in `evals/` and a regression fixture.

## Design decisions

Each decision has an ID so that code, issues and PRs can cite it ("per D-12"). To change a decision, open a PR against this section that says what changed and why. Decisions the user made directly are marked *(user)*.

### Product and project

**D-01 · RW is not an AI reviewer**

- **Decision:** RW explains, organizes and runs things. It never posts its own opinions as review comments and never approves. Findings from other tools appear as snippets labeled with where they came from.
- **Why:** the reviewer's understanding is the product. Studies of LLM-assisted review find reviewers focus on what the tool flagged and stop looking elsewhere (Tufano et al.). AI reviewers are also a crowded market.
- **Instead of:** an AI reviewer with a map attached.
- **Revisit:** not planned. Importing AI reviewers' findings as snippets, or installing one as a plugin (D-32), already covers that need.

**D-02 · First users and forges** *(user)*

- **Decision:** open-source maintainers and individual developers reviewing their own coding agents' changes. GitHub support lands in M3 and GitLab in M7; both are in the public alpha.
- **Why:** reviewing your own agent's work has no trust boundary to manage, and it is exactly how RW is built, so dogfooding and the target user line up.
- **Instead of:** enterprise teams first, which need SSO, a server and policy before anything else.
- **Revisit:** at M9.

**D-03 · Apache-2.0, DCO, business model postponed** *(user)*

- **Decision:** all code is Apache-2.0. Contributors sign off under the DCO; there is no CLA. Whether a paid tier exists is postponed, and RW may stay purely open source.
- **Why:** Apache-2.0 is permissive and includes an explicit patent grant. Because it is permissive, a later team server could be built on top under any license without relicensing contributions, so no CLA is needed.
- **Instead of:** AGPL (deters company use), MIT (no patent grant), source-available licenses such as BSL or FSL (not open source).
- **Revisit:** if a team server is built; it would live in a separate module.

**D-04 · Bring your own model or agent** *(user)*

- **Decision:** RW never sells or proxies tokens. Keys come from the environment or the OS keychain. Through ACP, a user's existing coding agent can do synthesis. Agent-drafted maps cost RW nothing. No model is needed at all: RW computes a starting map and a person can write the rest (D-35).
- **Why:** no billing and no account means RW is free to run for anyone, which suits open source.
- **Instead of:** hosted inference.
- **Revisit:** local models through OpenAI-compatible servers in M8 *(user: later, not at launch)*.

**D-05 · No telemetry**

- **Decision:** RW never contacts any server except the forge and model the user configured, and the hosts that installed plugins declared (D-34). The dogfood log is local and opt-in. Diagnostic bundles from `rw doctor` are written to a file for the user to share if they choose.
- **Why:** RW reads private code. Trust is easier to keep than to win back.
- **Instead of:** opt-in telemetry.
- **Revisit:** if alpha users ask for it, and then only opt-in.

### Architecture

**D-06 · Rust core, TypeScript web UI**

- **Decision:** the core, CLI, local server and MCP server are Rust. The web UI is TypeScript and React.
- **Why:** one static binary with no runtime to install, which matters for a tool agents and CI call. Diffing and line matching over large repos need speed. The key libraries are Rust-native: imara-diff, gitoxide, tree-sitter, axum and rmcp, the official Rust MCP SDK. The UI side has the best diff-rendering ecosystem.
- **Instead of:** Node everywhere (quicker to write, but a runtime dependency and slower hot paths) or Go (a fine binary story, but weaker fits for the diff, git and schema libraries above).
- **Revisit:** if Rust slows the dogfood gates (see Risks).

**D-07 · One binary with a local server**

- **Decision:** `rw` holds the CLI, an axum HTTP server, the MCP server and the web assets embedded at build time. The UI runs in the user's browser against 127.0.0.1.
- **Why:** nothing else to install; works over SSH with port forwarding; the CLI and UI share one state.
- **Instead of:** a desktop app (Electron or Tauri) or an editor extension. Both could be added later as clients of the same server. Plugins run as separate processes, never inside the binary (D-33).
- **Revisit:** after alpha.

**D-08 · Schema-first protocol**

- **Decision:** JSON-RPC 2.0 over HTTP, with a WebSocket for updates. Types are written once in Rust with serde and schemars, exported as JSON Schema, and generated into TypeScript. The same schemas define the public map format.
- **Why:** one source of truth, clients in any language, and a published contract for agents that write maps.
- **Instead of:** Rust-to-TypeScript generators such as ts-rs or specta (no JSON Schema for third parties), gRPC (awkward in browsers) or GraphQL.
- **Revisit:** not planned.

**D-09 · State lives in git**

- **Decision:** local state goes in `.git/rw/`; shareable drafts go in `refs/rw/maps/*`. Paths resolve through `git rev-parse --git-common-dir`, so all worktrees of a clone share one state.
- **Why:** no database server; state travels with the clone and can't be committed by accident. Agents often work in worktrees.
- **Instead of:** a database in the home directory (split from the repo), committed files (noise in history), or git notes (dropped by rebases unless configured, need explicit fetch refspecs, poor forge support).
- **Revisit:** if file counts hurt performance, add a SQLite cache inside `.git/rw/`.

**D-10 · Configuration**

- **Decision:** TOML. Precedence: flags, then environment, then `.rw/config.toml`, then the user's config file, then defaults. The repository's file sets only what a project can safely decide for everyone. It never sets what is compared, where pull requests are fetched from or how the local server starts: those come from the user's own settings alone. Secrets never go in repo config. When reviewing someone else's change, repo config is read from base, never from head.
- **Why:** TOML is familiar to Rust users. Reading config from base stops a PR from reconfiguring the tool that reviews it. A branch that is checked out brings its own copy of the repository's file, so a key there that chose the base would let a branch hide its own changes.
- **Instead of:** YAML.
- **Revisit:** not planned.

**D-11 · git CLI first, gitoxide later**

- **Decision:** call the `git` binary for fetch, rev-parse, merge-base and batched object reads. Move hot paths to gitoxide when profiling says so.
- **Why:** the git CLI already handles every user's auth, config and edge cases.
- **Instead of:** libgit2 (a C dependency that lags git) or gitoxide from day one.
- **Revisit:** when object reads become a bottleneck, or to drop the git requirement.

### Change model

**D-12 · Pinned diff and hunk identity**

- **Decision:** RW computes diffs itself with imara-diff's histogram algorithm, with context lines and hunk-merge distance fixed. RW carries its own copy of that library. User git settings and external diff drivers are ignored. Hunk IDs follow the rule in Specifications.
- **Why:** maps and ledgers must name the same hunks on every machine. `git diff` output varies with config and version.
- **Instead of:** `git diff` with forced flags, or IDs based on line numbers, which break on any shift.
- **Revisit:** a change to the rule bumps the hunk format version, which every map records.

**D-13 · A change-scoped code graph, no vector index**

- **Decision:** parse the files a change touches, plus one hop of callers and callees, with tree-sitter, cached by blob hash. Anything further comes from agentic search (grep and read) during synthesis.
- **Why:** RW explains one change; it does not need retrieval over the whole repo. Leading coding agents such as Claude Code and Cline chose agentic search over vector indexes, and Aider's repo map shows a tree-sitter graph is cheap and effective. No embedding cost, no stale index, no code sent to an embedding API.
- **Instead of:** a whole-repo graph with embeddings, as Greptile uses.
- **Revisit:** for very large monorepos, an optional persistent symbol index in M8.

### Maps

**D-14 · A public, versioned map format**

- **Decision:** maps are JSON with a JSON Schema in `spec/`. v0 ships in M1 and v1 is frozen in M7. Unknown fields are preserved on round trips, and snippet kinds are open (D-32): a viewer without a kind's renderer shows its fallback.
- **Why:** agents need a contract to write drafts. A public format invites other tools and prevents lock-in.
- **Instead of:** an internal format.
- **Revisit:** v2 only with a migration tool.

**D-15 · Coverage and citations are enforced**

- **Decision:** a map is valid only if every hunk of the subject RW resolved itself sits in exactly one leaf chapter or in Unmapped, and every citation resolves with a matching quote. The hunks are never taken from a base the map's author names. Other chapters may still cite a hunk as a cross-reference. Invalid drafts are rejected with errors; invalid synthesis output is retried, then leftover hunks go to Unmapped.
- **Why:** principle 2. The typical failure of AI walkthroughs is skipping code silently.
- **Instead of:** best-effort coverage.
- **Revisit:** not planned.

**D-16 · Agent drafts first, RW synthesis second** *(user: both supported)*

- **Decision:** M1 relies on maps written by the authoring agent. RW's own synthesis arrives in M4. Drafts are verified like any other claim, and their provenance is shown. A person can write or edit a map at any stage (D-35).
- **Why:** the fastest path to dogfooding. The authoring agent already holds the intent RW would have to reconstruct, and drafting costs RW nothing.
- **Instead of:** synthesis first, which needs model integration and evals before any dogfooding.
- **Revisit:** if draft quality falls short (see Risks).

**D-17 · Finding a draft by revision**

- **Decision:** lookup order is `.git/rw/maps/`, then `refs/rw/maps/<head>` from the PR's head repository (forks included), then a collapsed comment by the PR author that names the same head, then RW's own map: the starting map, or from M4 a synthesized one if the user has turned synthesis on (D-35). Within a source, the newest valid revision wins (D-18). A map from any source applies only if it was written for the base and head trees RW resolved; otherwise RW says that a map for another change exists, and looks further down the list. Committing map files is opt-in. Git notes are not supported. The agent's private reasoning is never stored.
- **Why:** local first for self-review. Refs travel with a push without touching history. Comments work when a contributor can't push refs, but GitHub caps comment size, so large maps need the ref.
- **Instead of:** committed files only, or git notes (see D-09).
- **Revisit:** if a forge adds native support for attaching data to a PR.

**D-18 · One canonical map per change, kept in revisions**

- **Decision:** each change, meaning each pair of base and head trees, has one canonical map: the newest valid revision of it. Maps are filed under the two tree IDs, not under a commit. A map can be revised while the code stays the same, as when an author rewords a chapter that confused a reviewer. Every revision is a complete map, validated in full, that names the revision it replaces, and earlier revisions are kept. A push produces a map for the new head, either a refreshed draft or an incremental synthesis that reuses unchanged chapters.
- **Why:** progress lives in brains, not maps, so replacing a map loses nothing. A complete revision checked against the code cannot drift the way a map patched in place does. Keeping the earlier ones lets RW show a reviewer what changed (D-36). Hunk IDs depend only on the two trees, so a map filed under them is still found after an amend, a reworded message or a squash that leaves the content alone, and a working-tree snapshot needs no special case.
- **Instead of:** a map that cannot be corrected once review has started, or editing one map in place across pushes. Also instead of filing maps under the head commit, where one head compared against two bases shares a single slot.
- **Revisit:** when a pruning policy is chosen (see Open questions).

**D-19 · A map is as deep as its change needs** *(user)*

- **Decision:** a map is a tree. Its root is the overview, every node below it is a chapter, and a chapter either covers hunks or is divided into chapters of its own, as deep as the change needs. The source is below every place and is never authored. No depth is special: the checks are the same at every level, and the page draws a place by what it holds, which is the overview, a chapter that holds chapters, a chapter that holds hunks, or the source. Two levels of chapters is the usual depth, and what the skill teaches first. A change with one purpose may be the overview alone. RW warns about a chapter that is its parent's only one, since that level divides nothing, and about a map deeper than level 3. It refuses one deeper than level 8. Zoom with the keyboard or mouse, with breadcrumbs.
- **Why:** the first maps of real size showed the fixed levels to be arbitrary at both ends. A map of eight chapters had no way to group them, and a chapter at the last level that held fourteen hunks could not be divided again; a change with one purpose needed an overview and a chapter that said the same thing twice. The format was a tree already, and the page already drew a place by what it holds, so the limit was a single rule. What fixed levels were chosen for is kept in another way. A usual depth keeps a map easy for an agent to write. No check depends on depth. And each kind of place keeps a presentation of its own, which is what the semantic-zoom research (Code Canvas) asks for. Depth is warned about, and not left free, because every level is one more page for the reviewer to read. The bound is there because a map is untrusted input (D-26).
- **Instead of:** four fixed levels (overview, chapters, sketches, source), which this replaced on December 6, 2026, while the format was still version 0. Also instead of dropping `level` from a node, though it says only what the node's depth says: with it kept, every map already stored is still valid and keeps its revision ID. And instead of a chapter that holds hunks and chapters at once. Only a leaf covers hunks, so every hunk is explained by prose and a citation written about it, and Deeper, a place's source and what is accepted of a place each mean one thing. The price is that dividing a chapter means placing every one of its hunks. Should maps turn up with a chapter written only to hold what was left over, the answer is the one the overview already has in Unmapped: a chapter's leftover hunks as a labelled place of their own, last under it. Allowing that later makes no stored map invalid.
- **Revisit:** after D2, with the depths that maps were written to, what their reviewers made of them, and whether any chapter was written only to hold what was left over.

**D-35 · Anyone can write a map, and no model is needed** *(user)*

- **Decision:** a map can be written by a person, by a coding agent, by RW, or by any mix of them. The format, the checks and the UI are the same for all, and every map lists its authors. RW always has a map to show without calling a model: the starting map, computed from the diff. A person can write or edit any map, in the file from M1 and in the web UI from M2. Model use is opt-in at every step: RW calls a model only once the user has configured one, and then only for the synthesis they asked for.
- **Why:** RW treats a map as a claim to check, whoever wrote it, so none of its checks depend on the author being a model. A tool built on the view that models are fallible has to be useful without one, and some open-source projects accept no AI-written content. When the agent that wrote the code also writes the map, the map repeats that agent's beliefs about the change; a map a person wrote or corrected is one a person vouches for.
- **Instead of:** maps written only by models, with a plain diff for everyone else. Also instead of trusting a person's map more than an agent's: authors misdescribe their own changes too, so the checks are identical and only the label differs.
- **Revisit:** after D2, with the dogfood log's count of maps edited by hand.

### Review state and comments

**D-20 · Line-level brains** *(user: as fine-grained as possible)*

- **Decision:** brains store accepted lines with their content and context, matched through five tiers plus the four-way check. A hunk with no lines, such as a replaced binary file, is accepted and stored as a hunk. Progress counts only what was accepted at level 3. An accepted line the author later takes back is reported as withdrawn.
- **Why:** Iron showed that recording what a reviewer has seen survives rebases. Line level fits agents' frequent small fixes.
- **Instead of:** marks keyed by hunk ID (lost on rebase) or file-level "viewed" flags like GitHub's, which reset when a file changes.
- **Revisit:** matching thresholds are tuned with D2 data.

**D-21 · Personal brains** *(user)*

- **Decision:** brains belong to one reviewer and stay local. Sharing is an explicit export or push, and later the team server.
- **Why:** one person's reading is not another's understanding; brains also reveal how someone works.
- **Instead of:** shared by default.
- **Revisit:** M9.

**D-22 · Comments shaped like Web Annotations**

- **Decision:** a comment has a body and one or more anchors (lines of code, a chapter, a claim or a snippet), modeled on W3C Web Annotations. Comments are stored locally and delivered through sinks. Forge translation adds hidden metadata so RW can rebuild them on import. A comment on a chapter records the map revision it was written against (D-36).
- **Why:** comments that link several snippets are a core feature that forges can't hold natively. A standard shape avoids inventing one. Local storage allows buffering.
- **Instead of:** forge-native comments only.
- **Revisit:** if forges add multi-range comments.

**D-23 · MCP for the agent loop**

- **Decision:** `rw mcp` exposes comments and maps to the coding agent, which reads, fixes, replies and resolves. RW ships skills for the loop.
- **Why:** most coding agents support MCP, and the loop stays local with no forge involved.
- **Instead of:** pasting exported markdown (the M1 stopgap) or round trips through a forge.
- **Revisit:** not planned.

**D-36 · A changed map is shown as a change** *(user)*

- **Decision:** when a map is revised or replaced, every accepted line stays accepted, and RW shows the reviewer what changed in the map since they last looked: chapters added, removed or reworded, hunks moved, risk changed. Nothing a map's author does removes an acceptance: when a chapter's risk rises, lines accepted with less scrutiny than it now asks for stay accepted and are marked as skimmed. Code a reviewer accepted whose explanation has since changed stays accepted and is marked, and one key shows the old and new text. RW keeps no read state for a map's prose: progress counts source only, which is lines and hunks that have no lines (D-20). A comment on a chapter follows that chapter between revisions and keeps the text it was written about. A comment can be resolved by a map revision as well as by a code change.
- **Why:** principle 4. Authors fix a confusing map only if doing so costs their reviewers nothing, and reviewers need to see when the explanation of code they accepted has changed. Brains already treat a line whose context changed this way: carried, and marked. Because acceptance is per line, regrouping cannot hide code: an unread hunk moved into a finished chapter reopens that chapter.
- **Instead of:** resetting progress when a map changes, which punishes fixing maps; swapping maps silently, which changes the story under the reviewer; or tracking which prose was read, which would let reading a summary count as review.
- **Revisit:** with D2 data on how often revisions reword chapters whose code did not change (see Risks).

### Evidence

**D-24 · Runners and recipes**

- **Decision:** backends are host with an OS sandbox (the reviewer's own code), containers (anyone else's code), imported CI results, and later microVMs. The environment comes from the first recipe found: `.rw/env`; then `copilot-setup-steps.yml` or `.cursor/environment.json`; then a devcontainer; then a Nix flake, Dockerfile or mise config; then the CI job; then agent-led setup, saved as a new `.rw/env` for the user to commit.
- **Why:** projects already describe their environments for agents and CI. RW shouldn't assume a ready dev environment or require Docker or Nix.
- **Instead of:** assuming the host is set up (breaks on others' PRs and is unsafe) or requiring Docker.
- **Revisit:** microVMs in M8.

**D-25 · Overlay tests**

- **Decision:** tests RW writes live outside the working tree and run in a scratch worktree on base and head. Results are classified: fail→pass is a witness, pass→pass a guard, pass→fail a regression or intended change (the claims decide which), fail→fail is discarded, and inconsistent results are quarantined as flaky. Witnesses can be offered to the author.
- **Why:** running new tests on both sides shows what behavior actually changed (Testora's approach). The author's tree is never touched.
- **Instead of:** writing tests into the branch.
- **Revisit:** mutation testing in M8.

### Security

**D-26 · Untrusted by default**

- **Decision:** synthesis reads the code before the PR text, so the description can't steer what the map says. Synthesis tools are read-only, with no network and no secrets. Others' code runs only in containers, with no secrets, and with network access only while the environment is set up. Repo config comes from base (D-10). Model output renders as text, never raw HTML. Plugin output is untrusted in the same way (D-34).
- **Why:** prompt injection through PR descriptions and comments is a known attack on AI review tools.
- **Instead of:** trusting content from the forge.
- **Revisit:** before every release, with the prompt-injection corpus.

**D-27 · Local server hardening**

- **Decision:** bind to 127.0.0.1 on a random port. `rw review` opens a URL with a one-time token, which is swapped for an HttpOnly, SameSite=Strict cookie; it prints that URL too, and `rw serve` only prints it. Host and Origin headers are checked to block DNS rebinding. A strict Content Security Policy, and no CORS. The policy allows only the app's own files: nothing from another origin, no inline or evaluated script, no WebAssembly and no framing. Inline styles are the one exception, because the diff renderer (D-28) writes `<style>` elements and `style` attributes and offers no nonce; they cannot run code or load anything from elsewhere.
- **Why:** web pages can attack local dev servers through DNS rebinding and cross-site requests.
- **Instead of:** an open localhost port.
- **Revisit:** not planned.

### UI

**D-28 · Web UI stack**

- **Decision:** React, Vite and @pierre/diffs for diff rendering; TanStack Query for server state; keyboard-first with a command palette; WCAG 2.2 AA. Plugin views render in sandboxed iframes (D-33).
- **Why:** @pierre/diffs is built for exactly this kind of view, React has the largest ecosystem, and coding agents write it well.
- **Instead of:** Svelte or Solid, or the Monaco diff editor (heavy and editor-focused).
- **Revisit:** not planned.

**D-29 · CLI parity now, TUI later**

- **Decision:** every UI action has a CLI command with JSON output. A ratatui TUI comes in M8.
- **Why:** principle 7; agents and scripts drive RW through the CLI.
- **Instead of:** a TUI in the first release.
- **Revisit:** M8.

### Quality

**D-30 · Versioned prompts and an eval gate**

- **Decision:** prompts live in `prompts/` and each map records the prompt hash. Changing a prompt or a default model requires passing the eval job, which is built from RW's own history.
- **Why:** model behavior drifts and regressions are silent without measurement.
- **Instead of:** editing prompts by feel.
- **Revisit:** not planned.

**D-31 · Packaging**

- **Decision:** release with dist if it is still actively maintained at M7, otherwise a custom GitHub Actions workflow. Ship a Homebrew tap, a curl installer, `cargo install`, and an npm wrapper for agent environments, with checksums and GitHub artifact attestations.
- **Why:** reach every place reviewers and agents run.
- **Instead of:** a single channel.
- **Revisit:** at M7.

**D-37 · Every change goes through a pull request** *(user)*

- **Decision:** every change to the repository reaches `main` through a pull request whose checks pass: code, tests, CI and this document alike. Nothing is pushed to `main` directly. GitHub is not set to enforce this; the maintainer and the agents working for them keep to it.
- **Why:** all of M0 and several edits to this document went onto `main` with no review, which the first independent review found. An edit here changes what every later change is held to, so it needs the same review as code.
- **Instead of:** pull requests for code only, with this document edited directly; or branch protection, which the maintainer chose not to turn on.
- **Revisit:** when a second maintainer joins, or if a change reaches `main` without a pull request.

### Extensibility

**D-32 · Snippets are the extension point** *(user: snippets and claims only, at first)*

- **Decision:** a snippet has a namespaced kind (such as `rw/diff` or `linear/issue`), data matching that kind's schema, anchors, a text fallback, provenance and a visibility flag. Providers find snippets and renderers draw them. RW's five built-in kinds use the same interface as plugins. At first, plugins may add snippets and claims, nothing else.
- **Why:** RW's job is putting the right context next to the code, and snippets are where that happens. Built-ins on the public interface keep it honest. Chapters stay with RW and a map's authors (D-35), because chapters are where coverage is enforced.
- **Instead of:** a closed set of kinds, or hooks throughout synthesis, chapters and sinks.
- **Revisit:** plugins as sinks after alpha (M8). Plugins writing chapters is not planned.

**D-33 · Plugins are MCP servers, packaged like pi**

- **Decision:** a plugin's provider is an MCP server, local over stdio or remote over HTTP, implementing RW's snippet profile. A manifest can instead map an existing server, such as Linear's, onto the profile. Custom views use MCP Apps; most plugins use RW's standard views. Packages come from npm, git or a local path and can bundle providers, views and agent skills.
- **Why:** MCP works in any language, RW already speaks it, and many services already run MCP servers. MCP Apps, an official MCP extension since January 2026, renders views in sandboxed iframes that reach the host only through messages. The agents that draft maps can use the same plugins as tools. pi showed how simple installing packages from npm or git can be.
- **Instead of:** in-process TypeScript plugins as in pi (full access to the reviewer's machine, and a JavaScript engine inside the binary), WebAssembly plugins as in Zed (strong isolation, harder to write), or a custom protocol (MCP without its servers).
- **Revisit:** if the snippet profile proves broadly useful, propose it upstream as an MCP extension.

**D-34 · Plugin permissions and trust**

- **Decision:** a manifest declares the context a plugin receives, the hosts it contacts and the secrets it uses, and the user approves these at install. Local plugins run in the OS sandbox. Plugin output is untrusted, labeled reported, and never counts toward coverage or progress. A repo may recommend plugins, but RW never installs or enables one by itself, and for others' PRs config comes from base (D-10). A lockfile pins versions and checksums, with no silent updates. Shared maps carry references to private snippets, never their contents; each viewer fetches them with their own credentials.
- **Why:** plugins see private code and hold third-party tokens, and RW reads strangers' PRs. A ticket's text can carry prompt injection as easily as a PR description.
- **Instead of:** pi's model, where installed code runs with full access and users are asked to read the source first.
- **Revisit:** before the alpha, with a malicious-plugin test corpus.

## Specifications

These are the starting contracts. Where code and this section disagree, the code wins until this section is updated in the same PR.

### Repository layout

| Path | Contents | Milestone |
| --- | --- | --- |
| `crates/rw-cli` | The `rw` binary and its commands | M0 |
| `crates/rw-core` | Subjects, git access, diff engine, hunks, config | M0 |
| `crates/rw-protocol` | Protocol and map types; JSON Schema export | M0 |
| `crates/rw-server` | axum server, JSON-RPC, embedded UI, auth | M0 |
| `crates/rw-map` | Map validation, coverage ledger, citations, the starting map, draft lookup | M1 |
| `crates/rw-brain` | Accepted lines, matching tiers, four-way check | M1 (v0), M2 |
| `crates/rw-comments` | Annotation model, re-anchoring, sinks | M1 |
| `crates/rw-mcp` | MCP server | M2 |
| `crates/rw-forge` | GitHub and GitLab clients, comment translation | M3, M7 |
| `crates/rw-graph` | Deterministic pre-pass, tree-sitter graph | M2, M4 |
| `crates/rw-synth` | Model adapters, ACP client, synthesis, claims | M4 |
| `crates/rw-runner` | Runners, recipes, result ingestion, overlay tests | M5 |
| `crates/rw-snippets` | Provider interface and built-in providers. The envelope's types are in `rw-protocol` (D-08). The snippet cache arrives when snippets are fetched (M6) | M1 |
| `crates/rw-plugin` | Plugin host: MCP client, manifests, permissions, sandbox, install | M6 |
| `vendor/imara-diff` | RW's own copy of the diff library (D-12) | M0 |
| `web/` | React app | M0 |
| `skills/` | Draft-map and resolve skills | M1, M2 |
| `spec/` | JSON Schemas, format docs, example maps | M1 |
| `fixtures/` | Scripted fixture repositories | M0 |
| `fuzz/` | Fuzz targets. A workspace of its own, since it needs a nightly compiler | M1 |
| `prompts/` | Versioned prompts | M4 |
| `evals/` | Eval cases and harness | M4 |
| `plugins/` | Plugin template and reference plugins | M6 |

### Hunk identity

Everything in this section is hunk format `h1`. Changing any of it changes hunk IDs, so it needs a new format version (D-12). The golden corpus in `fixtures/` pins it on Linux and macOS. `h1` was amended once, on December 5, 2026, after the review of M0 and before anything stored an ID: a change of mode became a hunk of its own, and files over a size limit stopped being diffed line by line.

- **Diff settings:** imara-diff 0.2.0, with the histogram algorithm followed by its indent heuristic (`Diff::postprocess_lines`), which settles where a change sits when it could slide up or down. 3 context lines.
- **The library is RW's own copy**, in `vendor/imara-diff`, so that its output cannot change under a format. It is the 0.2.0 package with one upstream fix that no release holds: a step of its Myers fallback looked back to the start of the file where it was meant to look back 100 lines, which made a large file of repeated lines take time that grows with the square of its length. The copy's README lists the change. Changing the copy is a format change unless every golden ID stays the same.
- **Lines:** a file is split after each `\n`. A line keeps its terminator, so `\r\n` differs from `\n`, and a last line with no newline differs from one with it. A bare `\r` is an ordinary byte. Lines are compared byte for byte. Whitespace is never ignored; formatting-only changes are a pre-pass label, not a diff option.
- **Hunks:** two blocks of changed lines belong to one hunk when at most 6 unchanged lines lie between them, as in git: with 3 context lines each, their context would touch or overlap. Context lines are shown but are not part of a hunk's identity.
- **Files:** RW lists the paths that differ between the base tree and the head tree. File changes are ordered by path, comparing bytes: the head path, or the base path of a deleted file.
- **Renames and copies:** detected by RW at a fixed 50% similarity, by the rules below. A pure rename is one hunk with no lines.
- **Binary files:** a file is binary when a NUL byte appears in the first 8,000 bytes of either side, as in git. `.gitattributes` is not consulted. One hunk per file, with no lines.
- **Files too large to diff:** a file is too large when either side is over 50 MiB (52,428,800 bytes), or is text of more than 500,000 lines. It is not diffed line by line: it gets one hunk with no lines and is labelled as too large, as a binary file is labelled binary. The byte limit is checked first, from the blob's size alone, so RW never reads such a file. A file that was read is binary before it is too long. The limit depends only on content, so every machine agrees, and it bounds what one file in a stranger's pull request can cost.
- **Changes with no changed lines:** every file change has at least one hunk, so that coverage can account for it. A pure rename, a pure copy, a binary change, a file too large to diff, an added or deleted empty file, and a submodule moved to another commit each get exactly one hunk with no lines.
- **Mode changes:** a change of file mode is a hunk of its own. It has no lines, its ID includes the old and the new mode, and it comes after the file's other hunks. A file whose mode is all that changed has that hunk alone. Coverage then has to account for a file made executable, a reviewer can accept it, and a later push that changes only a mode shows as one new hunk. A mode is in no other ID: the hunks of a file's content are the same whatever its mode.
- **ID:** `h1_` followed by the first 16 bytes, in lowercase hex, of SHA-256 over a length-prefixed encoding of: the format version, old path, new path, old blob ID, new blob ID, removed lines, added lines, and an occurrence index. The exact bytes are given below.
- **Occurrence index:** the number of earlier hunks in the same file change that remove and add exactly the same lines. It is 0 unless an identical hunk appears earlier in the same file pair. The hunk for a change of mode is not counted, and its own index is 0.
- **Working tree:** the head of a working-tree subject is a tree RW builds from the working tree in a temporary index, holding what `git add --all` would stage: tracked files as they are on disk, plus untracked files that are not ignored. Its blob IDs are therefore the ones a commit of the same content would have. The user's index, HEAD and refs are untouched.
- **Scope:** an ID is exact for one revision pair. Following lines across revisions is the job of brains and comment re-anchoring, which match on content (D-20).

**Encoding.** All integers are unsigned, 64 bits, big-endian.

```text
id       = "h1_" + hex(first 16 bytes of SHA-256(preimage))
preimage = str("h1") str(old_path) str(new_path) str(old_blob) str(new_blob)
           list(removed) list(added) u64(occurrence)
           [ str(old_mode) str(new_mode) ]    only in the hunk for a change of mode
str(b)   = u64(length of b in bytes) b
list(xs) = u64(number of items) str(x) for each x
```

| Field | Bytes |
| --- | --- |
| `"h1"` | The format version, in ASCII. |
| `old_path`, `new_path` | The path at base and at head, as git stores it: raw bytes, `/` separators, no quoting. Empty for the side an added or deleted file does not have. They differ for a rename or copy. |
| `old_blob`, `new_blob` | The blob ID at base and at head, as lowercase hex in ASCII: 40 characters in a SHA-1 repository, 64 in a SHA-256 one. Empty for a missing side. For a submodule, the commit it points at. |
| `removed`, `added` | The lines the hunk removes and the lines it adds, each list in file order, each line with its terminator. A hunk that merges several blocks lists all their lines; the unchanged lines between them are left out. |
| `occurrence` | The occurrence index. |
| `old_mode`, `new_mode` | Only in the hunk for a change of mode, which has no lines and occurrence 0: the file's mode at base and at head, as six octal digits in ASCII, such as `100644`. |

A worked example, which the tests check against a value computed outside RW. The file `src/a.txt` keeps its path, its blob ID goes from forty `1`s to forty `2`s, and one hunk removes `b\n` and adds `B\n` and `c\n`:

```text
0000000000000002 6831                         "h1"
0000000000000009 7372632f612e747874           "src/a.txt"
0000000000000009 7372632f612e747874           "src/a.txt"
0000000000000028 31 (40 times)                old blob ID
0000000000000028 32 (40 times)                new blob ID
0000000000000001 0000000000000002 620a        removed: "b\n"
0000000000000002 0000000000000002 420a        added:   "B\n"
                 0000000000000002 630a                 "c\n"
0000000000000000                              occurrence

SHA-256 = fe719e5790a33335eae9e8c88b173eae92eec22d3d89d757c9f39be23542e1d2
id      = h1_fe719e5790a33335eae9e8c88b173eae
```

A second example, for a change of mode. The file `run.sh` is made executable and its content does not change, so both blob IDs are forty `1`s:

```text
0000000000000002 6831                         "h1"
0000000000000006 72756e2e7368                 "run.sh"
0000000000000006 72756e2e7368                 "run.sh"
0000000000000028 31 (40 times)                old blob ID
0000000000000028 31 (40 times)                new blob ID
0000000000000000                              no removed lines
0000000000000000                              no added lines
0000000000000000                              occurrence
0000000000000006 313030363434                 "100644"
0000000000000006 313030373535                 "100755"

SHA-256 = 8a394a70a4dda61c8388e403a3cf274adbe28f22c93ca9b0ac91dbe431fa1809
id      = h1_8a394a70a4dda61c8388e403a3cf274a
```

**Renames and copies.** Pairing decides which lines a hunk removes and adds, so it is part of the format.

- **Destinations** are the files a subject adds. **Rename sources** are the files it deletes. **Copy sources** are the files it deletes or modifies, as with `git diff -C`; an unmodified file is never a source.
- **Similarity.** Two files with the same blob ID are 100% similar. Otherwise, similarity is the number of bytes in the lines the two files share, divided by the size in bytes of the larger file. Lines are shared as multisets: a line that appears twice in one file and three times in the other is shared twice. Two files pair when this is at least 50%; the percentage RW reports is rounded down.
- **What can pair.** Only regular files that are text on both sides are compared line by line. Binary files, files too large to diff and symbolic links pair only when their blob IDs are equal, and only with their own kind. Empty files and submodules never pair.
- **Renames first.** Every deleted file is scored against every added file. Pairs are taken best score first, and each file is used once. Ties go to the smaller source path, then the smaller destination path, comparing bytes.
- **Then copies.** Each added file still unpaired takes its best-scoring source among the deleted and modified files, with ties going to the smaller source path. A source can be copied any number of times, including a deleted file that was renamed elsewhere.
- **Limit.** Line-by-line scoring is skipped for a step when it would score more than 1,000,000 pairs: deleted × added files for renames, and (deleted + modified) × remaining added files for copies. Files with equal blob IDs still pair.
- **Result.** A rename replaces its deleted and added entries with one file change; a copy leaves its source's own entry in place. Either way the destination is diffed against the source's content at base, and a pair with equal blob IDs is one hunk with no lines.

**Type changes.** A path whose type changes, between a regular file, a symbolic link and a submodule, is two file changes: the old entry deleted, then the new one added. Its lines are never diffed across the two types, so a link's target is not compared with a file's content.

### Map format v0

The types are written in Rust (D-08). They are shown here in TypeScript notation for readability.

```typescript
type RwMap = {
  format: "rw-map/0";
  hunkFormat: "h1";
  subject: { baseTree: string; headTree: string;   // the change this map is for: what RW checks and files it under
             base: string; head: string;           // the revisions its author wrote it against, for the record
             forge?: string; pr?: number };
  provenance: { authors: Author[];   // everyone who wrote part of the map, oldest first; never empty
                replaces?: MapRevision;   // the revision this one was made from
                rwVersion: string; createdAt: string };
  root: MapNode;               // level 0
  unmapped: HunkId[];
  claims: Claim[];
};

type MapNode = {
  id: string;                  // stable across revisions and refreshes where possible
  level: number;               // 0 for the root, one more than its parent's, 8 at most; the source is never authored
  kind: "summary" | "chapter" | "pattern" | "snippet";
  title: string;
  body: BodyItem[];
  cites: Anchor[];             // prose refers to these as [[c1]], [[c2]], ...
  covers: HunkId[];            // leaves only
  seeAlso?: HunkId[];          // cross-references, not coverage
  risk?: "low" | "medium" | "high";
  children: MapNode[];
};

// One item of a node's body: an object with exactly one of these members.
type BodyItem =
  | { prose: string }                                   // text; see "Prose" below
  | { diagram: { format: string; source: string } }     // source text in a named language, such as mermaid
  | { snippet: Snippet };

// Names one revision of a map (D-18): "m1_" and 32 hex digits, from a hash of the
// map's canonical JSON, so an edited map never keeps its ID and a reformatted one
// never loses it. See "Revision IDs" below.
type MapRevision = string;

// Who wrote a map (D-35). In a draft this is the author's own statement.
type Author =
  | { kind: "person"; name: string }
  | { kind: "agent"; model: string; name?: string }        // a coding agent outside RW
  | { kind: "rw"; model?: string; promptHash?: string };   // RW itself; no model means computed from the diff

type Anchor = { file: string; side: "base" | "head"; blobSha: string;
                range: [startLine: number, endLine: number];   // 1-based, inclusive
                quote: string };                               // the text of those lines; see rule 3

// Snippets are an open envelope (D-32). Built-in kinds are rw/diff, rw/context,
// rw/test, rw/example and rw/finding; plugins add their own, e.g. linear/issue.
type Snippet = {
  id: string;
  kind: string;                // "namespace/name", e.g. "rw/diff"
  kindVersion: number;
  provider: string;            // "rw" or the plugin's name
  anchors: Array<Anchor | { node: string } | { claim: number } | { subject: true }>;
  data?: unknown;              // matches the kind's published schema; absent if private and shared
  view?: string;               // a standard view, or "app" for an MCP Apps view
  fallback: { text: string; url?: string };   // required: CLI, agents and forges show this
  trust: "executed" | "derived" | "illustrative" | "reported";
  source?: { url?: string; fetchedAt?: string; ref?: string };  // ref: e.g. "LIN-123"
  visibility: "shareable" | "private";
};

type Claim = { text: string; source: "pr" | "issue" | "map" | "goals" | "plugin";
               evidence: Evidence[]; status: "supported" | "contradicted" | "untested" };

type Evidence = { test: string; written: "project" | "rw";
                  base: Outcome; head: Outcome;   // Outcome: pass | fail | error | skipped
                  covers: HunkId[]; env: string };  // env: the recipe hash it ran in
```

A map is valid only if all of these hold:

1. It matches the schema. It is one JSON document of at most 16 MiB, and no object in it names a member twice: tools disagree about which of two they keep, so two readers would see different maps.
2. Its `baseTree` and `headTree` are the trees of the subject RW resolved itself. A map written for any other pair is not a map of this subject, whatever it covers. The set of hunk IDs RW computes for that subject equals the ledger: every hunk is in exactly one leaf's `covers` or in `unmapped`, and no unknown IDs appear, in `seeAlso` either.
3. Every anchor's `file` is a path in its side's tree, its blob is the blob at that path, its range lies inside the file, and its quote equals those lines. The details are under "Citations" below.
4. Every `[[cN]]` marker in prose resolves, and every chapter has at least one citation, as has a root that covers hunks itself. `[[cN]]` names the Nth entry of the node's own `cites`, counting from 1.
5. A node is exactly one level below its parent. The root is level 0, and no node is deeper than level 8 (D-19). Only leaves have `covers`: a node with children covers nothing itself, since a hunk sits in exactly one leaf or in `unmapped` (D-15). The root is the summary. It is a leaf only when the map is the overview alone: a change with one purpose, whose hunks it covers, or the starting map. No two nodes share an `id`.
6. A draft may not label evidence `executed` or set a claim's status; only RW's runner and claims check do that. So a draft's claims are `untested` and carry no evidence. Every snippet has a namespaced kind and a fallback, no two snippets share an `id`, and a snippet's anchor to a node or a claim names one the map has. A map shared beyond this machine carries no data from a snippet marked private. A snippet of one of RW's own kinds is what that kind is: its data, its trust label and what it is anchored to are checked by the kind's provider (see "RW's snippet kinds" below).
7. `provenance.authors` has at least one entry. A draft names RW as an author only when it edits a map RW wrote, which RW checks against the map it replaces: each `rw` entry must be one that map has. A draft that names no revision replaces the starting map. The last author of a map handed to RW is never RW, because whoever hands it over wrote or edited it.
8. Once a person or an agent has written a map for a change, a new revision names the canonical one in `provenance.replaces` (see "Revisions" below).

These rules are the same whoever wrote the map (D-35). Rules 1 to 7 need only the map and the repository, so any tool can check them, and the conformance suite in `spec/` covers them. Rule 8 depends on the maps RW already holds.

**What RW reports.** `rw map validate` and `rw map draft` list every problem they find, each with the number of the rule it breaks, a short name such as `hunk-not-placed`, the place in the map as a JSON Pointer (RFC 6901), what is wrong and, where RW can tell, what to do about it. A quote that does not match comes with the text the file has. An agent can fix a map from the report alone. When the map does not match the schema, RW reports that one problem and checks no further. When the map was written for other trees, it does not go on to list every hunk and citation, which would nearly all be wrong.

**Prose.** Prose is text, not markup RW must trust. A blank line separates paragraphs, text between backticks is code, and `[[cN]]` cites. Nothing in it is ever read as HTML (D-26).

**Diagrams.** A diagram is its source text in a named language. Until RW draws diagrams (M8), it shows the source.

**Citations.** An anchor names lines of one file on one side of the change. They need not be changed lines: a chapter can cite the unchanged code it relies on.

- **Text files only.** A binary file, a file over the size limit for diffing and a submodule have no lines to cite. Their hunks are covered by ID like any others.
- **Paths are text.** `file` is compared byte for byte with the paths in the tree, so a file whose name is not valid UTF-8 cannot be cited. RW still shows the file and its hunks, and its JSON marks the path as inexact (`pathLossy`).
- **The quote** is the text of the lines from the first to the last as the file has them, each with its line ending. The last line's ending may be left off, and `rw map cite` leaves it off. Nothing else is trimmed, so a range that ends in a blank line is quoted with a line feed at its end.
- **Bytes that are not UTF-8** are quoted as RW's JSON shows them, with replacement characters. The blob ID beside the quote is what pins the bytes.
- **`rw map cite <file>:<lines>`** prints an anchor with the blob ID and the quote filled in, so nobody types either.

**Authors.** `provenance.authors` lists everyone who wrote part of the map, oldest first: people, coding agents and RW itself. Editing a map adds the editor to the end of the list unless they are already last. RW shows the list as given. In a draft it is the author's own statement, as untrusted as the rest of the draft (D-26). An `rw` author with no model means RW computed its part from the diff; with a model, the entry names the model and the prompt (D-30).

**The starting map.** `rw map init` writes a valid map that holds one level 0 node and has every hunk in `unmapped`, with `rw` and no model as its only author. `rw review` shows it when nobody has written a map, and a person or an agent can start from it. From M2 the deterministic pre-pass adds a chapter for each group it finds.

**Revisions.** A change's map is a chain of revisions (D-18). Each is a complete map that passes every rule above, and `provenance.replaces` names the one it was made from: an earlier revision for the same change, or the map of an earlier head when a draft is refreshed after a push. Storing a valid map for a change that already has one adds a revision and makes it canonical.

Once a person or an agent has written a map for a change, a draft must name the revision it replaces. `rw map draft` refuses a draft that names none, with an error that gives the canonical revision's ID and says to start from it. It refuses a draft that names any revision but the canonical one as out of date. So two edits cannot silently overwrite each other, and a map regenerated from scratch cannot take the place of one that was corrected by hand. RW's own starting map is the exception: a draft may replace it without naming it, so a first draft needs nothing extra. Which revision is newest is read from the `replaces` chain, never from `createdAt`. RW keeps every revision it has stored or shown.

- **A first draft may name a revision too:** the map of an earlier head, when a draft is refreshed after a push. If RW does not hold that revision it stores the draft and warns that it cannot show what changed since.
- **The canonical map** of a change is the written revision that no other written revision replaces, where written means that a person or an agent is among its authors. `rw map draft` leaves exactly one. Should files copied in by hand leave several, the one with the longest history wins, then the smallest ID, so that every machine holding the same files shows the same map.
- **The same map handed over again** is the same revision. RW says it already holds it and stores nothing.
- **The starting map** carries the time it was made, so RW keeps the first one it shows for a change and shows that one again, for as long as it would compute the same map. A change's starting map then has one ID.
- **A revision is a file** named by its ID, holding the map as the bytes RW was handed. A file whose content no longer has the ID in its name, such as one edited in place, is not a revision, and RW passes over it.

**Revision IDs.** A revision's ID is a hash of the map's canonical JSON form (RFC 8785): sorted keys, no spacing, one way to write each number and string. The same revision then has the same ID on every machine and keeps it when a tool or a forge reformats the file, and any edit gives a new one. The hash leaves out the data of private snippets, which is stripped when a map is shared, so an author's copy and a reviewer's copy agree. IDs carry a versioned prefix, as hunk IDs do.

```text
id        = "m1_" + hex(first 16 bytes of SHA-256(canonical))
canonical = the map as a JSON document, in the canonical form of RFC 8785, in UTF-8,
            after removing the member `data` from every snippet whose
            `visibility` is "private"
```

- **The document as written.** The ID is computed from the JSON document, not from RW's reading of it. A member RW does not know, or one given as `null`, is part of the map and of its ID. RW stores a revision as the bytes it was handed.
- **Canonical form.** Object members are ordered by name, comparing UTF-16 code units. There is no spacing. Strings and numbers are written as ECMAScript's `JSON.stringify` writes them, so `1.0` and `1` are the same number. Every number is read as ECMAScript reads it: as the double nearest to what is written. RFC 8785's sample `333333333.33333329` is the double `333333333.3333333`; a reader that settles for a double one step off gives the map another ID. The conformance case `number-that-needs-care` holds that number, and the tests run it through the `rw` that is built as it is shipped.
- **Where snippets are.** A snippet is the value of a `snippet` member in the `body` of the root or of any node under it through `children`. Nothing else is left out of the hash.
- **Changing any of this** needs a new prefix, as a change to hunk identity needs a new hunk format.

A worked example, which the tests check against a second implementation in another language (`scripts/map-revision.mjs`): the map `spec/conformance/maps/full.json` has the ID `m1_5e5494f8efe6be0ec477cd5b4a42bfae`. It holds one private snippet, and the ID is the same with that snippet's `data` taken out.

**Map changes.** RW compares two maps of one subject, such as the revision a reviewer last had open and the canonical one, in three steps:

1. Chapters with the same `id` are the same chapter.
2. Of the rest, two leaf chapters are the same when they hold mostly the same code: at least half of the changed lines of the larger one. For two revisions of one change the code is identical, so hunks are compared by ID. Across heads, lines are matched as brains match them, by tiers 1 to 3.
3. Any chapter still unpaired was added or removed.

For each pair RW reports a new title, reworded prose as a word-level diff, citations added or dropped, a change of risk, and hunks that moved in or out. `rw map draft` warns when a revision rewords chapters whose hunks did not change. The threshold is a starting value to tune with D2 data.

Length guidance (titles under 80 characters, a chapter at level 2 or deeper under about 120 words) produces warnings, not errors. So does a leaf chapter that covers no hunks. So do two things about depth (D-19): a chapter that is its parent's only one, and a map with a chapter deeper than level 3.

### Brain matching

```typescript
type ReviewerBrain = {
  reviewer: string;
  subject: { repo: string; pr?: number; branch?: string };
  accepted: AcceptedLine[];      // what was read, as content, not pointers
  acceptedHunks: AcceptedHunk[]; // accepted hunks that have no lines
  map?: { revision: MapRevision; seenAt: string };  // the map the reviewer last had open
};

type AcceptedLine = {
  file: string;
  fileHash?: string;             // SHA-256 of the path's bytes, when the path is not valid UTF-8
  symbol?: string;               // enclosing function or class
  kind: "added" | "removed";
  text: string;
  textHash?: string;             // SHA-256 of the line's bytes, when the line is not valid UTF-8
  context: { before: string[]; after: string[] };  // three lines each side
  base: string; head: string;    // revisions it was read against
  scrutiny: number;              // 1 skim, 2 read, 3 careful
  acceptedAt: string;
  coveredBy?: string;            // the exemplar, when accepted through a pattern chapter
  hunk?: HunkId;                 // the hunk it was accepted in; breaks ties between identical lines
};

// A hunk with no lines: a binary file swapped, a submodule moved, a pure rename
// or copy, a mode change, a file too large to diff.
type AcceptedHunk = {
  oldFile: string; newFile: string;     // empty for a side the change does not have
  oldFileHash?: string; newFileHash?: string;
  oldBlob: string; newBlob: string;     // for a submodule, the commit it points at
  oldMode: string; newMode: string;
  modeChange?: boolean;                 // true for the hunk that is the file's change of mode
  base: string; head: string;
  scrutiny: number;
  acceptedAt: string;
};
```

**What a record holds.** Each is defined so that it stays true of the line when the code around it moves, and so that it can be computed from RW's hunks alone.

- **`file`** is the path on the line's own side: at head for an added line, at base for a removed one.
- **`text`** is the line without its line ending.
- **`context`** is the line's neighbours on its own side of the change: up to three lines before it and three after, taken from the unchanged lines and the lines that side alone holds. A hunk carries three lines of context around its changes, so these are always in the hunk. At the edge of a file there are fewer.
- **Line numbers** are no part of a record.
- **`hunk`** is the hunk the line was accepted in. It is no part of what the line is. The same edit made twice in one file gives lines that are identical, with identical lines around them, and an acceptance of one is given first to the line in that hunk, for as long as the hunk exists. Forgetting one such hunk then does not show as the other being forgotten. What is left is handed out in the diff's order.
- **The brain's subject** is a line of work, not a revision. A pull request is itself. A branch, or a range that ends at one, is that branch, and `HEAD` is the branch checked out. A snapshot belongs to the branch it was taken on, so work accepted before it was committed is still accepted after. The working tree has no brain.
- **The reviewer** is the `reviewer` setting, or the name git knows them by.

**Brain v0** (M1) matches exactly, which is tier 1 below: a line is carried only when its file, kind, text and context are all unchanged. It counts the accepted lines that match nothing in the revision at hand, and cannot yet tell an edited line from one taken back. The other tiers, diffs of diffs and withdrawn lines arrive in M2.

A brain stores `AcceptedLine` records (above): file, symbol, added or removed, text, three lines of context on each side, the revisions it was read against, scrutiny and time. For each changed line in a new revision, RW tries these tiers in order:

| Tier | Match | Result |
| --- | --- | --- |
| 1 Exact | Same file, kind, text and context | Carried |
| 2 Context changed | Same file or symbol, kind and text; context differs | Carried, marked; one key reveals what changed |
| 3 Moved | Same kind and text in another file or symbol, inside a block the pre-pass detected as moved | Carried, marked as moved |
| 4 Edited | Same file and symbol, text similarity of at least 0.6 (normalized edit distance) | Not carried; shown as a diff of diffs |
| 5 None | No match | Unread |

Two rules guard against false carries. Each accepted line can vouch for at most one new line, assigned greedily by tier and then by position. And trivial lines (blank, braces only, or under three non-whitespace characters) carry only through tier 1.

**Withdrawn lines.** Matching also runs the other way. An accepted line that no line of the new revision matches through tiers 1 to 4 is no longer part of the change: its author took it back. RW reports it as *accepted, since withdrawn*, and the since-your-last-review view lists such lines by file. Removing a check the reviewer already read is exactly what a re-review has to show. The four-way check sets aside lines that left only because the base now holds them.

**Hunks with no lines.** A replaced binary file, a submodule moved to another commit, a pure rename or copy, a mode change and a file too large to diff have nothing to accept line by line. The reviewer accepts the hunk itself, and the brain stores an `AcceptedHunk`: the paths, the blob or commit on each side, and the modes. It carries to a later revision only when all of those are equal.

**Text that is not UTF-8.** A brain is JSON, so a line or a path that is not valid UTF-8 is stored with replacement characters, and two different lines could then look equal. Beside any such text the brain stores a SHA-256 of the real bytes (`textHash`, `fileHash`), and wherever a hash is present matching compares the hash and not the text. Comments store the same hash beside such a path.

**Four-way check.** When the base moves, RW compares the reviewed change (old base to old tip) with the new one (new base to new tip) and sets aside differences that come only from the base moving. A rebase onto a busy main asks nothing new of the reviewer unless the author's change itself differs.

**Scrutiny.** Each acceptance records skim, read or careful. A line accepted with less scrutiny than its chapter's risk calls for is shown as skimmed. Progress is what was accepted over what changed, counting each line and each hunk with no lines as one, with generated and formatting-only lines excluded if the reviewer chooses. All thresholds here are starting values to tune with D2 data.

**Operations.** Accept or forget a line, a hunk, a chapter or the whole subject; each stores or removes every line inside it. In a pattern chapter the reviewer may accept one exemplar for all identical instances. Each instance is still stored as its own accepted line, marked as covered by the exemplar, so the one-to-one rule above holds. Only forget removes an acceptance. When a chapter's required scrutiny rises, whoever raised it, lines accepted below the new level stay accepted, are shown as skimmed, and are listed in the since-your-last-review view.

**When the map changes.** A new map, whether a revision for the same change or the map of a new one, never changes an accepted line (D-36). The brain records the map revision the reviewer last had open, and the since-your-last-review view compares it with the canonical one (see Map format v0, Map changes). Accepted lines in a chapter whose title, prose or citations changed are marked "explanation changed", and one key shows the old and new text. A hunk that moves to another chapter keeps its accepted and unread lines, so an unread hunk moved into a finished chapter reopens it. A chapter whose risk rose falls under the scrutiny rule above. The changes stay listed until the reviewer dismisses them, which moves the brain's record to the canonical revision.

### Comments and translation

```typescript
type Comment = {
  id: string; author: string; body: string;      // markdown
  anchors: Array<Anchor | { node: string; map?: MapRevision } | { snippet: string }>;  // first is primary
  replyTo?: string;
  state: "draft" | "pending" | "posted" | "resolved" | "orphaned";
  resolvedBy?: MapRevision;                      // the map revision that answered it, if one did
  forge?: { kind: "github" | "gitlab"; id: string; url: string };
  createdAt: string;
};
```

| RW | GitHub | GitLab |
| --- | --- | --- |
| Primary anchor on lines in the diff | Review comment with `line`, `start_line` and `side` | Discussion with a text position, multi-line via `line_range` |
| Primary anchor outside the diff | Review summary, with a permalink | Overall MR note, with a permalink |
| Other anchors | Permalinks to the blob SHA and lines, in the body | Same |
| Anchor to a chapter or claim | Review summary | Overall MR note |
| Anchor to a snippet | Review summary, with the snippet's fallback and link | Same, in the overall MR note |
| Batched review | Pending review, submitted with the reviewer's chosen verdict | Draft notes, published together |
| Resolve | `resolveReviewThread` (GraphQL) | Resolve the discussion |
| Metadata | Hidden `<!-- rw:v1 {…} -->` in the body | Same |

**Local comments (M1).** Until sinks arrive, a comment lives in the repository and reaches the author's agent as exported markdown.

- **One anchor.** A comment is about lines of code, a chapter of the map, or a snippet. Lines of code are anchored as a map cites them: the file, the side, the blob and the quoted lines, so the anchor says exactly what was commented on. A reply has no anchor of its own. Comments with several anchors arrive in M2.
- **It starts out about something that is there.** RW refuses a comment whose anchor does not hold in the revision at hand. A comment on a chapter records the map revision it was written against (D-36).
- **It is never dropped.** When its lines are no longer that file's lines, or its chapter is no longer in the map, the comment is still listed and exported, and is said to be about an earlier revision. Moving it to where the code went is re-anchoring, which arrives in M2.
- **States.** A new comment is `pending`: written, and not yet delivered to a sink. Resolving one makes it `resolved`, and it can be opened again. The other states arrive with sinks and re-anchoring.
- **Where it is kept.** One file to a comment, under the line of work its subject belongs to, the same one brains are kept for. Its ID is `c_` and 16 hex digits. `createdAt` is to the millisecond, so that comments list in the order they were written.
- **A file whose name is not valid UTF-8** cannot be commented on by its lines yet, since an anchor names its file as text. Its chapter can be.
- **`rw comments export --format md`** prints the open comments, oldest first, each under a heading that says what it is about, with the quoted lines in a code block, the comment, its replies and its ID. Resolved comments are left out unless `--all` is given.


### Snippets and plugins

**RW's snippet kinds.** RW has five kinds of its own, each at version 1. The schema of each kind's `data` is published in `spec/snippets/`, generated from the Rust types (D-08).

| Kind | What it is | `data` | Trust in a draft | Needs |
| --- | --- | --- | --- | --- |
| `rw/diff` | One hunk of the change, shown in place. The lines are RW's own | `{ hunk }` | `derived` | A hunk of the subject |
| `rw/context` | Code worth seeing beside the change, which the change may not touch | `{ note? }`, or none | `derived` | An anchor to lines of code, which is the code shown |
| `rw/test` | A test that bears on the chapter. Until RW runs tests (M5) it says only that the test exists | `{ name, command? }` | `derived` or `illustrative` | An anchor to the test's lines |
| `rw/example` | An example of use or behaviour that the map's author wrote and did not run | `{ text, title?, language? }` | `illustrative` | Nothing |
| `rw/finding` | Something another tool said about the code. RW reports it and does not vouch for it (D-01) | `{ tool, message, rule?, severity? }` | `reported` | Nothing |

- **The provider interface.** A provider is what knows a kind: its name and version, the schema of its data, the trust labels it may carry, and a check of one snippet. RW's five kinds go through the same interface a plugin's will (M6). In M1 snippets are written into maps by their authors, so a provider's job is to check them. Finding snippets for a review, and fetching and caching their data, arrive with plugins.
- **The `rw` namespace is RW's.** A snippet whose kind starts with `rw/` must be one of the five, at a version RW knows, with `rw` as its provider.
- **A kind's data holds only the members its version names.** A member the version does not have is refused, so adding one means a new version of the kind. The map around it still keeps members it does not know (D-14); a snippet's `data` is kept as written either way.
- **Any other kind is not RW's to check.** Its data is its own provider's business. It is valid in a map as long as it has a fallback, and it is shown as that fallback.

**Snippet profile.** A plugin's provider exposes an MCP tool named `rw_snippets`. RW calls it with a review context and gets back snippets in the envelope above, checked against the schemas the plugin publishes. The context holds only the fields the manifest declares, chosen from: subject and forge, branch name, PR title and body, linked references, changed paths, changed symbols, and hunk text. A provider may also expose `rw_claims` to return claims, such as a ticket's acceptance criteria.

**Triggers.** A manifest says when its provider runs, so RW doesn't call every plugin on every review: patterns in the branch name or PR text (such as ticket IDs), globs over changed paths (such as `web/**`), or always.

**Manifest.** An example for a plugin that maps Linear's hosted MCP server onto the profile:

```toml
[plugin]
name = "linear"
version = "0.1.0"
kinds = ["linear/issue"]

[provider]
mcp = { url = "https://mcp.linear.app/mcp" }  # or command = ["node", "dist/server.js"]
map = "maps/linear.toml"                      # maps the server's own tools onto rw_snippets

[permissions]
context = ["branch", "pr.title", "pr.body", "links"]
hosts = ["mcp.linear.app"]
secrets = ["linear"]                          # kept in the OS keychain

[triggers]
text = ['[A-Z]+-[0-9]+']
```

**Standard views:** card, key-value list, markdown, table, image, before-and-after image, checklist and link. A snippet names its view and supplies data for it; a plugin needs an MCP Apps view only for anything else. These are for snippets whose kinds RW does not know, so they arrive with plugins (M6). M1's "renderer registry with standard views" is read as the registry and RW's own view for each of its five kinds: in M1 a snippet of any other kind shows its fallback, so nothing could yet be drawn through the eight, and a snippet's `view` is not read. The registry is keyed so that they can join it.

**Caching and privacy.** Fetched snippets are cached by content hash in `.git/rw/cache/snippets/` and shown as of their fetch time until refreshed. In shared maps, a private snippet keeps only its provider, kind and reference. Pushing a map ref or posting a map comment strips the data, and each viewer's RW fetches it again with their own credentials.

**Installing.** `rw plugin install` accepts `npm:pkg@version`, `git:host/repo@ref` or a local path. It shows the manifest's permissions and asks before enabling. Installed plugins and their checksums are recorded in a lockfile in the user's config directory.

### The map view

The page shows a subject through its map (D-19). Where the reader is has two parts: a place in the map, which is the overview, a chapter at any depth or Unmapped, and whether its source is shown. What a page shows follows from what its place holds, and not from how deep the place is.

| Place | Shows |
| --- | --- |
| The overview | The map's title, authors and revision, the overview's prose, the claims, the coverage counts, and a card for each chapter under it and for Unmapped. An overview that covers hunks itself lists them where the cards would be, with the card for Unmapped beneath them |
| A chapter that holds chapters | The chapter's prose, citations and snippets, then a card for each chapter directly under it |
| A chapter that holds hunks | The chapter's prose, citations and snippets, and the hunks it covers |
| The source of a place | The hunks themselves, drawn from RW's hunks by the same renderer as the file view (D-12). For a place that holds chapters, the hunks of each leaf under it, beneath that leaf's heading, in map order |

- **Moving.** Deeper goes to the first chapter under a place, and from a place with hunks of its own to its source. Up goes back out. Next and previous step across places at the same depth; where source is shown they step through every place that holds hunks, so that stepping reads the whole change in map order. The keys are `d`, `u`, `n` and `p`. `s` shows the source of the place the reader is at, and pressed again goes back to its words. A digit goes to that level on the reader's own way down: `0` to the overview, `1` to the chapter at level 1 that holds the place, and so on, and past the place to the first chapter under it at each step. Each level the map has is a button as well, pressed for the level the reader's place is at, and the source has one beside them, pressed while the source is shown. Up, Deeper, Previous and Next are buttons in a row of four whose columns are the same on every page: a title too long for its column is cut short on the screen, and whole in the button's name. The address bar holds the position, so Back steps out again and a reload stays put. A move starts the new page at its top, with the keyboard at its heading.
- **Breadcrumbs** (D-19). Above every page but the overview, the way down to it: the overview, then each chapter on the way, and Source when the source is what is shown. Each but the last leads back to that place. They are the places Up passes through, the other way round.
- **The outline** is beside every page of the map: the overview, then every chapter by number and title, each indented a step further than the chapter that holds it, then Unmapped. A title has the whole width of its row and wraps at words. The place's risk and what is accepted of it are on a line beneath, so that they take no width from the title.
- **What stays in view.** Where the window is wide enough for the outline to stand beside the page, the header stays at the top of the window, with the progress in it, and the outline stays beside the page and scrolls on its own. The place the reader is at is kept in view in the outline. Wherever source is shown, a file's name stays beneath the header for as long as its lines are on the screen. In a narrower window the header scrolls away with the page, and the outline is a short box above it.
- **Cards.** The overview has a card for each chapter and for Unmapped, and a chapter has one for each chapter directly under it. As many go side by side as fit at 26rem each, so that a summary has about fifty letters to a line or more. Where the page is narrower than that, a card has the page's width. A card leads to its place wherever on it the pointer is, and from its title by keyboard.
- **A very wide window.** A page of the map is its words, then its parts: the cards of what is under it, or its hunks. Where the page is 110rem wide or more, which a window of about 2,000px gives it, the two stand side by side: the words in a column the width of a line of prose, the parts in the rest. So such a window shows a chapter's words and what it holds at once. The outline is wider there too, 22rem for 17, so that a long title is one or two lines.
- **Files.** `f`, or the Files button, shows every file in the diff's own order, as M0 did, with each hunk labelled on its own row by the place a written map gives it.
- **Which view opens.** A map somebody wrote opens as a map. The starting map has every hunk in Unmapped and offers nothing the files do not, so it opens as files, with the map one click away. A subject with no map, such as the working tree, shows files only. That is decided when the page opens. A map that is written while the page is showing files does not move the reader: the page says a map has arrived and offers it.
- **Unmapped** is a place like a chapter. It is listed last, with its count, whenever a map leaves any hunk unmapped.
- **A map's words are text.** Titles, prose, quotes and snippet text are drawn as text and never as HTML, with the characters a browser would obey or hide shown as they are in a diff (see Showing unusual characters). A `[[cN]]` marker is a button that opens the lines it cites, which are listed under the prose, and brings them into view; a marker with no citation stays as written. A snippet's link is a link only when it is an `http` or `https` address.
- **Snippets** are drawn by a registry of views, one for each kind and version RW knows. `rw/diff` draws the hunk it names from RW's own hunks; `rw/context` and `rw/test` show the lines their anchors quote; `rw/example` shows the example; `rw/finding` shows what the tool said. Each says its kind, who provided it, and how far to trust it (D-32). A kind RW has no view for shows its fallback and says so, and so does a snippet a view cannot draw.
- **A written map that no longer passes** RW's checks is still shown, with a warning that names the first problems.
- **Accepting** is done where the source is shown: at the source of any place, and in the file view. Each hunk says where it stands and has a button to accept it or forget it, and each place has buttons for all its hunks. A hunk's row is beneath its last line, inside the diff, so that it is accepted where it was read. A hunk with no lines has its row beside the words that say what it is, and so has each hunk of a file whose diff is not drawn. `a` accepts everything the source page shows. A hunk is accepted at the scrutiny its place calls for, and at least as read: low risk calls for a skim, medium for a read, high for care, and a chapter with no risk of its own takes that of the nearest chapter above it that has one. Skim, read and care can also be chosen outright.
- **Progress** is shown in the header as lines accepted of lines changed, counting each hunk with no lines as one, and under each place in the outline. It counts only source (D-20).
- **A hunk accepted with less scrutiny than its place calls for** stays accepted and says so. One that is partly accepted, because some of its lines were carried from an earlier revision, says how many.
- **Comments** are read where they belong: a comment on lines of code beneath the last of those lines that the diff shows, wherever that file's source is shown, and a comment on a chapter on that chapter's page. A comment none of whose lines are drawn is listed above its file's diff. Each hunk's row has a button to comment on its changed lines, and the box to write in opens there, with the lines above it. Each chapter has a button to comment on the chapter. A box is saved with Ctrl or ⌘ and Enter as well as with its button, and left with Escape. Either way the keyboard goes back to the button that opened it, and a box that is left keeps what was typed. A thread can be answered and resolved in place. The overview counts the open comments and lists the ones written about an earlier revision. A comment's words are drawn as text.
- **Controls.** A control looks the same wherever it is, in each of its states: at rest, under the pointer, with the keyboard on it, pressed or current, busy, and unavailable. The keyboard's place is always ringed. Each group of controls has at most one usual action, filled in: the accept that a place calls for, until it is done, and Save. What takes something back or leaves, such as Forget and Cancel, is quiet. Colour is never the only sign: a risk, a state and a warning are also said in words.
- **Colour.** The page follows the system's light or dark scheme, and states its own background in each. The diff renderer draws code in colours the page gives it, one for each kind of token, in place of a theme of the renderer's own. Each has a contrast of 4.5 to 1 or more against every background it is drawn on: the page, a plain line, an added or a removed line, and the changed words within one (D-28).
- **The page follows changes.** It keeps a socket open for the server's events (see Local protocol). When a map, an acceptance or a comment changes, whoever changed it, the page asks again for what that makes out of date: everything after `map.updated`, since a new map often comes with new commits, and only its own kind after the other two. If the socket is lost the page says it is not connected and keeps showing what it had, and tries again after a wait that grows from one second to thirty.

### Showing unusual characters

A terminal obeys control characters and a browser redraws them, so a line or a file name holding one would not read as its bytes do. The CLI's text output and the page therefore never pass these through. Each is shown in a visible form, and the page says how many it replaced in a file:

| Characters | Shown as |
| --- | --- |
| U+0000 to U+001F except tab, and U+007F | The matching control picture, U+2400 to U+2421: `␛` for escape, `␍` for a carriage return |
| U+0080 to U+009F | `<U+009B>`, with the character's own number |
| Characters that reorder text: U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069 | The same form |
| Characters with no width, and line separators: U+200B, U+2060, U+FEFF, U+2028, U+2029 | The same form |

A line's own terminator, LF or CRLF, is not shown this way; the page says when a file has CRLF endings. U+200C and U+200D are left alone, because several scripts and most emoji sequences need them. In the CLI's text a byte that is not UTF-8 is written as `<FF>`, and a file name holding any of these is quoted as git quotes one, with the bytes as octal escapes. JSON carries text as it is: `lossy` marks a line, and `pathLossy` a file, whose bytes are not valid UTF-8 and so are not exact.

The page also states what a diff of lines cannot show: a change of mode, a file that is executable, a symbolic link or a submodule and its commits, and the length of any line over 1,000 characters. Lines are never cut. On the page a line too long for the window wraps onto further rows, so that a paragraph is read where it stands and nothing is off to the right unseen. The one exception is a file with a line over 5,000 characters, which is drawn without highlighting: wrapped, a minified file's single line would be thousands of rows, so such a file scrolls sideways, and the page says to scroll right. A subject's `notes` say what RW had to leave out, such as a directory in the working tree that git cannot record, and every surface shows them.

### Local protocol

JSON-RPC 2.0 over HTTP, with server events over a WebSocket. The WebSocket arrives with the first events, in M1.

- **`POST /rpc`** takes one JSON-RPC request with `Content-Type: application/json`; batches are refused. A failure of the protocol or of the operation is a JSON-RPC error in a 200 response: the standard codes, plus `-32000` when RW could not carry the request out, with the reason as its message. HTTP status codes are for the transport: 401 without a session, 403 for a refused Host or Origin, 415 for another content type.
- **`GET /auth?token=…`** swaps the one-time token for the session cookie (D-27). The cookie is named `rw_session_<port>`, so two servers on one machine keep separate sessions.
- **`GET /events`** upgrades to a WebSocket. It is behind the same checks as every route: a handshake from another origin, or without a session, is refused (D-27). A WebSocket is not held to the same-origin policy, so the Origin check is what keeps another site's page from listening. The server sends events on the socket and acts on nothing the page sends. A socket that is open does not keep the server from stopping.
- **Anything else** is a file of the embedded web app. A binary built without the app serves a page that says how to build it.
- **Every request** must name a loopback host (`127.0.0.1`, `localhost` or `[::1]`, on any port, so SSH port forwarding works), must not carry another origin, and except for `/auth` must carry the session cookie.
- A request that names a `Sec-Fetch-Site` other than `same-origin` or `none` is refused, except at `/auth`. Params are named, and a param a method does not know is an error.
- The methods' params and results are defined in `crates/rw-protocol`. `subject.resolve` and `subject.hunks` take an optional `spec` and `base`; without a `spec` they answer for the subject `rw serve` was started with, resolved afresh on each call.
- The map methods answer from the same code as `rw map`, so the page and the command line cannot disagree about which map is the map of a change. `map.get` and `map.revisions` take the same params as the subject methods. `map.get` says where the map came from: `written` by a person or an agent, RW's `starting` map, or `none` with the reason, as for the working tree, which is not an error. For a written map it also carries what checking the map against the subject finds now. `map.validate` and `map.putDraft` take a `map` as well, as the JSON document it was written as, and return the same report `rw map validate` prints; `map.putDraft` stores a valid map and is logged as `rw map draft` is. A request body is limited to 2 MiB, so a larger map is handed over with `rw map draft`.
- `brain.status` takes the same params as the subject methods and answers with how much of the subject the reviewer has accepted, hunk by hunk. `brain.accept` and `brain.forget` take `hunks`, a list of hunk IDs, and `brain.accept` an optional `scrutiny` from 1 to 3. Each answers with the status afterwards. A hunk that is not the subject's is an error, and a subject with no brain, such as the working tree, is one too.
- `comments.list` takes the same params as the subject methods and answers with the comments on the subject, each with whether what it is about is still there. `comments.create` takes a `body` and an `anchor`; `comments.update` and `comments.reply` take a comment's `id` and a `body`; `comments.resolve` takes an `id`, and `resolved: false` to open it again. Each answers with the comment.
- `snippets.list` takes the same params as the subject methods, and perhaps `node`, the ID of one node of the map. It answers with the snippets of the map RW shows, or of that node and the nodes under it, in map order, each with the node that holds it and whether RW knows its kind. A subject with no map has none. A node the map does not have is an error.
- The page asks for the diff and for the map separately. It lays a map over a diff only when both name the same two trees, so a branch that moved between the two answers shows as files until the next reload.

| Method | Purpose | Milestone |
| --- | --- | --- |
| `subject.resolve`, `subject.hunks` | Turn a subject spec into revisions and hunks | M0 |
| `map.get`, `map.validate`, `map.putDraft` | Read, check and store maps, with their source | M1 |
| `map.revisions`, `map.changes` | A change's map revisions; what changed between two maps | M1, M2 |
| `brain.status`, `brain.accept`, `brain.forget`, `brain.since` | Progress and the since-last-review view | M1, M2 |
| `comments.list`, `.create`, `.update`, `.reply`, `.resolve` | Local comments | M1 |
| `forge.sync`, `sinks.post`, `review.submit` | Import others' comments; post; submit a review | M3 |
| `map.synthesize`, `claims.list` | Synthesis jobs and claims | M4 |
| `tests.plan`, `tests.run`, `tests.results` | Evidence | M5 |
| `jobs.status` | Progress and cost of long jobs | M4 |
| `snippets.list, snippets.refresh` | Snippets for a subject or chapter; fetch them again | M1, M6 |
| `plugins.list, plugins.permissions` | Installed plugins and what each may see | M6 |

Events: `map.updated`, `brain.updated` and `comments.updated` (M1), and `job.progress` (M4).

- **An event is a JSON-RPC notification** with no `id` and, so far, no params: `{"jsonrpc":"2.0","method":"map.updated"}`. It says what kind of state changed and carries none of it. The page asks again through `/rpc`, so everything it shows comes by one checked path. A reader ignores members it does not know, so params can be added later.
- **What each means.** `map.updated`: a map was stored. `brain.updated`: lines were accepted, or an acceptance was taken back. `comments.updated`: a comment was written, answered, edited, resolved or reopened. An event is about the repository, not one subject.
- **How a change is noticed.** Most changes are made by another process: an agent running `rw map draft`, or a person in a terminal. So the server does not rely on its own requests. Each connection looks at the stored files under `.git/rw/maps`, `brains` and `comments` twice a second, and compares their names, sizes and modification times with what it last saw. A file that is still being written is not counted.
- **What a socket is not told.** It hears of changes made after it opened. So a page asks again when its socket opens, and asks for everything when it opens again after being lost.
- **The Content Security Policy is unchanged.** `connect-src 'self'` covers a WebSocket to the page's own host and port in the browsers RW is tested in. A browser that reads it otherwise refuses the socket; the page then says it is not connected, and works as it did before events.

### CLI

Subjects, as every command that takes one reads them:

- **No argument** means the working tree against HEAD. Untracked files count unless they are ignored. In a repository with no commits, the base is the empty tree.
- **`main..feature`** is a range: `feature` against its merge base with `main`, so it shows only what the commits in the range changed. `main...feature` means the same. An omitted end is HEAD.
- **A branch name**, or any other revision, means that revision against its merge base with the default branch. The default branch is `default_branch` from the user's own settings if set, otherwise the remote's HEAD, otherwise `main` or `master`. It can exist as a local branch and as a remote-tracking branch, and either can lag behind the other. RW uses whichever gives the merge base nearer to the branch under review. A branch cut from `origin/main` is then not shown as holding everything merged since the local `main` was last pulled, nor the other way round. One merge base is nearer when it builds on the other. When neither builds on the other, the two have diverged and the branch holds both: RW uses the local branch and says so in a note. RW fetches nothing for a branch.
- **A number or URL** means a PR or MR. Until M3 only the number works, also spelled `--pr N`: RW fetches `refs/pull/N/head` from the remote into `refs/rw/pr/N/head` and writes nothing to the forge. Its target is the remote's default branch, fetched in the same step into `refs/rw/pr/N/target`: the remote's HEAD, or the branch `default_branch` names. The comparison then never rests on a remote-tracking branch that is older than the pull request, which would show other people's merged work as part of it. With `--base`, only the head is fetched.
- **A number that is also a name.** A bare number means a pull request. When a branch or a tag has exactly that name, RW stops and names both spellings: `--pr N` for the pull request, `--rev <name>` for the branch or tag. It never picks one silently.
- **`--rev <name>`** names a branch or any other revision outright, and reviews it as a branch name is reviewed. It is the way to name one made only of digits, including a short commit ID.
- **`--base <rev>`** compares a branch or PR against another branch instead of the default one. The base is the merge base with it.
- **A snapshot** (from M1), named as `rw snapshot` printed it, such as `snapshot:3`: the working tree as it was then, against the HEAD it was taken from. A branch name cannot hold a colon, so the name is never a branch. `--base` does not apply to it.

**Snapshots.** `rw snapshot` records the working tree as a commit under `refs/rw/snapshots/<n>` and prints its name. The index, HEAD, the user's branches and the working tree are untouched.

- **What it holds** is what the working-tree subject shows: tracked files as they are on disk, plus untracked files that are not ignored. Its parent is the HEAD it was taken from, and that is its base; in a repository with no commits it has no parent, and the base is the empty tree.
- **The commit is RW's own.** It carries RW's name and no signature, so taking one never depends on the user's git identity or key.
- **Numbers** count up from 1 and are never reused. Taking a snapshot twice with nothing changed gives the same one: when the newest snapshot already holds this working tree on this HEAD, RW names it and makes nothing new.
- **It does not follow later edits.** When the working tree differs from the snapshot, the subject carries a note saying so, which every surface shows. The snapshot stays what it was.
- **What could not be recorded**, such as a directory holding a repository with no commits, is written into the snapshot's commit message and shown as a note whenever the snapshot is.
- **A map written for a snapshot** is filed under its two trees (D-18). When the same work is committed on the same HEAD, the commit has the same trees, and the map is already its map.

Maps need a head that stays put. Every `rw map` command therefore takes a branch, a range, a pull request or a snapshot, and given the working tree it stops and says so.

- **`rw map validate` and `rw map draft`** read the map named by `--from <file>`, or standard input for `-`. Both print the same report and exit with 1 when the map breaks a rule. `validate` stores nothing and can be run as often as wanted; without `--from` it checks the map RW holds. `draft` stores a valid map as a new revision, which makes it canonical, and is what the dogfood log counts.
- **`rw map cite`** takes the lines to cite as its arguments, as `<file>:<line>` or `<file>:<first>-<last>`, so it takes its subject as `--subject <subject>`, and `--side base` reads the file as it was before the change. It prints one anchor to a line, as JSON.
- **`rw map show`** prints the canonical map as an outline: chapters, prose, citations and the hunks each leaf covers. With `--json` it prints the map itself, byte for byte as it was stored, which is the file to edit and hand back. When nobody has written a map it shows the starting map, and keeps it. `--revision <id>` shows an earlier revision.
- **`rw map log`** lists the revisions RW holds for the change: the canonical map's history, newest first, then any other, such as the starting map.
- **`rw map export`** prints a map as it may leave this machine: the `data` of every snippet marked private is taken out, which leaves its revision ID unchanged.
- **`rw brain status`** prints how much of the subject you have accepted, hunk by hunk. **`rw brain accept`** and **`rw brain forget`** take hunks by `--hunk <id>`, by `--chapter <id>` for every hunk of a chapter of the subject's map, at any depth, by `--unmapped`, or `--all`. `accept` takes `--scrutiny skim`, `read` or `careful`, and reads when it is left out. Reading again more closely raises the scrutiny, and nothing lowers it. Only `forget` removes an acceptance.
- **`rw comments add`** writes a comment about `--at <file>:<lines>`, with `--side base` for lines as they were before the change, or about `--chapter <id>`. The text is `--body`, or standard input for `--body -`. It prints the new comment's ID. **`rw comments reply`**, **`edit`** and **`resolve`** take a comment's ID; `resolve --reopen` opens it again. **`rw comments list`** and **`rw comments export`** leave out resolved comments unless `--all` is given.
- **`rw note "<text>"`** adds a note to the local log (see Dogfooding → Measuring it).

`rw review [subject]` is the command for reviewing. It resolves the subject, says which map it has (the revision and its authors, or that RW will show its starting map, or that the working tree has none), starts the server and opens the browser. `--no-open` prints the link without opening one. `rw serve` only serves.

| Command | Does | Milestone |
| --- | --- | --- |
| `rw diff`, `rw hunks` | Print the subject's diff or hunks, with `--json` | M0 |
| `rw serve`, `rw doctor` | Start the server and print its link; check setup and write a diagnostic bundle | M0 |
| `rw review [subject]` | Find or build the map and open the browser | M1 |
| `rw map init \| validate \| draft \| cite \| show \| export` | Work with maps from the shell or an agent | M1 |
| `rw snapshot` | Record the working tree so it can be reviewed before it is committed | M1 |
| `rw map log \| diff` | List a change's map revisions; show what changed between two maps | M1, M2 |
| `rw brain status \| accept \| forget` | Inspect and edit a brain | M1, M2 |
| `rw comments list \| add \| reply \| edit \| resolve \| export`, `rw note` | Comments and friction notes | M1 |
| `rw mcp` | Serve MCP over stdio | M2 |
| `rw map push`, `rw post` | Share a draft ref; send comments to a sink | M3 |
| `rw synth [subject]` | Synthesize a map, with `--budget` | M4 |
| `rw test plan \| run` | Select and run tests on base and head | M5 |
| `rw plugin install \| list \| remove \| update` | Manage plugins and approve their permissions | M6 |

### Configuration

Settings are TOML, merged in the order D-10 gives: flags, then environment, then `.rw/config.toml`, then the user's `config.toml`, then defaults. When the subject is someone else's change (in M0, a pull request), `.rw/config.toml` is read from the subject's base revision, never from its head or the working tree. Keys RW does not know are ignored and reported by `rw doctor`, so a file written for a newer RW still loads. A file that does not parse is an error.

**What the repository's file may set.** None of the keys below (D-10). Each decides what is compared, where pull requests come from or how the local server starts, and a branch that is checked out brings its own copy of that file. So what is compared is settled from the user's own settings before the repository's file is read. A key it sets anyway is ignored: the subject carries a note saying so, which every surface shows, and `rw doctor` lists it.

| Key | Environment | Flag | Repository's file | Default | Meaning |
| --- | --- | --- | --- | --- | --- |
| `default_branch` | `RW_DEFAULT_BRANCH` | | No | worked out | The branch a branch or PR subject is compared against |
| `remote` | `RW_REMOTE` | `--remote` | No | `origin` | The remote pull requests are fetched from |
| `serve.port` | `RW_SERVE_PORT` | `--port` | No | `0` | The port `rw serve` listens on; 0 means any free port |
| `serve.open` | `RW_SERVE_OPEN` | `--open`, `--no-open` | No | `false` | Whether `rw serve` opens the browser |
| `log` | `RW_LOG` | | No | `false` | Whether RW keeps its local log in `.git/rw/log.jsonl` (D-05). The log is opt-in, so the person reviewing turns it on, never a repository on their behalf |
| `reviewer` | `RW_REVIEWER` | | No | git's `user.name`, or `reviewer` | Who is reviewing: the name their brains are kept under. A repository that named the reviewer would file everyone's brains under one name |

Later milestones add keys here: the reviewer's identity (M1) and model settings (M4). With no model settings, RW calls no model (D-35).

### Storage

```text
.git/rw/                         # found with git rev-parse --git-common-dir
  tmp/                           # scratch files, such as the temporary index for a working-tree snapshot,
                                 # and locks/, the locks held while a brain, a comment or a map is changed
  maps/<base-tree>-<head-tree>/<revision>.json  # every revision of a change's map that RW has stored or shown
  brains/<reviewer>/<subject>.json                # <subject> is pr-<number> or branch-<name>; any byte that is
                                                  # not a letter, a digit, ".", "_" or "-" is written as %xx
  comments/<subject>/<id>.json                    # <subject> as for brains: a comment belongs to a line of work
  overlay/<head-sha>/            # tests RW wrote (M5)
  runs/<run-id>/                 # results and coverage (M5)
  cache/graph/<blob-sha>         # tree-sitter facts (M4)
  cache/snippets/<hash>          # fetched snippet data, with fetch time
  log.jsonl                      # opt-in dogfood log
refs/rw/maps/<head-sha>          # commit whose tree holds map.json, for sharing; its parent is the revision before.
                                 # Named by head commit so it can be found; RW checks the map's trees after fetching
refs/rw/snapshots/<n>            # a working tree recorded for review (M1); its parent is the HEAD it was taken from
refs/rw/pr/<number>/head         # a pull request's head, fetched read-only
refs/rw/pr/<number>/target       # the branch it is compared against, fetched with it
.rw/                             # committed, all optional
  config.toml                    # may recommend plugins; never installs them
  goals.md
  env/                           # the project's own recipe (M5)
<user config dir>/rw/             # $XDG_CONFIG_HOME/rw/, or ~/.config/rw/, on Linux and macOS alike
  config.toml
  plugins/                       # installed plugins (M6)
  plugins.lock                   # versions and checksums (M6)
```

**Writing what is kept.** A map revision, a brain and a comment are each one whole file under `.git/rw/`, and every store writes through the same two rules (`rw_core::kept`).

- **A file is written whole.** It is written beside its place, under a name no other writer has, and moved there. A reader finds the file as it was or as it is now, never half of it. Two writers never share a scratch file, whether they are two processes or two requests to one server.
- **A file that is read, changed and written back is held meanwhile.** A brain is held from the read to the write of each accept and forget; a line of work's comments while one is written, answered, edited or resolved; a change's revisions while a draft is checked against them and stored. Whoever comes second waits, and makes its change to what the first stored.
- **How it is held.** By a lock on an empty file in `.git/rw/tmp/locks/`, named for what is held, which stays there afterwards. The locks are apart from what they hold, so a change that is refused leaves its store as it was, with not even a directory made. The operating system drops a lock when its holder ends, however it ends, so a crash leaves nothing held. Readers take no lock.
- **Why.** The page sends one change for each part of a place when `a` is pressed, an agent and a person may run `rw` at the same moment, and two pages may be open. Without the hold, the later change writes back what it read before the earlier one wrote, and an acceptance is lost with nothing said.

## Testing RW itself

RW asks reviewers to trust what it says about their code, so its own tests have to be stronger than a typical tool's. The riskiest parts (hunk identity, brain matching, comment placement, and whether the page shows what RW computed) are the most heavily tested.

### Harnesses, with cases as data

RW is written quickly, mostly by coding agents, and a test written by the author of the code shares the author's blind spots. So correctness rests on a few harnesses that are reviewed carefully once. Each fix or feature then adds cases to them as data: a scenario repository, a row in a table, a map with its expected verdict. Reviewing a new test means reading an input and its recorded output, not test code. Every fix lands with the case that fails without it.

| Harness | What it checks | A case is | From |
| --- | --- | --- | --- |
| Invariants | Statements that hold for any input, listed below. proptest in Rust, fast-check in the web app | A generator, shared across crates | M0 |
| Second opinions | RW against something that does not share its code: `git apply` accepts RW's hunks as a patch and yields the head; a separate script recomputes every hunk ID from this document, and another every map revision ID; a JSON Schema validator holds the published map schema to RW's own reading of the format; from M3, GitHub's own diff of a pull request | The corpus, the conformance maps and generated inputs | M0 |
| One corpus, every surface | Each scenario repository in `fixtures/` goes through the CLI's text, its JSON, the RPC and the real page in a browser. They must agree line for line, and a fact one surface states about a file, each must state | A scenario repository; one of them is hostile on purpose | M0 |
| Real pull requests | RW over pull requests pinned from other projects and kept in a mirror repository. Each goes through the second opinions, and a quick subset through the page in a browser. What is pinned per pull request is a digest of its hunk IDs, not its output | A line in `fixtures/real/manifest.json` | M0 |
| Repository states | A table of awkward repository states against each kind of subject. RW must agree with git or fail with a clear message, and must leave the repository byte for byte as it found it | A row in the table | M0 |
| Mutation testing | cargo-mutants alters the Rust code a PR changed and reports every alteration no test noticed. It reports and does not block a merge | None | M1 |
| Fuzzing | A fuzzer feeds the parsers of input that strangers control, starting with maps, and holds RW to what it promises of any input | A seed: for maps, a conformance case | M1 |
| Map conformance | A public set of maps in `spec/conformance/`, each with its expected verdict and the rule it breaks, checked against a repository that a script there builds. It tests RW's validator and gives other tools something to check against. What RW says about each map is pinned in a snapshot, since an agent fixes its map from those words | A valid map and a JSON Patch (RFC 6902) that breaks one rule | M1 |

**Real pull requests.** The fixtures hold only the cases their author thought of, and RW's own changes are small. So the tests also run over real pull requests from other open-source projects, chosen for what they contain: large renames, generated files, submodules, binary assets, CRLF endings, long force-push histories, and changes that introduced a bug a later one fixed.

- **What is pinned.** For each pull request: the tip of its target branch, its head, and up to three earlier heads from before force-pushes. The commits live in a mirror repository, so the tests do not depend on a project keeping its history. The mirror holds commits only: no review comments and no names beyond what the commits carry. Each project's code stays under its own licence, and only permissively licensed projects are used.
- **What is checked.** A real pull request comes with no expected output, so it goes through the checks that supply their own answer: the second opinions, the page agreeing with the JSON, and a time limit. Its hunk count and one digest of its hunk IDs are recorded, so a change that alters IDs reads as "IDs changed in 3 of 36 pull requests", not as thousands of changed lines.
- **When.** A quick subset runs on every PR, on every surface. All of them, with their earlier pushes, run nightly.
- **Later milestones** use the same pull requests: push histories for brains (M2), and GitHub's own diff and comment positions for comment placement (M3).

**Mutation testing.** A test suite written by the author of the code can pass while checking little. cargo-mutants measures that from the other side: it alters the Rust code a PR changed, one alteration at a time (a function's body replaced by a default value, an operator swapped for another), and runs the tests against each. An alteration that every test survives marks a place where a bug of that shape would get through.

- **What is altered.** Only lines the PR changed, in RW's own crates. Tests, examples, the fuzzer and `vendor/imara-diff` are left alone.
- **What is run.** The whole workspace's Rust tests under nextest, against every alteration. RW's harnesses cross crates, so a test in one crate is often what notices a change in another. The browser tests and the real pull requests are not run.
- **The report** is the summary of a job on each PR: how many alterations were noticed, the list of those that were not, and how many were not reached. cargo-mutants also marks each one that was not noticed on the line it alters. `mise run mutants` makes the same report on a developer's machine.
- **It does not block.** The job ends well whatever the report lists, and is not a required check. It fails only when the report could not be made, for example because the tests fail before anything is altered.
- **It stops after 45 minutes.** A large PR has more alterations than that allows, and the report says how many were left.

"Posted on each PR" is read as that job's summary and marks. A comment on the PR would need a token that may write to pull requests, which a PR from a fork does not get without running the fork's code beside it.

**Fuzzing.** A map can come from a stranger (D-26). So RW promises these of any bytes at all that are handed to it as a map of a change:

- RW can check them. No map makes the checking itself fail, panic, or run for ten seconds.
- A map RW cannot read is not valid.
- Every problem and warning is reported at a place the document has.
- Written out again as other text, a map has the same revision ID and is told the same things.
- A map RW calls valid was written for that change, and places every hunk of it exactly once. The hunks are counted apart from RW's own ledger.

One function holds RW to them, in the support code of `rw-map`'s tests. Two things call it:

- **The conformance test**, with every case, on every PR.
- **The fuzzer** in `fuzz/`, with input it makes up, for ten minutes each night. It is cargo-fuzz and libFuzzer, built by a pinned nightly compiler that nothing else in RW uses. `mise run fuzz` runs it on a developer's machine.

The fuzzer checks its input against the change the conformance maps describe, so an input grown from one of them reaches the rules and is not turned away as a map of another change. Its seeds are the conformance cases, and its dictionary is the member names and short texts they hold. Both are written out afresh for each run, so a new case is a new seed. That is the reading taken of "a seed from the corpus": the corpus a map fuzzer has is the conformance suite.

An input that breaks a promise is kept by the run that found it. The fix starts by adding that input to the conformance suite as a case, which every PR then runs. Other parsers of what strangers write get targets of their own as they arrive: what a forge answers (M3), and what a plugin returns (M6).

**What these tests avoid.** Line-coverage targets. Stand-ins at seams inside RW: a page test that replaces the renderer says nothing about what is drawn. Screenshot comparisons. Regenerating a snapshot or a golden file to make a test pass. Snapshots pin contracts (hunk IDs, JSON shapes, error messages) and never decide whether a diff is right.

**An independent review at every gate.** Before a dogfood gate is called passed, reviewers who did not write the code and are not shown the author's reasoning try to break the milestone. Each reproduction they produce becomes a case in a harness. The first such review, after M0, is where this section's harnesses come from.

### Layers

| Layer | Tools | What it proves | When |
| --- | --- | --- | --- |
| Unit and integration | cargo-nextest | Each crate's behavior | Every PR |
| Golden diffs | Fixture repos, stored hunks and IDs | Identical hunk IDs on Linux and macOS, and with the oldest supported git (2.39) as well as a current one | Every PR |
| Property tests | proptest, fast-check | The invariants below | Every PR |
| Snapshots | insta | CLI JSON, validation errors, map changes, translated forge comment bodies | Every PR |
| Mutation testing | cargo-mutants, over the Rust code a PR changed | Which alterations of that code no test notices | Every PR, as a report that does not block |
| Fuzzing | cargo-fuzz and libFuzzer, on a pinned nightly compiler | No bytes handed over as a map break what RW promises of one | Nightly, for ten minutes; the conformance cases are held to the same promises every PR |
| Fixture repos | Scripts in `fixtures/` with fixed author and date | Rebases, force-pushes, moves, renames, generated and binary files, hostile content, all reproducible | Every PR |
| Real pull requests | Commits pinned from other projects, in a mirror repository | RW's hunks are right on changes nobody wrote for the tests | Quick subset every PR; all nightly |
| Forges | Recorded HTTP replays; live tests against sandbox repos | Comments land on the right lines and round-trip | Replays every PR; live nightly |
| Web UI | Vitest and Testing Library; Playwright against the built `rw` binary; axe | Components; the corpus drawn exactly as RW computed it; end-to-end review flows; accessibility | Every PR |
| Models | Recorded responses; the eval job on live models under a budget cap | Synthesis logic; map quality over time | Replays every PR; evals on PRs touching `prompts/` or `rw-synth`, and nightly |
| Security | Dedicated tests and fixtures | Server rejects bad Host, Origin or token, on every route; sandbox blocks writes and network; injected PR text can't skip coverage or run code | Every PR |
| Plugins | A fake MCP provider; recorded remote servers; a malicious-plugin corpus | Plugins get only their declared context and hosts; malformed or hostile output can't break a map or the UI | Every PR |
| Performance | Benchmarks on a large real refactor | Hunking and first paint stay fast as features land | Nightly, with alerts on regressions |

**Accessibility.** axe scans each kind of page the app draws, in a real browser, served by the built `rw`: the files, each level of a map, source with hunks accepted and comments written, every kind of snippet, the starting map, and the states in which the page has nothing to show or is not connected. Each is scanned in the light scheme and in the dark one, against axe's rules for WCAG 2.2 AA (D-28), and no scan may find anything. axe reads the diff renderer's elements too, so the colours of code are held to the same contrast as the page's own. What is left out is one rule on one kind of element, listed with its reason in `web/e2e/accessibility.spec.ts`. axe cannot judge everything the standard asks, such as whether a label is clear, so passing it is the least RW asks of a page and not the whole of D-28.

### Invariants

**Diffs and hunks:**

- Applying a file's hunks to its old content gives its new content, byte for byte.
- Every hunk ID recomputes from the encoding in Specifications, in a second implementation.
- No two hunks of one subject share an ID.
- A file whose mode changes has exactly one hunk that says so, with both modes, after its other hunks. No other file has one.
- The page shows each line of each hunk once, in order, with the line numbers the JSON gives.
- Across its leaves and Unmapped, the map view draws every hunk of the change exactly once.
- The breadcrumbs of any place are the places Up passes through from it, the other way round: they start at the overview and end where the reader is.
- In a map of any depth, a digit leads to the place at that level on the reader's own breadcrumbs, or below the reader to a place whose breadcrumbs pass through where the reader is. The switch to the source changes whether source is shown and never the place.
- In the map view's outline a title is as wide as its row, however long it is and whatever labels its place has.
- A card in the map view is at least 26rem wide, or as wide as the page where the page is narrower than that.
- Up, Deeper, Previous and Next are in the same places on every page of a map, however long the titles they name: one row of four, or two rows of two in a window too narrow for the outline to stand beside the page.
- While a page scrolls in a window wide enough for the outline to stand beside it, the header is at the top of the window, the name of the file being read is right beneath the header, and the outline is inside the window with the reader's place inside the outline.
- A hunk's row is right beneath the hunk's last line, and a comment on lines is beneath the last of them that is drawn.
- No line of a file runs past the file's right edge, unless the file has a line over 5,000 characters.
- Accepting a hunk or writing a comment draws no line of any diff on the page again: only the rows between the lines change.
- The CLI's text output never passes a control character from a file or a file name through to the terminal.
- No `rw` command that reads a repository changes its index, refs, config or working tree. `rw snapshot` adds one ref under `refs/rw/` and changes nothing else.

**Brains and maps:**

- Accepting every line and re-matching the same revision carries 100% of lines.
- A line whose text changed is never carried by tiers 1 to 3.
- No accepted line vouches for more than one new line.
- Re-anchoring is idempotent: applying it twice gives the same result as once.
- Replacing a map with any other valid map of the same change changes no accepted line.
- Nothing but forget removes an acceptance.
- Changes made to one brain at the same moment are all kept, and its file is never left as one RW cannot read.
- Every accepted line is either matched to a line of the new revision or reported as withdrawn, and never both.
- A map written for other trees than the subject's is never shown as that subject's map.
- Whatever drafts are handed over and in whatever order, RW never loses or alters a revision it stored, and a change is left with exactly one written revision that nothing replaces.
- The starting map of any change is valid once an editor is named.
- A map that leaves a hunk out, or places one twice, is never valid.
- Depth alone never makes a map invalid: the same hunks under the same citation are a valid map at any level down to 8, and as the overview alone. One level further is never one.
- A citation `rw map cite` prints always resolves, and stops resolving when its quote, its blob or its file is changed.
- Depth alone never makes a map invalid: the same hunks under the same citation are a valid map at any level down to 8, and as the overview alone. One level further is never one.
- A map's revision ID does not depend on how the map is laid out as text, and a second implementation computes the same one from the same text, whichever way RW was built.
- Comparing a map with itself reports no change.

### Continuous integration

**Required checks:** rustfmt, clippy with warnings denied, nextest (with the quick subset of real pull requests), golden diffs (also under the oldest supported git), Vitest, Playwright against the built binary, the DCO sign-off, and a check that the generated schema and TypeScript types are up to date. The web app is built before the Rust tests run, so the server's tests see the real page. From M1 the mutation report is posted on each PR, as the summary of a job that is not required. Nightly, CI runs every real pull request, and from M1 the fuzzer. From M3, CI also runs `rw map validate` on the PR's draft map, so every RW PR must carry a valid map. That turns dogfooding into a merge requirement.

**RW's own environment:** the repo pins its Rust toolchain with `rust-toolchain.toml`, and Node, pnpm and the cargo test tools with mise. From M5 it also ships a devcontainer and a `.rw/env` recipe, which RW uses to test itself.

## Risks and open questions

### Risks

| Risk | Mitigation | Early warning |
| --- | --- | --- |
| Agent-drafted maps are shallow or grouped badly | Validation errors an agent can act on; example maps in `spec/`; iterating on the skill; RW synthesis as a backstop in M4 | Under 80% of drafts pass at D1, or reviews feel slower than plain diffs |
| Writing a map by hand is too much work to be worth it | The starting map; a valid map needs only chapters with a title and one citation each; editing in the web UI from M2; agent drafts stay the default for anyone who uses an agent | No map edited by hand in the D2 log |
| An agent rewrites the whole map for a small fix, so every chapter looks changed | The skill edits the existing map; chapters are matched by ID, then by the code they hold; `rw map draft` warns when chapters are reworded but hold the same hunks | Chapters reworded per map revision in the D2 log |
| Brains carry a line whose meaning changed | Strict tier rules; the trivial-line rule; adversarial fixtures; a toggle that shows carried lines; scrutiny levels | Any wrong carry recorded in the D2 log |
| Maps do not help reviewers, or slow them down | Accepted for now: the maintainer chose not to add a test of it. The dogfood log records minutes per review and defects found after merge. Nothing compares a review made with a map against one made without | Reviews feel slower than plain diffs; a defect found after merge that the map view should have shown |
| Rust slows iteration | UI kept in TypeScript; small crates; fast linking and build caching; coding agents write Rust well | A gate slips by more than a week twice |
| Forge API quirks (comments only on diff lines, rate limits, fork permissions) | Translation falls back to the review summary; recorded replays; nightly live tests | Misplaced or failed posts at D3 |
| Users' model costs are too high | Agent drafts cost nothing; estimates and caps before every run; incremental synthesis | Cost per RW PR in the dogfood log |
| Prompt injection through PR text or code comments | D-26; the injection corpus; synthesis can't run anything | Any corpus case that changes a map |
| Plugin snippets bury the code in noise | Snippets must attach to something; a cap per chapter; mute a provider per repo; snippets never count toward progress | Snippets muted more often than opened in the D6 log |
| A malicious or compromised plugin | Declared context and hosts approved at install; the OS sandbox; pinned checksums; no automatic installs (D-34) | Any corpus plugin that sees or sends more than it declared |
| Plugin interface changes break plugins | Marked experimental at alpha; versioned kinds and profile; reference plugins updated in the same PR as the interface | Breakage reports after a release |
| Scope creep | Dogfood gates; M8 is the parking lot; one milestone at a time | Work started outside the current milestone |
| Incumbents copy the features | An open format and local-first design are hard for hosted vendors to copy; ship quickly; build a community | Competitor launches |
| One maintainer | This plan, decision IDs and the public spec make the project legible to contributors | Unanswered issues and PRs |

### Open questions

- **GitHub App or user token?** Start with the user's `gh` token. An App could post as RW and receive webhooks, but needs hosting. Decide at M9.
- **When does Windows arrive?** Path handling, sandboxing and git behavior differ. Planned for M8; adding a compile-only Windows CI job at M7 would catch drift early.
- **Name and binary.** Check "Review Wrangler" for trademark conflicts and `rw` for clashes with existing commands and package names before M7.
- **Which ecosystems follow Rust and TypeScript** for the code graph? Python and Go are likely, since their test results are already ingested in M5.
- **Map refs and revisions pile up.** Decide a pruning policy (`rw map prune`) for both, and confirm at M3 that forges accept many custom refs.
- **Local and fetched revisions.** When a reviewer holds a local revision of a map and its author pushes a newer one, which does RW show? Decide at M3, when map refs arrive.
- **Who wrote which chapter?** v0 lists a map's authors for the map as a whole, and RW can work out who last changed a chapter from the revisions it holds. Decide at M4 whether the format should carry it.
- **Drafts and synthesis together.** When a draft exists, which synthesis steps still run (for example the claims check)? Decide at M4.
- **A plugin catalog?** Rely on npm and git alone, or host an index like pi's package catalog. Decide after the alpha.
- **Propose the snippet profile upstream?** If other review tools want the same plugins, the profile could become an MCP extension, as MCP Apps did.

## Sources

The full red team, prior-art comparison and research survey are in [the research and architecture analysis](research-and-architecture.md). The sources this plan relies on directly:

**Prior art**

- [Stage is sunsetting](https://stagereview.app/blog/stage-is-sunsetting) and the [Stage CLI](https://github.com/ReviewStage/stage-cli)
- [Greptile review interface](https://www.greptile.com/docs/code-review/review-interface), [Graphite Code Tours](https://graphite.com/blog/code-tours), [Cursor Origin Code Tours](https://docs.grok.com/build/agents-window/origin/code-tours)
- [GitHub stacked pull requests, generally available](https://github.blog/changelog/2026-10-06-stacked-pull-requests-generally-available)
- Jane Street Iron: [Code review that isn't boring](https://blog.janestreet.com/code-review-that-isnt-boring/), [the code review talk](https://www.janestreet.com/tech-talks/janestreet-code-review/), [Scrutinize your code in style](https://blog.janestreet.com/scrutinizing-your-code-in-style/)

**Research**

- [Tufano et al.](https://arxiv.org/abs/2411.11401v3) on reviewers working with automated reviews; [JetBrains Research](https://blog.jetbrains.com/research/2026/10/review-ai-generated/) on reviewing AI-generated code; [Trust-Calibrated Code Review](https://arxiv.org/abs/2606.01969)
- [Testora](https://arxiv.org/abs/2503.18597v3), intent-aware differential testing of PRs
- Change decomposition: [ClusterChanges](https://www.microsoft.com/en-us/research/publication/helping-developers-help-themselves-automatic-decomposition-of-code-review-changesets/), [SmartCommit](https://2021.esec-fse.org/details/fse-2021-papers/20/SmartCommit-A-Graph-Based-Interactive-Assistant-for-Activity-Oriented-Commits)
- Review ordering: [Baum et al.](https://tobiasbaum.github.io/rp/optimalordering.pdf), [Breaking the Alphabet (ICSE 2026)](https://conf.researchr.org/details/icse-2026/icse-2026-research-track/310/Breaking-the-Alphabet-Rethinking-File-Ordering-in-Code-Review)
- [Critics](https://tianyi-zhang.github.io/files/fse2014-demo-critics.pdf), [RAID](https://arxiv.org/abs/2103.11453), [TCTracer](https://link.springer.com/article/10.1007/s10664-021-10079-1), [Practical mutation testing at Google](https://research.google/pubs/practical-mutation-testing-at-scale-a-view-from-google/), [Code Canvas](https://www.microsoft.com/en-us/research/publication/code-canvas-zooming-towards-better-development-environments/)

**Formats and protocols**

- [W3C Web Annotation Data Model](https://www.w3.org/TR/annotation-model), [SARIF](https://github.com/microsoft/sarif-tutorials/blob/master/docs/1-Introduction.md), [Agent Client Protocol](https://zed.dev/acp), [Agent Trace](https://github.com/cursor/agent-trace), [Entire](https://github.com/entireio/cli)
- Forge APIs: [GitHub pull request reviews](https://docs.github.com/en/rest/pulls/reviews), [GitHub review comments](https://docs.github.com/en/rest/pulls/comments), [GitLab draft notes](https://docs.gitlab.com/api/draft_notes/)

**Technology**

- [imara-diff](https://docs.rs/imara-diff), [rmcp](https://docs.rs/crate/rmcp), [@pierre/diffs](https://diffs.com/docs), [sandbox-runtime](https://github.com/anthropic-experimental/sandbox-runtime), [dist](https://axodotdev.github.io/cargo-dist/)
- Agent environments: [copilot-setup-steps.yml](https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/customize-cloud-agent/customize-the-agent-environment), [Cursor cloud agents](https://cursor.com/docs/cloud-agent), [Codex cloud environments](https://developers.openai.com/codex/cloud/environments)
- Indexing: [Aider's repository map](https://aider.chat/docs/repomap.html), [Why Cline doesn't index your codebase](https://cline.bot/blog/why-cline-doesnt-index-your-codebase-and-why-thats-a-good-thing), [Boris Cherny on Claude Code's agentic search](https://x.com/bcherny/status/2017824286489383315)
- Extensibility: [pi packages](https://pi.dev/docs/latest/packages), [MCP Apps](https://modelcontextprotocol.io/extensions/apps/overview) and [its launch as an official extension](https://blog.modelcontextprotocol.io/posts/2026-01-26-mcp-apps/), [Linear's MCP server](https://linear.app/docs/mcp)

**Security**

- [PromptPwnd](https://aikido.dev/blog/promptpwnd-github-actions-ai-agents), [Comment and Control prompt injection](https://labs.cloudsecurityalliance.org/research/csa-research-note-comment-control-github-prompt-injection-20/)
