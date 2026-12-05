#!/bin/sh
# ADR 0147 I1 and I2: reference cache keys follow the build inputs.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"

mkdir -p scripts tools/ft-dump tools/hb-dump .github/workflows
cp "$root/scripts/build-ci-reference-tools.sh" scripts/
cp "$root"/tools/ft-dump/build.sh "$root"/tools/ft-dump/ft-dump.c \
    "$root"/tools/ft-dump/ftmodule.h "$root"/tools/ft-dump/psrandom.c tools/ft-dump/
cp "$root"/tools/hb-dump/build.sh "$root"/tools/hb-dump/hb-dump.cc tools/hb-dump/
cp "$root"/tools/variation-sample.h tools/
cp "$root/testdata.lock" .

key() {
    sh scripts/build-ci-reference-tools.sh --cache-inputs
}

original=$(key)
printf '# description of an unrelated job\n' > .github/workflows/ci.yml
test "$(key)" = "$original"

for input in scripts/build-ci-reference-tools.sh tools/ft-dump/build.sh \
    tools/ft-dump/ft-dump.c tools/ft-dump/ftmodule.h tools/ft-dump/psrandom.c \
    tools/hb-dump/build.sh tools/hb-dump/hb-dump.cc tools/variation-sample.h; do
    cp "$input" saved
    printf '\n' >> "$input"
    test "$(key)" != "$original"
    mv saved "$input"
done

for reference in freetype harfbuzz; do
    awk -v reference="$reference" '$1 == reference { $3 = "other" } { print }' \
        "$root/testdata.lock" > testdata.lock
    test "$(key)" != "$original"
done
cp "$root/testdata.lock" .
test "$(ImageVersion="${ImageVersion:-}-other" key)" != "$original"
test "$(key)" = "$original"
echo 'ADR 0147 I1 and I2: reference cache keys follow the build inputs'
