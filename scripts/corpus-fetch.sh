#!/usr/bin/env bash
# Downloads the corpus of real pull requests (fixtures/real/manifest.json) from
# its mirror into target/corpus/mirror.git, or into $RW_CORPUS_DIR.
#
# Running it again fetches only what is new. It then checks that every commit
# the manifest names is present.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/fixtures/real/manifest.json"
dir="${RW_CORPUS_DIR:-$root/target/corpus/mirror.git}"
mirror="$(sed -n 's/^  "mirror": "\(.*\)",$/\1/p' "$manifest")"
if [ -z "$mirror" ]; then
  echo "cannot find the mirror's address in $manifest" >&2
  exit 1
fi

if [ ! -d "$dir" ]; then
  git init --quiet --bare "$dir"
fi
# The machine's own git settings have no say here, as in the fixtures.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
git -C "$dir" fetch --quiet --force "$mirror" 'refs/tags/*:refs/tags/*'

missing=0
for commit in $(grep -oE '"[0-9a-f]{40}"' "$manifest" | tr -d '"' | sort -u); do
  if ! git -C "$dir" cat-file -e "$commit^{commit}" 2>/dev/null; then
    echo "the mirror does not hold $commit, which the manifest names" >&2
    missing=$((missing + 1))
  fi
done
if [ "$missing" -gt 0 ]; then
  echo "$missing commit(s) missing. Were new cases added without their tags being pushed to the mirror?" >&2
  exit 1
fi
echo "The corpus of real pull requests is in $dir."
