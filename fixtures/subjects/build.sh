#!/usr/bin/env bash
# History for subject resolution: a branch against its merge base, a commit
# range, and a pull request fetched from a remote.
#
#   origin.git   a bare repository standing in for the forge, with
#                refs/pull/7/head
#   work         a clone of it:
#
#     main:     c1 -- c2 -------- c4      (c4 edits shared.txt after the fork)
#                       \
#     feature:           f1 -- f2         (adds feature.txt, edits app.txt)
#
#   Pull request 7 is one commit on top of c2 that edits app.txt differently.
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"

mkdir -p "$FX_DEST"
FX_DEST="$(cd "$FX_DEST" && pwd)"
fx_init "$FX_DEST/work"

fx_lines 1 8 app > app.txt
fx_lines 1 8 shared > shared.txt
fx_commit "c1: start"
printf 'app 9\n' >> app.txt
fx_commit "c2: grow app"

git checkout --quiet -b feature
printf 'the feature\n' > feature.txt
fx_commit "f1: add the feature"
{
  printf 'app 1, edited on feature\n'
  fx_lines 2 9 app
} > app.txt
fx_commit "f2: edit app on feature"

git checkout --quiet -b pr-7 main
{
  fx_lines 1 8 app
  printf 'app 9, edited in the pull request\n'
} > app.txt
fx_commit "pr: edit app in the pull request"

git checkout --quiet main
{
  printf 'shared 1, edited on main\n'
  fx_lines 2 8 shared
} > shared.txt
fx_commit "c4: edit shared on main"

git init --quiet --bare --initial-branch=main "$FX_DEST/origin.git"
git remote add origin "$FX_DEST/origin.git"
git push --quiet origin main feature
git push --quiet origin pr-7:refs/pull/7/head
git branch --quiet -D pr-7
git fetch --quiet origin
git remote set-head origin main
