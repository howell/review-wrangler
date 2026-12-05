# shellcheck shell=bash
# Shared setup for fixture repositories. A fixture's build.sh sources this file.
#
# Every fixture must come out identical on any machine: same file bytes, same
# commit IDs. So nothing from the machine's git configuration may leak in, and
# the author, committer and dates are fixed. Stick to POSIX tools and bash 3.2,
# which is what macOS ships.

set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <destination directory>" >&2
  exit 2
fi
# The destination, for the fixture script to pass to fx_init.
# shellcheck disable=SC2034
FX_DEST="$1"

export GIT_CONFIG_GLOBAL=/dev/null
export GIT_CONFIG_SYSTEM=/dev/null
export GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME="RW Fixture"
export GIT_AUTHOR_EMAIL="fixture@review-wrangler.invalid"
export GIT_COMMITTER_NAME="RW Fixture"
export GIT_COMMITTER_EMAIL="fixture@review-wrangler.invalid"
export TZ=UTC
export LC_ALL=C
# Nothing else of the caller's git environment may leak in. A git hook, for
# one, sets GIT_DIR and GIT_INDEX_FILE, and a fixture built under them would
# write into the caller's own repository.
for fx_variable in $(env | sed -n 's/^\(GIT_[A-Za-z0-9_]*\)=.*/\1/p'); do
  case "$fx_variable" in
    GIT_CONFIG_GLOBAL | GIT_CONFIG_SYSTEM | GIT_CONFIG_NOSYSTEM) ;;
    GIT_AUTHOR_NAME | GIT_AUTHOR_EMAIL | GIT_COMMITTER_NAME | GIT_COMMITTER_EMAIL) ;;
    *) unset "$fx_variable" ;;
  esac
done
unset fx_variable

# 2023-11-14T22:13:20Z. Each commit is one minute after the last.
FX_CLOCK=1700000000

# fx_init <dir>: create a repository and enter it.
fx_init() {
  mkdir -p "$1"
  cd "$1"
  git init --quiet --initial-branch=main .
  # Pin every setting that changes what `git add` stores, so that tests which
  # run git without this file's environment still see the same repository.
  git config core.autocrlf false
  git config core.safecrlf false
  git config core.fileMode true
  git config core.symlinks true
  git config core.excludesFile /dev/null
  git config core.attributesFile /dev/null
  git config commit.gpgsign false
  git config tag.gpgsign false
  git config gc.auto 0
}

# fx_commit <message>: stage everything and commit, one minute after the last commit.
fx_commit() {
  FX_CLOCK=$((FX_CLOCK + 60))
  git add --all
  GIT_AUTHOR_DATE="$FX_CLOCK +0000" GIT_COMMITTER_DATE="$FX_CLOCK +0000" \
    git commit --quiet --allow-empty -m "$1"
}

# fx_lines <first> <last> [prefix]: print "<prefix> <n>" for each n, LF-terminated.
fx_lines() {
  local n="$1" prefix="${3:-line}"
  while [ "$n" -le "$2" ]; do
    printf '%s %d\n' "$prefix" "$n"
    n=$((n + 1))
  done
}

# The next four build a commit through the index alone, with no files in the
# working tree. Use them for entries a filesystem might refuse or alter as
# files: names that are not UTF-8, symbolic links, submodules, exact modes.

# fx_put <mode> <path>: store standard input as a blob at <path> in the index.
fx_put() {
  local blob
  blob=$(git hash-object -w --stdin)
  git update-index --add --cacheinfo "$1,$blob,$2"
}

# fx_gitlink <path> <commit id>: record a submodule at <path> in the index.
fx_gitlink() {
  git update-index --add --cacheinfo "160000,$2,$1"
}

# fx_drop <path>: remove <path> from the index.
fx_drop() {
  git update-index --force-remove -- "$1"
}

# fx_commit_index <message>: commit the index as it stands, one minute after
# the last commit. Unlike fx_commit it stages nothing from the working tree.
fx_commit_index() {
  FX_CLOCK=$((FX_CLOCK + 60))
  GIT_AUTHOR_DATE="$FX_CLOCK +0000" GIT_COMMITTER_DATE="$FX_CLOCK +0000" \
    git commit --quiet --allow-empty -m "$1"
}
