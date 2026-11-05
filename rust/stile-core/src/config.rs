//! Configuration model for the Stile engine.
//!
//! The whole engine is driven by a single serializable [`Config`]. The Flutter
//! front-end, the CLI and the FFI layer all speak JSON of this shape.

use anyhow::{bail, Context, Result};
use ipnet::{IpNet, Ipv4Net, Ipv6Net};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr};

/// Upstream proxy protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyKind {
    Socks5,
    Http,
}

impl Default for ProxyKind {
    fn default() -> Self {
        ProxyKind::Socks5
    }
}

impl std::fmt::Display for ProxyKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProxyKind::Socks5 => f.write_str("socks5"),
            ProxyKind::Http => f.write_str("http"),
        }
    }
}

/// Upstream proxy endpoint and credentials.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxyConfig {
    pub kind: ProxyKind,
    /// Hostname or IP of the proxy server. Resolved *before* the tunnel is up.
    pub server: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Forward UDP through the proxy (SOCKS5 `UDP ASSOCIATE`). Ignored for HTTP.
    pub udp: bool,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        ProxyConfig {
            kind: ProxyKind::Socks5,
            server: "127.0.0.1".to_string(),
            port: 1080,
            username: None,
            password: None,
            udp: true,
        }
    }
}

/// How DNS queries are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsMode {
    /// Answer locally with fake addresses (198.18.0.0/15 by default) and let the
    /// proxy perform the real resolution. Zero DNS leak, preserves domain names
    /// for the upstream proxy.
    FakeIp,
    /// Forward the query to `DnsConfig::server` *through the proxy* using
    /// DNS-over-TCP. No leak, remote resolution, but one extra round-trip.
    Tunnel,
    /// Do not touch DNS. Queries are proxied like any other UDP/TCP flow.
    Disabled,
}

impl Default for DnsMode {
    fn default() -> Self {
        DnsMode::FakeIp
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DnsConfig {
    pub mode: DnsMode,
    /// Upstream resolver address (`host:port`) used in [`DnsMode::Tunnel`].
    pub server: String,
    /// Address range handed out for fake IPv4 answers.
    pub fake_ipv4: Ipv4Net,
    /// Address range handed out for fake IPv6 answers.
    pub fake_ipv6: Ipv6Net,
    /// Maximum number of live fake-IP mappings kept in memory.
    pub fake_ip_max: usize,
    /// TTL (seconds) for fake-IP mappings and the DNS answer TTL.
    pub fake_ip_ttl: u32,
}

impl Default for DnsConfig {
    fn default() -> Self {
        DnsConfig {
            mode: DnsMode::FakeIp,
            server: "1.1.1.1:53".to_string(),
            fake_ipv4: "198.18.0.0/15".parse().unwrap(),
            fake_ipv6: "fdfe:dcba:9876::/48".parse().unwrap(),
            fake_ip_max: 8192,
            fake_ip_ttl: 600,
        }
    }
}

/// TUN device parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TunConfig {
    /// Requested interface name. `None` lets the OS choose.
    pub name: Option<String>,
    pub address: Ipv4Addr,
    pub netmask: Ipv4Addr,
    /// IPv6 address assigned to the interface when [`TunConfig::enable_ipv6`].
    pub address_v6: Ipv6Addr,
    /// Interface MTU. 1400 is a safe default for a userspace stack.
    pub mtu: u16,
    /// Enable dual-stack. Disabled by default to avoid IPv6 leaks/half-broken
    /// connections.
    pub enable_ipv6: bool,
}

impl Default for TunConfig {
    fn default() -> Self {
        TunConfig {
            name: None,
            address: Ipv4Addr::new(10, 0, 0, 1),
            netmask: Ipv4Addr::new(255, 255, 255, 0),
            address_v6: "fd00::1".parse().unwrap(),
            mtu: 1400,
            enable_ipv6: false,
        }
    }
}

/// OS routing policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RouteConfig {
    /// Whether the engine rewrites the OS routing table. Disable on Android,
    /// where `VpnService` owns the routes.
    pub manage: bool,
    /// Automatically add a bypass route for the proxy server IP(s) so the
    /// tunnel does not loop back into itself.
    pub auto_bypass_proxy: bool,
    /// Additional networks that must never enter the tunnel.
    pub bypass: Vec<IpNet>,
}

impl Default for RouteConfig {
    fn default() -> Self {
        RouteConfig {
            manage: true,
            auto_bypass_proxy: true,
            bypass: Vec::new(),
        }
    }
}

/// Top level engine configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub proxy: ProxyConfig,
    pub dns: DnsConfig,
    pub tun: TunConfig,
    pub route: RouteConfig,
    /// `tracing` filter, e.g. `info`, `stile_core=debug`.
    pub log_level: String,
}

impl Config {
    pub fn from_json(s: &str) -> Result<Self> {
        let cfg: Config = serde_json::from_str(s).context("invalid config JSON")?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn validate(&self) -> Result<()> {
        if self.proxy.server.trim().is_empty() {
            bail!("proxy.server must not be empty");
        }
        if self.proxy.port == 0 {
            bail!("proxy.port must not be zero");
        }
        if self.tun.mtu < 1280 {
            bail!("tun.mtu must be >= 1280 (got {})", self.tun.mtu);
        }
        if self.tun.mtu > 9000 {
            bail!("tun.mtu is implausibly large (got {})", self.tun.mtu);
        }
        if self.dns.mode == DnsMode::Tunnel {
            self.dns
                .server
                .parse::<std::net::SocketAddr>()
                .context("dns.server must be a valid `ip:port` in tunnel mode")?;
        }
        if let Some(u) = &self.proxy.username {
            if self.proxy.kind == ProxyKind::Socks5 && u.len() > 255 {
                bail!("socks5 username must be <= 255 bytes");
            }
        }
        Ok(())
    }
}
