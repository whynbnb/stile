# Building & packaging

English | [简体中文](../zh-CN/building.md)

## Prerequisites

- Rust 1.82 or newer (workspace `rust-version`).
- Flutter with the desktop/Android toolchains for your target platform.
- Android builds additionally require the Android SDK, NDK and `cargo-ndk`.
- Creating a TUN device and modifying routes needs administrative privileges.

## Desktop (macOS / Linux / Windows)

```bash
# Build the native library and copy it next to the Flutter runner.
./scripts/build_native.sh --copy

# Run the app.
cd app
flutter run -d macos
```

`scripts/build_native.sh` builds `stile-ffi` in release mode. Add `--debug` for
a debug build. On macOS, if both `aarch64-apple-darwin` and
`x86_64-apple-darwin` Rust targets are installed, it links a universal
`libstile.dylib` with `lipo`.

The library can also be loaded explicitly without copying:

```bash
cd app
flutter run -d macos --dart-define=STILE_LIB="$PWD/../rust/target/release/libstile.dylib"
```

The macOS Xcode project includes two build phases:

- **Build Stile Native Library** runs `scripts/build_native.sh --copy`.
- **Bundle Framework** copies `libstile.dylib` into `Contents/Frameworks`
  with `CodeSignOnCopy`.

So `flutter build macos --release` produces a self-contained `Stile.app`. The
bundle is ad-hoc signed, not Developer ID signed or notarized; Gatekeeper may
warn on other machines.

For Linux and Windows, use `flutter build linux` / `flutter build windows`
after running `scripts/build_native.sh --copy`. Application icons are already
defined for both platforms:

- Windows: multi-size `app/windows/runner/resources/app_icon.ico`.
- Linux: window icon at `runner/resources/app_icon.png` and hicolor icons
  installed by CMake under `share/icons/hicolor/<size>/apps/`.

## Android

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi \
                  x86_64-linux-android i686-linux-android
cargo install cargo-ndk

export ANDROID_HOME="$HOME/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/<ndk-version>"

./scripts/build_android.sh

cd app
flutter build apk --release
# or per-ABI APKs:
flutter build apk --release --split-per-abi
```

`scripts/build_android.sh` runs `cargo ndk` from `rust/` for `arm64-v8a`,
`armeabi-v7a`, `x86_64` and `x86`, and writes `libstile.so` into
`app/android/app/src/main/jniLibs/`. It also enables 16 KB page-size alignment.

Application ID and namespace are `me.whynbnb.stile`. The Kotlin layer
(`StileVpnService`) establishes the VPN, detaches the TUN file descriptor and
hands it to Rust. Routes are owned by Android, so the Flutter app forces
`route.manage = false`. JNI exports are named
`Java_me_whynbnb_stile_StileVpnService_*`.

## CLI

```bash
cargo build --release -p stile-cli --manifest-path rust/Cargo.toml
sudo ./rust/target/release/stile --proxy socks5://127.0.0.1:1080
```

Options:

| Option | Default | Description |
| --- | --- | --- |
| `--proxy <url>` | `socks5://127.0.0.1:1080` | `socks5://[user[:pass]@]host:port` or `http://...` |
| `--tun-name <name>` | OS default | TUN interface name |
| `--mtu <n>` | `1400` | Interface MTU |
| `--dns <mode>` | `fake-ip` | `fake-ip`, `tunnel` or `disabled` |
| `--dns-server <ip:port>` | `1.1.1.1:53` | Resolver used by `--dns tunnel` |
| `--ipv6` | off | Enable dual-stack IPv6 |
| `--no-route` | off | Do not modify the OS routing table |
| `--bypass <cidr>` | — | Extra bypass network (repeatable) |
| `--log <filter>` | `info` | Tracing filter, e.g. `debug` |
| `--dry-run` | off | Print the effective JSON config and exit |

## Tests

```bash
cargo test --workspace --manifest-path rust/Cargo.toml
cd app && flutter test
```

## Distribution artifacts

Release packages are written to `dist/` (ignored by git):

- `Stile-<version>-universal.apk` — all ABIs in one APK.
- `Stile-<version>-arm64-v8a.apk` — arm64 split APK.
- `Stile-<version>-macos-universal.zip` — zipped `Stile.app`.
- `Stile-<version>-macos-universal.dmg` — disk image containing `Stile.app`.

The `dist/` folder, copied `jniLibs/*.so` and `Runner/libstile.dylib`, and
Android build outputs are intentionally ignored by Git.
