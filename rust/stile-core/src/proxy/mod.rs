//! Upstream proxy clients (SOCKS5 / HTTP CONNECT) plus the UDP relay.
//!
//! Every upstream connection is created through [`crate::netio`] so the
//! platform protect hook runs before `connect(2)`, which is what keeps the
//! tunnel from looping back into itself on Android.

pub mod http;
pub mod socks5;
pub mod udp;

use anyhow::{bail, Context, Result};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::config::{ProxyConfig, ProxyKind};
use crate::netio::ProtectFn;

/// Destination of a proxied connection.
#[derive(Debug, Clone)]
pub enum Target {
    Ip(SocketAddr),
    /// Domain name plus port; the upstream proxy resolves it.
    Domain(String, u16),
}

impl Target {
    pub fn port(&self) -> u16 {
        match self {
            Target::Ip(a) => a.port(),
            Target::Domain(_, p) => *p,
        }
    }

    pub fn host(&self) -> String {
        match self {
            Target::Ip(a) => a.ip().to_string(),
            Target::Domain(d, _) => d.clone(),
        }
    }

    pub fn authority(&self) -> String {
        match self {
            Target::Ip(SocketAddr::V4(a)) => format!("{}:{}", a.ip(), a.port()),
            Target::Ip(SocketAddr::V6(a)) => format!("[{}]:{}", a.ip(), a.port()),
            Target::Domain(d, p) => format!("{d}:{p}"),
        }
    }
}

impl From<SocketAddr> for Target {
    fn from(a: SocketAddr) -> Self {
        Target::Ip(a)
    }
}

/// Resolve a proxy server hostname into socket addresses.
pub async fn resolve_host(host: &str, port: u16) -> Result<Vec<SocketAddr>> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| anyhow::anyhow!("cannot resolve proxy host `{host}`: {e}"))?
        .collect();
    if addrs.is_empty() {
        bail!("no addresses for proxy host `{host}`");
    }
    Ok(addrs)
}

/// Open a TCP stream to `target` through the proxy at an already-resolved
/// address. The engine uses this to avoid DNS lookups once the tunnel is up.
pub async fn connect_to(
    addr: SocketAddr,
    proxy: &ProxyConfig,
    target: &Target,
    protect: Option<&ProtectFn>,
) -> Result<TcpStream> {
    match proxy.kind {
        ProxyKind::Socks5 => socks5::connect_to(addr, proxy, target, protect).await,
        ProxyKind::Http => http::connect_to(addr, proxy, target, protect).await,
    }
}

/// Convenience wrapper used by tools/tests: resolve the proxy host and connect.
pub async fn connect(
    proxy: &ProxyConfig,
    target: &Target,
    protect: Option<&ProtectFn>,
) -> Result<TcpStream> {
    let addr = resolve_host(&proxy.server, proxy.port)
        .await?
        .into_iter()
        .next()
        .context("empty proxy address list")?;
    connect_to(addr, proxy, target, protect).await
}

/// Copy one direction, counting bytes, then half-close the writer.
pub async fn copy_direction<R, W>(
    from: &mut R,
    to: &mut W,
    counter: &AtomicU64,
) -> std::io::Result<u64>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; 32 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = from.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        to.write_all(&buf[..n]).await?;
        counter.fetch_add(n as u64, Ordering::Relaxed);
        total += n as u64;
    }
    let _ = to.shutdown().await;
    Ok(total)
}
