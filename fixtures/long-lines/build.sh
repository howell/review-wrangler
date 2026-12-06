#!/usr/bin/env bash
# Lines too long for a window, of the lengths that prose and tables have.
# A page wraps them; none is long enough to be drawn without highlighting.
#
#   prose.md   two paragraphs, each one line: about 900 characters, and about
#              1,500, which is past the length a page states. A few words
#              change in the middle of each.
#   table.md   a row of a table, about 220 characters, gains some more
#   wide.rs    one line of code of about 640 characters is added
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

# repeat <times> <text>: the text that many times, on one line.
repeat() {
  local count=0
  while [ "$count" -lt "$1" ]; do
    printf '%s' "$2"
    count=$((count + 1))
  done
}

first='A paragraph in a file is one line, however long, and a diff shows it as one. '
second='Each sentence of this one is the same, so that only its middle changes. '
cell='a cell of the table that says a little more than a cell needs to say'

# prose.md <words in the first paragraph> <words in the second>
prose() {
  printf '# Why lines wrap\n\n'
  repeat 6 "$first"
  printf '%s' "$1"
  repeat 5 "$first"
  printf '\n\n'
  repeat 10 "$second"
  printf '%s' "$2"
  repeat 10 "$second"
  printf '\n\nA short line ends it.\n'
}

# table.md <the last cell of the second row>
table() {
  printf '| Kind | What it is | Why it is here |\n| --- | --- | --- |\n'
  printf '| prose | %s | %s | %s |\n' "$cell" "$cell" "$1"
  printf '| code | short | short |\n'
}

prose 'The reader scrolls sideways to reach the end of it. ' 'Here it is cut at the edge of the window. ' > prose.md
table "$cell" > table.md
printf 'fn build() -> Request {\n    Request::new()\n}\n' > wide.rs
fx_commit "base"
git tag fixture-base

prose 'The reader reads it where it wraps, with nothing off to the right. ' 'Here it goes on beneath, on the next row. ' > prose.md
table "$cell, and then goes on to say it once again" > table.md
{
  printf 'fn build() -> Request {\n'
  printf '    Request::new()'
  repeat 12 '.header("x-a-name-of-some-length", "and a value")'
  printf '.timeout(Duration::from_secs(30))\n'
  printf '}\n'
} > wide.rs
fx_commit "head"
git tag fixture-head
