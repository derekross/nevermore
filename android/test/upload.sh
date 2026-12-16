#!/bin/bash
# Posts a note with a photo: picks it in the system photo picker, uploads it
# to the (local) media server, posts, then checks the note on the relay and
# that the server hands the same file back. Run after up.sh.
source "$(dirname "$0")/env.sh"; cd "$WORK"
fail() { echo "FAIL: $1"; ui list | head -12; exit 1; }
command -v magick >/dev/null || { echo "needs ImageMagick"; exit 1; }
magick -size 640x480 gradient:'#9a5cff'-'#08070b' -set comment "GPSDATA-should-not-leave" photo.jpg
adb push photo.jpg /data/local/tmp/nm-test-photo.jpg >/dev/null
adb shell 'mkdir -p /sdcard/Pictures; cp /data/local/tmp/nm-test-photo.jpg /sdcard/Pictures/nm-test-photo.jpg'
adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Pictures/nm-test-photo.jpg >/dev/null; sleep 3
adb shell input tap 980 2180; sleep 2                      # the compose button
ui tapx "Photo or video" || fail "no composer"; sleep 4
ui tap "Photo taken on" || fail "the photo isn't in the picker"; sleep 2
ui tap "Add (" || fail "couldn't confirm the pick"
for i in $(seq 1 30); do sleep 2; ui list | grep -q "✕" && break; done
ui list | grep -q "✕" || fail "the upload didn't finish"
adb shell input tap 540 800; adb shell input text "upload%stest"
ui tapx "Post" || fail "no Post button"; sleep 6
me=$(nak key public $ME </dev/null)
note=$(nak req -k 1 -a $me -l 1 $RELAY </dev/null 2>/dev/null)
url=$(echo "$note" | grep -oE 'http://[^ "\\]+\.jpg' | head -1)
echo "$note" | grep -q '"imeta"' || fail "the note has no imeta tag"
[ -n "$url" ] || fail "the note has no media link"
curl -sL --max-time 10 -o back.jpg "${url//10.0.2.2/127.0.0.1}" || fail "the server didn't serve the file"
sha=$(sha256sum back.jpg | cut -d' ' -f1)
echo "$note" | grep -q "x $sha" || fail "the served file isn't the one the note names"
grep -aq "GPSDATA" back.jpg && fail "the photo's metadata was uploaded"
adb logcat -d | grep -q "FATAL EXCEPTION" && fail "the app crashed"
echo "PASS: photo uploaded, posted, served back, metadata stripped"
