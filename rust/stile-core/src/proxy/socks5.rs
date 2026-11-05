//! SOCKS5 client: TCP `CONNECT` and `UDP ASSOCIATE` (RFC 1928 / RFC 1929).

use anyhow::{bail, Context, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::Target;
use crate::config::ProxyConfig;
use crate::netio::{tcp_connect, ProtectFn};

const VER: u8 = 0x05;
const CMD_CONNECT: u8 = 0x01;
const CMD_UDP_ASSOCIATE: u8 = 0x03;

pub const ATYP_IPV4: u8 = 0x01;
pub const ATYP_DOMAIN: u8 = 0x03;
pub const ATYP_IPV6: u8 = 0x04;

const METHOD_NO_AUTH: u8 = 0x00;
const METHOD_USERPASS: u8 = 0x02;

/// Connect to `target` through a SOCKS5 proxy.
pub async fn connect(
    proxy: &ProxyConfig,
    target: &Target,
    protect: Option<&ProtectFn>,
) -> Result<TcpStream> {
    let addr = super::resolve_host(&proxy.server, proxy.port)
        .await?
        .into_iter()
        .next()
        .context("empty proxy address list")?;
    let mut stream = tcp_connect(addr, protect)
        .await
        .with_context(|| format!("socks5: connect to {addr} failed"))?;
    handshake(&mut stream, proxy).await?;

    let mut req = Vec::with_capacity(32);
    req.extend_from_slice(&[VER, CMD_CONNECT, 0x00]);
    encode_target(&mut req, target);
    stream.write_all(&req).await?;

    let (rep, _bind) = read_reply(&mut stream).await?;
    if rep != 0 {
        bail!("socks5 CONNECT rejected: {}", reply_str(rep));
    }
    Ok(stream)
}

/// Establish a UDP association. Returns the control connection (must be kept
/// alive) and the relay address datagrams should be sent to.
pub async fn udp_associate(
    proxy: &ProxyConfig,
    protect: Option<&ProtectFn>,
) -> Result<(TcpStream, SocketAddr)> {
    let addr = super::resolve_host(&proxy.server, proxy.port)
        .await?
        .into_iter()
        .next()
        .context("empty proxy address list")?;
    let mut stream = tcp_connect(addr, protect)
        .await
        .with_context(|| format!("socks5: connect to {addr} failed"))?;
    handshake(&mut stream, proxy).await?;

    let mut req = Vec::with_capacity(10);
    req.extend_from_slice(&[VER, CMD_UDP_ASSOCIATE, 0x00, ATYP_IPV4, 0, 0, 0, 0, 0, 0]);
    stream.write_all(&req).await?;

    let (rep, bind) = read_reply(&mut stream).await?;
    if rep != 0 {
        bail!("socks5 UDP ASSOCIATE rejected: {}", reply_str(rep));
    }
    // A relay returning 0.0.0.0 means "same host as the proxy".
    let bind = if bind.ip().is_unspecified() {
        SocketAddr::new(addr.ip(), bind.port())
    } else {
        bind
    };
    Ok((stream, bind))
}

async fn handshake(stream: &mut TcpStream, proxy: &ProxyConfig) -> Result<()> {
    let need_auth = proxy.username.is_some();
    let mut greet = vec![VER];
    if need_auth {
        greet.extend_from_slice(&[2, METHOD_NO_AUTH, METHOD_USERPASS]);
    } else {
        greet.extend_from_slice(&[1, METHOD_NO_AUTH]);
    }
    stream.write_all(&greet).await?;

    let mut resp = [0u8; 2];
    stream.read_exact(&mut resp).await?;
    if resp[0] != VER {
        bail!("socks5: bad version {} in method reply", resp[0]);
    }
    match resp[1] {
        METHOD_NO_AUTH => Ok(()),
        METHOD_USERPASS => userpass_auth(stream, proxy).await,
        0xFF => bail!("socks5: proxy accepts none of our auth methods"),
        m => bail!("socks5: proxy selected unsupported auth method {m}"),
    }
}

async fn userpass_auth(stream: &mut TcpStream, proxy: &ProxyConfig) -> Result<()> {
    let user = proxy.username.clone().unwrap_or_default();
    let pass = proxy.password.clone().unwrap_or_default();
    if user.len() > 255 || pass.len() > 255 {
        bail!("socks5: credentials exceed 255 bytes");
    }
    let mut buf = Vec::with_capacity(3 + user.len() + pass.len());
    buf.push(0x01);
    buf.push(user.len() as u8);
    buf.extend_from_slice(user.as_bytes());
    buf.push(pass.len() as u8);
    buf.extend_from_slice(pass.as_bytes());
    stream.write_all(&buf).await?;

    let mut resp = [0u8; 2];
    stream.read_exact(&mut resp).await?;
    if resp[1] != 0x00 {
        bail!(
            "socks5: username/password authentication failed ({})",
            resp[1]
        );
    }
    Ok(())
}

pub fn encode_target(buf: &mut Vec<u8>, target: &Target) {
    match target {
        Target::Ip(SocketAddr::V4(a)) => {
            buf.push(ATYP_IPV4);
            buf.extend_from_slice(&a.ip().octets());
            buf.extend_from_slice(&a.port().to_be_bytes());
        }
        Target::Ip(SocketAddr::V6(a)) => {
            buf.push(ATYP_IPV6);
            buf.extend_from_slice(&a.ip().octets());
            buf.extend_from_slice(&a.port().to_be_bytes());
        }
        Target::Domain(domain, port) => {
            let d = domain.as_bytes();
            buf.push(ATYP_DOMAIN);
            buf.push(d.len().min(255) as u8);
            buf.extend_from_slice(&d[..d.len().min(255)]);
            buf.extend_from_slice(&port.to_be_bytes());
        }
    }
}

/// Read an address in SOCKS5 form (`ATYP` already consumed).
pub async fn read_addr<R: AsyncReadExt + Unpin>(reader: &mut R, atyp: u8) -> Result<SocketAddr> {
    let addr = match atyp {
        ATYP_IPV4 => {
            let mut b = [0u8; 4];
            reader.read_exact(&mut b).await?;
            IpAddr::V4(Ipv4Addr::from(b))
        }
        ATYP_IPV6 => {
            let mut b = [0u8; 16];
            reader.read_exact(&mut b).await?;
            IpAddr::V6(Ipv6Addr::from(b))
        }
        ATYP_DOMAIN => {
            let mut len = [0u8; 1];
            reader.read_exact(&mut len).await?;
            let mut b = vec![0u8; len[0] as usize];
            reader.read_exact(&mut b).await?;
            let name = String::from_utf8_lossy(&b).into_owned();
            let mut port = [0u8; 2];
            reader.read_exact(&mut port).await?;
            let port = u16::from_be_bytes(port);
            // Resolve locally only for the relay address case; callers that
            // need a real domain keep the port via the returned socket address.
            let ip = tokio::net::lookup_host((name.as_str(), port))
                .await
                .ok()
                .and_then(|mut it| it.next())
                .map(|s| s.ip())
                .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
            return Ok(SocketAddr::new(ip, port));
        }
        other => bail!("socks5: unknown address type {other}"),
    };
    let mut port = [0u8; 2];
    reader.read_exact(&mut port).await?;
    Ok(SocketAddr::new(addr, u16::from_be_bytes(port)))
}

/// Read a full SOCKS5 reply header plus bound address.
pub async fn read_reply(stream: &mut TcpStream) -> Result<(u8, SocketAddr)> {
    let mut head = [0u8; 4];
    stream.read_exact(&mut head).await?;
    if head[0] != VER {
        bail!("socks5: bad version {} in reply", head[0]);
    }
    let bind = read_addr(stream, head[3]).await?;
    Ok((head[1], bind))
}

pub fn reply_str(code: u8) -> &'static str {
    match code {
        0 => "succeeded",
        1 => "general SOCKS server failure",
        2 => "connection not allowed by ruleset",
        3 => "network unreachable",
        4 => "host unreachable",
        5 => "connection refused",
        6 => "TTL expired",
        7 => "command not supported",
        8 => "address type not supported",
        _ => "unknown error",
    }
}
