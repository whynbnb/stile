<img src="docs/assets/icon.png" width="112" alt="Stile 应用图标">

# Stile

> Vibe Coding而成（DeepSeek V4.1 Flash 1214 / OpenCode / HITL）  
> Build · hub/deepseek-flash mg · high  
> GPLv3 开源

[English](README.md) | 简体中文

Stile 是一款跨平台的 **SOCKS5 / HTTP 代理 → TUN/VPN** 客户端，支持
**Android、Windows、macOS 和 Linux**。界面使用 **Flutter**，网络路径全部由
**Rust** 实现。

它创建 TUN 网卡，在用户态网络栈中终结 TCP/UDP（无需内核模块、无需 root
级抓包改包），并把所有流量通过 SOCKS5 或 HTTP 代理转发。DNS 默认由本地
Fake-IP 应答，因此不会发生 DNS 泄漏。

```text
apps ── OS routes ──▶ TUN ── ipstack ──▶ TCP/UDP/DNS streams ──▶ SOCKS5/HTTP proxy
```

## 功能特性

- **TUN → 代理**：支持 TCP（`CONNECT`）与 UDP（`UDP ASSOCIATE`）。
- 默认使用 **Fake-IP DNS**；也可选隧道内 DNS-over-TCP。
- 同时拦截 **TCP 与 UDP 53 端口**的 DNS 请求。
- 在建立隧道前解析代理地址，并自动添加旁路路由，避免代理回环。
- **IPv6 需手动开启**；关闭时会捕获并丢弃 IPv6 流量，避免泄漏。
- **Android** 使用真实的 `VpnService`，通过 JNI 调用 `VpnService.protect`
  保护所有上游 Socket。
- 默认 MTU 1400（建议 1280–1500），支持实时流量统计、日志流以及桌面调试用
  的 `stile` CLI。

## 快速开始

```bash
# 桌面端（macOS / Linux / Windows）
./scripts/build_native.sh --copy
cd app && flutter run -d macos

# Android
./scripts/build_android.sh
cd app && flutter build apk --release

# CLI（需要管理员权限）
cargo build --release -p stile-cli --manifest-path rust/Cargo.toml
sudo ./rust/target/release/stile --proxy socks5://127.0.0.1:1080
```

## 文档

- [架构设计](docs/zh-CN/architecture.md) — 数据包路径、DNS/UDP/路由/IPv6 设计
  与性能说明
- [构建与打包](docs/zh-CN/building.md) — 桌面端、Android、CLI、测试与发布产物
- [配置说明](docs/zh-CN/configuration.md) — JSON 配置字段、默认值与引擎选项

English docs: [Architecture](docs/en/architecture.md) ·
[Building & packaging](docs/en/building.md) ·
[Configuration](docs/en/configuration.md)

## 许可证

Stile 是自由软件，基于 **GNU General Public License v3.0** 开源。
详见 [`LICENSE`](LICENSE)。
