#!/usr/bin/env bash
# Line endings are compared byte for byte.
#
#   windows.txt        CRLF throughout; one line edited
#   converted.txt      LF at base, CRLF at head: every line changes
#   mixed.txt          one CRLF line becomes LF
#   gains_newline.txt  the final newline is added
#   loses_newline.txt  the final newline is removed
#   lone_cr.txt        bare CR is not a line ending
# shellcheck source-path=SCRIPTDIR source=../lib.sh
. "$(dirname "$0")/../lib.sh"
fx_init "$FX_DEST"

printf 'one\r\ntwo\r\nthree\r\nfour\r\nfive\r\n' > windows.txt
printf 'one\ntwo\nthree\n' > converted.txt
printf 'unix\nwindows\r\nunix again\n' > mixed.txt
printf 'first\nlast' > gains_newline.txt
printf 'first\nlast\n' > loses_newline.txt
printf 'a\rb\rc\nnext\n' > lone_cr.txt
fx_commit "base"
git tag fixture-base

printf 'one\r\ntwo\r\nTHREE\r\nfour\r\nfive\r\n' > windows.txt
printf 'one\r\ntwo\r\nthree\r\n' > converted.txt
printf 'unix\nwindows\nunix again\n' > mixed.txt
printf 'first\nlast\n' > gains_newline.txt
printf 'first\nlast' > loses_newline.txt
printf 'a\rB\rc\nnext\n' > lone_cr.txt
fx_commit "head"
git tag fixture-head
