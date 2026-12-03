#!/usr/bin/env bash
# Renames, copies and moved code.
#
#   src/alpha.txt        -> src/renamed/alpha.txt   pure rename
#   src/beta.txt         -> src/beta_v2.txt         rename with edits: 3 of 20 lines change
#   src/gamma.txt        -> src/gamma_rewrite.txt   under 50% similar: a delete and an add
#   lib/shared.txt       edited; lib/shared_copy.txt copies its old content, with edits
#   lib/exact_copy.txt   an unedited copy of lib/shared.txt's old content
#   moved_within.txt     a block moved from the top of the file to the bottom
#   docs/guide.md        a block cut out and pasted into the new docs/appendix.md
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

mkdir -p src lib docs
fx_lines 1 20 alpha > src/alpha.txt
fx_lines 1 20 beta > src/beta.txt
fx_lines 1 12 gamma > src/gamma.txt
fx_lines 1 20 shared > lib/shared.txt
{
  printf 'fn helper() {\n    setup();\n    run();\n    teardown();\n}\n\n'
  fx_lines 1 14 body
} > moved_within.txt
{
  fx_lines 1 10 intro
  printf '## Appendix\n\nThe long explanation.\nIt has three lines.\nThis is the third.\n\n'
  fx_lines 1 14 guide
} > docs/guide.md
fx_commit "base"
git tag fixture-base

# Pure rename.
mkdir -p src/renamed
git mv src/alpha.txt src/renamed/alpha.txt

# Rename with edits: 3 of 20 lines change.
git mv src/beta.txt src/beta_v2.txt
{
  fx_lines 1 4 beta
  printf 'beta five, edited\n'
  fx_lines 6 11 beta
  printf 'beta twelve, edited\nbeta thirteen, edited\n'
  fx_lines 14 20 beta
} > src/beta_v2.txt

# Too different to be a rename: only 2 of 12 lines survive.
git rm --quiet src/gamma.txt
{
  fx_lines 1 2 gamma
  fx_lines 1 10 rewritten
} > src/gamma_rewrite.txt

# A copy with edits, whose source is itself edited; and an exact copy.
cp lib/shared.txt lib/exact_copy.txt
{
  fx_lines 1 17 shared
  printf 'copy eighteen\ncopy nineteen\n'
  fx_lines 20 20 shared
} > lib/shared_copy.txt
{
  printf 'shared one, edited\n'
  fx_lines 2 20 shared
} > lib/shared.txt

# Moved within a file.
{
  fx_lines 1 14 body
  printf '\nfn helper() {\n    setup();\n    run();\n    teardown();\n}\n'
} > moved_within.txt

# Moved across files.
{
  fx_lines 1 10 intro
  fx_lines 1 14 guide
} > docs/guide.md
printf '## Appendix\n\nThe long explanation.\nIt has three lines.\nThis is the third.\n' > docs/appendix.md

fx_commit "head"
git tag fixture-head
