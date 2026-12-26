# Stile

A cross-platform **SOCKS5 / HTTP proxy → TUN/VPN** client for **Android, Windows,
macOS and Linux**, built with **Flutter** for the UI and **Rust** for everything
on the network path.

Stile creates a TUN interface, terminates TCP/UDP in a userspace network stack
(so no root-level packet mangling and no kernel module), and forwards every
flow through your SOCKS5 or HTTP proxy. DNS is answered locally with fake IPs so
it can never leak.

```
   apps ──OS routes──▶ TUN ──ipstack──▶ TCP/UDP/DNS streams ──▶ SOCKS5/HTTP proxy
```

## Features

- **TUN → proxy** for TCP (`CONNECT`) and UDP (`UDP ASSOCIATE`).
- **Fake-IP DNS** (default): queries are answered locally from `198.18.0.0/15`;
  the real names are resolved by the proxy. No DNS leak, and the proxy sees
  hostnames, not bare IPs.
- **Tunnelled DNS** alternative: forward queries to a resolver *through* the
  proxy using DNS-over-TCP.
- **DNS for TCP and UDP** (port 53) is intercepted, not just UDP.
- **Route loop prevention**: the proxy endpoint is resolved *before* the tunnel
  comes up and a bypass route is installed, so upstream sockets leave through
  the physical interface.
- **IPv6 is opt-in** (dual stack when enabled, explicitly NODATA when disabled).
- **MTU 1400** by default, tunable 1280–1500.
- **Android** uses a real `VpnService` and calls `VpnService.protect(fd)` on
  every upstream socket through a JNI bridge.
- Live traffic counters and log streaming in the UI.
- A `stile` CLI for desktop debugging.

## Repository layout

```
rust/
  stile-core/   engine: netstack glue, proxy clients, DNS, routing
  stile-cli/    `stile` command line runner
  stile-ffi/    C ABI + Android JNI bridge (consumed by Flutter)
app/            Flutter front-end (android / macos / linux / windows)
scripts/        native build helpers
docs/           architecture and design notes
```

## Building

### Desktop (macOS / Linux / Windows)

```bash
# Build the native library and copy it next to the Flutter runner.
./scripts/build_native.sh --copy

# Run the app. On macOS you can also point at the dylib directly:
cd app
flutter run -d macos --dart-define=STILE_LIB="$PWD/../rust/target/release/libstile.dylib"
```

For a distributable macOS bundle, add `libstile.dylib` to a Xcode *Copy Files*
build phase (destination *Frameworks*); the loader also searches `@rpath`.

### Android

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi \
                  x86_64-linux-android i686-linux-android
cargo install cargo-ndk
./scripts/build_android.sh
cd app && flutter build apk
```

The Kotlin layer (`StileVpnService`) establishes the VPN, detaches the TUN file
descriptor and hands it to Rust. Routes are owned by Android, so the Flutter app
forces `route.manage = false`.

### CLI

```bash
cargo build --release --manifest-path rust/Cargo.toml -p stile-cli
sudo ./rust/target/release/stile --proxy socks5://127.0.0.1:1080

# options
#   --dns fake-ip|tunnel|disabled   --dns-server 1.1.1.1:53
#   --mtu 1400   --ipv6   --no-route   --bypass 192.168.0.0/16
```

> Creating a TUN interface and editing routes needs administrative privileges.

## Configuration

The engine is driven by a single JSON document (produced by the Flutter app):

```json
{
  "proxy": { "kind": "socks5", "server": "proxy.example.com", "port": 1080,
             "username": "bob", "password": "secret", "udp": true },
  "dns":   { "mode": "fake_ip", "server": "1.1.1.1:53",
             "fake_ipv4": "198.18.0.0/15", "fake_ipv6": "fdfe:dcba:9876::/48",
             "fake_ip_max": 8192, "fake_ip_ttl": 600 },
  "tun":   { "name": null, "address": "10.0.0.1", "netmask": "255.255.255.0",
             "address_v6": "fd00::1", "mtu": 1400, "enable_ipv6": false },
  "route": { "manage": true, "auto_bypass_proxy": true, "bypass": [] },
  "log_level": "info"
}
```

## Design notes

See [`docs/architecture.md`](docs/architecture.md) for the full rationale behind
DNS handling, UDP, route loops, IPv6, MTU and the performance model.

## Limitations

- HTTP proxies are TCP-only: UDP (QUIC, some games, WebRTC) degrades to TCP.
- DNS-over-HTTPS/TLS is not intercepted; it is tunnelled like any other TLS
  flow (no leak, but it uses the remote resolver instead of fake-IP).
- ICMP (ping) is not proxied.
- Windows routing is best-effort and less battle-tested than Linux/macOS.
- If the proxy server is configured as a hostname, that hostname is resolved
  via the local system resolver before the tunnel comes up; configure an IP
  address to avoid disclosing the proxy hostname to local DNS.

## License

MIT.
