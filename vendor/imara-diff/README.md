# RW's copy of imara-diff

This is [imara-diff](https://github.com/pascalkuthe/imara-diff) 0.2.0 by Pascal Kuthe, licensed under Apache-2.0 (see `LICENSE`), with one fix. RW computes every diff with it.

## Why RW carries a copy

A hunk's ID depends on exactly which lines the diff library reports as changed (D-12 in `docs/bible.md`). So RW can never simply take a new version: any change in the library's output is a new hunk format. The Bible pinned version 0.2.0 for that reason.

0.2.0 has a defect. A step in its Myers fallback, `should_prune_common_line`, is meant to look back 100 lines and looks back to line 100 of the file instead. On a large file made of a few repeated lines, the time grows with the square of the file's length: 120,000 lines took 19 seconds, and a few megabytes would take hours. A pull request from a stranger could hold such a file.

The author fixed it upstream in commit [`f02e46a`](https://github.com/pascalkuthe/imara-diff/commit/f02e46a737c43c0d9c65a42e5e08046bd10fd739), but no release holds the fix. With it, the same 120,000 lines take a quarter of a second.

## What is here

| Path | Contents |
| --- | --- |
| `src/` | The source of the 0.2.0 package from crates.io, with the change below |
| `plots/` | Two images the library's documentation includes |
| `LICENSE` | Its licence, unchanged |
| `Cargo.toml`, `rustfmt.toml` | Written for this copy |

The package's SHA-256 on crates.io is `2f01d462f766df78ab820dd06f5eb700233c51f0f4c2e846520eaf4ba6aa5c5c`.

## What was changed

One file, `src/myers/preprocess.rs`, by applying the upstream commit:

- The backward scan in `should_prune_common_line` starts at `pos.saturating_sub(WINDOW_SIZE)`.
- The commit's regression test is added at the end of the file.
- A comment at the top of the file says it was changed, as the licence asks.

To check, compare `src/` with the unpacked 0.2.0 package: that file is the only difference.

## What the change does to hunk IDs

The fix can change the diff of a file only where the old code looked outside its window, which takes a long run of very common lines. When the copy was made, every hunk ID in `fixtures/*/golden/` and in the real pull requests of `fixtures/real/manifest.json` came out the same with and without it.

## Changing this copy

Don't, without a decision in the Bible. Any change to what it outputs is a new hunk format (D-12). The golden corpus and the real pull requests are the check: if one ID moves, the change needs a format version.

The library's own tests run with `cargo test` in this directory. Two of them, `hand_checked_udiffs` and `complex_diffs`, read data files that the published package leaves out, and fail here for that reason alone.
