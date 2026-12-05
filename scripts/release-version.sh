#!/bin/sh
# Print the workspace release version and, if supplied, verify its tag.
set -eu

if [ "$#" -gt 1 ]; then
    echo "usage: $0 [vMAJOR.MINOR.PATCH[-PRERELEASE]]" >&2
    exit 2
fi

metadata=$(cargo metadata --locked --format-version 1 --no-deps)
version=$(printf '%s\n' "$metadata" | jq -er '
    [.workspace_members[] as $id | .packages[] | select(.id == $id) | .version]
    | unique
    | if length == 1 then .[0] else error("workspace package versions differ") end
')
tag=${1:-v$version}
if ! printf '%s\n' "$tag" | grep -Eq '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$'; then
    echo "release tag has unsupported format: $tag" >&2
    exit 1
fi
if [ "$tag" != "v$version" ]; then
    echo "release tag $tag differs from workspace version $version" >&2
    exit 1
fi

printf '%s\n' "$version"
