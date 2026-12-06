#!/usr/bin/env bash
# Files at and past the size limit (Specifications → Hunk identity, "Files too
# large to diff"): over 500,000 lines, or over 50 MiB.
#
#   long.txt     grows to 500,001 lines: one too many, so it has no line diff
#   limit.txt    500,000 lines on both sides, the last one changed: diffed as usual
#   huge.dat     grows to one byte over 50 MiB: RW never reads it
#
# The commits are built through the index, so nothing this large is written
# to the working tree.
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

# --- base ---------------------------------------------------------------
seq 1 500000 | fx_put 100644 long.txt
seq 1 500000 | fx_put 100644 limit.txt
printf 'small\n' | fx_put 100644 huge.dat
fx_commit_index "base"
git tag fixture-base

# --- head ---------------------------------------------------------------
seq 1 500001 | fx_put 100644 long.txt
{
  seq 1 499999
  printf 'the last line, changed\n'
} | fx_put 100644 limit.txt
# 50 MiB is 52,428,800 bytes.
head -c 52428801 /dev/zero | tr '\0' 'a' | fx_put 100644 huge.dat
fx_commit_index "head"
git tag fixture-head
