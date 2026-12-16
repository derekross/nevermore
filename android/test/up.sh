#!/bin/bash
# Starts what the tests need: the emulator (headless), a local relay that is
# also a media server, two accounts with a few notes, and a signer for the
# test account. Then installs the debug build and signs in.
source "$(dirname "$0")/env.sh"; cd "$WORK"
command -v nak >/dev/null || { echo "needs nak"; exit 1; }
[ -f "$APK" ] || { echo "build the app first (android/build-core.sh, then ./gradlew assembleDebug)"; exit 1; }
(setsid nohup "$ANDROID_HOME/emulator/emulator" -avd "$AVD" -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot > emulator.log 2>&1 & echo $! > emulator.pid)
(setsid nohup nak serve --blossom --hostname 0.0.0.0 --port $PORT > relay.log 2>&1 & echo $! > relay.pid); sleep 1
F=$(nak key generate </dev/null); FP=$(nak key public $F </dev/null); echo $F > follow.sec
say() { nak event "$@" $RELAY </dev/null >/dev/null 2>&1; }
say -k 0 -c '{"name":"Hosty"}' --sec $ME
say -k 0 -c '{"name":"Edgar"}' --sec $F
say -k 3 -p $FP --sec $ME
say -k 10002 -t r=ws://$FROM_PHONE --sec $ME
say -k 10002 -t r=ws://$FROM_PHONE --sec $F
# Both take private messages on the local relay.
say -k 10050 -t relay=ws://$FROM_PHONE --sec $ME
say -k 10050 -t relay=ws://$FROM_PHONE --sec $F
# The test account's media server is the local one: uploads stay here.
say -k 10063 -t server=http://$FROM_PHONE --sec $ME
say -k 1 -c "Once upon a midnight dreary, from the Rust core on Android" --sec $F
say -k 1 -c "a note of my own, read from the encrypted store" --sec $ME
say -k 1 -c "Quoth the raven: it compiles" --sec $F
# NM_SYNCED=1: decks saved from "another device", waiting to be synced in.
if [ -n "$NM_SYNCED" ]; then
    decks='{"v":1,"data":{"active":0,"decks":[{"id":"s1","name":"From my desk","columns":[{"id":"c1","title":"Synced notes","feed":"notes"},{"id":"c2","title":"Notifications","feed":"notifications"}]},{"id":"s2","name":"Second deck","columns":[]}]}}'
    say -k 30078 -d nevermore/decks -c "$(nak encrypt --sec $ME -p $(nak key public $ME </dev/null) "$decks" </dev/null)" --sec $ME
fi
(NOSTR_SECRET_KEY="$ME" setsid nohup nak bunker $RELAY </dev/null > bunker.log 2>&1 & echo $! > bunker.pid)
for i in $(seq 1 20); do link=$(grep -oE 'bunker://[^ ]+' bunker.log | head -1); [ -n "$link" ] && break; sleep 0.5; done
link=${link//127.0.0.1/10.0.2.2}
adb wait-for-device
for i in $(seq 1 100); do [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 3; done
adb install -r "$APK" | tail -1
adb shell pm clear app.nevermore >/dev/null
for p in POST_NOTIFICATIONS RECORD_AUDIO; do adb shell pm grant app.nevermore android.permission.$p; done
adb logcat -c
adb shell am start -n app.nevermore/.MainActivity -e relay ws://$FROM_PHONE -e bunker "'$link'" >/dev/null
for i in $(seq 1 30); do ui list | grep -q "Hosty" && { echo "signed in"; exit 0; }; sleep 2; done
echo "didn't reach the deck"; ui list | head -5; exit 1
