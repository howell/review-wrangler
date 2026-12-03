#!/usr/bin/env bash
# Whitespace is never ignored: a formatting-only change is still a hunk.
#
#   indent.txt     a block wrapped in an `if`, so five lines gain four spaces
#   tabs.txt       tabs become spaces
#   trailing.txt   trailing spaces added to one line and removed from another
#   blank.txt      a blank line added in one place and removed in another
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

printf 'fn main() {\n    one();\n    two();\n    three();\n    four();\n    five();\n}\n' > indent.txt
printf 'start\n\tfirst\n\t\tsecond\n\tthird\nend\n' > tabs.txt
printf 'keep\nadd trailing\nkeep\nremove trailing   \nkeep\n' > trailing.txt
{
  fx_lines 1 4 top
  printf '\n'
  fx_lines 5 16 middle
  fx_lines 17 20 bottom
} > blank.txt
fx_commit "base"
git tag fixture-base

printf 'fn main() {\n    if ready() {\n        one();\n        two();\n        three();\n        four();\n        five();\n    }\n}\n' > indent.txt
printf 'start\n    first\n        second\n    third\nend\n' > tabs.txt
printf 'keep\nadd trailing  \nkeep\nremove trailing\nkeep\n' > trailing.txt
{
  fx_lines 1 4 top
  fx_lines 5 16 middle
  printf '\n'
  fx_lines 17 20 bottom
} > blank.txt
fx_commit "head"
git tag fixture-head
