#!/usr/bin/env bash
# The mutation report (docs/bible.md, "Testing RW itself" → Mutation testing).
# cargo-mutants alters the Rust code a change touched, one alteration at a
# time, runs the tests against each, and lists every alteration that no test
# noticed.
#
# Usage: scripts/mutants.sh [base]
#
# The change is what HEAD holds that `base` does not; `base` is `main` when
# not given. The report is printed as markdown, and mutants.out/ holds the
# detail of every alteration. The report is not a check: this ends well
# whatever it lists, and fails only when it could not be made.
#
# It alters the source files where they are, and puts each back before the
# next, which is far quicker than building a copy of the tree. So it starts
# only from a clean working tree. Do not edit, commit or run tests meanwhile.
#
# $RW_MUTANTS_MINUTES stops it after that many minutes, and the report then
# says how many alterations were not reached. CI sets it.
#
# The report means something only when the tests pass with nothing altered:
# a test that fails anyway makes every alteration look noticed. cargo-mutants
# checks that first, but only for the crates it alters.
#
# cargo-mutants, at the version named below, is built into target/tools/ the
# first time.
set -euo pipefail

cargo_mutants="27.1.0"
base="${1:-main}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if [ -n "$(git status --porcelain)" ]; then
  echo "The working tree has changes that are not committed. Commit them or put them aside first:" >&2
  echo "this alters source files where they are, and needs to tell its own changes from yours." >&2
  exit 1
fi

# What an earlier run left is cleared first. cargo-mutants writes nothing
# when it finds nothing to alter, and the report must be of this run.
out="$root/mutants.out"
rm -rf "$out"
report() {
  node "$root/scripts/mutants-report.mjs" "$out" "$@" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
}

# Nothing to alter is the usual case for a change to documents or the page,
# and needs no build to find out.
diff="$(mktemp)"
trap 'rm -f "$diff"' EXIT
git diff "$base...HEAD" -- '*.rs' > "$diff"
if [ ! -s "$diff" ]; then
  report --no-rust
  exit 0
fi

cargo install --quiet --locked --root target/tools "cargo-mutants@$cargo_mutants"
export PATH="$root/target/tools/bin:$PATH"

# Altering in place leaves cargo-mutants unable to set a time limit from how
# long the tests usually take, so it is given one: several times what the
# whole suite takes on a slow machine.
cargo mutants --in-place --in-diff "$diff" --no-shuffle --timeout 300 --output "$root" &
running=$!
watcher=
if [ -n "${RW_MUTANTS_MINUTES:-}" ]; then
  # cargo-mutants ends a run it is told to end by putting the file it was
  # altering back, and leaves its lists as far as they went.
  (
    sleep "$((RW_MUTANTS_MINUTES * 60))"
    kill -TERM "$running"
  ) 2> /dev/null &
  watcher=$!
fi
status=0
wait "$running" || status=$?
flags=()
if [ -n "$watcher" ]; then
  if kill -0 "$watcher" 2>/dev/null; then
    # Still waiting, so the run ended inside its time. Its sleep goes with it.
    pkill -P "$watcher" 2> /dev/null || true
    kill "$watcher" 2> /dev/null || true
    wait "$watcher" 2> /dev/null || true
  else
    flags=(--stopped)
  fi
fi

# An alteration left behind by a run that was stopped is put back. Each one
# carries cargo-mutants' own mark, so nothing else is touched.
left="$(git grep -l 'changed by cargo-mutants' -- '*.rs' || true)"
if [ -n "$left" ]; then
  echo "$left" | xargs git restore --worktree --
  echo "Put back what cargo-mutants had left altered: $left" >&2
fi

# 0: every alteration was noticed. 2: some were not. 3: some ran out of time.
# Each of those is a report. Anything else is a run that could not be made,
# unless it was this script that stopped it.
case "$status" in
  0 | 2 | 3) report "${flags[@]+"${flags[@]}"}" ;;
  *)
    if [ "${#flags[@]}" -gt 0 ]; then
      report --stopped
    else
      echo "cargo-mutants could not make the report (exit status $status)." >&2
      echo "Status 4 means the tests fail before anything is altered." >&2
      exit "$status"
    fi
    ;;
esac
