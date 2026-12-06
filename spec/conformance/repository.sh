#!/usr/bin/env bash
# Builds the repository the conformance maps describe.
#
#   bash spec/conformance/repository.sh <destination directory>
#
# The change under review is from the tag `spec-base` to the tag `spec-head`. The script
# gives the same trees, blobs and commits on any machine: nothing from the
# machine's git configuration is read, and the author and dates are fixed. It
# needs only bash 3.2, git and POSIX tools, and it uses nothing else from this
# repository, so another tool can run it as it is.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <destination directory>" >&2
  exit 2
fi

export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME="RW Conformance" GIT_AUTHOR_EMAIL="conformance@review-wrangler.invalid"
export GIT_COMMITTER_NAME="RW Conformance" GIT_COMMITTER_EMAIL="conformance@review-wrangler.invalid"
export TZ=UTC LC_ALL=C
for variable in $(env | sed -n 's/^\(GIT_[A-Za-z0-9_]*\)=.*/\1/p'); do
  case "$variable" in
    GIT_CONFIG_GLOBAL | GIT_CONFIG_SYSTEM | GIT_CONFIG_NOSYSTEM) ;;
    GIT_AUTHOR_NAME | GIT_AUTHOR_EMAIL | GIT_COMMITTER_NAME | GIT_COMMITTER_EMAIL) ;;
    *) unset "$variable" ;;
  esac
done

mkdir -p "$1"
cd "$1"
git init --quiet --initial-branch=main .
git config core.autocrlf false
git config core.safecrlf false
git config core.fileMode true
git config commit.gpgsign false
git config tag.gpgsign false
git config gc.auto 0

# Every entry goes in through the index, so that a file system which cannot
# hold a name, a mode or a link changes nothing. The working tree stays empty.
put() { # put <mode> <path>: standard input becomes the blob at <path>
  git update-index --add --cacheinfo "$1,$(git hash-object -w --stdin),$2"
}
commit() { # commit <seconds since 1970> <message>
  GIT_AUTHOR_DATE="$1 +0000" GIT_COMMITTER_DATE="$1 +0000" git commit --quiet -m "$2"
}
numbered() { # numbered <first> <last> <word>: "<word> <n>" on each line
  local n="$1"
  while [ "$n" -le "$2" ]; do
    printf '%s %d\n' "$3" "$n"
    n=$((n + 1))
  done
}

# --- base -------------------------------------------------------------------
printf '# Fetcher\n\nFetches a page.\n' | put 100644 README.md
{
  printf 'fn fetch(url) {\n    let page = get(url)\n    return page\n}\n'
  numbered 5 24 filler
  printf 'fn limit() {\n    return 1\n}\n'
} | put 100644 src/fetch.txt
numbered 1 12 moved | put 100644 src/moved.txt
printf '# Old notes\n\nNo longer true.\n' | put 100644 docs/old.md
printf 'echo run\n' | put 100644 run.sh
printf 'first\r\nsecond\r\nthird\r\n' | put 100644 crlf.txt
printf 'caf\351 au lait\nplain\n' | put 100644 latin1.txt
printf 'BIN\000\001\002base' | put 100644 assets/logo.bin
printf 'odd name\n' | put 100644 "$(printf 'notes/caf\351.txt')"
git update-index --add --cacheinfo 160000,1111111111111111111111111111111111111111,vendor/lib
commit 1700000000 "Base"
git tag spec-base

# --- head -------------------------------------------------------------------
# Two hunks far apart in one file.
{
  printf 'fn fetch(url) {\n    let page = retry(3, || get(url))\n    return page\n}\n'
  numbered 5 24 filler
  printf 'fn limit() {\n    return 3\n}\n'
} | put 100644 src/fetch.txt
# A file added.
printf 'fn retry(times, action) {\n    loop {\n        if let Ok(value) = action() {\n            return value\n        }\n    }\n}\n' |
  put 100644 src/retry.txt
# A file deleted.
git update-index --force-remove docs/old.md
# A file renamed and edited.
git update-index --force-remove src/moved.txt
{
  numbered 1 5 moved
  printf 'moved six\n'
  numbered 7 12 moved
} | put 100644 src/renamed.txt
# A mode changed and nothing else.
printf 'echo run\n' | put 100755 run.sh
# A line changed in a file with CRLF endings.
printf 'first\r\nSECOND\r\nthird\r\n' | put 100644 crlf.txt
# A line changed beside one that is not UTF-8.
printf 'caf\351 au lait\nplainer\n' | put 100644 latin1.txt
# A binary file replaced.
printf 'BIN\000\001\002head' | put 100644 assets/logo.bin
# A file whose name is not UTF-8, changed.
printf 'odd name, changed\n' | put 100644 "$(printf 'notes/caf\351.txt')"
# A submodule moved to another commit.
git update-index --add --cacheinfo 160000,2222222222222222222222222222222222222222,vendor/lib
commit 1700000060 "Head"
git tag spec-head
