# Opus is built by CMake, which has to be told which Android ABI it is
# building for (the NDK's toolchain file assumes 32-bit ARM otherwise).
set(ANDROID_ABI arm64-v8a)
set(ANDROID_PLATFORM android-26)
include($ENV{ANDROID_NDK_HOME}/build/cmake/android.toolchain.cmake)
