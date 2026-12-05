#!/usr/bin/env bash
# Checks that every commit in a revision range carries a Signed-off-by line
# matching its author (the DCO, see CONTRIBUTING.md and D-03).
#
# A merge commit needs no sign-off when it adds nothing of its own: when its
# tree is exactly what merging its two parents gives. A merge that resolved a
# conflict, or that carries a change neither parent has, is checked like any
# other commit.
#
# Usage: scripts/dco-check.sh <rev-range>      e.g. main..HEAD, or HEAD for all history
set -euo pipefail

range="${1:?usage: dco-check.sh <rev-range>}"
checked=0
missing=0

# adds_nothing <commit>: true for a two-parent merge whose tree is the plain
# merge of its parents.
adds_nothing() {
  local parents merged
  parents="$(git rev-list --parents -n 1 "$1" | cut -d' ' -f2-)"
  # shellcheck disable=SC2086  # two words, on purpose
  set -- "$1" $parents
  [ "$#" -eq 3 ] || return 1
  merged="$(git merge-tree --write-tree "$2" "$3" 2>/dev/null | head -n 1)" || return 1
  [ "$merged" = "$(git rev-parse "$1^{tree}")" ]
}

while IFS= read -r sha; do
  checked=$((checked + 1))
  if adds_nothing "$sha"; then
    continue
  fi
  author="$(git log -1 --format='%an <%ae>' "$sha" | tr '[:upper:]' '[:lower:]')"
  signoffs="$(git log -1 --format='%(trailers:key=Signed-off-by,valueonly)' "$sha" | tr '[:upper:]' '[:lower:]')"
  if ! grep -Fxq -- "$author" <<<"$signoffs"; then
    missing=$((missing + 1))
    subject="$(git log -1 --format='%h %s' "$sha")"
    echo "missing sign-off: $subject" >&2
    echo "  expected a line: Signed-off-by: $(git log -1 --format='%an <%ae>' "$sha")" >&2
  fi
done < <(git rev-list "$range")

if [ "$checked" -eq 0 ]; then
  echo "No commits in $range. A range with nothing in it is probably the wrong range." >&2
  exit 2
fi
if [ "$missing" -gt 0 ]; then
  echo "$missing of $checked commits lack a matching Signed-off-by line." >&2
  echo "Fix with: git commit --amend -s   (or: git rebase --signoff <base>)" >&2
  exit 1
fi
echo "All $checked commits are signed off."
