# Review Wrangler: Red Team, Research and Architecture

Sam Caldwell · December 2, 2026 · exported from claude.ai on December 3, 2026

## Summary

Review Wrangler's core bet, reviewing by zooming through levels of detail instead of reading file diffs, is backed by 2026 research. Its "chapters" layer is no longer a differentiator, though: four products now ship AI-written, grouped walkthroughs of pull requests, and Stage's hosted version closed in July 2026, so RW has to win on what they lack.

- **Tours are table stakes.** Greptile, Graphite, Cursor Origin and CodeRabbit all ship grouped, ordered, explained walkthroughs, and Stage's open-source CLI still does. GitHub made stacked pull requests generally available on 6 October 2026.
- **The biggest risk is a confident map that hides bugs.** Reviewers handed an LLM review look where it points and find no more serious defects. RW should prove coverage: every changed line belongs to a map node, and progress counts only code actually seen.
- **Behavior evidence must be executed, not imagined.** Synthetic examples should run on the old and new code before RW presents them as fact. That means running untrusted code, so a sandbox belongs in the core. RW should find the environment from what the repo already declares rather than require Docker or Nix.
- **The PR author controls RW's input.** Descriptions, comments and code can carry prompt injections. Keep "what the author says" apart from "what RW observed", and give the synthesis agent no secrets.
- **Architecture:** a Rust core and CLI (git, parsing, diffing, sandbox, map store, local server) with a TypeScript web UI, joined by one typed protocol. Models come from provider APIs or from the user's own coding agent over the Agent Client Protocol. The map is a versioned JSON document anchored to code. Each reviewer's progress lives apart from it, as the diff they accepted, so pushes and rebases never reset it.
- **Licensing as written is not open source.** Charging enterprises for code that is free to individuals needs open core or a source-available license such as FSL. We chose open core, and postponed deciding what, if anything, is paid; RW may stay purely open source.

**Decided so far** (see Decisions): the first users are open-source maintainers and developers reviewing their own coding agents' changes. Users bring their own keys or agent, RW launches on GitHub and GitLab, and reviewer brains are a core differentiator.

## Red team: where the design could come apart

The design holds up, but it has 14 weak points. The first four could sink the product; the rest will hurt or need planning.

### Could sink it

1. **The map becomes a confident lens that hides bugs.** Zooming out means reading model prose instead of code. In a controlled experiment, reviewers given an LLM review concentrated on the locations it flagged, found no more high-severity issues, and saved no time ([Tufano et al.](https://arxiv.org/abs/2411.11401v3)). A summary that is 95% right is most dangerous in the other 5%.
   - *Mitigation:* a **coverage ledger**. Every changed hunk must belong to at least one leaf of the map; anything left over lands in a visible "Unmapped" chapter. Every sentence in the map cites the code spans it came from, and a deterministic verifier rejects citations that don't resolve. Review progress counts only hunks seen at source level, never summaries read.
2. **The author's framing leaks into the map.** Synthesis reads the PR description, and models tend to echo it. The reviewer then reads "this PR only refactors X", written by the model paraphrasing the author.
   - *Mitigation:* synthesize the observed summary from code first, without the description. Then compare it with the author's claims and show mismatches as findings. [Testora](https://arxiv.org/abs/2503.18597v3) uses exactly this intent-versus-behavior comparison to catch regressions. In the UI, "Author says" and "RW observed" are separate, labeled blocks.
3. **RW ingests untrusted text and may execute untrusted code.** Anyone who can open a PR controls part of the synthesis prompt. Attacks like [PromptPwnd](https://aikido.dev/blog/promptpwnd-github-actions-ai-agents) and "Comment and Control" used PR titles and comments to make review agents leak secrets. Running tests or examples executes the PR's own code.
   - *Mitigation:* the synthesis agent gets read-only tools, no credentials and no network by default. Execution happens only in a sandbox with no secrets. Model output renders as text, never HTML. CI mode never runs with secrets on fork PRs.
4. **Walkthroughs are now a commodity.** Greptile, Graphite, Cursor Origin and CodeRabbit all ship grouped, ordered, explained tours (see Prior art). Stage's hosted chapters product closed in July 2026, about three months after its public launch. If RW's pitch is "chapters, but deeper", an incumbent can copy it in a quarter.
   - *Mitigation:* lead with what incumbents can't or won't do. That means local-first and forge-neutral (works on uncommitted changes), an open map format, executed behavior evidence, provable coverage, multi-snippet comments, and bring-your-own model or agent.

### Will hurt

5. **Maps go stale on every push.** PRs change mid-review through new commits, rebases and force-pushes. Regenerating the map reshuffles chapters under the reviewer's comments and progress.
   - *Mitigation:* borrow Jane Street Iron's model. Keep a record per reviewer of the diff they accepted (Iron calls it a brain), not of which commits or hunks they opened. Remaining work is that record compared with the current change, so pushes, rebases and squashes never erase progress. When the base moves, show a diff of diffs across old base, old tip, new base and new tip. Hunks whose only change is surrounding context carry over, flagged quietly. Comments anchor to code, and review state is projected onto whatever map the latest synthesis produced.
6. **Zoom has no natural geometry.** Google Maps works because geography is one stable 2D layout. A change has several competing hierarchies: directory, call graph, concern, commit order. Microsoft's Code Canvas leaned on spatial memory of a stable layout, which a fresh per-PR layout lacks. A Hacker News commenter on Stage's launch also asked why chapters beat the author's own commits.
   - *Mitigation:* treat zoom as discrete levels of detail on a tree, with animated transitions, a persistent outline and breadcrumb. Keep layout stable across revisions. Let the reviewer switch the organizing axis (concern, module, commit), and use well-structured commits as the default chapters.
7. **Synthetic examples are fiction unless they run.** A model-written example "showing" new behavior can simply be wrong.
   - *Mitigation:* three visibly different trust labels. *Executed* ran on base and head with captured output; *derived* comes from an existing test; *illustrative* was not run. Prefer fail-to-pass tests (fail on base, pass on head) as behavior witnesses.
8. **A shared map conflicts with personal settings.** Reviewers who override the model or prompt get different maps, so "chapter 3" means different things in a discussion.
   - *Mitigation:* one canonical map per revision, pinned with provenance (model, prompt hash, tool versions). Personal regenerations are overlays. Comments anchor to code, so they survive either.
9. **Cost and latency peak where RW matters most.** Large PRs are the reason to use RW and the most expensive to synthesize. Cursor Origin simply shows "Too large for a tour".
   - *Mitigation:* a deterministic pre-pass shrinks the problem. It detects generated, vendored and lockfile changes, moves and renames, formatting-only hunks, and repeated edits ("this rename was applied 412 times; 3 instances differ"). Synthesize the top level first and deeper levels lazily, as the reviewer zooms. Users bring their own keys, so RW shows the estimated cost before synthesis and lets them set a cap.

### Plan for it

10. **Forges can't hold RW's comment model.** GitHub review comments attach to lines in one file's diff. Comments on unchanged files, synthetic examples or several snippets at once have no native home.
    - *Mitigation:* explicit translation rules. The primary anchor becomes a line comment; other anchors become permalinks in its body; non-code anchors go to the review summary. Hidden metadata in the body lets RW rebuild the links when it reimports. Show a preview before posting.
11. **CLI parity can quietly drive the design.** A zoomable graphical view can't exist in a terminal.
    - *Mitigation:* define parity as "every operation and every piece of map data is reachable from the CLI", not identical UX. Ship a TUI outline with levels of detail, and render diagrams as text or open them in the browser.
12. **Agent logs are sensitive and biased.** Session logs can hold secrets, private prompts and abandoned approaches. They explain intent, which is not correctness.
    - *Mitigation:* opt-in per author, a redaction pass, and display as provenance beside snippets rather than as justification. Read emerging formats ([Agent Trace](https://github.com/cursor/agent-trace), [Entire](https://github.com/entireio/cli)) instead of parsing each agent's logs.
13. **The licensing plan isn't open source.** The Open Source Definition forbids discriminating by person or field of use, so "free for individuals, paid for enterprises" on the same code needs a source-available license.
    - *Mitigation:* open core, now decided. The core, CLI, map format and local UI are Apache-2.0; team-server features (shared map cache, SSO, org policy, audit) would be the commercial part, if there is one; that choice is postponed. [FSL](https://blog.sentry.io/sentry-is-now-fair-source) or AGPL with a commercial license are the alternatives; neither is as friendly to adoption.
14. **Nobody will know whether it works.** Without an evaluation harness, prompt changes are guesswork.
    - *Mitigation:* build an eval set of PRs with seeded defects in phase 1. Track coverage, citation validity, claim accuracy, defects found and time to review against a plain-diff baseline.

## Prior art: products

Every major review product now groups and explains changes. None offers zoomable levels of detail, executed behavior evidence or multi-snippet comments, which is the gap RW can own.

| Product | What it does that matters to RW | Lesson for RW |
| --- | --- | --- |
| [Stage](https://stagereview.app/) and its [MIT CLI](https://github.com/ReviewStage/stage-cli) | Splits a PR into ordered chapters, each with a summary and a "what to review" list. A chat assistant cites files and lines. Comments sync both ways with GitHub. The CLI runs as an agent skill (`/stage-chapters`), opens a local browser UI, and `/stage-resolve` has the agent answer open threads. | Shipping as an agent skill plus a local UI is cheap distribution. "Done when every chapter is reviewed" is a good completion model. Chapters are flat, which leaves depth to RW. The hosted product closed on 31 July 2026 ([sunset notice](https://stagereview.app/blog/stage-is-sunsetting), no reason given); the open-source CLI and skill continue. |
| [Greptile Tour](https://www.greptile.com/docs/code-review/review-interface) | Groups related edits and explains each with key issues and surrounding code. Toggles between Tour and Full diff, with a Chat with PR panel. | A tour/diff toggle plus chat is now the baseline, not a feature. |
| [Graphite Code Tours](https://graphite.com/blog/code-tours) (Apr 2026, owned by Cursor) | Narrative beside the diff, built from the description, discussion, stack and code. Plans visual artifacts and showing the tests that validated a change. | Graphite is heading toward behavior evidence, so RW's window there is limited. |
| [Cursor Origin Code Tours](https://docs.grok.com/build/agents-window/origin/code-tours) | Overview, grouped walkthrough, review pointers, glossary, and the authoring agent's notes and media. Per-section "mark reviewed" syncs with the diff. A version picker and "changes since your last review"; tours regenerate in the background on push. Comments on code missing from a version are flagged. Very large PRs get no tour. | The most complete tour today. Copy its version handling and per-section review state; beat it on large PRs and depth. |
| [CodeSee Review Maps](https://codesee.io/visual-code-reviews) | Visual dependency maps of a PR's changes, plus author-written tours. Shut down in 2024 and sold to [GitKraken](https://gitkraken.com/press/gitkraken-acquires-codesee-launches-devex-platform). | A graph of files is not understanding. Visuals must carry meaning, not just topology. |
| [Jane Street Iron](https://blog.janestreet.com/code-review-that-isnt-boring/) (internal; code no longer published) | Each reviewer has a [brain](https://www.janestreet.com/tech-talks/janestreet-code-review/): the diff they have accepted. Review is the brain compared with the branch, so pushes and rebases are always safe. After a rebase or conflicted merge, reviewers read a diff of diffs. Comments live in the code as CR and XCR lines. Obligations files set who reviews which paths, at what scrutiny. | Track what each reviewer accepted, not what they opened. Iron reviews whole branches and keeps them small; RW's chapter-by-chapter review of large PRs needs the line-level matching Iron left unsolved. |
| [GitHub stacked PRs](https://github.blog/changelog/2026-10-06-stacked-pull-requests-generally-available) (GA Oct 2026) | Native ordered stacks of dependent PRs, with existing checks and merge rules. | Read stacks as structure: one map per layer plus a stack overview. Don't reinvent stacking. |
| [Agent Trace](https://github.com/cursor/agent-trace) and [Entire CLI](https://github.com/entireio/cli) | Agent Trace is an RFC format linking line ranges to the agent conversations behind them. Entire stores agent sessions on a separate git branch, linked to commits. | Ingest these for the "why" instead of parsing each agent's log format. |

## Research: techniques and algorithms

A decade of software-engineering research supports RW's premise and supplies most of the machinery. A 2026 JetBrains and Lund University study, run with 17 practitioners, arrived independently at a three-level overview, file and snippet workflow with zooming in and out. It named trust calibration, not comprehension, as the core problem ([JetBrains Research](https://blog.jetbrains.com/research/2026/10/review-ai-generated/)).

| Technique | Evidence | How RW uses it |
| --- | --- | --- |
| Change decomposition (untangling) | [ClusterChanges](https://www.microsoft.com/en-us/research/publication/helping-developers-help-themselves-automatic-decomposition-of-code-review-changesets/) clusters by def-use links (Microsoft, ICSE 2015). [SmartCommit](https://2021.esec-fse.org/details/fse-2021-papers/20/SmartCommit-A-Graph-Based-Interactive-Assistant-for-Activity-Oriented-Commits) partitions a change graph at 71–84% median accuracy (FSE 2021). [ColaUntangle](https://arxiv.org/html/2507.16395v1) and [Atomizer](https://arxiv.org/pdf/2601.01233) add LLM agents. | Seed chapters deterministically from a dependency graph, then let the model name, merge and split them. A deterministic seed keeps chapters stable across reruns. |
| Decomposition helps reviewers | A [controlled experiment](https://peerj.com/articles/cs-193) found decomposed changes led to fewer wrongly reported issues. | Evidence that chapters are worth the cost. |
| Review ordering | [Baum et al.](https://tobiasbaum.github.io/rp/optimalordering.pdf) (ICSME 2017): the best order is mostly grouping by relatedness, formalized as a partial order. Only 10.2% of reviewers think alphabetical order is optimal ([ICSE 2026](https://conf.researchr.org/details/icse-2026/icse-2026-research-track/310/Breaking-the-Alphabet-Rethinking-File-Ordering-in-Code-Review)). | Order chapters by dependency, and offer test-first ordering as an option. |
| Change size and working memory | Review effectiveness is significantly higher for small changes ([Baum et al., EMSE 2019](https://zenodo.org/records/2001923/files/article.pdf)). | Cap the size of a chapter at each zoom level. |
| Systematic edits | [Critics](https://tianyi-zhang.github.io/files/fse2014-demo-critics.pdf) (ICSE 2015) generalizes one edit into a template, finds similar edits, and flags missing or inconsistent ones. | "Pattern chapters" for codemods: one exemplar, a count, and the outliers. |
| Refactoring-aware diffs | [RAID](https://arxiv.org/abs/2103.11453) cut the median lines to review for a moved function from 14.5 to 2, and for an extraction from 113 to 55 (ICPC 2021). | Show a move or extract as one snippet: "moved X, with 2 edits". |
| Test-to-code traceability | [TCTracer](https://link.springer.com/article/10.1007/s10664-021-10079-1) links tests to functions at 78% mean average precision and test classes to classes at 93%. | Connect changed logic to its tests; confirm with coverage from actual runs. |
| Intent-aware behavioral diff | [Testora](https://arxiv.org/abs/2503.18597v3) (ICSE 2026) generates tests, runs them on old and new code, and classifies differences as intended or not against the PR text. 11 of 13 reported regressions were confirmed; cost was about 12 minutes and $0.003 per PR. [ADAPT](https://arxiv.org/pdf/2611.16114) uses fail-to-pass tests as behavior witnesses. | Executed behavior snippets, plus an "unexpected behavior change" flag. |
| Mutation testing in review | Google mutates only changed lines and surfaces surviving mutants during review, used by more than 24,000 developers ([TSE 2021](https://research.google/pubs/practical-mutation-testing-at-scale-a-view-from-google/)). | Optional "untested behavior" snippets: changed lines no test constrains. |
| Semantic zoom | [Code Canvas](https://www.microsoft.com/en-us/research/publication/code-canvas-zooming-towards-better-development-environments/) and Debugger Canvas (Microsoft Research) put code on one pan-and-zoom surface to exploit spatial memory. | Discrete levels of detail with a layout that stays put across revisions. |
| Automation bias | Reviewers given an LLM review anchored on its flagged locations ([Tufano et al.](https://arxiv.org/abs/2411.11401v3)). | Design against it: coverage ledger, risk shown at every level, no "focus areas" without the rest. |
| Robust annotation anchoring | The [W3C Web Annotation Data Model](https://www.w3.org/TR/annotation-model) allows many targets per annotation and stacked selectors (quoted text plus position). | RW's comment model: multi-snippet comments that survive code edits. |
| Findings interchange | [SARIF 2.1.0](https://github.com/microsoft/sarif-tutorials/blob/master/docs/1-Introduction.md) is the OASIS format GitHub and GitLab ingest; reviewdog has its own [diagnostic format](https://redirect.github.com/reviewdog/reviewdog/blob/master/proto/rdf). | Ingest external review and analysis output, mapped onto snippets. |
| Rebase-aware review | Jane Street's patdiff4 shows each hunk of a four-way diff in its simplest form ([Code review that isn't boring](https://blog.janestreet.com/code-review-that-isnt-boring/)). In Iron, most diffs of diffs turn out trivial, and reviewers can drop a confusing one and re-review ([tech talk](https://www.janestreet.com/tech-talks/janestreet-code-review/)). | Sort hunks after every push without a model; show a diff of diffs only where the author's change moved; offer "forget and re-review" per chapter. |

## Proposed architecture

One Rust engine, rw-core, turns a subject into a verified map. The web UI, CLI, MCP server and team server are thin clients over one protocol. The map, not the UI, is the center of the product: a file you can store, share, diff and check.

```mermaid
flowchart TB
  subgraph inputs["Inputs"]
    S["Subject to review: edits, branch, PR/MR or stack"]
    C["Context: PR text (untrusted), issues, agent logs"]
    X["External results: CI tests, SARIF, other tools"]
  end
  subgraph core["rw-core (Rust): one engine, one binary"]
    CM["Change model"] --> PP["Deterministic pre-pass"] --> SY["Synthesis"]
    SY -->|draft map| VE["Verifier: coverage, citations, claims"]
    VE --> MS["Map store"]
    SY <-->|execute| TR["Test runner"]
    RS["Review state, comments and sinks"]
  end
  inputs --> core
  core <-->|typed JSON-RPC| WEB["Web UI"] & CLI["CLI and TUI"] & MCP["MCP server"] & TEAM["Team server (later)"]
```

Inputs enter at the top, the map is built and checked inside rw-core, and every interface below reads the same stored map.

Synthesis runs in six steps:

1. **Resolve the subject** to a base and head revision, or the working tree, and compute line and structural diffs.
2. **Pre-pass, no model:** classify hunks, detect moves and refactorings, cluster repeated edits, build the dependency graph, and link tests to code.
3. **Draft the map:** the model names and refines the seeded chapters top-down, citing code spans for every claim. If the authoring agent supplied a draft map, RW starts from it and verifies it like any other claim. Deeper levels are generated lazily as a reviewer zooms.
4. **Gather behavior evidence:** run existing and generated tests on base and head in the sandbox; keep fail-to-pass results as executed snippets.
5. **Verify:** check coverage and citations, then compare observed behavior with the author's description and record mismatches as findings.
6. **Publish:** store the map with its provenance and push it to a git ref or the team server, so every reviewer reuses it.

When the PR changes through new commits, a rebase or a force-push, RW updates the map instead of starting over:

1. **Compute the four-way diff:** old base, old tip, new base and new tip, as Jane Street's Iron does.
2. **Sort every hunk, no model:** unchanged; only surrounding lines changed; upstream-only (hidden); changed by the author; or a conflict resolution (always shown).
3. **Redo only what moved:** re-synthesize the chapters whose hunks changed, and re-run the tests and examples they touch on the new base.
4. **Re-project review state:** match each reviewer's brain against the new hunks and open "changes since your last review" by default.

### Draft maps from the authoring agent

RW finds a draft map by the base and head commits it describes, not at a fixed location. It looks in this order:

1. The local git directory, `.git/rw/maps/`, which is never committed.
2. `refs/rw/maps/<head>` on whichever remote holds the head commit, including a contributor's fork.
3. A collapsed comment by the PR's author that links to that ref or, for a small map, embeds it.
4. Nowhere: RW synthesizes the map itself.

When you review your own agent's work, the agent skill writes to the local git directory. When a contributor's agent prepares a PR, it pushes the ref alongside the branch and posts the one comment. Committed map files are opt-in, and git notes are not supported.

Wherever it is stored, a draft map records the revisions it describes and who wrote it. Agent reasoning is redacted before anything is pushed, and RW verifies the map like any other claim. A map for an earlier revision still seeds an incremental update.

### Map data model

Nodes, snippets and comments all point at code through one anchor type, so they survive regeneration and translate cleanly to forges.

```typescript
type Anchor = {
  file: string; side: "base" | "head"; blobSha: string;
  range: [startLine: number, endLine: number];
  quote: string;                    // re-anchors after edits
};

type Snippet = {
  kind: "diff" | "context" | "test" | "example" | "finding";
  anchors: Anchor[];
  evidence?: "executed" | "derived" | "illustrative";
  output?: { base?: string; head?: string };
};

type MapNode = {
  id: string;                       // stable across re-synthesis where possible
  level: number;                    // 0 = bird's-eye
  kind: "summary" | "chapter" | "pattern" | "snippet";
  title: string;
  body: Array<Prose | Diagram | Snippet>;
  cites: Anchor[];                  // sources of every claim
  covers: HunkId[];                 // feeds the coverage ledger
  risk?: "low" | "medium" | "high";
  children: MapNode[];
};

type RwMap = {
  subject: { base: string; head: string; forge?: string; pr?: number };
  provenance: {
    author: "rw" | "authoring-agent";   // who drafted it; RW verifies either
    model: string; promptHash: string; rwVersion: string; createdAt: string;
  };
  root: MapNode;
  unmapped: HunkId[];               // empty, or shown as its own chapter
  claims: Claim[];                  // kept apart from observations
};

type Claim = {
  text: string;
  source: "pr" | "issue" | "map" | "goals";
  evidence: Evidence[];
  status: "supported" | "contradicted" | "untested";
};

type Evidence = {
  test: string;
  written: "project" | "rw";        // RW's own tests live in an overlay
  base: Outcome; head: Outcome;     // pass | fail | error | flaky | not-run
  covers: HunkId[];
  env: string;                      // recipe hash, or why it did not run
};

// Review state lives outside the map, so a new map never erases it.
type ReviewerBrain = {              // one per reviewer per subject, after Iron
  reviewer: string;
  subject: { repo: string; pr?: number; branch?: string };
  accepted: AcceptedLine[];         // what was read, as content, not pointers
};

type AcceptedLine = {
  file: string;
  symbol?: string;                  // enclosing function or class
  kind: "added" | "removed";
  text: string;
  context: { before: string[]; after: string[] };
  base: string; head: string;       // revisions it was read against
  scrutiny: number;                 // a later rise resets it
  acceptedAt: string;
};
```

Comments follow the W3C Web Annotation shape: one body with any number of `Anchor` targets. When posted to GitHub, the first anchor becomes the line comment and the rest become permalinks in its body.

### Reviewer brains

Reviewer brains are a core differentiator, so they work at the finest grain RW can match reliably: individual changed lines, not hunks or files. A reviewer's remaining work is computed from the brain, never stored.

**What a brain stores.** For each changed line the reviewer accepted: its text, whether it was added or removed, the lines around it, the enclosing symbol, the revisions it was read against and the scrutiny it was read at. Accepting a hunk, a chapter or the whole PR stores all of its lines.

**How a new revision is matched,** strongest match first:

1. **Exact:** same file, same text, same surrounding lines. Still reviewed.
2. **Context changed:** same text in the same symbol, different neighbours. Carried over, flagged quietly.
3. **Moved:** same text and symbol in another file or place, found by move detection. Carried over, flagged.
4. **Edited:** a near match in the same symbol. Shown as a diff of diffs.
5. **No match:** new.

A hunk can mix these, so RW shows a diff of diffs for its unmatched lines only. After line matching, RW also runs Iron's whole-change comparison across old base, old tip, new base and new tip. That catches what line matching misses, such as an upstream change to a function the PR calls.

**Operations.** Accept or forget a line, a hunk, a chapter or the whole PR. Let one reviewed exemplar cover the identical instances of a pattern, where policy allows. Reset lines whose required scrutiny rises.

**Storage and sharing.** Brains are personal and local by default, under `.git/rw/brains/`. Sharing is opt-in per reviewer: a brain can sync through a git ref or the team server, so co-maintainers who choose to share see the union of what has been reviewed.

**What brains power:** "since your last review", the agent loop (see only what your agent changed after your comments), chapter progress on any map version, and team coverage.

## Running and writing tests

RW runs the project's tests itself and can write new ones, but it never requires a particular environment. It finds one from what the repo already declares, runs both base and head, and reports results against the PR's claims. When nothing can run, it says so and labels the evidence accordingly.

### Where tests run

| Mode | Runner | Isolation |
| --- | --- | --- |
| Local: your checkout, with your change or your agent's | The developer's own environment, with base and head in separate git worktrees | An OS sandbox such as Anthropic's [sandbox-runtime](https://github.com/anthropic-experimental/sandbox-runtime): writes confined, network denied |
| PR review, CI, team server | A container built from the repo's recipe | No secrets; network only during setup |
| Hosted | The same recipe in a microVM | As above, plus VM isolation |
| Nothing can run | Import CI's test results and coverage | Nothing executes |

### Finding the environment

RW tries these in order and records whichever works as a hashed recipe:

1. An RW recipe in the repo (`.rw/env`).
2. Setup files written for coding agents: GitHub's [copilot-setup-steps.yml](https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/customize-cloud-agent/customize-the-agent-environment), which Copilot code review also reuses, and Cursor's [.cursor/environment.json](https://cursor.com/docs/cloud-agent).
3. devcontainer.json, a Nix flake, a Dockerfile or compose file, or mise/asdf version files. Docker and Nix are used when present, never required.
4. The CI job that runs the tests.
5. Agent-led setup: the synthesis agent builds the project and runs its tests, then proposes committing the recipe it found.

Snapshots are cached per recipe and lockfile. As in [Codex cloud environments](https://developers.openai.com/codex/cloud/environments), setup is the only phase with network access and secrets, and a short maintenance step refreshes a cached snapshot. Base-revision results are cached by commit and shared through the team server.

### What runs

- **The base once, with per-test coverage.** On the head, RW runs only the tests that touch changed hunks, plus its own. CI runs the full suite, and RW imports those results.
- **Tests RW writes** use the project's framework and conventions and sit next to the nearest existing test. They stay in an overlay that is never committed; "Adopt this test" hands one to the coding agent or proposes a commit.
- **Every test is classified** by its results on base and head:

| Base → head | Meaning |
| --- | --- |
| Fails → passes | Witness for the new behavior |
| Passes → passes | Regression guard |
| Passes → fails | Regression, or an intended change; checked against the PR's claims |
| Fails → fails | Broken test; discarded |
| Varies between runs | Flaky; rerun, then quarantined |

### Reporting against goals

Runner output is normalized to JUnit XML or TAP for results, and to LCOV or Cobertura with per-test contexts for coverage, so RW never parses a framework's own output. The report is organized as claims and evidence, not as a test log.

- **Claims** come from the PR description, the linked issue's acceptance criteria, the map's behavior changes and an optional goals file (`.rw/goals.md`).
- **Each claim shows** its tests and examples, their base-to-head results, the share of its changed lines covered by a passing test, and any surviving mutants.
- **Evidence that could not run** says why (no working environment, needs network, timed out), and its claim falls back to "illustrative".

## Technology choices and rationale

Build the core and CLI in Rust and the web UI in TypeScript, with one schema-generated protocol between them. RW needs TypeScript for the browser regardless, so the real question is where the core logic lives. Rust wins on three things RW can't do without: a sandbox for running untrusted code, speed on very large diffs, and native tree-sitter and git libraries.

| Component | Choice | Why | Alternatives |
| --- | --- | --- | --- |
| Core engine and CLI | Rust, shipped as one static binary | No Node install needed. OpenAI [rewrote Codex CLI in Rust](https://www.infoq.com/news/2025/06/codex-cli-rust-native-rewrite) for zero-dependency installs and native sandbox bindings. Native tree-sitter, gitoxide and git2, and fast diffing for 10,000-line PRs. | TypeScript compiled with Bun: faster to iterate, and it's what Stage's CLI uses, but sandboxing and big-diff performance get harder. Go: easy distribution, weaker tree-sitter story. |
| Terminal UI | ratatui | Mature Rust TUI library; shares the core in-process. | Ink (TypeScript) if the core were TypeScript. |
| Local server | axum, with UI assets embedded in the binary | `rw review` starts a localhost server and opens the browser, the same pattern as stage-cli. WebSocket streams synthesis progress. | None needed. |
| Protocol | JSON-RPC over stdio or WebSocket; types defined in Rust and exported as JSON Schema and TypeScript | One source of truth for the CLI, web UI, MCP server and team server. | gRPC: heavier, worse in browsers. |
| Web UI | TypeScript with React | Largest ecosystem for diff, graph and editor components. | Solid or Svelte: smaller and faster, fewer ready-made components. |
| Diff rendering | [@pierre/diffs](https://diffs.com/docs) | Shiki-based, split or stacked layouts, line selection, annotations, worker-pool highlighting, virtualization, SSR. | CodeMirror 6 merge view; Monaco diff editor (heavy). |
| Diagrams | ELK.js layout with custom SVG; Mermaid or D2 for model-written diagrams | ELK does layered architecture layouts well; models write Mermaid reliably. | React Flow for interactive graphs. |
| Parsing and code intelligence | tree-sitter everywhere; SCIP indexes or LSP when available; ast-grep for structural queries | tree-sitter covers nearly every language cheaply; precise references are an upgrade, not a requirement. | Language-specific compilers: precise but per-language work. |
| Diffing | imara-diff (histogram) for lines; tree-sitter structural diff, as difftastic does; move and refactor detection | Line diffs for anchoring; structure for snippets and refactoring awareness. | GumTree for full AST edit scripts. |
| Model access | Bring-your-own keys through built-in provider adapters (Anthropic, OpenAI, Google; local OpenAI-compatible servers later) plus an [Agent Client Protocol](https://zed.dev/acp) client | Direct mode gives control over cost and caching. ACP mode lets RW drive the agent the user already pays for: Claude Code, Codex, Gemini CLI and dozens more. | Writing RW's agent loop in TypeScript or Python for SDK maturity, at the cost of a second runtime. |
| Agent integration | MCP server | Coding agents read maps and pull local review comments, closing the review-to-fix loop. | Writing comments to a file the agent reads. |
| Test runner | One runner interface with three backends: the host inside an OS sandbox (Anthropic's sandbox-runtime), an OCI container built from the repo's recipe, or a microVM such as Firecracker | No network and no secrets by default. Local mode reuses the environment the change was written in; the recipe search covers the rest (see Running and writing tests). | Requiring Docker or Nix everywhere: simpler, but excludes many projects and ignores the agent setup files teams already maintain. |
| Storage | Map and comments as JSON documents. Local cache in SQLite. Sharing via git refs (`refs/rw/maps/...`) or the team server (Postgres plus object storage). | Git refs make maps reusable by every reviewer with no server; the team server is optional. | Git notes: awkward to fetch and merge. |
| Desktop app (later) | Tauri | Wraps the same web UI and Rust core. | Electron: heavier. |

## Suggested phasing

*Superseded:* the implementation plan in [the RW Bible](bible.md) replaces these phases with ten milestones ordered so RW reviews its own changes from week 3. Where the two disagree, the plan wins.

Start local and single-player, where RW needs no forge integration and no security story for strangers' PRs, then add sharing and execution.

1. **Local map.** The map format, the CLI on uncommitted changes and branches, the deterministic pre-pass, two-level synthesis, the coverage ledger, and the project's own tests run on the host inside an OS sandbox. A local web UI with outline, snippets and a classic-diff toggle. Local comments flow to the coding agent over MCP, and a reviewer brain shows only what the agent changed in response. Publish the map format as a spec, with a skill so coding agents can emit a draft map. Start the eval harness here.
2. **GitHub and GitLab.** Read and write comments, the buffered sink, multi-snippet translation and reimport. One canonical map per revision, diffs of diffs after rebases, and "changes since your last review" computed from reviewer brains. Container runners built from each repo's recipe, since maintainers review strangers' code.
3. **Behavior evidence.** RW-written tests in an overlay, fail-to-pass evidence, test-to-code links, and the claims-and-evidence report.
4. **Depth.** N-level zoom, diagrams, pattern chapters, refactoring-aware snippets, SARIF ingest, agent-log provenance, stack-aware maps, and local models for offline use.
5. **Team server.** Shared map cache, safe CI synthesis, SSO, org policy and audit. Whether it is paid or open source is decided later.

## Decisions

| Question | Decision | What follows |
| --- | --- | --- |
| Who is the first user? | Open-source maintainers, and individual developers reviewing their own coding agent's changes | Local-first ships first. Maintainers review strangers' PRs, so other people's code runs only in a container from phase 2. |
| Who pays for tokens? | Users bring their own keys or agent | No hosted synthesis at launch. RW shows the estimated cost before synthesis and lets users cap it. |
| Which license? | Open core | Core, CLI, map format and local UI under Apache-2.0. Whether anything is ever commercial is postponed (see the last row). |
| Should the authoring agent write the map? | Supported, not required | The map format is a public spec. RW verifies an agent's draft like any other claim, and synthesizes the map itself when there is no draft. |
| Where does an agent's draft map live? | Found by the revisions it describes, not at one location | Local git directory first, then a git ref, then a PR comment (see Draft maps from the authoring agent). Committed map files are opt-in; git notes are not supported. |
| Must RW run offline with local models? | Not at launch; planned | Model access stays behind one adapter. Local models arrive in phase 4. |
| Which forges at launch? | GitHub and GitLab | Comment sinks, translation and reimport ship for both in phase 2. |
| How fine-grained should a reviewer's brain be? | As fine-grained and complete as possible; a core differentiator | Brains track individual changed lines, with full matching across revisions (see Reviewer brains). |
| Should co-maintainers share brains by default? | No | Brains stay personal; each reviewer opts in to sharing. |
| What would a paid tier sell? | Postponed; RW may stay a purely open-source project | The phase 5 team server is designed without assuming it is paid. Nothing earlier depends on a business model. |

## Sources

Product pages and papers are linked where they're cited above. Additional sources:

- [Cursor's acquisition of Graphite](https://techcrunch.com/2025/12/19/cursor-continues-acquisition-spree-with-graphite-deal) (TechCrunch, Dec 2025)
- [GitHub stacked pull requests, public preview](https://github.blog/changelog/2026-07-30-stacked-pull-requests-are-now-in-public-preview/)
- [Comment and Control prompt injection](https://labs.cloudsecurityalliance.org/research/csa-research-note-comment-control-github-prompt-injection-20/) (Cloud Security Alliance)
- [Trust-Calibrated Code Review](https://arxiv.org/abs/2606.01969) (ESEM 2026)
- [ACP Registry announcement](https://zed.dev/blog/acp-registry) (Zed, Jan 2026)
- [Fair Source and FSL](https://blog.sentry.io/sentry-is-now-fair-source) (Sentry)
- [Stage Show HN thread](https://hn.svelte.dev/item/47796818) (Apr 2026)
- [Stage is sunsetting](https://stagereview.app/blog/stage-is-sunsetting) (Stage, Jul 2026)
- [How Jane Street Does Code Review](https://www.janestreet.com/tech-talks/janestreet-code-review/) (Jane Street tech talk)
- [Scrutinize your code in style](https://blog.janestreet.com/scrutinizing-your-code-in-style/) (Jane Street)
