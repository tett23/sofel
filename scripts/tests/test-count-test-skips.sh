#!/bin/sh
# Tests for scripts/ci/count-test-skips.sh and docs/budgets.md (ADR 0259 I1 to I3).
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
script=$root/scripts/ci/count-test-skips.sh
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-count-skips.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

failed=0
pass() { echo "ok - $1"; }
fail() {
  echo "FAIL - $1: $2" >&2
  failed=1
}

# Create a minimal fixture root with a crate and ci.yml.
make_fixture() {
  dir=$tmp/$1
  rm -rf "$dir"
  mkdir -p "$dir/crates/sample/tests" "$dir/.github/workflows"
  cat >"$dir/crates/sample/Cargo.toml" <<'EOF'
[package]
name = "sample"
version = "0.1.0"
edition = "2024"
EOF
  cat >"$dir/.github/workflows/ci.yml" <<'EOF'
name: CI
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: cargo test
EOF
  printf '%s\n' "$dir"
}

check_count() {
  name=$1
  dir=$2
  want=$3
  if ! out=$(sh "$script" --root "$dir" 2>"$tmp/err"); then
    fail "$name" "expected exit 0, got non-zero: $(cat "$tmp/err")"
    return
  fi
  got=$(printf '%s\n' "$out" | awk 'NF { line = $0 } END { print line }')
  if [ "$got" = "$want" ]; then
    pass "$name"
  else
    fail "$name" "expected count $want, got [$got] (stderr: $(cat "$tmp/err"))"
  fi
}

check_nonzero() {
  name=$1
  shift
  if sh "$script" "$@" >/dev/null 2>&1; then
    fail "$name" "expected non-zero exit"
  else
    pass "$name"
  fi
}

# 1. Help output and usage errors (ADR 0259 I1)
if help_out=$(sh "$script" --help 2>&1) &&
  printf '%s\n' "$help_out" | grep -q 'Usage:' &&
  printf '%s\n' "$help_out" | grep -q -- '--root'; then
  pass 'ADR 0259 I1: --help prints usage and exits 0'
else
  fail 'ADR 0259 I1: --help prints usage and exits 0' "unexpected output or exit"
fi

check_nonzero 'ADR 0259 I1: missing --root directory exits non-zero' --root "$tmp/does-not-exist"
check_nonzero 'ADR 0259 I1: unknown flag exits non-zero' --unknown-flag
check_nonzero 'ADR 0259 I1: --root without argument exits non-zero' --root

# 2. Unexecuted #[ignore] test (ADR 0259 I1)
f1=$(make_fixture case1)
cat >"$f1/crates/sample/tests/basic.rs" <<'EOF'
#[test]
#[ignore = "not run in CI"]
fn unrun_ignored_test() {}
EOF
check_count 'ADR 0259 I1: unexecuted #[ignore] test counts as 1' "$f1" 1

# 3. Executed #[ignore] test with --ignored and substring filter (ADR 0259 I1)
f2=$(make_fixture case2)
cat >"$f2/crates/sample/tests/basic.rs" <<'EOF'
#[test]
#[ignore]
fn adr0001_i1_heavy_check() {}

// #[ignore] inside comment must be ignored
#[test]
fn normal_test() {
    let _s = "#[ignore]\nfn fake() {}";
}
EOF
cat >"$f2/.github/workflows/ci.yml" <<'EOF'
name: CI
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: cargo test --release -p sample --test basic i1_heavy -- --ignored
EOF
check_count 'ADR 0259 I1: CI-executed #[ignore] test counts as 0' "$f2" 0

# 4. Silent skip in Rust test without SOFEL_REQUIRE_* (ADR 0259 I1)
f3=$(make_fixture case3)
cat >"$f3/crates/sample/tests/silent.rs" <<'EOF'
#[test]
fn silent_return_when_missing() {
    let path = std::path::Path::new("target/testdata/foo.ttf");
    if !path.exists() {
        return;
    }
}
EOF
check_count 'ADR 0259 I1: silent return on missing testdata without SOFEL_REQUIRE_* counts as 1' "$f3" 1

# 5. SOFEL_REQUIRE_TESTDATA referenced without CI enforcement (ADR 0259 I1)
f4=$(make_fixture case4)
cat >"$f4/crates/sample/tests/guarded.rs" <<'EOF'
#[test]
fn guarded_by_require() {
    let path = std::env::var_os("SOFEL_TESTDATA").unwrap_or_default();
    if !std::path::Path::new(&path).exists() {
        assert!(std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none());
        return;
    }
}
EOF
check_count 'ADR 0259 I1: SOFEL_REQUIRE_TESTDATA without CI enforcement counts as 1' "$f4" 1

# With --workspace --exclude sample and SOFEL_REQUIRE_TESTDATA=1, sample is still unenforced.
cat >"$f4/.github/workflows/ci.yml" <<'EOF'
name: CI
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - name: Run others
        env:
          SOFEL_REQUIRE_TESTDATA: '1'
        run: cargo test --workspace --exclude sample
EOF
check_count 'ADR 0259 I1: excluded crate remains unenforced for SOFEL_REQUIRE_TESTDATA' "$f4" 1

# Once sample is included (via -p sample or unexcluded --workspace), count becomes 0.
cat >"$f4/.github/workflows/ci.yml" <<'EOF'
name: CI
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - name: Run sample
        env:
          SOFEL_REQUIRE_TESTDATA: '1'
        run: cargo test --workspace
EOF
check_count 'ADR 0259 I1: workspace CI enforcement clears SOFEL_REQUIRE_TESTDATA gap' "$f4" 0

# 6. --skip flag in ci.yml (ADR 0259 I1)
f5=$(make_fixture case5)
cat >"$f5/.github/workflows/ci.yml" <<'EOF'
name: CI
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: cargo test -- --skip foo
EOF
check_count 'ADR 0259 I1: --skip in ci.yml counts as 1' "$f5" 1

# 6b. Silent skip with cfg!(debug_assertions) without SOFEL_REQUIRE_*, C test, shell test, and SOFEL_HB_DUMP without SOFEL_REQUIRE_HB_DUMP (ADR 0259 I1)
f5b=$(make_fixture case5b)
cat >"$f5b/crates/sample/tests/dbg.rs" <<'EOF'
#[test]
fn debug_only_skip() {
    if cfg!(debug_assertions) {
        return;
    }
}
EOF
check_count 'ADR 0259 I1: affirmative cfg!(debug_assertions) skip without SOFEL_REQUIRE_* counts as 1' "$f5b" 1

f5c=$(make_fixture case5c)
mkdir -p "$f5c/crates/sofel-capi/tests/c"
cat >"$f5c/crates/sofel-capi/tests/c/test.c" <<'EOF'
static void t(void) {
    uint8_t *d = read_testdata("a.ttf", &len);
    if (d == NULL) {
        return;
    }
}
EOF
check_count 'ADR 0259 I1: C test silent skip without SOFEL_REQUIRE_* counts as 1' "$f5c" 1

f5d=$(make_fixture case5d)
mkdir -p "$f5d/scripts/tests"
cat >"$f5d/scripts/tests/test-sample.sh" <<'EOF'
#!/bin/sh
if [ ! -d "${SOFEL_TESTDATA:-target/testdata}" ]; then
  exit 0
fi
EOF
check_count 'ADR 0259 I1: shell test silent exit 0 on missing testdata without SOFEL_REQUIRE_* counts as 1' "$f5d" 1

f5e=$(make_fixture case5e)
cat >"$f5e/crates/sample/tests/hb.rs" <<'EOF'
#[test]
fn hb_check() {
    let hb = std::env::var_os("SOFEL_HB_DUMP").unwrap_or_default();
    if !std::path::Path::new(&hb).exists() {
        assert!(std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none());
        return;
    }
}
EOF
cat >"$f5e/.github/workflows/ci.yml" <<'EOF'
name: CI
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - env:
          SOFEL_REQUIRE_TESTDATA: '1'
        run: cargo test -p sample
EOF
check_count 'ADR 0259 I1: SOFEL_HB_DUMP skip guarded only by SOFEL_REQUIRE_TESTDATA counts as 1' "$f5e" 1

# 7. False-positive guards (ADR 0259 I2)
f6=$(make_fixture case6)
cat >"$f6/crates/sample/tests/non_skips.rs" <<'EOF'
#[rustfmt::skip]
const MATRIX: [u8; 2] = [1, 2];

#[test]
fn a_skips_b() {
    let items = [1, 2, 3];
    let rest: Vec<_> = items.iter().skip(1).skip_while(|&&x| x < 2).collect();
    assert_eq!(rest.len(), 2);
}

#[test]
fn internal_case_filter_and_perf_guard() {
    let mut skipped = Vec::new();
    for x in 0..4 {
        if x == 2 {
            skipped.push(x);
            continue;
        }
    }
    assert_eq!(skipped, vec![2]);
    if !cfg!(debug_assertions) {
        assert!(true);
    }
}
EOF
mkdir -p "$f6/scripts/tests"
cat >"$f6/scripts/tests/test-ci-result.sh" <<'EOF'
#!/bin/sh
RUST_RESULT=skipped
echo "$RUST_RESULT"
EOF
check_count 'ADR 0259 I2: non-skip constructs count as 0' "$f6" 0

# 8. Real repository target tree and docs/budgets.md (ADR 0259 I3)
check_count 'ADR 0259 I3: repository target tree has 0 test skips' "$root" 0

budgets=$root/docs/budgets.md
if [ -f "$budgets" ] &&
  grep -Fqx '| 名前 | 指標と単位 | 比較 | 値 | 計測のコマンド | ADR |' "$budgets" &&
  awk -F '|' '
    {
      if (NF < 7) next
      for (i = 2; i <= 7; i++) {
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", $i)
      }
      if ($2 == "テストの skip" && $4 == "<=" && $5 == "0" && $6 == "`sh scripts/ci/count-test-skips.sh`") {
        found = 1
      }
    }
    END { exit !found }
  ' "$budgets"; then
  pass 'ADR 0259 I3: docs/budgets.md has valid zero-skip budget row'
else
  fail 'ADR 0259 I3: docs/budgets.md has valid zero-skip budget row' "missing or malformed row in $budgets"
fi

exit "$failed"
