<img src="docs/assets/icon.png" width="112" alt="Stile app icon">

# Stile

> Vibe Coded with (DeepSeek V4.1 Flash 1214 / OpenCode / HITL)

English | [简体中文](README.zh-CN.md)

Stile is a cross-platform **SOCKS5 / HTTP proxy → TUN/VPN** client for
**Android, Windows, macOS and Linux**, built with **Flutter** for the UI and
**Rust** for everything on the network path.

It creates a TUN interface, terminates TCP/UDP in a userspace network stack
(no root-level packet mangling and no kernel module), and forwards every flow
through your SOCKS5 or HTTP proxy. DNS is answered locally with fake IPs so it
cannot leak.

```text
apps ── OS routes ──▶ TUN ── ipstack ──▶ TCP/UDP/DNS streams ──▶ SOCKS5/HTTP proxy
```

## Features

- **TUN → proxy** for TCP (`CONNECT`) and UDP (`UDP ASSOCIATE`).
- **Fake-IP DNS** by default; optional tunnelled DNS-over-TCP.
- DNS for **both TCP and UDP port 53** is intercepted.
- Proxy endpoint resolved before the tunnel comes up, with automatic bypass
  routes to prevent loops.
- **IPv6 is opt-in**; IPv6 traffic is captured/blocked when disabled.
- **Android** uses a real `VpnService` and protects every upstream socket via
  JNI (`VpnService.protect`).
- MTU 1400 by default (1280–1500 recommended), live traffic counters and log
  streaming, and a `stile` CLI for desktop debugging.
- **Responsive UI** that adapts to phones, tablets, foldables and landscape
  screens with multi-column layouts on wide displays.

## Quick start

```bash
# Desktop (macOS / Linux / Windows)
./scripts/build_native.sh --copy
cd app && flutter run -d macos

# Android
./scripts/build_android.sh
cd app && flutter build apk --release

# CLI (requires administrative privileges)
cargo build --release -p stile-cli --manifest-path rust/Cargo.toml
sudo ./rust/target/release/stile --proxy socks5://127.0.0.1:1080
```

## Documentation

- [Architecture](docs/en/architecture.md) — packet path, DNS/UDP/routing/IPv6
  design and performance notes
- [Building & packaging](docs/en/building.md) — desktop, Android, CLI, tests and
  distribution artifacts
- [Configuration](docs/en/configuration.md) — JSON schema, defaults and engine
  options

中文文档：[架构设计](docs/zh-CN/architecture.md) ·
[构建与打包](docs/zh-CN/building.md) · [配置说明](docs/zh-CN/configuration.md)

## License

Stile is free software licensed under the **GNU General Public License v3.0**.
See [`LICENSE`](LICENSE).
