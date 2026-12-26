# Stile architecture

English | [简体中文](../zh-CN/architecture.md)

## Packet path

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

1. The OS routes traffic into a TUN interface created by the `tun` crate.
2. `ipstack` parses each IP packet and turns it into a stream-like object
   (`IpStackTcpStream` / `IpStackUdpStream`) — TCP is terminated in userspace,
   UDP datagrams are surfaced per flow.
3. `stile-core` drives those streams:
   - TCP → SOCKS5 `CONNECT` or HTTP `CONNECT`, then a bidirectional copy.
   - UDP → SOCKS5 `UDP ASSOCIATE` (unless the proxy is HTTP).
   - port 53 → the DNS handler (fake-IP or tunnelled DNS).
4. Upstream sockets are created through `netio`, which runs the platform
   *protect* hook (Android) before `connect(2)`.

## The six hard problems

### 1. DNS leaks

Stile **never sends a DNS query to a real resolver on the host**.

- **Fake-IP (default).** A local resolver intercepts `:53` (both UDP *and* TCP).
  For `A`/`AAAA` questions it allocates an address from `198.18.0.0/15` and
  remembers `fake-IP ↔ domain`. The client connects to the fake address; the
  engine looks the domain up and hands it to the proxy, which resolves remotely.
  Because names travel to the proxy, CDN/SNI correctness is preserved too.
- **Tunnel.** `A`/`AAAA` (and every other record type) are forwarded to
  `dns.server` through the proxy as **DNS-over-TCP**. The queries leave inside
  the tunnel, so there is no leak either.
- `AAAA` is answered with **NODATA** when IPv6 is disabled, so apps fall back to
  IPv4 instead of leaking IPv6.

Only DoH/DoT (ports 443/853) cannot be inspected; those flows are still tunnelled
and therefore do not leak — they simply use their own remote resolver.

### 2. UDP

- SOCKS5 proxies: a single `UDP ASSOCIATE` control connection multiplexes all
  datagrams. The relay returns the source address of each reply, which the engine
  maps back to the owning `IpStackUdpStream` through a small routing table. This
  is full-cone for practical purposes.
- HTTP proxies: UDP cannot be tunnelled; UDP flows are logged and dropped, so
  QUIC/games degrade. (A `udpgw` UDP-over-TCP gateway is the natural extension.)
- One UDP association multiplexes all local flows. Replies from IP targets are
  matched by source IP/port; replies for fake-IP domain targets are matched by
  destination port, so two concurrent domain flows on the same port can be
  ambiguous (a limitation of multiplexed SOCKS5 UDP without flow IDs).

### 3. Route loops

The proxy's hostname is resolved **before** the tunnel is brought up (via the
host resolver; configure a literal IP to avoid sending the proxy hostname to
local DNS), cached for all later connections, and the resulting addresses are
installed as **bypass routes via the original gateway**.
The engine then adds `0.0.0.0/1` + `128.0.0.0/1` (and `::/1` + `8000::/1` when
IPv6 is on) pointing at the TUN device. Two `/1` routes override the default
route *without deleting it*, which makes teardown exact and safe.

On Android there is no route editing: the app calls
`VpnService.protect(fd)` on every upstream socket via the JNI bridge in
`stile-ffi/src/android.rs`.

### 4. IPv6

IPv6 is **opt-in**, but IPv6 traffic is always captured so it cannot leak around
the tunnel. When disabled, AAAA answers are suppressed, `::/1` + `8000::/1` are
still routed to the TUN (or a kernel blackhole fallback) and IPv6 flows are
dropped by the engine; on Android the VPN still claims the IPv6 route. When
enabled, the interface gets `fd00::1/128`, `::/1` + `8000::/1` routes are added,
and AAAA questions receive fake IPv6 answers.

### 5. MTU

Default **1400**. The userspace stack adds no headers of its own, but the tunnel
and any upstream encapsulation (WireGuard, TLS) consume headroom; 1400 avoids
fragmentation on typical 1500-byte paths. The value is clamped to `[1280, 1500]`
and pushed to the TUN device *and* the netstack.

### 6. Performance

- `ipstack` terminates TCP/UDP in Rust without a kernel round-trip per packet;
  buffers are bounded and per-session, not global.
- The TCP proxy path uses a **pinned `tokio::io::split` + bidirectional copy**
  with 32 KiB buffers, so proxying a connection never allocates per packet.
- The engine runs on a multi-threaded Tokio runtime; each connection is an
  independent task. A `SESSION_LIMIT` bounds memory under floods.
- Release profile uses thin LTO, one codegen unit and `strip`.

**When the kernel can do better.** On Linux, a kernel TUN + `TPROXY` +
`redsocks`-style setup can beat a userspace stack at high connection rates,
because it avoids re-implementing TCP. Stile deliberately trades a little peak
throughput for portability, correctness and a single code path across all four
targets. If raw throughput on Linux is the priority, the networking layer is
isolated behind `stile-core` and can be swapped for a TPROXY backend without
touching the Flutter app.

## Module map

| Module | Responsibility |
| --- | --- |
| `config` | the JSON configuration model |
| `tun` | TUN creation per OS, packet-information normalisation |
| `engine` | accept loop, TCP/UDP/DNS dispatch, lifecycle |
| `proxy::socks5` | SOCKS5 handshake, `CONNECT`, `UDP ASSOCIATE` |
| `proxy::http` | HTTP `CONNECT` (with Basic auth) |
| `proxy::udp` | SOCKS5 UDP relay + reply demultiplexing |
| `dns` | minimal DNS wire format (parse question, build answers) |
| `fakeip` | fake address allocator with TTL/LRU eviction |
| `routing` | platform routing table management (`RouteGuard`) |
| `netio` | protected socket helpers (`VpnService.protect`) |
| `stats` / `logging` | counters and the UI log ring buffer |
