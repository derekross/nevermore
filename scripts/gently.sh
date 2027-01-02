#!/bin/bash
# scripts/gently.sh <command…>: run a build or test so a game can go on
# beside it. It gets only processor time nothing else wants, on half the
# cores, inside a memory limit of its own: if it needs more than the limit,
# it's what gets stopped, not the game or browser you have open.
# NM_MEMORY (default 8G) is the limit. CARGO_BUILD_JOBS is how many compilers
# run at once (default 4). NM_CORES=all uses every core.
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
cores=$(lscpu -p=CPU,CORE | awk -F, '!/^#/ { cpu[NR] = $1; core[NR] = $2; if ($2 > top) top = $2 }
    END { for (i in cpu) if (core[i] >= (top + 1) / 2) out = out (out == "" ? "" : ",") cpu[i]; print out }')
pin=()
[ "$NM_CORES" != all ] && [ -n "$cores" ] && pin=(taskset -c "$cores")
# A group of its own, so the low priority counts against the desktop too, not
# only against other apps.
systemctl --user start nevermorebuild.slice
systemctl --user set-property --runtime nevermorebuild.slice CPUWeight=idle
exec systemd-run --user --scope --quiet --collect --slice=nevermorebuild.slice \
    -p MemoryMax="${NM_MEMORY:-8G}" -p MemorySwapMax=1G -p OOMPolicy=continue \
    -- nice -n 19 ionice -c 3 chrt --idle 0 "${pin[@]}" "$@"
