#!/bin/bash
# Builds Nevermore's Rust core for Android and generates its Kotlin bindings.
# Needs: the Android NDK (ANDROID_NDK_HOME), `cargo install cargo-ndk`, and
# `rustup target add aarch64-linux-android x86_64-linux-android`.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to the Android NDK}"
export ANDROID_NDK_HOME
# Opus is built by CMake, which needs to be told the ABI.
export CMAKE_TOOLCHAIN_FILE_aarch64_linux_android=$here/cmake/aarch64-linux-android.cmake
export CMAKE_TOOLCHAIN_FILE_x86_64_linux_android=$here/cmake/x86_64-linux-android.cmake

cd "$root"
# The "mobile" profile (Cargo.toml): built for size, with what must be fast left fast.
cargo ndk -t arm64-v8a -t x86_64 --platform 26 -o "$here/app/src/main/jniLibs" \
    build -p nm-mobile --profile mobile --locked

# The Kotlin side is generated from the library itself.
cargo build -p nm-mobile --locked
cargo run -q -p nm-mobile --features bindgen --bin uniffi-bindgen --locked -- \
    generate --library target/debug/libnm_mobile.so --language kotlin \
    --out-dir "$here/app/build/generated/uniffi"

# The audio code (Oboe) is C++, so the app has to carry the C++ runtime.
sysroot=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib
cp "$sysroot/aarch64-linux-android/libc++_shared.so" "$here/app/src/main/jniLibs/arm64-v8a/"
cp "$sysroot/x86_64-linux-android/libc++_shared.so" "$here/app/src/main/jniLibs/x86_64/"

# What the phone doesn't need to run it: a third of the download.
strip=$(echo "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-strip)
"$strip" "$here"/app/src/main/jniLibs/*/*.so
