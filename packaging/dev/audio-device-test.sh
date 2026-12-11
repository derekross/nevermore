#!/usr/bin/env bash
# Exercise Nevermore's speaker and microphone code against the real audio
# stack (cpal → ALSA → PipeWire) using a temporary silent virtual device:
# nothing plays out loud, no real microphone is opened, your default devices
# are untouched, and the virtual device is removed afterwards.
set -euo pipefail
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
sink=$(pactl load-module module-null-sink sink_name=nm_test_sink sink_properties=device.description=nevermore-test)
src=$(pactl load-module module-remap-source master=nm_test_sink.monitor source_name=nm_test_src)
cleanup() { pactl unload-module "$src" 2>/dev/null || true; pactl unload-module "$sink" 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT
cargo test -q -p nm-nests --test device_e2e --no-run 2>/dev/null

# Speakers: what Nevermore plays into the silent sink, recorded from its monitor.
pw-record --target nm_test_src --rate 48000 --channels 1 --format s16 "$work/out.wav" & rec=$!
sleep 0.5
NM_AUDIO_TEST=speakers PIPEWIRE_NODE=nm_test_sink cargo test -q -p nm-nests --test device_e2e speakers_play
sleep 0.3; kill $rec; wait $rec 2>/dev/null || true
python3 -I - "$work/out.wav" <<'PY'
import sys, wave, struct, math
w = wave.open(sys.argv[1]); n = w.getnframes(); raw = w.readframes(n)
x = [v / 32768 for v in struct.unpack("<%dh" % (len(raw) // 2), raw)]
loud = sum(1 for i in range(0, len(x) - 480, 480) if math.sqrt(sum(v*v for v in x[i:i+480]) / 480) > 0.1)
print(f"speakers: recorded {len(x)/48000:.1f}s, {loud*10} ms of tone")
assert loud * 10 >= 1500, "the tone reached the output"
PY

# Microphone: a tone played into the silent sink is the virtual mic's input.
python3 -I - "$work/tone.wav" <<'PY'
import sys, wave, struct, math
w = wave.open(sys.argv[1], "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(44100)
w.writeframes(b"".join(struct.pack("<h", int(12000 * math.sin(i * 440 * 2 * math.pi / 44100))) for i in range(44100 * 8)))
PY
pw-play --target nm_test_sink "$work/tone.wav" & play=$!
sleep 0.5
NM_AUDIO_TEST=mic PIPEWIRE_NODE=nm_test_src cargo test -q -p nm-nests --test device_e2e microphone_captures -- --nocapture | grep -E "captured|test result"
kill $play 2>/dev/null || true
echo "audio devices: ok"
