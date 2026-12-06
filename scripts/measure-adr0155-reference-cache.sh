#!/bin/sh
# Same-runner comparison for the disposable root ADR 0155/0156 branch.
set -eu
export LC_ALL=C

data=target/testdata
probe=target/adr0155-reference-probe
bin=$probe/bin
before=$probe/before
report=$probe/report

now_ns() { date +%s%N; }

elapsed() {
    started=$(cat "$report/stamp")
    finished=$(now_ns)
    awk -v phase="$1" -v ns="$((finished - started))" \
        'BEGIN { printf "%s\t%.6f\t-\t-\n", phase, ns / 1e9 }' >> "$report/timings.tsv"
}

time_step() {
    step=$1
    shift
    /usr/bin/time -a -o "$report/timings.tsv" -f "$step\t%e\t%U\t%S" "$@"
}

references() {
    mode=$1
    time_step "$mode-color-check" env SOFEL_HB_RASTER_PNG=1 \
        sh tools/hb-raster-reference/check.sh "$data" conformance/color-raster "$bin/color"
    time_step "$mode-atan2f-differences" sh tools/hb-raster-reference/atan2f-changes.sh \
        "$data" "$bin/color-libm" "$bin/color" > "$report/$mode-atan2f.txt"

    fixture=$data/harfbuzz/test/api/fonts/varc-ac00-ac01.ttf
    time_step "$mode-varc-default" "$bin/varc" "$fixture" 0 1,2,3,5,7,8,9 \
        > "$report/$mode-varc-default.txt"
    time_step "$mode-varc-varied" "$bin/varc" "$fixture" 0 1,2,3,5,7,8,9 --variations=wght=500 \
        > "$report/$mode-varc-varied.txt"
    for location in default varied; do
        test "$(grep -c '^glyph ' "$report/$mode-varc-$location.txt")" -eq 7
        grep -q '^M ' "$report/$mode-varc-$location.txt"
    done
}

case "$1" in
    build)
        mkdir -p "$bin" "$before" "$report"
        printf 'phase\twall_s\tuser_s\tsys_s\n' > "$report/timings.tsv"
        {
            git rev-parse HEAD
            printf 'image=%s %s\n' "${ImageOS:-unknown}" "${ImageVersion:-unknown}"
            uname -srm
            cc --version
            c++ --version
            rustc -Vv
            dpkg-query -W libpng-dev zstd
            git -C "$data/harfbuzz" rev-parse HEAD
            git -C "$data/freetype" rev-parse HEAD
        } > "$report/environment.txt"
        time_step build-color env SOFEL_HB_RASTER_PNG=1 \
            sh tools/hb-raster-reference/build.sh "$data/harfbuzz" "$bin/color"
        time_step build-color-libm env SOFEL_HB_RASTER_PNG=1 SOFEL_HB_RASTER_ATAN2F=libm \
            sh tools/hb-raster-reference/build.sh "$data/harfbuzz" "$bin/color-libm"
        time_step build-varc-musl sh tools/hb-varc-reference/build.sh \
            "$data/harfbuzz" "$bin/varc" musl
        time_step build-ft-dump-legacy sh tools/ft-dump/build.sh \
            "$data/freetype" "$RUNNER_TEMP/ft-dump-legacy"
        mkdir -p target/ft-dump
        time_step build-ft-dump-standard env SOFEL_FT_PNG=0 sh tools/ft-dump/build.sh \
            "$data/freetype" target/ft-dump/ft-dump
        sha256sum "$RUNNER_TEMP/ft-dump-legacy" target/ft-dump/ft-dump > "$report/ft-dump.sha256"
        if cmp -s "$RUNNER_TEMP/ft-dump-legacy" target/ft-dump/ft-dump; then
            printf 'standard binary byte-identical\n' > "$report/ft-dump-comparison.txt"
        else
            printf 'standard binary differs\n' > "$report/ft-dump-comparison.txt"
        fi
        pfb=$data/extra-fonts/fonts/cmr10.pfb
        "$RUNNER_TEMP/ft-dump-legacy" --native-hint 16 16 mono "$pfb" > "$report/ft-dump-legacy.txt"
        target/ft-dump/ft-dump --native-hint 16 16 mono "$pfb" > "$report/ft-dump-standard.txt"
        test -s "$report/ft-dump-legacy.txt"
        cmp "$report/ft-dump-legacy.txt" "$report/ft-dump-standard.txt"
        printf 'CMR10 native hint output byte-identical\n' >> "$report/ft-dump-comparison.txt"

        (cd "$bin" && sha256sum color color-libm varc) > "$report/executables.sha256"
        (cd "$bin" && wc -c color color-libm varc) > "$report/executable-sizes.txt"
        references built
        ;;
    stamp)
        now_ns > "$report/stamp"
        ;;
    elapsed)
        elapsed "$2"
        ;;
    stash)
        for mode in color color-libm varc; do
            mv "$bin/$mode" "$before/$mode"
            test ! -e "$bin/$mode"
        done
        ;;
    verify)
        (cd "$bin" && sha256sum -c "../report/executables.sha256")
        for mode in color color-libm varc; do
            cmp "$bin/$mode" "$before/$mode"
        done
        references restored
        for output in atan2f varc-default varc-varied; do
            cmp "$report/built-$output.txt" "$report/restored-$output.txt"
        done
        ;;
    *)
        echo 'expected build, stamp, elapsed, stash or verify' >&2
        exit 2
        ;;
esac
