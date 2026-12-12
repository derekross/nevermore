#!/usr/bin/env bash
# QML checks for CI (run after `cargo build -p nevermore`):
#  1. qmllint over every QML file, against the generated app.nevermore
#     module. Categories that misfire on this app's dynamic JSON models are
#     off; syntax errors, unknown types, bad handlers and the rest fail.
#  2. An offscreen launch that must render a screenshot with no QML errors.
set -euo pipefail
target="${CARGO_TARGET_DIR:-target}"
bin="${1:-$target/debug/nevermore}"
qtbin="$(qtpaths6 --query QT_HOST_BINS 2>/dev/null || qmake6 -query QT_HOST_BINS 2>/dev/null || echo /usr/lib/qt6/bin)"
lint="$qtbin/qmllint"
[ -x "$lint" ] || lint="$(command -v qmllint6 || command -v qmllint)"

echo "== qmllint"
"$lint" -I "$target/cxxqt/qml_modules" \
  --unqualified disable --missing-property disable --incompatible-type disable \
  --import disable --id-shadows-member disable --signal-handler-name-clash disable \
  --Quick.layout-positioning disable -W 0 \
  crates/nevermore/qml/*.qml crates/nevermore/qml/components/*.qml

echo "== offscreen launch"
out="$(mktemp -d)"
QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 timeout 120 \
  "$bin" --ephemeral --relays=ws://127.0.0.1:1 --screenshot="$out/smoke.png" >"$out/log" 2>&1 || {
  cat "$out/log"; exit 1; }
test -s "$out/smoke.png"
if grep -E "\.qml:[0-9]+" "$out/log"; then
  echo "QML errors at startup (above)"; exit 1
fi
echo "ok"
