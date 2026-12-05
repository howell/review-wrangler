# Contributing to Review Wrangler

Thanks for helping. This page covers what a change needs before it can merge.

## The design is written down

[`docs/bible.md`](docs/bible.md) is the source of truth for RW's design. It holds the principles, the milestones, the design decisions D-01 to D-37 and the specifications.

- Cite the decision or section a change implements, in the commit message and the pull request: "per D-12", or "Specifications → Hunk identity".
- If a change conflicts with a decision, stop and open an issue or a pull request against the Bible first. Decisions change by editing their entry, with a note on what changed and why.
- Every change reaches `main` through a pull request whose checks pass, edits to the Bible included (D-37).
- When code and the Bible's specifications differ, update `docs/bible.md` in the same commit.

## Sign your work (DCO)

RW uses the [Developer Certificate of Origin](https://developercertificate.org/) instead of a contributor license agreement (D-03). Every commit must carry a `Signed-off-by` line that matches its author:

```sh
git commit -s
```

By signing off you certify the following:

```text
Developer's Certificate of Origin 1.1

By making a contribution to this project, I certify that:

(a) The contribution was created in whole or in part by me and I
    have the right to submit it under the open source license
    indicated in the file; or

(b) The contribution is based upon previous work that, to the best
    of my knowledge, is covered under an appropriate open source
    license and I have the right under that license to submit that
    work with modifications, whether created in whole or in part
    by me, under the same open source license (unless I am
    permitted to submit under a different license), as indicated
    in the file; or

(c) The contribution was provided directly to me by some other
    person who certified (a), (b) or (c) and I have not modified
    it.

(d) I understand and agree that this project and the contribution
    are public and that a record of the contribution (including all
    personal information I submit with it, including my sign-off) is
    maintained indefinitely and may be redistributed consistent with
    this project or the open source license(s) involved.
```

CI rejects a pull request if any of its commits lacks a matching sign-off. A merge commit needs one only if it carries a change of its own. To fix a commit, amend it with `git commit --amend -s`, or sign off a whole branch with `git rebase --signoff main`.

All contributions are licensed under [Apache-2.0](LICENSE).

## Setting up

RW pins its tools so that everyone builds the same thing:

- Rust, through [`rust-toolchain.toml`](rust-toolchain.toml). `rustup` installs the pinned version the first time you run `cargo` here.
- Node, pnpm and the cargo test tools, through [mise](https://mise.jdx.dev/). Run `mise install` once.
- `git` 2.39 or later.

Then:

```sh
pnpm install
mise run e2e:install   # the browser the browser tests use, once
mise run build         # web app, then the rw binary with the app embedded
```

If you have Chrome installed you can skip the download and set `RW_E2E_CHANNEL=chrome` instead, for example in a `mise.local.toml`.

Some tests run RW over real pull requests from other projects. `mise run corpus:fetch` downloads them (about 100 MB, once). Without it those tests say so and are skipped; CI runs them.

## Before each commit

```sh
mise run check
```

This runs every check CI makes of the code: rustfmt, clippy with warnings denied, the Rust tests under cargo-nextest (including the golden hunk-ID corpus), a check that the generated schema and TypeScript types are up to date, the web type check and Vitest, and the browser tests against the built `rw`. CI also builds the release binary, checks sign-offs and repeats the golden corpus under the oldest supported git.

Keep commits small enough to review in one sitting. Each commit message says which Bible section or decision it implements.

## Adding tests

RW's correctness rests on a few harnesses, and a fix or a feature adds a case to one as data ([the Bible](docs/bible.md), "Testing RW itself"). A reviewer can then read an input and what RW made of it, without reading test code.

- **A change RW must diff or display correctly:** add it to a fixture, or add a fixture and a line in [`fixtures/corpus.json`](fixtures/corpus.json). Every surface's tests run over that list: the JSON, the text output, the RPC and the page in a real browser.
- **A state a repository can be in:** add a row to the table in [`crates/rw-cli/tests/states.rs`](crates/rw-cli/tests/states.rs). Every row is also held to "RW leaves the repository byte for byte as it found it".
- **A rule that holds for any input:** state it under "Invariants" in the Bible and check it with a property test, in [`crates/rw-core/tests/invariants.rs`](crates/rw-core/tests/invariants.rs) or [`web/src/invariants.test.ts`](web/src/invariants.test.ts).
- **Every fix lands with the case that fails without it.**

A golden file only says that nothing changed. Whether the hunks are right is checked by second opinions that share no code with RW ([`crates/rw-core/tests/second_opinions.rs`](crates/rw-core/tests/second_opinions.rs)): the hunks applied to the old content, `git apply`, and a second implementation of the hunk-ID encoding. They need `node`, which `mise` provides, so run the tests with `mise run test`.

## Tests that pin output

- **Golden hunks** live in `fixtures/*/golden/`. See [`fixtures/README.md`](fixtures/README.md) and the next section before touching one.
- **Snapshots** of the CLI's output live in `crates/rw-cli/tests/snapshots/`. When you mean to change the output, run the tests, then accept the new snapshots with `cargo insta review` and commit them.
- **Generated files**: `crates/rw-protocol/schema/` and `web/src/protocol/` are generated from the Rust types in `crates/rw-protocol`. Edit the types, run `mise run gen`, and commit the result.

## Working on the web app

The app in `web/` is embedded in the `rw` binary at build time. For quick changes to the page, run a server and point Vite's dev server at it:

```sh
cargo run -p rw-cli -- serve --port 4100
RW_DEV_SERVER=http://127.0.0.1:4100 pnpm --filter @review-wrangler/web dev
```

Then open the link `rw serve` printed, with its address replaced by the dev server's. Before you commit, run `mise run build` and look at the page as `rw serve` itself serves it: the dev server does not send RW's Content Security Policy.

## Hunk identity is a contract

Hunk IDs name changes in maps and ledgers, so they must come out the same on every machine. The golden corpus under [`fixtures/`](fixtures/) pins them. If a change alters a golden ID, that is a new hunk format: it needs a decision in the Bible (see D-12), not just an updated golden file.

## Conduct

Everyone taking part is expected to follow the [code of conduct](CODE_OF_CONDUCT.md).
