#!/bin/sh
set -eu
mode=${1-}
docs=${2-false}
if [ -z "$mode" ]; then
  case ${3-} in
    codex/probe-ci-conformance-paired/*-all) mode=all ;;
    codex/probe-ci-conformance-paired/*-split) mode=split ;;
    codex/probe-ci-conformance-paired/*-docs) mode=split; docs=true ;;
    *) echo 'conformance trial: unsupported push ref' >&2; exit 2 ;;
  esac
fi
case "$mode" in
  all) shards='["all"]' ;;
  split) shards='["heavy","rest"]' ;;
  *) echo 'conformance trial: mode must be all or split' >&2; exit 2 ;;
esac
case "$docs" in
  true|false) ;;
  *) echo 'conformance trial: invalid docs-only fixture' >&2; exit 2 ;;
esac
matrix=$(jq -nc --argjson shards "$shards" '
  {include: [("ubuntu-latest", "macos-latest") as $os
      | $shards[] | {os: $os, shard: .}]}')
printf 'docs_only=%s\nmatrix=%s\n' "$docs" "$matrix"
