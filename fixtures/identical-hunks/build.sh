#!/usr/bin/env bash
# The same change several times in one file: the occurrence index tells the
# hunks apart.
#
#   handlers.txt   the same one-line edit in three places, and the same
#                  two-line insertion in two more
#   other.txt      the same one-line edit once, in another file
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

# handlers base|head: the file at that revision.
handlers() {
  local block
  for block in 1 2 3; do
    fx_lines 1 10 "filler $block"
    if [ "$1" = base ]; then
      printf '    return None\n'
    else
      printf '    return Some(value)\n'
    fi
  done
  for block in 4 5; do
    fx_lines 1 10 "filler $block"
    if [ "$1" = head ]; then
      printf '    log(value);\n    count += 1;\n'
    fi
  done
  fx_lines 1 5 "filler 6"
}

handlers base > handlers.txt
{
  fx_lines 1 3 other
  printf '    return None\n'
  fx_lines 4 6 other
} > other.txt
fx_commit "base"
git tag fixture-base

handlers head > handlers.txt
{
  fx_lines 1 3 other
  printf '    return Some(value)\n'
  fx_lines 4 6 other
} > other.txt
fx_commit "head"
git tag fixture-head
