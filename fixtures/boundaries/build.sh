#!/usr/bin/env bash
# Hunk boundaries, and changes that have no changed lines.
#
#   gap6.txt            two edits 6 unchanged lines apart: one hunk
#   gap7.txt            two edits 7 unchanged lines apart: two hunks
#   first_line.txt      an edit on the first line
#   last_line.txt       an edit on the last line
#   empty_added.txt     an empty file added
#   empty_deleted.txt   an empty file deleted
#   mode.sh             made executable, content unchanged
#   edit_and_mode.sh    made executable and edited
#   link                a symbolic link pointed somewhere else
#   latin1.txt          text that is not valid UTF-8
#   unicode/héllo wörld.txt   a path with non-ASCII characters and a space
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

# gap_file <n>: two marked lines with <n> unchanged lines between them.
gap_file() {
  fx_lines 1 5 before
  printf '%s\n' "$2"
  fx_lines 1 "$1" between
  printf '%s\n' "$3"
  fx_lines 1 5 after
}

gap_file 6 'first: old' 'second: old' > gap6.txt
gap_file 7 'first: old' 'second: old' > gap7.txt
fx_lines 1 8 row > first_line.txt
fx_lines 1 8 row > last_line.txt
: > empty_deleted.txt
printf '#!/bin/sh\necho run\n' > mode.sh
printf '#!/bin/sh\necho old\n' > edit_and_mode.sh
ln -s gap6.txt link
printf 'caf\351\nna\357ve\nplain\n' > latin1.txt
mkdir -p unicode
# "héllo wörld.txt" in UTF-8, precomposed (NFC), spelled out in octal.
unicode_name="$(printf 'unicode/h\303\251llo w\303\266rld.txt')"
fx_lines 1 3 unicode > "$unicode_name"
fx_commit "base"
git tag fixture-base

gap_file 6 'first: new' 'second: new' > gap6.txt
gap_file 7 'first: new' 'second: new' > gap7.txt
{
  printf 'row one, edited\n'
  fx_lines 2 8 row
} > first_line.txt
{
  fx_lines 1 7 row
  printf 'row eight, edited\n'
} > last_line.txt
: > empty_added.txt
git rm --quiet empty_deleted.txt
printf '#!/bin/sh\necho new\n' > edit_and_mode.sh
rm link
ln -s gap7.txt link
printf 'caf\351\nna\357ve, edited\nplain\n' > latin1.txt
{
  fx_lines 1 3 unicode
  printf 'unicode 4\n'
} > "$unicode_name"
chmod +x mode.sh edit_and_mode.sh
fx_commit "head"
git tag fixture-head
