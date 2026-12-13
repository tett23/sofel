#!/bin/bash
set -euo pipefail
out="${RUNNER_TEMP:?}/shape-paired"
data=target/testdata
inputs="$data/gpos-index"
hb="$data/harfbuzz"
mkdir -p "$inputs"
ruby - "$hb/perf/texts" "$inputs" <<'RUBY'
source, output = ARGV
{'ja-runs.txt' => 'japanese', 'react-dom.txt' => 'code'}.each do |name, fixture|
  left = 10_000
  lines = File.foreach(File.join(source, name), encoding: 'UTF-8').take_while do |line|
    (left -= line.chomp.length) >= 0
  end
  File.write(File.join(output, fixture + '.txt'), lines.join)
  File.write(File.join(output, fixture + '-long.txt'), lines.map(&:chomp).join)
end
File.write(File.join(output, 'unique.txt'), (0x4e00...(0x4e00 + 9999)).to_a.pack('U*'))
File.write(File.join(output, 'marked.txt'), ("e\u0301a\u0308A\u030Ac\u0327i\u0302" * 1000))
RUBY
(
  cd "$inputs"
  sha256sum -c <<'SUMS'
1974dab34ee435a1341a1210de8e50cdf4d3a84c8cf71e4ac0eae14f0b840ff6  japanese-long.txt
8742aa8f901008fdc01b07f69adcdf6a0f9b1dbc6dee108345d5994839f88827  japanese.txt
9d3538d8d74186d03a19c9d268c50425ba1be802127af7d5dc24ad4b5e416be3  code.txt
ec701d2c40a649800e3f22f10db0d690ba4a3177f9d7ad92693c2e13494f2b0d  code-long.txt
bf137cff2d5142b3338f9301e6a2fee49b7d135061ff99b98d3fa88dbce07b00  unique.txt
SUMS
)
cpu=$(awk '$1=="Cpus_allowed_list:" {split($2, a, /[-,]/); print a[1]}' /proc/self/status)
{
  cat /etc/os-release
  lscpu
  printf 'Pinned CPU %s\n' "$cpu"
  rustc -Vv
  wasmtime --version
  git -C "$hb" rev-parse HEAD
  git rev-parse HEAD
  sha256sum "$inputs"/*.txt
  sha256sum "$hb/test/api/fonts/Mplus1p-Regular.ttf" "$hb/test/subset/data/fonts/SourceSerifVariable-Roman.ttf"
} > "$out/environment.txt"
mplus="$hb/test/api/fonts/Mplus1p-Regular.ttf"
serif="$hb/test/subset/data/fonts/SourceSerifVariable-Roman.ttf"
if [[ ! -f "$out/native-E" ]]; then
  for engine in sofel hb; do
    for scenario in japanese-long japanese; do
      mode=lines
      if [[ "$scenario" == japanese-long ]]; then mode=single; fi
      taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
        --profile="guest,$out/$engine-$scenario.json,1ms" "$out/wasi-A.wasm" \
        shape "$mplus" "$inputs/$scenario.txt" Hani ja "$mode" 1700 A "$engine" |
        tee "$out/$engine-$scenario.txt"
    done
  done
  exit 0
fi
printf 'platform\tscenario\tblock\tposition\tvariant\tsofel_ns\thb_ns\tsofel_digest\tallocs\tbytes\thb_digest\n' > "$out/trials.tsv"
for platform in native wasi; do
  for scenario in japanese-long japanese code code-long unique marked plan-serif plan-mplus; do
    case "$scenario" in
      japanese-long|unique) set -- shape "$mplus" "$inputs/$scenario.txt" Hani ja single 35 ;;
      japanese) set -- shape "$mplus" "$inputs/$scenario.txt" Hani ja lines 15 ;;
      code) set -- shape "$serif" "$inputs/code.txt" Latn en lines 15 ;;
      code-long|marked) set -- shape "$serif" "$inputs/$scenario.txt" Latn en single 35 ;;
      plan-serif) set -- plan "$serif" "$inputs/code.txt" Latn en lines 2400 ;;
      plan-mplus) set -- plan "$mplus" "$inputs/japanese.txt" Hani ja lines 2400 ;;
    esac
    block=0
    # Same baseline, then ABBA and BAAB for each candidate independently.
    orders=(AAAA ACCA EAAE CAAC AEEA AAAA AEEA ACCA EAAE CAAC AAAA CAAC EAAE ACCA AEEA AAAA)
    for order in "${orders[@]}"; do
      block=$((block + 1))
      for pos in 0 1 2 3; do
        variant=${order:$pos:1}
        order_hint=A
        if ((pos % 2)); then order_hint=B; fi
        if [[ "$platform" == native ]]; then cmd=("$out/native-$variant"); else
          cmd=(wasmtime run -W exceptions=y --dir "$data" "$out/wasi-$variant.wasm")
        fi
        value=$(taskset -c "$cpu" "${cmd[@]}" "$@" "$order_hint")
        printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$platform" "$scenario" "$block" "$pos" "$variant" "$value" >> "$out/trials.tsv"
      done
    done
  done
done
ruby -rcsv - "$out/trials.tsv" <<'RUBY'
groups = CSV.read(ARGV[0], headers: true, col_sep: "\t").group_by { |r| r['scenario'] }
groups.each do |name, rows|
  %w[sofel_digest hb_digest].each do |key|
    abort "#{name}: #{key} differs across versions or targets" unless rows.map { |r| r[key] }.uniq.one?
  end
  next if name.start_with?('plan-')
  puts [name, "HarfBuzz digest match", rows.first['sofel_digest'] == rows.first['hb_digest']].join("\t")
end
RUBY
ruby bench/probes/gpos-index-summary.rb "$out/trials.tsv" | tee "$out/summary.tsv"

# Samples are taken after the uninstrumented timing and never mixed with it.
for variant in A C E; do
  taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
    --profile="guest,$out/sofel-japanese-long-$variant.json,1ms" "$out/wasi-$variant.wasm" \
    shape "$mplus" "$inputs/japanese-long.txt" Hani ja single 1700 A sofel |
    tee "$out/sofel-japanese-long-$variant.txt"
done
