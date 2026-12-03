#!/usr/bin/env bash
# Checks that every commit in a revision range carries a Signed-off-by line
# matching its author (the DCO, see CONTRIBUTING.md and D-03).
#
# Usage: scripts/dco-check.sh <rev-range>      e.g. main..HEAD, or HEAD for all history
set -euo pipefail

range="${1:?usage: dco-check.sh <rev-range>}"
checked=0
missing=0

while IFS= read -r sha; do
  checked=$((checked + 1))
  author="$(git log -1 --format='%an <%ae>' "$sha" | tr '[:upper:]' '[:lower:]')"
  signoffs="$(git log -1 --format='%(trailers:key=Signed-off-by,valueonly)' "$sha" | tr '[:upper:]' '[:lower:]')"
  if ! grep -Fxq -- "$author" <<<"$signoffs"; then
    missing=$((missing + 1))
    subject="$(git log -1 --format='%h %s' "$sha")"
    echo "missing sign-off: $subject" >&2
    echo "  expected a line: Signed-off-by: $(git log -1 --format='%an <%ae>' "$sha")" >&2
  fi
done < <(git rev-list --no-merges "$range")

if [ "$missing" -gt 0 ]; then
  echo "$missing of $checked commits lack a matching Signed-off-by line." >&2
  echo "Fix with: git commit --amend -s   (or: git rebase --signoff <base>)" >&2
  exit 1
fi
echo "All $checked commits are signed off."
