# Emulator tests

Scripts that drive the debug build in an Android emulator against a local
relay (`nak serve`, which is also the media server) and a local signer.
Nothing leaves the machine. They need `nak`, ImageMagick, the Android SDK
with an AVD (default name `nevermore-trial`, override with `NM_AVD`).

    android/build-core.sh && (cd android && ./gradlew assembleDebug)
    android/test/up.sh        # emulator, relay, accounts, install, sign in
    android/test/upload.sh    # photo upload through the composer
    android/test/down.sh

`ui.sh list` prints what's on screen; `ui.sh tap "text"` taps it. Run files
go in `$NM_TEST_DIR` (default: a folder under the temp directory).

HTTPS itself (certificate checking on Android) isn't covered by the local
media server, which is plain HTTP: the GIF picker is the quickest check of
that, since it talks to a real HTTPS service.
