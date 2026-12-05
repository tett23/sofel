#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/raster-hot-paths"
mkdir -p "$out"
raster=crates/sofel-raster/src/lib.rs
git show "05bd908675dd3fb9b45f67d5ee2f336d0e1eecdd:$raster" > "$out/base.rs"
cp "$raster" "$out/trial.rs"
trap 'cp "$out/trial.rs" "$raster"' EXIT
cpu="$(taskset -pc $$ | sed -e 's/.*: //' -e 's/[-,].*//')"
{
    printf 'runner %s %s; pinned CPU %s\n' "$ImageOS" "$ImageVersion" "$cpu"
    git rev-parse HEAD
    lscpu
    rustc --version
    wasmtime --version
    awk '$1 == "freetype" || $1 == "harfbuzz"' testdata.lock
} > "$out/environment.txt"

build() {
    variant=$1
    cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels
    cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels --target wasm32-wasip1
    cp bench/target/release/sofel-bench "$out/bench-$variant"
    cp bench/target/release/raster-pixels "$out/pixels-$variant"
    cp bench/target/wasm32-wasip1/release/sofel-bench.wasm "$out/bench-$variant.wasm"
    cp bench/target/wasm32-wasip1/release/raster-pixels.wasm "$out/pixels-$variant.wasm"
}
build B
cp "$out/base.rs" "$raster"
build A
cp "$out/trial.rs" "$raster"
for platform in native wasm; do
    for side in A B; do
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/pixels-$side" > "$out/pixels-$side.dump"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata "$out/pixels-$side.wasm" > "$out/pixels-$side.dump"
        fi
    done
    cmp "$out/pixels-A.dump" "$out/pixels-B.dump"
    printf '%s: %s byte comparison passed\n' "$platform" "$(wc -c < "$out/pixels-A.dump")" >> "$out/pixels.txt"
    shasum -a 256 "$out/pixels-A.dump" "$out/pixels-B.dump" >> "$out/pixels.txt"
    rm "$out/pixels-A.dump" "$out/pixels-B.dump"
    round=0
    if [ "$platform" = native ]; then order='A B B A B A A B'; else order='A B B A'; fi
    for side in $order; do
        round=$((round+1))
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/bench-$side" --filter ADR0128-raster > "$out/$platform-$round-$side.log" 2>&1
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata "$out/bench-$side.wasm" --filter ADR0128-raster > "$out/$platform-$round-$side.log" 2>&1
        fi
        rows=$(grep -E '^\| raster (12|24|48|96)px \|' "$out/$platform-$round-$side.log")
        test "$(printf '%s\n' "$rows" | wc -l)" -eq 12
        printf '\n%s %s-%s\n%s\n' "$platform" "$round" "$side" "$rows" >> "$out/results.txt"
    done
done
for side in A B; do
    nm -S -n -C "$out/bench-$side" |
        awk '/sofel_raster.*(sweep_|render_|add_samples)/' > "$out/symbols-$side.txt"
    objdump -d -C --no-addresses --no-show-raw-insn "$out/bench-$side" |
        awk '/^[[:xdigit:]]*[[:space:]]*<.*>:[[:space:]]*$/ { raster = /sofel_raster.*(sweep_|render_|add_samples)/ } raster' > "$out/sweep-assembly-$side.txt"
done
rm "$out"/bench-[AB] "$out"/bench-[AB].wasm "$out"/pixels-[AB] "$out"/pixels-[AB].wasm
cat "$out/results.txt"

# Instrument separate binaries after the uninstrumented A/B comparison.
pixel_source=bench/src/bin/raster-pixels.rs
cp "$pixel_source" "$out/pixels.rs"
trap 'cp "$out/trial.rs" "$raster"; cp "$out/pixels.rs" "$pixel_source"' EXIT
profile_stage() {
    probe_source=$1
    stage_log=$2
    awk '
/^extern crate alloc;/ {
    print
    print "extern crate std;"
    print "use core::sync::atomic::{AtomicU64, Ordering::Relaxed};"
    print "use std::time::Instant;"
    print "static STAGES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];"
    print "#[doc(hidden)]"
    print "pub fn take_probe_stage_times() -> [u64; 4] {"
    print "    core::array::from_fn(|i| STAGES[i].swap(0, Relaxed))"
    print "}"
    next
}
/let sw = w.saturating_mul/ {
    active = 1
    print "        let mut ns = [0u64; 4];"
    print "        let mut stamp = Instant::now();"
}
active && /^            for c in &self.commands/ {
    print "            ns[0] += stamp.elapsed().as_nanos() as u64;"
    print "            stamp = Instant::now();"
}
active && /^            if self.reference/ && commands {
    print "            ns[1] += stamp.elapsed().as_nanos() as u64;"
    print "            stamp = Instant::now();"
}
active && /^            for c in &self.commands/ { commands = 1 }
active && /^            y0 = y1;/ {
    print "            ns[2] += stamp.elapsed().as_nanos() as u64;"
    print "            stamp = Instant::now();"
    commands = 0
}
active && /^    }/ {
    print "        ns[3] += stamp.elapsed().as_nanos() as u64;"
    print "        for (total, value) in STAGES.iter().zip(ns) {"
    print "            total.fetch_add(value, Relaxed);"
    print "        }"
    active = 0
}
{ print }
' "$probe_source" > "$raster"
    awk '
/        for ppem in \[/ {
    print "        let mut setup = std::time::Instant::now();"
}
/        }$/ && pending {
    print "            let [setup_ns, cells_ns, sweep_ns, compose_ns] = sofel_raster::take_probe_stage_times();"
    print "            eprintln!(\"{name} {ppem} {} {setup_ns} {cells_ns} {sweep_ns} {compose_ns}\", setup.elapsed().as_nanos());"
    print "            setup = std::time::Instant::now();"
    pending = 0
}
/^            }$/ { pending = 1 }
{ print }
' "$out/pixels.rs" > "$pixel_source"
    cargo build --release --manifest-path bench/Cargo.toml --bin raster-pixels
    for round in 1 2 3; do
        printf 'Round %s: font ppem render+dump-ns band-setup-ns cell-accumulate-ns row-sweep-ns compose-ns\n' "$round" >> "$stage_log"
        taskset -c "$cpu" bench/target/release/raster-pixels > /dev/null 2>> "$stage_log"
    done
    cat "$stage_log"
}
profile_stage "$out/base.rs" "$out/stages.txt"
profile_stage "$out/trial.rs" "$out/stages-trial.txt"
