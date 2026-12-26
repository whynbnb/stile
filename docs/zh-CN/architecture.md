# Stile 架构设计

[English](../en/architecture.md) | 简体中文

## 数据包路径

```
                      ┌──────────────────────────── stile-core (Rust) ───────────────────────────┐
 apps                  │                                                                          │
  │  OS routing table   │   tun::AsyncDevice          ipstack                    proxy clients     │
  ▼                     │        │                       │                              │           │
 TUN device ◀───────────┼────────┘                       │                              │           │
  (utun / tun / wintun) │        raw IP packets          │                              │           │
                        │            │                   ▼                              ▼           │
                        │            └─────────▶  TCP / UDP / ICMP  ──▶  SOCKS5 CONNECT / HTTP CONNECT
                        │                        userspace netstack      SOCKS5 UDP ASSOCIATE
                        │                              │
                        │                              ├─▶ :53  ──▶ fake-IP resolver
                        │                              └─▶ UDP  ──▶ SOCKS5 UDP relay
                        └──────────────────────────────────────────────────────────────────────┘
```

1. 操作系统将流量路由到由 `tun` crate 创建的 TUN 网卡。
2. `ipstack` 解析每个 IP 数据包并转换为流式对象
   （`IpStackTcpStream` / `IpStackUdpStream`）——TCP 在用户态终结，UDP
   数据报按流暴露。
3. `stile-core` 驱动这些流：
   - TCP → SOCKS5 `CONNECT` 或 HTTP `CONNECT`，随后双向转发。
   - UDP → SOCKS5 `UDP ASSOCIATE`（HTTP 代理除外）。
   - 53 端口 → DNS 处理器（Fake-IP 或隧道 DNS）。
4. 上游 Socket 通过 `netio` 创建，它会在 `connect(2)` 之前执行平台的
   *protect* 钩子（Android）。

## 六个关键难题

### 1. DNS 泄漏

Stile **绝不会向本机真实解析器发送 DNS 查询**。

- **Fake-IP（默认）。** 本地解析器拦截 `:53`（UDP *与* TCP 均拦截）。对于
  `A`/`AAAA` 查询，它从 `198.18.0.0/15` 分配地址并记录
  `Fake-IP ↔ 域名` 映射。客户端连接伪造地址；引擎查出域名并交给代理，由代理
  在远端解析。由于域名会传给代理，CDN/SNI 的正确性也得以保留。
- **隧道模式。** `A`/`AAAA`（以及其他所有记录类型）以 **DNS-over-TCP**
  通过代理转发到 `dns.server`。查询在隧道内离开本机，因此同样不会泄漏。
- 关闭 IPv6 时，`AAAA` 应答为 **NODATA**，促使应用回退到 IPv4，而不是通过
  IPv6 泄漏。

只有 DoH/DoT（443/853 端口）无法检查；但这些流量仍会走隧道，因此不会泄漏——
它们只是使用自己的远端解析器。

### 2. UDP

- SOCKS5 代理：单个 `UDP ASSOCIATE` 控制连接复用所有数据报。中继会返回每个
  应答的源地址，引擎通过小型路由表将其映射回所属的 `IpStackUdpStream`。
  实际效果接近 full-cone。
- HTTP 代理：无法隧道化 UDP；UDP 流会被记录并丢弃，因此 QUIC/游戏会降级。
  （`udpgw` 这类 UDP-over-TCP 网关是自然扩展方向。）
- 单个 UDP 关联复用所有本地流。来自 IP 目标的应答按源 IP/端口匹配；Fake-IP
  域名目标的应答按目标端口匹配，因此同一端口上两个并发的域名流可能产生歧义
  （这是无流 ID 的多路复用 SOCKS5 UDP 的固有限制）。

### 3. 路由回环

代理主机名会在隧道建立**之前**解析（使用系统解析器；填写字面 IP 可避免把代理
主机名发送给本地 DNS），并为后续连接缓存，解析出的地址会通过**原始网关**安装
为**旁路路由**。
随后引擎添加指向 TUN 网卡的 `0.0.0.0/1` + `128.0.0.0/1`（开启 IPv6 时还包括
`::/1` + `8000::/1`）。两条 `/1` 路由可以在*不删除默认路由*的情况下覆盖它，
因此清理时精确且安全。

Android 上不修改路由表：应用通过 `stile-ffi/src/android.rs` 中的 JNI 桥，对每个
上游 Socket 调用 `VpnService.protect(fd)`。

### 4. IPv6

IPv6 是**手动开启**的，但 IPv6 流量始终会被捕获，避免绕过隧道泄漏。关闭时，
AAAA 应答会被抑制，`::/1` + `8000::/1` 仍会路由到 TUN（或使用内核 blackhole
作为回退），引擎会丢弃 IPv6 流；Android 上 VPN 仍会声明 IPv6 路由。开启时，
网卡会获得 `fd00::1/128`，添加 `::/1` + `8000::/1` 路由，并且 AAAA 查询会收到
Fake IPv6 应答。

### 5. MTU

默认 **1400**。用户态网络栈本身不增加头部开销，但隧道及任何上游封装
（WireGuard、TLS）都会占用余量；在典型的 1500 字节路径上，1400 可以避免分片。
该值会被限制在 `[1280, 1500]` 内，并同时下发给 TUN 设备和 netstack。

### 6. 性能

- `ipstack` 在 Rust 中终结 TCP/UDP，无需每个数据包一次内核往返；缓冲区按会话
  限制，而非全局共享。
- TCP 代理路径使用**固定的 `tokio::io::split` + 双向复制**，配合 32 KiB
  缓冲区，代理连接时不会逐包分配内存。
- 引擎运行在多线程 Tokio runtime 上，每个连接是独立任务。`SESSION_LIMIT`
  限制洪水场景下的内存占用。
- Release 配置启用 thin LTO、单 codegen unit 和 strip。

**内核可能更快的情况。** 在 Linux 上，内核 TUN + `TPROXY` + `redsocks`
风格的方案在高连接速率下可能优于用户态网络栈，因为它避免了重新实现 TCP。
Stile 有意在峰值吞吐上做出一点牺牲，以换取可移植性、正确性以及四个平台统一
的代码路径。如果 Linux 上的原始吞吐是首要目标，网络层已隔离在 `stile-core`
之后，可以替换为 TPROXY 后端而无需改动 Flutter 应用。

## 模块划分

| 模块 | 职责 |
| --- | --- |
| `config` | JSON 配置模型 |
| `tun` | 各平台 TUN 创建、数据包信息规范化 |
| `engine` | accept 循环、TCP/UDP/DNS 分发、生命周期 |
| `proxy::socks5` | SOCKS5 握手、`CONNECT`、`UDP ASSOCIATE` |
| `proxy::http` | HTTP `CONNECT`（含 Basic 认证） |
| `proxy::udp` | SOCKS5 UDP 中继与应答解复用 |
| `dns` | 最小 DNS 线格式（解析问题、构造应答） |
| `fakeip` | 带 TTL/LRU 淘汰的伪造地址分配器 |
| `routing` | 平台路由表管理（`RouteGuard`） |
| `netio` | 受保护 Socket 辅助（`VpnService.protect`） |
| `stats` / `logging` | 计数器与界面日志环形缓冲区 |
