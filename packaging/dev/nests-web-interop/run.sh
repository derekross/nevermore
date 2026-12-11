#!/usr/bin/env bash
# Nests interop, both ways, on moq.nostrnests.com with throwaway keys and a
# private, unlisted namespace (no Nostr events are published):
#  1. Nevermore speaks a 440 Hz tone; headless Chromium listens with the
#     Nests web client's own libraries.
#  2. Chromium speaks a tone (a WAV as its fake microphone) with the Nests
#     web client's publisher; Nevermore listens.
# Usage: run.sh [seconds]. Needs node/npm and chromium.
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd); ROOT=$(cd "$D/../../.." && pwd); SECS=${1:-30}
W=$(mktemp -d); trap 'kill ${web:-} ${spk:-} 2>/dev/null || true; rm -rf "$W"' EXIT
cp "$D/entry.js" "$D/speak.js" "$D/package.json" "$W/"
(cd "$W" && npm install -s --no-audit --no-fund --ignore-scripts \
  && ./node_modules/.bin/esbuild entry.js --bundle --format=esm --outfile=bundle.js --log-level=warning \
  && ./node_modules/.bin/esbuild speak.js --bundle --format=esm --outfile=speak-bundle.js --log-level=warning)
echo '<!doctype html><meta charset=utf-8><script type=module src=bundle.js></script>' > "$W/index.html"
echo '<!doctype html><meta charset=utf-8><script type=module src=speak-bundle.js></script>' > "$W/speak.html"
cd "$ROOT"
NM_NESTS_LIVE=speaker NM_NESTS_HANDOFF=$W/handoff.json NM_NESTS_SECONDS=$((SECS + 30)) \
  cargo test -q -p nm-nests --test live_e2e speaker_for_browser -- --nocapture > "$W/speaker.log" 2>&1 & spk=$!
for _ in $(seq 120); do [ -s "$W/handoff.json" ] && break; sleep 1; done
PORT=$(python3 -c "import socket;s=socket.socket();s.bind(('127.0.0.1',0));print(s.getsockname()[1])")
python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$W" > /dev/null 2>&1 & web=$!
Q=$(python3 -I -c "import json,sys,urllib.parse;h=json.load(open(sys.argv[1]));print(urllib.parse.urlencode({'ns':h['namespace'],'token':h['token'],'speaker':h['speaker']}))" "$W/handoff.json")
sleep 1
timeout "$SECS" chromium --headless=new --no-first-run --user-data-dir="$W/profile" --autoplay-policy=no-user-gesture-required \
  --enable-logging=stderr --v=0 "http://127.0.0.1:$PORT/index.html?$Q" > "$W/chrome.log" 2>&1 || true
levels=$(grep -o 'RESULT level [0-9.]*' "$W/chrome.log" | awk '{print $3}' | tail -n +4)
skips=$(grep -c 'skipping' "$W/chrome.log" || true)
echo "levels: $(echo $levels)"; echo "skipped groups: $skips"
python3 -I -c "
import sys; l=[float(x) for x in sys.argv[1].split()]; s=int(sys.argv[2])
assert len(l)>=5, 'the web player heard nothing'
assert min(l)>0.3, f'gaps in the audio: {min(l)}'
assert s==0, f'{s} groups skipped'
print('web client hears Nevermore: ok')" "$levels" "$skips"
kill $spk 2>/dev/null || true

# 2. The web client speaks, Nevermore listens.
python3 -I -c "
import sys, wave, struct, math
w = wave.open(sys.argv[1], 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(48000)
w.writeframes(b''.join(struct.pack('<h', int(16000 * math.sin(i * 440 * 2 * math.pi / 48000))) for i in range(48000 * 10)))" "$W/tone.wav"
rm -f "$W/handoff.json"
NM_NESTS_TRACE=${NM_NESTS_TRACE:-} NM_NESTS_LIVE=listener NM_NESTS_HANDOFF=$W/handoff.json \
  cargo test -q -p nm-nests --test live_e2e listener_for_browser -- --nocapture > "$W/listener.log" 2>&1 & lst=$!
for _ in $(seq 120); do [ -s "$W/handoff.json" ] && break; sleep 1; done
Q=$(python3 -I -c "import json,sys,urllib.parse;h=json.load(open(sys.argv[1]));print(urllib.parse.urlencode({'ns':h['namespace'],'token':h['token'],'speaker':h['speaker']}))" "$W/handoff.json")
timeout 60 chromium --headless=new --no-first-run --user-data-dir="$W/profile2" --use-fake-ui-for-media-stream \
  --use-fake-device-for-media-stream --use-file-for-fake-audio-capture="$W/tone.wav" \
  --enable-logging=stderr --v=0 "http://127.0.0.1:$PORT/speak.html?$Q" > "$W/chrome2.log" 2>&1 & chr=$!
ok=0; wait $lst && ok=1; kill $chr 2>/dev/null || true
grep -E "web speaker|pitch|panicked|assert|trace" "$W/listener.log" | head -4 | cut -c1-1500
grep -o 'RESULT [a-z]* [a-z]*' "$W/chrome2.log" | sort -u
[ $ok = 1 ] && echo "Nevermore hears the web client: ok" || { echo "Nevermore hears the web client: FAILED"; exit 1; }
