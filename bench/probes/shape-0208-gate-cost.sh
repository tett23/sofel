#!/bin/bash
set -euo pipefail
out="${RUNNER_TEMP:?}/shape-paired"
data=target/testdata
cpu=$(awk '$1=="Cpus_allowed_list:" {split($2, a, /[-,]/); print a[1]}' /proc/self/status)
ruby bench/probes/stub-native-probe.rb "$out/native-B" "$out/native-probe-disabled"
printf 'block\tposition\tprofile\tsofel_ns\thb_ns\tsofel_digest\tallocs\tbytes\thb_digest\n' >"$out/unique-gate.tsv"
block=0
for order in BBSS BSSB SBBS BSSB SBBS BBSS; do
  block=$((block + 1))
  for pos in 0 1 2 3; do
    item=${order:$pos:1}
    bin="$out/native-B"
    if [[ "$item" == S ]]; then bin="$out/native-probe-disabled"; fi
    row=$(taskset -c "$cpu" "$bin" shape "$data/harfbuzz/test/api/fonts/Mplus1p-Regular.ttf" "$data/shape-0208-0209/unique.txt" Hani ja single 160 A)
    printf '%s\t%s\t%s\t%s\n' "$block" "$pos" "$item" "$row" >>"$out/unique-gate.tsv"
  done
done
ruby -rcsv - "$out/unique-gate.tsv" <<'RUBY'
rows = CSV.read(ARGV.fetch(0), headers: true, col_sep: "\t")
abort 'output changed' unless rows.map { |r| r['sofel_digest'] }.uniq.one?
rows.group_by { |r| r['block'] }.each do |block, entries|
  versions = entries.group_by { |r| r['profile'] }.transform_values do |samples|
    samples.sum { |row| row['sofel_ns'].to_i }.fdiv(samples.size)
  end
  puts "%s original %.1f ns stub %.1f ns overhead %+.3f%%" % [block, versions.fetch('B'), versions.fetch('S'), (versions.fetch('B') / versions.fetch('S') - 1) * 100]
end
RUBY
