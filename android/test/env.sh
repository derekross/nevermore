# Shared by the emulator test scripts (source it). Everything a run writes
# goes in $WORK, outside the repository.
export ANDROID_HOME=${ANDROID_HOME:-$HOME/Android/Sdk}
export ANDROID_AVD_HOME=${ANDROID_AVD_HOME:-$HOME/.config/.android/avd}
export PATH=$ANDROID_HOME/platform-tools:$PATH
export ANDROID_SERIAL=${ANDROID_SERIAL:-emulator-5554}
AVD=${NM_AVD:-nevermore-trial}
WORK=${NM_TEST_DIR:-${TMPDIR:-/tmp}/nevermore-android-test}
mkdir -p "$WORK"
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
APK=$HERE/../app/build/outputs/apk/debug/app-debug.apk
PORT=17778
RELAY=ws://127.0.0.1:$PORT
# The emulator reaches this machine at 10.0.2.2.
FROM_PHONE=10.0.2.2:$PORT
# A throwaway key, used only against the local relay.
ME=2ff3bb35ccfb1e7f294efb100bf21eba3bc207fee63e0b5634fcff6312220358
ui() { "$HERE/ui.sh" "$@"; }
