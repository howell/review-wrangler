#!/usr/bin/env bash
# Downloads the corpus of real pull requests (fixtures/real/manifest.json) from
# its mirror into target/corpus/mirror.git, or into $RW_CORPUS_DIR.
#
# Running it again fetches only what is new. It then checks that every commit
# the manifest names is present.
#
# $RW_CORPUS_MANIFEST names another manifest, which is how this script is tested.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="${RW_CORPUS_MANIFEST:-$root/fixtures/real/manifest.json}"
dir="${RW_CORPUS_DIR:-$root/target/corpus/mirror.git}"
mirror="$(sed -n 's/^  "mirror": "\(.*\)",$/\1/p' "$manifest")"
if [ -z "$mirror" ]; then
  echo "cannot find the mirror's address in $manifest" >&2
  exit 1
fi

# The machine's own git settings have no say here, as in the fixtures.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

# `git init` is safe to repeat, and it is repeated on purpose. A directory can
# be here and not be a repository: a restored build cache leaves an empty one.
mkdir -p "$dir"
git init --quiet --bare "$dir"

# Every command names the repository outright. Given a directory that is not a
# repository, `git -C` uses the repository around it without a word, and that
# one is RW's own checkout.
corpus() {
  git --git-dir="$dir" "$@"
}
corpus fetch --quiet --force "$mirror" 'refs/tags/*:refs/tags/*'

missing=0
for commit in $(grep -oE '"[0-9a-f]{40}"' "$manifest" | tr -d '"' | sort -u); do
  if ! corpus cat-file -e "$commit^{commit}" 2>/dev/null; then
    echo "the mirror does not hold $commit, which the manifest names" >&2
    missing=$((missing + 1))
  fi
done
if [ "$missing" -gt 0 ]; then
  echo "$missing commit(s) missing. Were new cases added without their tags being pushed to the mirror?" >&2
  exit 1
fi
echo "The corpus of real pull requests is in $dir."
