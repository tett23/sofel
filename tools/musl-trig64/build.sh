#!/bin/sh
# Usage: build.sh OUTPUT
# Builds hash.c with musl 1.2.6's f64 sin, cos and tan (root ADR 0201).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
objects=$out.objects
mkdir -p "$objects"

flags="-std=c11 -O2 -ffp-contract=off -Dhidden= -fno-builtin
  -Dsin=musl_sin -Dcos=musl_cos -Dtan=musl_tan -Dscalbn=musl_scalbn"

for name in sin cos tan __sin __cos __tan __rem_pio2 __rem_pio2_large scalbn; do
  # shellcheck disable=SC2086
  "${CC:-cc}" $flags -I "$here/musl" -c "$here/musl/$name.c" -o "$objects/$name.o"
done
"${CC:-cc}" -std=c11 -O2 -ffp-contract=off -fno-builtin -c "$here/hash.c" \
  -o "$objects/hash.o"
"${CC:-cc}" "$objects/hash.o" "$objects/sin.o" "$objects/cos.o" "$objects/tan.o" \
  "$objects/__sin.o" "$objects/__cos.o" "$objects/__tan.o" \
  "$objects/__rem_pio2.o" "$objects/__rem_pio2_large.o" "$objects/scalbn.o" \
  -lm -o "$out"
