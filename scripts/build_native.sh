#!/usr/bin/env bash
#
# Build the Stile native library for a desktop target and (optionally) copy it
# next to the Flutter runner so `flutter run` can load it.
#
# Usage:
#   scripts/build_native.sh                 # host target, release
#   scripts/build_native.sh --debug         # debug build
#   scripts/build_native.sh --copy          # also copy into app/ runners
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUST_DIR="$ROOT/rust"
APP_DIR="$ROOT/app"

PROFILE="release"
CARGO_FLAGS=("--release")
for arg in "$@"; do
  case "$arg" in
    --debug) PROFILE="debug"; CARGO_FLAGS=() ;;
    *) ;;
  esac
done

COPY=0
for arg in "$@"; do [[ "$arg" == "--copy" ]] && COPY=1; done

echo "==> building stile-ffi ($PROFILE)"
cargo build -p stile-ffi "${CARGO_FLAGS[@]}" --manifest-path "$RUST_DIR/Cargo.toml"

case "$(uname -s)" in
  Darwin) LIB="libstile.dylib" ;;
  Linux)  LIB="libstile.so" ;;
  *)      LIB="stile.dll" ;;
esac
SRC="$RUST_DIR/target/$PROFILE/$LIB"
echo "==> built $SRC"

if [[ "$COPY" == "1" ]]; then
  case "$(uname -s)" in
    Darwin)
      DEST="$APP_DIR/macos/Runner"
      ;;
    Linux)
      DEST="$APP_DIR/linux"
      ;;
    *)
      DEST="$APP_DIR/windows"
      ;;
  esac
  mkdir -p "$DEST"
  cp "$SRC" "$DEST/"
  echo "==> copied to $DEST/$LIB"
  echo
  echo "For macOS, add '$LIB' to the Xcode 'Bundle Framework' / 'Copy Files'"
  echo "phase, or run with:"
  echo "  flutter run -d macos --dart-define=STILE_LIB=$SRC"
fi
