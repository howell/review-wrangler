#!/usr/bin/env bash
# A working tree with uncommitted changes, for the working-tree subject.
#
#   tracked.txt      edited, not staged
#   staged.txt       edited and staged
#   both.txt         staged, then edited again: the working tree's version counts
#   removed.txt      deleted from the working tree
#   untracked.txt    new and untracked: included
#   new/staged.txt   new and staged: included
#   ignored.log      matches .gitignore: left out
#   build/           ignored directory: left out
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

printf '*.log\nbuild/\n' > .gitignore
fx_lines 1 6 tracked > tracked.txt
fx_lines 1 6 staged > staged.txt
fx_lines 1 6 both > both.txt
fx_lines 1 3 removed > removed.txt
fx_commit "base"

{
  fx_lines 1 2 tracked
  printf 'tracked three, edited\n'
  fx_lines 4 6 tracked
} > tracked.txt

{
  fx_lines 1 5 staged
  printf 'staged six, edited\n'
} > staged.txt
git add staged.txt

printf 'both, as staged\n' > both.txt
git add both.txt
printf 'both, as on disk\n' > both.txt

rm removed.txt
printf 'brand new\n' > untracked.txt
mkdir -p new build
printf 'new and staged\n' > new/staged.txt
git add new/staged.txt
printf 'noise\n' > ignored.log
printf 'artifact\n' > build/output.txt
