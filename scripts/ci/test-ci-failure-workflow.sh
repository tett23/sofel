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

# I3: the checkouts of the report jobs.
check_i3() {
  job=$(yq '.jobs | keys | .[0]' "$1/ci-failure.yml")
  status=0
  check_job "$1/ci-failure.yml" "$job" || status=1
  check_job "$1/bench-compare.yml" report || status=1
  check_job "$1/budget.yml" budget-report || status=1
  return $status
}

# I4: the jobs that may write issues are the three report jobs, and
# budget-report uses .ci-tools without --fail-on-violation.
check_i4() {
  writers=$(for f in "$1"/*.yml; do
    name=${f##*/}
    yq '(.permissions // {}) as $top | .jobs | to_entries[]
      | select(((.value.permissions // $top) | (. == "write-all" or (tag == "!!map" and .issues == "write"))))
      | .key' "$f" | sed "s|^|$name/|"
  done | LC_ALL=C sort)
  expected=$(printf 'bench-compare.yml/report\nbudget.yml/budget-report\nci-failure.yml/report')
  if [ "$writers" != "$expected" ]; then
    echo "jobs with issues: write: [$writers]"
    return 1
  fi
  if [ ! -f "$1/budget.yml" ]; then
    echo "missing $1/budget.yml"
    return 1
  fi
  perms=$(yq -o=json -I=0 '.jobs["budget-report"].permissions | to_entries | sort_by(.key) | from_entries' "$1/budget.yml")
  if [ "$perms" != '{"contents":"read","issues":"write"}' ]; then
    echo "budget-report permissions: $perms"
    return 1
  fi
  checkout_path=$(yq '.jobs["budget-report"].steps[] | select(.uses != null and (.uses | test("^actions/checkout@"))) | .with.path' "$1/budget.yml")
  if [ "$checkout_path" != ".ci-tools" ]; then
    echo "budget-report checkout path: $checkout_path"
    return 1
  fi
  fail_flag=$(yq '.jobs["budget-report"].steps[] | select(.run != null) | .run' "$1/budget.yml" | grep -c -- '--fail-on-violation')
  if [ "$fail_flag" != 0 ]; then
    echo "budget-report uses --fail-on-violation"
    return 1
  fi
}

# I5: budget.yml has only budget-measure and budget-report, triggers without
# path filters or docs_only, keeps budget-measure read-only with persist-credentials: false.
check_i5() {
  if [ ! -f "$1/budget.yml" ]; then
    echo "missing $1/budget.yml"
    return 1
  fi
  jobs=$(yq -o=json -I=0 '.jobs | keys | sort' "$1/budget.yml")
  if [ "$jobs" != '["budget-measure","budget-report"]' ]; then
    echo "budget.yml jobs: $jobs"
    return 1
  fi
  has_push_main=$(yq '.on.push.branches[]' "$1/budget.yml" 2>/dev/null | grep -cx 'main' || true)
  has_pr=$(yq '.on | has("pull_request")' "$1/budget.yml")
  has_dispatch=$(yq '.on | has("workflow_dispatch")' "$1/budget.yml")
  path_filters=$(yq '[.on.push.paths, .on.push."paths-ignore", .on.pull_request.paths, .on.pull_request."paths-ignore"] | map(select(. != null)) | length' "$1/budget.yml")
  if [ "$has_push_main" != 1 ] || [ "$has_pr" != "true" ] || [ "$has_dispatch" != "true" ] || [ "$path_filters" != 0 ]; then
    echo "budget.yml triggers invalid: push_main=$has_push_main pr=$has_pr dispatch=$has_dispatch filters=$path_filters"
    return 1
  fi
  top_perms=$(yq -o=json -I=0 '(.permissions // {}) | to_entries | sort_by(.key) | from_entries' "$1/budget.yml")
  measure_perms=$(yq -o=json -I=0 '(.jobs["budget-measure"].permissions // .permissions // {}) | to_entries | sort_by(.key) | from_entries' "$1/budget.yml")
  if [ "$measure_perms" != '{"contents":"read"}' ]; then
    echo "budget-measure permissions: $measure_perms (top: $top_perms)"
    return 1
  fi
  measure_if=$(yq '.jobs["budget-measure"].if // ""' "$1/budget.yml")
  measure_needs=$(yq '.jobs["budget-measure"].needs // ""' "$1/budget.yml")
  if [ -n "$measure_if" ] || [ -n "$measure_needs" ]; then
    echo "budget-measure has if=[$measure_if] or needs=[$measure_needs]"
    return 1
  fi
  bad_creds=$(yq '.jobs["budget-measure"].steps[] | select(.uses != null and (.uses | test("^actions/checkout@"))) | select(.with."persist-credentials" != false) | .uses' "$1/budget.yml" | awk 'END { print NR }')
  if [ "$bad_creds" != 0 ]; then
    echo "budget-measure checkout missing persist-credentials: false ($bad_creds)"
    return 1
  fi
  dotfiles_ref=$(yq '.jobs["budget-measure"].steps[] | select(.uses != null and (.uses | test("^actions/checkout@")) and .with.repository == "tett23/dotfiles") | .with.ref' "$1/budget.yml")
  dotfiles_path=$(yq '.jobs["budget-measure"].steps[] | select(.uses != null and (.uses | test("^actions/checkout@")) and .with.repository == "tett23/dotfiles") | .with.path' "$1/budget.yml")
  if ! printf '%s\n' "$dotfiles_ref" | grep -Eq '^[0-9a-f]{40}$' || [ "$dotfiles_path" != ".ci-tools" ]; then
    echo "budget-measure dotfiles checkout invalid: ref=$dotfiles_ref path=$dotfiles_path"
    return 1
  fi
  measure_fail_flag=$(yq '.jobs["budget-measure"].steps[] | select(.run != null) | .run' "$1/budget.yml" | grep -c -- '--fail-on-violation')
  if [ "$measure_fail_flag" != 0 ]; then
    echo "budget-measure uses --fail-on-violation"
    return 1
  fi
  report_needs=$(yq '.jobs["budget-report"].needs' "$1/budget.yml")
  report_if=$(yq '.jobs["budget-report"].if' "$1/budget.yml" | tr '\n' ' ' | sed 's/[[:space:]][[:space:]]*/ /g; s/^ //; s/ $//')
  if [ "$report_needs" != "budget-measure" ] || [ "$report_if" != "\${{ github.event_name != 'pull_request' }}" ]; then
    echo "budget-report needs=[$report_needs] if=[$report_if]"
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
expect_pass 'ADR 0233 I3, ADR 0259 I4: the report jobs check out tett23/dotfiles alone at a 40-hex commit, without credentials or cargo' check_i3
expect_pass 'ADR 0233 I4, ADR 0259 I4: only the report jobs of ci-failure.yml, bench-compare.yml, and budget.yml have issues: write' check_i4
expect_pass 'ADR 0259 I5: budget.yml has two jobs, read-only measure without docs_only or path filters, and non-PR report' check_i5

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

fresh_copy 6
yq -i '.jobs["budget-measure"].permissions.issues = "write"' "$copy/budget.yml"
expect_fail 'ADR 0259 I4: issues: write on budget-measure fails' check_i4

fresh_copy 7
yq -i '(.jobs["budget-report"].steps[] | select(.uses != null and (.uses | test("^actions/checkout@"))) | .with.ref) = "main"' "$copy/budget.yml"
expect_fail 'ADR 0259 I4: unpinned dotfiles ref in budget-report fails' check_i3

fresh_copy 8
yq -i '(.jobs["budget-report"].steps[] | select(.run != null) | .run) += " --fail-on-violation"' "$copy/budget.yml"
expect_fail 'ADR 0259 I4: --fail-on-violation in budget-report fails' check_i4

fresh_copy 9
yq -i '.jobs["budget-measure"].steps[0].with."persist-credentials" = true' "$copy/budget.yml"
expect_fail 'ADR 0259 I5: persist-credentials: true in budget-measure fails' check_i5

fresh_copy 10
yq -i '.jobs["budget-measure"].if = "needs.changes.outputs.docs_only == '\''false'\''"' "$copy/budget.yml"
expect_fail 'ADR 0259 I5: docs_only condition on budget-measure fails' check_i5

exit "$failed"
