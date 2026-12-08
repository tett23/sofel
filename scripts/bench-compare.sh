#!/bin/sh
# Measure two revisions alternately on one machine, and write one record
# that compares them (ADR 0187).
#
# Usage: scripts/bench-compare.sh --subject SUBJECT --base REV --head REV
#          [--bench REV] [--bench-base REV] [--harness bench|diverse]
#          [--filter TEXT] [--rounds N] [--out DIR]
#   SUBJECT     lowercase letters and digits joined by hyphens
#   --base      the revision before the change (A)
#   --head      the revision after the change (B)
#   --bench     the revision of the harness laid over B; default --head
#   --bench-base  the revision of the harness laid over A; default --bench
#   --harness   bench (bench/) or diverse (the diverse-character research)
#   --filter    passed to every run of the bench harness as --filter
#   --rounds    rounds per target, 1 to 20; default 4
#   --out       where the record goes; default docs/benchmarks
# Writes DIR/<YYYY-MM-DD>-<SUBJECT>-compare-<harness>-ci-<runner>.md (date in
# UTC) and prints its path. Exits 2 on wrong usage, and with the status of a
# failing checkout, build or run, writing nothing. When SOFEL_COMPARE_RUN is
# set, it runs `$SOFEL_COMPARE_RUN <A|B> <target> [--filter TEXT]` for each
# run instead of checking out, building and pinning.

set -u

usage() {
  [ $# -gt 0 ] && echo "bench-compare.sh: $*" >&2
  echo "usage: scripts/bench-compare.sh --subject SUBJECT --base REV --head REV [--bench REV] [--bench-base REV] [--harness bench|diverse] [--filter TEXT] [--rounds N] [--out DIR]" >&2
  exit 2
}

subject=
have_subject=0
base=
head=
bench=
bench_base=
harness=bench
filter=
have_filter=0
rounds=4
out=docs/benchmarks
while [ $# -gt 0 ]; do
  case "$1" in
    --subject) [ $# -ge 2 ] || usage; subject=$2; have_subject=1; shift 2 ;;
    --base) [ $# -ge 2 ] || usage; base=$2; shift 2 ;;
    --head) [ $# -ge 2 ] || usage; head=$2; shift 2 ;;
    --bench) [ $# -ge 2 ] || usage; bench=$2; shift 2 ;;
    --bench-base) [ $# -ge 2 ] || usage; bench_base=$2; shift 2 ;;
    --harness) [ $# -ge 2 ] || usage; harness=$2; shift 2 ;;
    --filter) [ $# -ge 2 ] || usage; filter=$2; have_filter=1; shift 2 ;;
    --rounds) [ $# -ge 2 ] || usage; rounds=$2; shift 2 ;;
    --out) [ $# -ge 2 ] || usage; out=$2; shift 2 ;;
    *) usage "unknown argument $1" ;;
  esac
done

[ "$have_subject" = 1 ] || usage "--subject is required"
printf '%s\n' "$subject" | grep -Eq '^[a-z0-9]+(-[a-z0-9]+)*$' ||
  usage "the subject must match ^[a-z0-9]+(-[a-z0-9]+)*\$"
[ -n "$base" ] || usage "--base is required"
[ -n "$head" ] || usage "--head is required"
case "$rounds" in
  '' | *[!0-9]*) usage "--rounds must be an integer from 1 to 20" ;;
esac
[ "$rounds" -ge 1 ] && [ "$rounds" -le 20 ] || usage "--rounds must be an integer from 1 to 20"
case "$harness" in
  bench) hdir=bench targets="native wasm" ;;
  diverse) hdir=docs/research/2026-12-06-diverse-char-rendering targets=native ;;
  *) usage "--harness must be bench or diverse" ;;
esac
[ "$harness" = diverse ] && [ "$have_filter" = 1 ] && usage "--filter cannot be used with --harness diverse"
[ -n "$bench" ] || bench=$head
[ -n "$bench_base" ] || bench_base=$bench

resolve() {
  git rev-parse --verify --quiet "$1^{commit}" 2>/dev/null
}
base_commit=$(resolve "$base") || usage "cannot resolve --base $base"
head_commit=$(resolve "$head") || usage "cannot resolve --head $head"
bench_commit=$(resolve "$bench") || usage "cannot resolve --bench $bench"
bench_base_commit=$(resolve "$bench_base") || usage "cannot resolve --bench-base $bench_base"

has() {
  command -v "$1" >/dev/null 2>&1
}

os_kernel=$(uname -s 2>/dev/null)
os=$(printf '%s' "$os_kernel" | tr 'A-Z' 'a-z')
[ "$os" = darwin ] && os=macos
arch=$(uname -m 2>/dev/null)
case "$arch" in
  x86_64) arch=x64 ;;
  aarch64 | arm64) arch=arm64 ;;
esac
runner=$os-$arch
day=$(date -u +%Y-%m-%d)
name=$day-$subject-compare-$harness-ci-$runner.md
[ -e "$out/$name" ] && usage "$out/$name already exists"

stub=${SOFEL_COMPARE_RUN:-}
pin=
if [ -z "$stub" ] && [ "$os_kernel" = Linux ]; then
  has taskset || usage "taskset is required on Linux"
  pin="taskset -c 0"
fi

# The first line of a command's output, or 未取得.
first() {
  v=$("$@" 2>/dev/null | head -n 1) || v=
  [ -n "$v" ] && printf '%s' "$v" || printf '未取得'
}

top=$(pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/bench-compare.XXXXXX") || exit 1
trees=
cleanup() {
  for t in $trees; do
    git -C "$top" worktree remove --force "$t" >/dev/null 2>&1
  done
  rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# Values of the environment, read before measuring (ADR 0080).
image=未取得
[ -n "${ImageOS:-}" ] && image="${ImageOS} ${ImageVersion:-}"
osname=未取得
if [ -r /etc/os-release ]; then
  osname=$(sed -n 's/^PRETTY_NAME="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' /etc/os-release)
  [ -n "$osname" ] || osname=未取得
elif has sw_vers; then
  osname="$(sw_vers -productName 2>/dev/null) $(sw_vers -productVersion 2>/dev/null)"
fi
cpu=未取得
if has lscpu; then
  cpu=$(lscpu 2>/dev/null | sed -n 's/^Model name: *//p' | head -n 1)
  [ -n "$cpu" ] || cpu=未取得
elif has sysctl; then
  cpu=$(first sysctl -n machdep.cpu.brand_string)
fi
cpus=未取得
if has nproc; then
  cpus=$(first nproc)
elif has sysctl; then
  cpus=$(first sysctl -n hw.ncpu)
fi
memory=未取得
if [ -r /proc/meminfo ]; then
  memory=$(sed -n 's/^MemTotal: *//p' /proc/meminfo)
  [ -n "$memory" ] || memory=未取得
elif has sysctl; then
  memory=$(first sysctl -n hw.memsize)
  [ "$memory" = 未取得 ] || memory="$memory bytes"
fi
load=未取得
has uptime && load=$(first uptime)
rust=未取得
has rustc && rust=$(first rustc -V)
compilers=未取得
if has cc || has c++; then
  ccv=未取得
  cxxv=未取得
  has cc && ccv=$(first cc --version)
  has c++ && cxxv=$(first c++ --version)
  compilers="cc: $ccv; c++: $cxxv"
fi
wasmtime=未取得
has wasmtime && wasmtime=$(first wasmtime --version)
wasisdk=未取得
if [ -r bench/wasi-sdk.lock ]; then
  wasisdk=$(grep -o 'wasi-sdk-[0-9][0-9.]*' bench/wasi-sdk.lock | head -n 1)
  [ -n "$wasisdk" ] || wasisdk=未取得
fi
refs=未取得
if [ -r testdata.lock ]; then
  refs=$(awk '$1 == "freetype" || $1 == "harfbuzz" { printf "%s%s %s", sep, $1, $3; sep = ", " }' testdata.lock)
  [ -n "$refs" ] || refs=未取得
fi
commit=$(first git rev-parse HEAD)
url=未取得
if [ -n "${GITHUB_SERVER_URL:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ] && [ -n "${GITHUB_RUN_ID:-}" ]; then
  url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID"
fi
if [ -n "$pin" ]; then
  pinned='CPU 0（`taskset -c 0`）'
elif [ -n "$stub" ]; then
  pinned='固定しない（`SOFEL_COMPARE_RUN` で回を差し替えた）'
else
  pinned="固定しない（${os_kernel}）"
fi

# Check out one side, lay the harness of a revision over it, and build it.
prepare() {
  # $1: the tree, $2: the library revision, $3: the harness revision.
  git -C "$top" worktree add --quiet --detach "$1" "$2" >&2 || return $?
  trees="$trees $1"
  git -C "$top" archive --format=tar "$3" "$hdir" >"$tmp/harness.tar" || return $?
  rm -rf "${1:?}/$hdir"
  tar -x -f "$tmp/harness.tar" -C "$1" || return $?
  mkdir -p "$1/target" || return $?
  for d in testdata bench-c diverse-bench-c; do
    rm -rf "$1/target/$d"
    ln -s "$top/target/$d" "$1/target/$d" || return $?
  done
  case "$harness" in
    bench)
      (cd "$1" && cargo build --release --manifest-path bench/Cargo.toml &&
        cargo build --release --manifest-path bench/Cargo.toml --target wasm32-wasip1) >&2 || return $?
      ;;
    diverse)
      (cd "$1" && cargo build --release --manifest-path "$hdir/Cargo.toml" --target-dir target/diverse-bench) >&2 || return $?
      ;;
  esac
}

if [ -z "$stub" ]; then
  prepare "$tmp/a" "$base_commit" "$bench_base_commit" || exit $?
  prepare "$tmp/b" "$head_commit" "$bench_commit" || exit $?
fi

# Start one run; its standard output goes to $3.
run() {
  # $1: A or B, $2: the target, $3: the output file.
  if [ -n "$stub" ]; then
    if [ "$have_filter" = 1 ]; then
      "$stub" "$1" "$2" --filter "$filter" >"$3"
    else
      "$stub" "$1" "$2" >"$3"
    fi
    return
  fi
  case "$1" in
    A) tree=$tmp/a ;;
    *) tree=$tmp/b ;;
  esac
  (
    cd "$tree" || exit 1
    case "$harness-$2" in
      bench-native) set -- bench/target/release/sofel-bench --testdata target/testdata ;;
      bench-wasm) set -- wasmtime run -W exceptions=y --dir target/testdata \
        bench/target/wasm32-wasip1/release/sofel-bench.wasm --testdata target/testdata ;;
      diverse-native) set -- env "SOFEL_ROOT=$tree" target/diverse-bench/release/sofel-diverse-char-research ;;
    esac
    [ "$have_filter" = 1 ] && set -- "$@" --filter "$filter"
    # shellcheck disable=SC2086 # $pin is empty or a list of words
    exec $pin "$@"
  ) >"$3"
}

# Judge one target's runs. Writes $tmp/<target>.judge, .values and .missing.
judge() {
  # $1: the target, $2: the sides in starting order (e.g. ABBA), then the
  # output files of the runs in the same order.
  t=$1
  sides=$2
  shift 2
  awk -v harness="$harness" -v sides="$sides" \
    -v judge_out="$tmp/$t.judge" -v values_out="$tmp/$t.values" -v missing_out="$tmp/$t.missing" '
    function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
    # A decimal string as an integer in units of 10^-digits.
    function scaled(v) { return int(v * scale + 0.5) }
    # An integer in units of 10^-(digits+1) as a decimal string.
    function decimal(m,   whole, frac, sign) {
      sign = ""
      if (m < 0) { sign = "-"; m = -m }
      whole = int(m / (scale * 10))
      frac = m - whole * scale * 10
      return sprintf("%s%d.%0" (digits + 1) "d", sign, whole, frac)
    }
    function isort(a, n,   i, j, x) {
      for (i = 2; i <= n; i++) {
        x = a[i]
        for (j = i - 1; j >= 1 && a[j] > x; j--) a[j + 1] = a[j]
        a[j + 1] = x
      }
    }
    function take(key, value, cell) {
      if (!(key in known)) { known[key] = 1; order[++nkeys] = key }
      count[run, key]++
      val[run, key] = value
      raw[run, key] = cell
    }
    BEGIN {
      digits = (harness == "bench") ? 1 : 4
      scale = (harness == "bench") ? 10 : 10000
      runs = length(sides)
    }
    FNR == 1 { run++ }
    harness == "bench" && /^\|/ {
      n = split($0, f, "|")
      if (n < 5) next
      item = trim(f[2]); font = trim(f[3]); cell = trim(f[4])
      if (item == "項目" || item ~ /^-+$/ || item ~ /^:?-+:?$/) next
      sp = index(cell, " ")
      v = (sp > 0) ? substr(cell, 1, sp - 1) : cell
      if (v !~ /^[0-9]+(\.[0-9]+)?$/) next
      take(item SUBSEP font, v, cell)
      next
    }
    harness == "diverse" && $2 ~ /^N=[0-9]+$/ && match($0, /med= *[0-9]+(\.[0-9]+)?/) {
      v = substr($0, RSTART, RLENGTH)
      sub(/^med= */, "", v)
      nn = $2
      sub(/^N=/, "", nn)
      take($1 SUBSEP nn, v, v)
    }
    END {
      if (harness == "bench") { k1 = "項目"; k2 = "フォント" } else { k1 = "名前"; k2 = "N" }
      printf "| %s | %s | A の中央値 | B の中央値 | B ÷ A − 1 | A の幅 | 判定 |\n", k1, k2 > judge_out
      printf "| --- | --- | ---: | ---: | ---: | ---: | --- |\n" > judge_out
      header = "| " k1 " | " k2 " |"
      rule = "| --- | --- |"
      na = 0; nb = 0
      for (r = 1; r <= runs; r++) {
        s = substr(sides, r, 1)
        header = header " " s ((s == "A") ? ++na : ++nb) " |"
        rule = rule " ---: |"
      }
      print header > values_out
      print rule > values_out
      nmissing = 0
      for (i = 1; i <= nkeys; i++) {
        key = order[i]
        split(key, kp, SUBSEP)
        line = "| " kp[1] " | " kp[2] " |"
        complete = 1
        for (r = 1; r <= runs; r++) {
          if (count[r, key] == 1) line = line " " raw[r, key] " |"
          else { line = line " — |"; complete = 0 }
        }
        print line > values_out
        if (!complete) {
          printf "- %s / %s\n", kp[1], kp[2] > missing_out
          nmissing++
          continue
        }
        nsa = 0; nsb = 0
        for (r = 1; r <= runs; r++) {
          x = scaled(val[r, key])
          if (substr(sides, r, 1) == "A") sa[++nsa] = x; else sb[++nsb] = x
        }
        isort(sa, nsa); isort(sb, nsb)
        ma = (sa[nsa / 2] + sa[nsa / 2 + 1]) * 5
        mb = (sb[nsb / 2] + sb[nsb / 2 + 1]) * 5
        if (sb[nsb] < sa[1]) verdict = "短い"
        else if (sb[1] > sa[nsa]) verdict = "長い"
        else verdict = "揺れの中"
        change = (ma > 0) ? sprintf("%.1f%%", (mb / ma - 1) * 100) : "—"
        width = (ma > 0) ? sprintf("%.1f%%", (sa[nsa] - sa[1]) * 10 / ma * 100) : "—"
        printf "| %s | %s | %s | %s | %s | %s | %s |\n", kp[1], kp[2], decimal(ma), decimal(mb), change, width, verdict > judge_out
      }
      if (nmissing == 0) print "なし" > missing_out
    }
  ' "$@"
}

for t in $targets; do
  mkdir -p "$tmp/runs/$t" || exit 1
  sides=
  set --
  i=0
  r=1
  while [ "$r" -le "$rounds" ]; do
    if [ $((r % 2)) = 1 ]; then order="A B B A"; else order="B A A B"; fi
    for s in $order; do
      i=$((i + 1))
      f=$tmp/runs/$t/$i
      run "$s" "$t" "$f" || exit $?
      sides=$sides$s
      set -- "$@" "$f"
    done
    r=$((r + 1))
  done
  judge "$t" "$sides" "$@" || exit 1
done

section() {
  # $1: the suffix of the per-target files.
  for t in $targets; do
    printf '\n### %s\n\n' "$t"
    cat "$tmp/$t.$1"
  done
}

{
  printf '# %s の比較の計測（CI、%s、%s）\n\n' "$subject" "$runner" "$day"
  printf '[ADR 0187](../adr/0187-compare-benchmarks-on-ci-arm-runner.md) の `scripts/bench-compare.sh` で、A と B を同じ機械で交互に測った記録である。\n'
  if [ "$harness" = bench ]; then
    printf '値は `sofel (µs)` の欄の中央値で、単位はマイクロ秒である。\n'
  else
    printf '値は `med=` の値で、単位はミリ秒である。\n'
  fi
  printf '判定は、B の値の最大が A の値の最小より小さいとき「短い」、B の値の最小が A の値の最大より大きいとき「長い」、ほかは「揺れの中」である。\n'
  [ "$have_filter" = 1 ] && printf '項目は `--filter %s` で絞った。\n' "$filter"
  printf '\n## 環境\n\n'
  printf '| 項目 | 値 |\n| --- | --- |\n'
  printf '| ランナーのイメージと版 | %s |\n' "$image"
  printf '| OS の名前と版 | %s |\n' "$osname"
  printf '| CPU の名前 | %s |\n' "$cpu"
  printf '| 論理 CPU の数 | %s |\n' "$cpus"
  printf '| メモリ | %s |\n' "$memory"
  printf '| 計測の直前の負荷平均 | %s |\n' "$load"
  printf '| Rust の版 | %s |\n' "$rust"
  printf '| C と C++ のコンパイラの版 | %s |\n' "$compilers"
  printf '| wasmtime の版 | %s |\n' "$wasmtime"
  printf '| wasi-sdk の版 | %s |\n' "$wasisdk"
  printf '| FreeType と HarfBuzz の版 | %s |\n' "$refs"
  printf '| sofel のコミット | %s |\n' "$commit"
  printf '| 実行の URL | %s |\n' "$url"
  printf '| A のコミット | %s |\n' "$base_commit"
  printf '| B のコミット | %s |\n' "$head_commit"
  printf '| --bench のコミット | %s |\n' "$bench_commit"
  printf '| --bench-base のコミット | %s |\n' "$bench_base_commit"
  printf '| 枠組み | %s |\n' "$harness"
  printf '| 巡の数 | %s |\n' "$rounds"
  printf '| CPU の固定 | %s |\n' "$pinned"
  printf '\n## 判定\n'
  section judge
  printf '\n## 回ごとの値\n'
  section values
  printf '\n## 欠けた項目\n'
  section missing
} >"$tmp/$name" || exit 1
mkdir -p "$out" && mv "$tmp/$name" "$out/$name" || exit 1
printf '%s\n' "$out/$name"
