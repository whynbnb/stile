# 配置说明

[English](../en/configuration.md) | 简体中文

引擎完全由一份 JSON 配置驱动。Flutter 应用根据界面设置生成该 JSON；CLI
则将常用字段暴露为命令行参数。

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

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `kind` | `socks5` | `socks5` 或 `http`；HTTP 代理仅支持 TCP。 |
| `server` | `127.0.0.1` | 代理主机名或 IP，会在创建隧道前解析。 |
| `port` | `1080` | 代理端口，不能为 0。 |
| `username` | `null` | 可选用户名（SOCKS5 最长 255 字节）。 |
| `password` | `null` | 可选密码。 |
| `udp` | `true` | 通过 SOCKS5 `UDP ASSOCIATE` 转发 UDP；HTTP 代理忽略该字段。 |

如果 `server` 填的是主机名，它会在隧道建立前通过系统本地 DNS 解析。若不希望
向本地 DNS 暴露代理主机名，请直接填写 IP 地址。

## `dns`

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `mode` | `fake_ip` | `fake_ip`、`tunnel` 或 `disabled`。 |
| `server` | `1.1.1.1:53` | `tunnel` 模式使用的上游解析器（`ip:port`）。 |
| `fake_ipv4` | `198.18.0.0/15` | Fake-IP 的 IPv4 地址段。 |
| `fake_ipv6` | `fdfe:dcba:9876::/48` | Fake-IP 的 IPv6 地址段。 |
| `fake_ip_max` | `8192` | 同时保留的 Fake-IP 映射上限。 |
| `fake_ip_ttl` | `600` | 映射与 DNS 应答的 TTL（秒）。 |

模式说明：

- `fake_ip` — 本地返回伪造地址，由代理解析真实域名，不会泄漏 DNS。
- `tunnel` — 通过代理以 DNS-over-TCP 转发到 `dns.server`。
- `disabled` — DNS 请求与普通 UDP/TCP 流量一样被代理。

## `tun`

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `name` | `null` | 网卡名称，`null` 时由系统决定。 |
| `address` | `10.0.0.1` | IPv4 地址。 |
| `netmask` | `255.255.255.0` | IPv4 子网掩码。 |
| `address_v6` | `fd00::1` | 开启 IPv6 时的 IPv6 地址。 |
| `mtu` | `1400` | 网卡 MTU，要求 `>= 1280`（校验上限 9000）；建议 1280–1500。 |
| `enable_ipv6` | `false` | 是否启用 IPv6 双栈；关闭时会捕获并丢弃 IPv6 流量。 |

## `route`

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `manage` | `true` | 是否修改系统路由表；Android 上强制为 `false`。 |
| `auto_bypass_proxy` | `true` | 自动为代理服务器 IP 添加旁路路由。 |
| `bypass` | `[]` | 额外不经过隧道的 CIDR 网段。 |

## `log_level`

`tracing` 过滤器字符串，例如 `info`、`debug` 或 `stile_core=trace`，
默认 `info`。

## 校验规则

- `proxy.server` 不能为空，`proxy.port` 不能为 0。
- `tun.mtu` 必须在 `1280` 到 `9000` 之间。
- `tunnel` DNS 模式下 `dns.server` 必须是合法的 `ip:port` 地址。
- SOCKS5 用户名不超过 255 字节。
