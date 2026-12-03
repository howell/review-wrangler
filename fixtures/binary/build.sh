#!/usr/bin/env bash
# Binary files: one hunk each, with no lines.
#
#   logo.bin      modified
#   data.bin   -> assets/data.bin   pure rename of a binary file
#   notes.txt     text at base, binary at head
#   was.bin       binary at base, text at head
#   old.bin       deleted
#   new.bin       added
#   late_nul.txt  a NUL after the first 8000 bytes: still text
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

printf '\211PNG\r\n\032\n\000\000\000\rIHDR-one' > logo.bin
printf 'DATA\000\001\002\003\377\376 payload' > data.bin
printf 'plain notes\nsecond line\n' > notes.txt
printf '\000\000binary before' > was.bin
printf 'OLD\000gone' > old.bin
{
  fx_lines 1 900 padding
  printf 'tail\000tail\n'
} > late_nul.txt
fx_commit "base"
git tag fixture-base

printf '\211PNG\r\n\032\n\000\000\000\rIHDR-two, a little longer' > logo.bin
mkdir -p assets
git mv data.bin assets/data.bin
printf 'notes\000now binary' > notes.txt
printf 'text now\nsecond line\n' > was.bin
git rm --quiet old.bin
printf 'NEW\000arrived' > new.bin
{
  fx_lines 1 900 padding
  printf 'tail\000tail, edited\n'
} > late_nul.txt
fx_commit "head"
git tag fixture-head
