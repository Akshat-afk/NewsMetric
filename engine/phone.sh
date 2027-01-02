#!/bin/sh
# Builds the engine for the phone apps: engine/phone.sh android|ios   (both when neither is named)
# The first time, make the small model with engine/shrink_model.py. Android also needs ANDROID_HOME and its NDK.
set -eu
cd "$(dirname "$0")"
app=../mobile
# Or the apps would hold the folder names, and with them the user name, of whoever builds them
export RUSTFLAGS="--remap-path-prefix=$HOME=/build ${RUSTFLAGS:-}"
[ -f phone/model.onnx ] || { echo "No model yet. docs/APP.md says how to make it" >&2; exit 1; }

build() { # target, kind of library
  rustup target add "$1"
  cargo rustc --release --lib --target "$1" --crate-type "$2"
}

case "${1:-all}" in all|android)
  ndk=$(ls -d "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}"/ndk/* | tail -1)
  tools=$(ls -d "$ndk"/toolchains/llvm/prebuilt/*/bin)
  # 24 is the oldest Android the app runs on, see mobile/android/variables.gradle
  export CC_aarch64_linux_android="$tools/aarch64-linux-android24-clang" CXX_aarch64_linux_android="$tools/aarch64-linux-android24-clang++" \
    AR_aarch64_linux_android="$tools/llvm-ar" CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$tools/aarch64-linux-android24-clang"
  build aarch64-linux-android cdylib
  mkdir -p $app/android/app/src/main/jniLibs/arm64-v8a
  for lib in target/aarch64-linux-android/release/libnewsmetric_engine.so "$tools/../sysroot/usr/lib/aarch64-linux-android/libc++_shared.so"; do
    "$tools/llvm-strip" -o "$app/android/app/src/main/jniLibs/arm64-v8a/$(basename "$lib")" "$lib"
  done
esac

case "${1:-all}" in all|ios)
  export IPHONEOS_DEPLOYMENT_TARGET=15.1 # as in the Xcode project
  for pair in aarch64-apple-ios:iphoneos aarch64-apple-ios-sim:iphonesimulator; do
    build "${pair%%:*}" staticlib
    mkdir -p "$app/ios/App/Engine/${pair##*:}"
    cp "target/${pair%%:*}/release/libnewsmetric_engine.a" "$app/ios/App/Engine/${pair##*:}/"
  done
esac
