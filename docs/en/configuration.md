# Configuration

English | [简体中文](../zh-CN/configuration.md)

The engine is driven by a single JSON document. The Flutter app builds it from
the UI settings; the CLI exposes the most common fields as flags.

```json
{
  "proxy": {
    "kind": "socks5",
    "server": "proxy.example.com",
    "port": 1080,
    "username": "bob",
    "password": "secret",
    "udp": true
  },
  "dns": {
    "mode": "fake_ip",
    "server": "1.1.1.1:53",
    "fake_ipv4": "198.18.0.0/15",
    "fake_ipv6": "fdfe:dcba:9876::/48",
    "fake_ip_max": 8192,
    "fake_ip_ttl": 600
  },
  "tun": {
    "name": null,
    "address": "10.0.0.1",
    "netmask": "255.255.255.0",
    "address_v6": "fd00::1",
    "mtu": 1400,
    "enable_ipv6": false
  },
  "route": {
    "manage": true,
    "auto_bypass_proxy": true,
    "bypass": []
  },
  "log_level": "info"
}
```

## `proxy`

| Field | Default | Description |
| --- | --- | --- |
| `kind` | `socks5` | `socks5` or `http`. HTTP proxies are TCP-only. |
| `server` | `127.0.0.1` | Proxy hostname or IP. Resolved before the tunnel is created. |
| `port` | `1080` | Proxy port; must be non-zero. |
| `username` | `null` | Optional username (max 255 bytes for SOCKS5). |
| `password` | `null` | Optional password. |
| `udp` | `true` | Forward UDP via SOCKS5 `UDP ASSOCIATE`; ignored for HTTP. |

If `server` is a hostname it is resolved by the local system resolver before
the tunnel comes up. Configure a literal IP to avoid disclosing the proxy
hostname to local DNS.

## `dns`

| Field | Default | Description |
| --- | --- | --- |
| `mode` | `fake_ip` | `fake_ip`, `tunnel`, or `disabled`. |
| `server` | `1.1.1.1:53` | Resolver address (`ip:port`) used in `tunnel` mode. |
| `fake_ipv4` | `198.18.0.0/15` | Range used for fake IPv4 answers. |
| `fake_ipv6` | `fdfe:dcba:9876::/48` | Range used for fake IPv6 answers. |
| `fake_ip_max` | `8192` | Maximum live fake-IP mappings. |
| `fake_ip_ttl` | `600` | TTL in seconds for mappings and DNS answers. |

Modes:

- `fake_ip` — answer locally with fake addresses and let the proxy resolve the
  real hostname. No DNS leak.
- `tunnel` — forward queries to `dns.server` through the proxy using
  DNS-over-TCP.
- `disabled` — treat DNS like any other UDP/TCP flow.

## `tun`

| Field | Default | Description |
| --- | --- | --- |
| `name` | `null` | Interface name; OS default when `null`. |
| `address` | `10.0.0.1` | IPv4 interface address. |
| `netmask` | `255.255.255.0` | IPv4 netmask. |
| `address_v6` | `fd00::1` | IPv6 interface address when IPv6 is enabled. |
| `mtu` | `1400` | Interface MTU. Must be `>= 1280` (validation allows up to 9000); 1280–1500 is recommended. |
| `enable_ipv6` | `false` | Enable dual-stack IPv6. When off, IPv6 traffic is captured and dropped. |

## `route`

| Field | Default | Description |
| --- | --- | --- |
| `manage` | `true` | Rewrite the OS routing table. Forced to `false` on Android. |
| `auto_bypass_proxy` | `true` | Add bypass routes for proxy server IPs. |
| `bypass` | `[]` | Additional CIDR networks that must bypass the tunnel. |

## `log_level`

`tracing` filter string, e.g. `info`, `debug`, or `stile_core=trace`.
Default: `info`.

## Validation notes

- `proxy.server` must not be empty and `proxy.port` must be non-zero.
- `tun.mtu` must be `>= 1280` and `<= 9000`.
- In `tunnel` DNS mode, `dns.server` must be a valid `ip:port` socket address.
- SOCKS5 usernames are limited to 255 bytes.
