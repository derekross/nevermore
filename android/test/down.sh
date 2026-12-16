#!/bin/bash
# Stops what up.sh started (by the process ids it wrote down).
source "$(dirname "$0")/env.sh"; cd "$WORK"
adb emu kill >/dev/null 2>&1
for f in bunker relay emulator; do [ -f $f.pid ] && kill "$(cat $f.pid)" 2>/dev/null; rm -f $f.pid; done
exit 0
