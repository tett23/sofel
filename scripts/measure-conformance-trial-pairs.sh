#!/bin/sh
# Execute and collect paired runs one at a time on an unchanged experiment commit.
# Usage: sh scripts/measure-conformance-trial-pairs.sh REPO REF LABEL OUTPUT [push|dispatch]
set -eu
repo=${1:?repository OWNER/NAME required}
ref=${2:?remote branch required}
label=${3:?unique trial label required}
out=${4:?output directory required}
trigger=${5-push}
case "$label" in ''|*[!A-Za-z0-9-]*) echo 'invalid trial label' >&2; exit 2 ;; esac
case "$trigger" in push|dispatch) ;; *) echo 'invalid trigger' >&2; exit 2 ;; esac
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
workflow=conformance-shards-probe.yml
source_url=https://github.com/$repo.git
sha=$(git -c credential.helper="!gh auth git-credential" ls-remote --exit-code "$source_url" "refs/heads/$ref" | cut -f1)
[ -n "$sha" ] && git cat-file -e "$sha^{commit}"
mkdir -p "$out"
: >"$out/runs.tsv"

for pair in 01 02 03; do
  for mode in all split; do
    if [ "$trigger" = dispatch ]; then
      branch=$ref
      title="Conformance trial $mode $label-$pair"
      gh workflow run "$workflow" --repo "$repo" --ref "$ref" -f mode="$mode" -f pair="$label-$pair"
      event=workflow_dispatch
    else
      branch="codex/probe-ci-conformance-paired/$label-$pair-$mode"
      title="Conformance trial $branch"
      git -c credential.helper="!gh auth git-credential" push "$source_url" "$sha:refs/heads/$branch"
      event=push
    fi
    for attempt in 1 2 3 4 5 6; do
      id=$(gh api --method GET "repos/$repo/actions/workflows/$workflow/runs" \
        -f branch="$branch" -f event="$event" -f head_sha="$sha" -f per_page=50 |
        jq -r --arg title "$title" '[.workflow_runs[] | select((.display_title | sub(" +$"; "")) == $title)][0].id // empty')
      [ -z "$id" ] || break
      sleep 10
    done
    [ -n "$id" ] || { echo "run not found for $branch" >&2; exit 1; }
    printf '%s\t%s\t%s\n' "$pair" "$mode" "$id" >>"$out/runs.tsv"
    gh run watch "$id" --repo "$repo" --interval 15
    gh api "repos/$repo/actions/runs/$id" >"$out/$id-run.json"
    gh api --paginate "repos/$repo/actions/runs/$id/jobs?per_page=100" >"$out/$id-jobs.json"
    jq -n --slurpfile run "$out/$id-run.json" --slurpfile pages "$out/$id-jobs.json" \
      --arg pair "$pair" --arg mode "$mode" -f scripts/conformance-trial-metrics.jq >"$out/$id-metrics.json"
    gh run download "$id" --repo "$repo" --pattern 'conformance-trial-*' --dir "$out/$id"
    for os in ubuntu-latest macos-latest; do
      (
        for artifact in "$out/$id/conformance-trial-$os-"*; do
          for log in "$artifact"/tests/*.log; do
            target=$(basename "$log" .log)
            awk -v target="$target" -f scripts/conformance-trial-test-list.awk "$log" || exit 1
          done
        done
      ) >"$out/$id-$os.unsorted.tsv"
      LC_ALL=C sort "$out/$id-$os.unsorted.tsv" >"$out/$pair-$mode-$os.tsv"
    done
    [ "$(jq -r '.gate' "$out/$id-metrics.json")" = success ] || exit 1
  done
  for os in ubuntu-latest macos-latest; do
    diff -u "$out/$pair-all-$os.tsv" "$out/$pair-split-$os.tsv"
  done
done
jq -s '
  def median: sort | (length / 2 | floor) as $middle
    | if length % 2 == 0 then (.[($middle-1)] + .[$middle]) / 2 else .[$middle] end;
  def spread: . as $values | median as $m
    | {median: $m, mad: ($values | map((. - $m) | fabs) | median)};
  (map(select(.mode=="all").wall_seconds) | spread) as $all
  | (map(select(.mode=="split").wall_seconds) | spread) as $split
  | {all: $all, split: $split, saved_seconds: ($all.median - $split.median),
     exceeds_both_mads: (($all.median - $split.median) > ([$all.mad, $split.mad] | max)),
     extra_runner_minutes_per_pair:
       ((map(select(.mode=="split").conformance[].runner_seconds) | add)
         - (map(select(.mode=="all").conformance[].runner_seconds) | add)) / 180}
' "$out"/*-metrics.json >"$out/summary.json"
