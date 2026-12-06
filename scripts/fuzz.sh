#!/usr/bin/env bash
# Fuzzes what RW does with a map (docs/bible.md, "Testing RW itself" → Fuzzing).
#
# Usage: scripts/fuzz.sh [seconds]      One minute when no time is given.
#
# libFuzzer needs a nightly compiler, which nothing else in RW does. This
# installs the one named below beside the pinned toolchain. It changes nothing
# about which compiler builds RW. cargo-fuzz, at the version named below, is
# built into target/tools/ the first time.
#
# An input that breaks a promise is left in fuzz/artifacts/map/, and the
# fuzzer prints how to run it again. To keep it for good, add it to the
# conformance suite as a case: see spec/conformance/README.md.
set -euo pipefail

nightly="nightly-2026-12-01"
cargo_fuzz="0.13.2"
seconds="${1:-60}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

rustup toolchain install "$nightly" --profile minimal --no-self-update
cargo install --quiet --locked --root target/tools "cargo-fuzz@$cargo_fuzz"
export PATH="$root/target/tools/bin:$PATH"

# What the fuzzer starts from is written out of the conformance suite each
# time, by the pinned compiler. What earlier runs found stays in the corpus.
corpus=fuzz/corpus/map
dictionary=fuzz/corpus/map.dict
cargo run --quiet --locked --manifest-path fuzz/Cargo.toml --example seeds -- "$corpus" "$dictionary"

# A map may be 16 MiB, but no rule needs a long one to be reached, and short
# inputs are tried far more often. An input that takes ten seconds is a fault.
cargo "+$nightly" fuzz run --fuzz-dir fuzz map "$corpus" -- \
  -dict="$dictionary" -max_len=65536 -timeout=10 -max_total_time="$seconds"
