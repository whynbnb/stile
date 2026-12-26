# 构建与打包

[English](../en/building.md) | 简体中文

## 环境要求

- Rust 1.82 或更高版本（见 workspace 的 `rust-version`）。
- Flutter 及目标平台对应的桌面/Android 工具链。
- Android 构建额外需要 Android SDK、NDK 与 `cargo-ndk`。
- 创建 TUN 网卡和修改路由表需要管理员权限。

## 桌面端（macOS / Linux / Windows）

```bash
# 构建原生库并复制到 Flutter runner 旁边
./scripts/build_native.sh --copy

# 运行应用
cd app
flutter run -d macos
```

`scripts/build_native.sh` 默认以 release 模式构建 `stile-ffi`，传入 `--debug`
可构建 debug 版本。在 macOS 上，如果同时安装了 `aarch64-apple-darwin` 与
`x86_64-apple-darwin` 两个 Rust target，脚本会用 `lipo` 合并出 universal
`libstile.dylib`。

也可以不复制库，通过环境变量直接指定：

```bash
cd app
flutter run -d macos --dart-define=STILE_LIB="$PWD/../rust/target/release/libstile.dylib"
```

macOS Xcode 工程包含两个构建阶段：

- **Build Stile Native Library**：执行 `scripts/build_native.sh --copy`。
- **Bundle Framework**：以 `CodeSignOnCopy` 方式将 `libstile.dylib` 复制到
  `Contents/Frameworks`。

因此 `flutter build macos --release` 会生成自包含的 `Stile.app`。当前包仅为
ad-hoc 签名，未经 Developer ID 签名和公证，在其他机器上可能触发 Gatekeeper
提示。

Linux 和 Windows 在执行 `scripts/build_native.sh --copy` 后，使用
`flutter build linux` / `flutter build windows` 构建即可。图标已配置完成：

- Windows：多尺寸 `app/windows/runner/resources/app_icon.ico`。
- Linux：窗口图标为 `runner/resources/app_icon.png`，CMake 会把 hicolor
  多尺寸图标安装到 `share/icons/hicolor/<size>/apps/`。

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
# 或分 ABI 构建：
flutter build apk --release --split-per-abi
```

`scripts/build_android.sh` 会在 `rust/` 目录下运行 `cargo ndk`，为
`arm64-v8a`、`armeabi-v7a`、`x86_64`、`x86` 四种 ABI 编译
`libstile.so` 并写入 `app/android/app/src/main/jniLibs/`，同时启用 16 KB
页对齐。

应用 ID 与 namespace 为 `me.whynbnb.stile`。Kotlin 层（`StileVpnService`）
负责建立 VPN、取出 TUN 文件描述符并交给 Rust。路由由 Android 管理，因此
Flutter 端强制设置 `route.manage = false`。JNI 导出符号为
`Java_me_whynbnb_stile_StileVpnService_*`。

## CLI

```bash
cargo build --release -p stile-cli --manifest-path rust/Cargo.toml
sudo ./rust/target/release/stile --proxy socks5://127.0.0.1:1080
```

参数说明：

| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `--proxy <url>` | `socks5://127.0.0.1:1080` | `socks5://[user[:pass]@]host:port` 或 `http://...` |
| `--tun-name <name>` | 系统默认 | TUN 网卡名称 |
| `--mtu <n>` | `1400` | 网卡 MTU |
| `--dns <mode>` | `fake-ip` | `fake-ip`、`tunnel` 或 `disabled` |
| `--dns-server <ip:port>` | `1.1.1.1:53` | `--dns tunnel` 使用的上游解析器 |
| `--ipv6` | 关闭 | 开启 IPv6 双栈 |
| `--no-route` | 关闭 | 不修改系统路由表 |
| `--bypass <cidr>` | — | 追加旁路网段（可重复） |
| `--log <filter>` | `info` | tracing 过滤器，例如 `debug` |
| `--dry-run` | 关闭 | 输出最终 JSON 配置后退出 |

## 测试

```bash
cargo test --workspace --manifest-path rust/Cargo.toml
cd app && flutter test
```

## 发布产物

发布包输出到 `dist/`（已被 git 忽略）：

- `Stile-<version>-universal.apk` — 包含全部 ABI 的通用 APK。
- `Stile-<version>-arm64-v8a.apk` — arm64 分架构 APK。
- `Stile-<version>-macos-universal.zip` — 压缩的 `Stile.app`。
- `Stile-<version>-macos-universal.dmg` — 包含 `Stile.app` 的磁盘映像。

`dist/`、复制生成的 `jniLibs/*.so` 与 `Runner/libstile.dylib` 以及 Android
构建产物均不会提交到 Git。
