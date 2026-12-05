#!/bin/sh
set -eu
if [ "${SOFEL_PROBE_ALIGN:-0}" -ne 0 ]; then
    previous=
    for arg do
        if [ "$previous" = --crate-name ] && [ "$arg" = sofel_raster ]; then
            exec "$@" "-Cllvm-args=-align-all-functions=$SOFEL_PROBE_ALIGN"
        fi
        previous=$arg
    done
fi
exec "$@"
