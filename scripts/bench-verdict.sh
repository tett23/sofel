#!/bin/sh
# Print the rows of a bench-compare.sh record that do not meet a
# comparison condition (ADR 0233).
#
# Usage: sh scripts/bench-verdict.sh <record> <shorter|not-longer>
#
# The rows are the data rows of every table whose last header cell is
# 「判定」. With shorter, a row whose verdict is not 「短い」 is printed; with
# not-longer, a row whose verdict is 「長い」. Each printed line is
# "<column 1> | <column 2>: <verdict> (<B ÷ A − 1>)". When the record has
# no verdict row, the one line 「判定の行が無い」 is printed. The exit code
# is 0 in every case but an unreadable record or a wrong argument.
#
# awk reads the record byte by byte (LC_ALL=C): the awk of macOS in a
# UTF-8 locale takes the table of the environment for a table of verdicts.

set -u

if [ $# -ne 2 ]; then
  echo "usage: sh scripts/bench-verdict.sh <record> <shorter|not-longer>" >&2
  exit 2
fi
record=$1
expect=$2
case $expect in
  shorter | not-longer) ;;
  *)
    echo "bench-verdict: expect is shorter or not-longer: $expect" >&2
    exit 2
    ;;
esac
if [ ! -f "$record" ] || [ ! -r "$record" ]; then
  echo "bench-verdict: cannot read the record: $record" >&2
  exit 1
fi

LC_ALL=C awk -v expect="$expect" '
  function cells(line, out,    n, i, parts) {
    sub(/^[ \t]*\|/, "", line)
    sub(/\|[ \t]*$/, "", line)
    n = split(line, parts, "|")
    for (i = 1; i <= n; i++) {
      out[i] = parts[i]
      gsub(/^[ \t]+|[ \t]+$/, "", out[i])
    }
    return n
  }
  # state 0: outside a verdict table; 1: after its header; 2: in its rows.
  state == 2 && /^[ \t]*\|/ {
    n = cells($0, c)
    rows++
    verdict = c[n]
    change = (changecol > 0 && changecol <= n) ? c[changecol] : "—"
    if ((expect == "shorter" && verdict != "短い") || (expect == "not-longer" && verdict == "長い"))
      printf "%s | %s: %s (%s)\n", c[1], c[2], verdict, change
    next
  }
  state == 1 && /^[ \t]*\|[ \t:|-]+\|[ \t]*$/ { state = 2; next }
  { state = 0 }
  /^[ \t]*\|/ {
    n = cells($0, h)
    if (h[n] == "判定") {
      state = 1
      changecol = 0
      for (i = 1; i <= n; i++) if (h[i] == "B ÷ A − 1") changecol = i
    }
  }
  END { if (rows == 0) print "判定の行が無い" }
' "$record"
