#!/bin/sh
# ADR 0032 I4, I6, ADR 0034 I4.
[ -n "${BASH_VERSION:-}" ] || exec bash "$0" "$@"
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
run() { bash "$root/scripts/ci-result.sh"; }
export CHANGES_RESULT=success ADR_RESULT=success DOCS_ONLY=true
export RUST_RESULT=skipped CONFORMANCE_RESULT=skipped WASM_RESULT=skipped WASM_SIMD128_RESULT=skipped
export FUZZ_RESULT=skipped BENCH_RESULT=skipped CAPI_WASM_RESULT=skipped
export GENERATORS_RESULT=skipped
run
for value in success failure cancelled ''; do
  GENERATORS_RESULT=$value run >/dev/null 2>&1 && { echo "ADR 0039 I2: accepted $value" >&2; exit 1; }
done
DOCS_ONLY=false bash "$root/scripts/ci-result.sh" >/dev/null 2>&1 && exit 1
export DOCS_ONLY=false GENERATORS_RESULT=success
export RUST_RESULT=success CONFORMANCE_RESULT=success WASM_RESULT=success WASM_SIMD128_RESULT=success
export FUZZ_RESULT=success BENCH_RESULT=success CAPI_WASM_RESULT=success
run
for value in skipped failure cancelled ''; do
  GENERATORS_RESULT=$value run >/dev/null 2>&1 && { echo "ADR 0039 I1: accepted $value" >&2; exit 1; }
done
for name in CHANGES_RESULT ADR_RESULT RUST_RESULT CONFORMANCE_RESULT WASM_RESULT WASM_SIMD128_RESULT FUZZ_RESULT BENCH_RESULT CAPI_WASM_RESULT; do
  old=${!name}
  printf -v "$name" failed
  export "$name"
  if run >/dev/null 2>&1; then echo "accepted failed $name" >&2; exit 1; fi
  printf -v "$name" "$old"
  export "$name"
done
for value in cancelled skipped ''; do
  RUST_RESULT=$value bash "$root/scripts/ci-result.sh" >/dev/null 2>&1 && exit 1
done
DOCS_ONLY= bash "$root/scripts/ci-result.sh" >/dev/null 2>&1 && exit 1
# ADR 0129 uses GitHub's aggregate result for the conformance matrix.
for value in failure cancelled skipped ''; do
  CONFORMANCE_RESULT=$value run >/dev/null 2>&1 && { echo "ADR 0129 I2: accepted conformance $value" >&2; exit 1; }
done
for value in success failure cancelled ''; do
  DOCS_ONLY=true RUST_RESULT=skipped GENERATORS_RESULT=skipped CONFORMANCE_RESULT=$value \
    WASM_RESULT=skipped WASM_SIMD128_RESULT=skipped FUZZ_RESULT=skipped BENCH_RESULT=skipped CAPI_WASM_RESULT=skipped \
    run >/dev/null 2>&1 && { echo "ADR 0129 I3: accepted docs-only conformance $value" >&2; exit 1; }
done
# ADR 0199 I6: GitHub reports one result for the whole matrix, so one
# failed or cancelled Linux job of a pull request fails ci-result.
for value in failure cancelled; do
  CONFORMANCE_RESULT=$value run >/dev/null 2>&1 && { echo "ADR 0199 I6: accepted conformance $value" >&2; exit 1; }
done
workflow="$root/.github/workflows/ci.yml"
conformance=$(awk '/^  conformance:$/ { matched=1; next } matched && /^  [^ ]/ && !/^  #/ { exit } matched { print }' "$workflow")
# The jobs of the matrix are checked by the ADR 0199 test.
for line in "if: needs.changes.outputs.docs_only == 'false'" 'fail-fast: false'; do
  if ! grep -Fq "$line" <<<"$conformance"; then
    echo "ADR 0129 I2, I3: missing workflow condition $line" >&2; exit 1
  fi
done
if ! grep -Fq 'CONFORMANCE_RESULT: ${{ needs.conformance.result }}' "$workflow"; then
  echo 'ADR 0129 I2: the conformance matrix is missing from the aggregate' >&2; exit 1
fi
echo 'ADR 0032 I4, I6, ADR 0034 I4: required job results'
echo 'ADR 0129 I2, I3: conformance matrix results'
echo 'ADR 0199 I6: a failed or cancelled conformance job fails ci-result'
