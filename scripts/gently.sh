#!/bin/bash
# scripts/gently.sh <command…>: run a build or test inside a memory limit of
# its own, behind everything else for processor time. If it needs more than
# the limit, it's what gets stopped, not the game or browser you have open.
# NM_MEMORY (default 8G) is the limit. CARGO_BUILD_JOBS is how many compilers
# run at once (default 8).
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-8}
exec systemd-run --user --scope --quiet --collect \
    -p MemoryMax="${NM_MEMORY:-8G}" -p MemorySwapMax=1G -p OOMPolicy=continue \
    -p CPUWeight=20 -p IOWeight=20 -- "$@"
