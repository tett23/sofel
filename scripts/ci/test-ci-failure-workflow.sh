#!/bin/sh
# Tests for .github/workflows/ci-failure.yml and the report job of
# .github/workflows/bench-compare.yml (ADR 0233 I1 to I4). The workflows
# are read with yq (mikefarah). The cases that must fail are checked on
# copies of the workflows in a temporary directory.

set -u

root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
failed=0

if ! yq --version 2>/dev/null | grep -q 'mikefarah'; then
  echo "FAIL - yq (https://github.com/mikefarah/yq) is required" >&2
  exit 1
fi

pass() { echo "ok - $1"; }
fail() {
  echo "FAIL - $1: $2" >&2
  failed=1
}

expected_if="\${{ (github.event.workflow_run.event == 'schedule' || github.event.workflow_run.event == 'workflow_dispatch') && github.event.workflow_run.head_branch == 'main' && github.event.workflow_run.conclusion != 'cancelled' }}"

# Each check reads the workflows of the directory $1, prints why it fails
# and returns nonzero when its invariant does not hold.

# I1: the workflows that ci-failure.yml watches are the workflows that have
# on.schedule, by name.
check_i1() {
  watched=$(yq '.on.workflow_run.workflows[]' "$1/ci-failure.yml" | LC_ALL=C sort -u)
  scheduled=$(for f in "$1"/*.yml; do
    yq 'select(.on.schedule != null) | .name' "$f"
  done | LC_ALL=C sort -u)
  types=$(yq -o=json -I=0 '.on.workflow_run.types' "$1/ci-failure.yml")
  if [ -z "$watched" ] || [ "$watched" != "$scheduled" ]; then
    echo "watched: [$watched], scheduled: [$scheduled]"
    return 1
  fi
  if [ "$types" != '["completed"]' ]; then
    echo "types: $types"
    return 1
  fi
}

# I2: the only job of ci-failure.yml has exactly the three permissions and
# the if expression of ADR 0233.
check_i2() {
  jobs=$(yq '.jobs | length' "$1/ci-failure.yml")
  perms=$(yq -o=json -I=0 '.jobs[].permissions | to_entries | sort_by(.key) | from_entries' "$1/ci-failure.yml")
  cond=$(yq '.jobs[].if' "$1/ci-failure.yml" | tr '\n' ' ' | sed 's/[[:space:]][[:space:]]*/ /g; s/^ //; s/ $//')
  if [ "$jobs" != 1 ]; then
    echo "jobs: $jobs"
    return 1
  fi
  if [ "$perms" != '{"actions":"read","contents":"read","issues":"write"}' ]; then
    echo "permissions: $perms"
    return 1
  fi
  if [ "$cond" != "$expected_if" ]; then
    echo "if: $cond"
    return 1
  fi
}

# check_job <file> <job>: the job checks out tett23/dotfiles alone, pinned
# to a 40-hex commit, without credentials, and runs no cargo.
check_job() {
  checkouts=$(yq ".jobs.\"$2\".steps[] | select(.uses != null and (.uses | test(\"^actions/checkout@\"))) | .uses" "$1" | awk 'END { print NR }')
  repo=$(yq ".jobs.\"$2\".steps[] | select(.uses != null and (.uses | test(\"^actions/checkout@\"))) | .with.repository" "$1")
  ref=$(yq ".jobs.\"$2\".steps[] | select(.uses != null and (.uses | test(\"^actions/checkout@\"))) | .with.ref" "$1")
  creds=$(yq ".jobs.\"$2\".steps[] | select(.uses != null and (.uses | test(\"^actions/checkout@\"))) | .with.\"persist-credentials\"" "$1")
  cargo=$(yq ".jobs.\"$2\".steps[] | select(.run != null) | .run" "$1" | grep -c 'cargo')
  if [ "$checkouts" != 1 ] || [ "$repo" != tett23/dotfiles ]; then
    echo "$1 $2: checkouts $checkouts, repository $repo"
    return 1
  fi
  if ! printf '%s\n' "$ref" | grep -Eq '^[0-9a-f]{40}$'; then
    echo "$1 $2: ref $ref is not a 40-hex commit"
    return 1
  fi
  if [ "$creds" != false ]; then
    echo "$1 $2: persist-credentials $creds"
    return 1
  fi
  if [ "$cargo" != 0 ]; then
    echo "$1 $2: a run step has cargo"
    return 1
  fi
}

# I3: the checkouts of the two report jobs.
check_i3() {
  job=$(yq '.jobs | keys | .[0]' "$1/ci-failure.yml")
  status=0
  check_job "$1/ci-failure.yml" "$job" || status=1
  check_job "$1/bench-compare.yml" report || status=1
  return $status
}

# I4: the jobs that may write issues are the two report jobs. A job without
# its own permissions takes those of its workflow.
check_i4() {
  writers=$(for f in "$1"/*.yml; do
    name=${f##*/}
    yq '(.permissions // {}) as $top | .jobs | to_entries[]
      | select(((.value.permissions // $top) | (. == "write-all" or (tag == "!!map" and .issues == "write"))))
      | .key' "$f" | sed "s|^|$name/|"
  done | LC_ALL=C sort)
  expected=$(printf 'bench-compare.yml/report\nci-failure.yml/report')
  if [ "$writers" != "$expected" ]; then
    echo "jobs with issues: write: [$writers]"
    return 1
  fi
}

# expect_pass <name> <check>: the check holds for the repository.
expect_pass() {
  if out=$($2 "$root/.github/workflows" 2>&1); then pass "$1"; else fail "$1" "$out"; fi
}

# fresh_copy <n>: copy the workflows to $tmp/case<n>, kept in $copy.
# expect_fail <name> <check>: the check fails for the changed copy.
copy=
fresh_copy() {
  copy=$tmp/case$1
  mkdir -p "$copy"
  cp "$root"/.github/workflows/*.yml "$copy"/
}
expect_fail() {
  if $2 "$copy" >/dev/null 2>&1; then fail "$1" "the check still holds"; else pass "$1"; fi
}

expect_pass 'ADR 0233 I1: ci-failure.yml watches the scheduled workflows of .github/workflows' check_i1
expect_pass 'ADR 0233 I2: the job of ci-failure.yml has actions: read, contents: read, issues: write and the if of the ADR' check_i2
expect_pass 'ADR 0233 I3: the report jobs check out tett23/dotfiles alone at a 40-hex commit, without credentials or cargo' check_i3
expect_pass 'ADR 0233 I4: only the report jobs of ci-failure.yml and bench-compare.yml have issues: write' check_i4

fresh_copy 1
cat >"$copy/nightly.yml" <<'EOF'
name: Nightly
on:
  schedule:
    - cron: "0 0 * * *"
permissions:
  contents: read
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - run: echo nightly
EOF
expect_fail 'ADR 0233 I1: a new scheduled workflow that ci-failure.yml does not watch fails' check_i1

fresh_copy 2
yq -i '.jobs[].permissions.contents = "write"' "$copy/ci-failure.yml"
expect_fail 'ADR 0233 I2: contents: write on the job of ci-failure.yml fails' check_i2

fresh_copy 3
yq -i '(.jobs[].steps[] | select(.uses != null and (.uses | test("^actions/checkout@"))) | .with.ref) = "master"' "$copy/ci-failure.yml"
expect_fail 'ADR 0233 I3: the dotfiles ref master in ci-failure.yml fails' check_i3

fresh_copy 4
yq -i '(.jobs.report.steps[] | select(.uses != null and (.uses | test("^actions/checkout@"))) | .with.ref) = "master"' "$copy/bench-compare.yml"
expect_fail 'ADR 0233 I3: the dotfiles ref master in the report job of bench-compare.yml fails' check_i3

fresh_copy 5
yq -i '.jobs.compare.permissions.issues = "write"' "$copy/bench-compare.yml"
expect_fail 'ADR 0233 I4: issues: write on the compare job of bench-compare.yml fails' check_i4

exit "$failed"
