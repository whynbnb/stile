#!/usr/bin/env bash
#
# Cross-compile the Stile native library for Android and drop the .so files into
# the Flutter app's jniLibs directory.
#
# Prerequisites:
#   rustup target add aarch64-linux-android armv7-linux-androideabi \
#                     x86_64-linux-android i686-linux-android
#   cargo install cargo-ndk
#   Android NDK installed (ANDROID_NDK_HOME or ANDROID_HOME/ndk/<ver>)
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUST_DIR="$ROOT/rust"
JNI_DIR="$ROOT/app/android/app/src/main/jniLibs"

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "cargo-ndk is required: cargo install cargo-ndk" >&2
  exit 1
fi

mkdir -p "$JNI_DIR/arm64-v8a" "$JNI_DIR/armeabi-v7a" "$JNI_DIR/x86_64" "$JNI_DIR/x86"

# 16 KB page size alignment for modern Android releases.
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"

cargo ndk \
  -t arm64-v8a -t armeabi-v7a -t x86_64 -t x86 \
  -o "$JNI_DIR" \
  --manifest-path "$RUST_DIR/Cargo.toml" \
  build --release -p stile-ffi

echo "==> Android libraries written to $JNI_DIR"
find "$JNI_DIR" -name '*.so' -maxdepth 2 -print
