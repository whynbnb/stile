//! HTTP `CONNECT` client for HTTP proxies.
//!
//! HTTP proxies are TCP-only; UDP cannot be tunnelled through them. The engine
//! logs and drops UDP flows in this mode (see the `udp` handling in `engine`).

use anyhow::{bail, Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::Target;
use crate::config::ProxyConfig;
use crate::netio::{tcp_connect, ProtectFn};
use crate::util::{base64_encode, find_subsequence};

const MAX_HEADER: usize = 32 * 1024;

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
        .with_context(|| format!("http proxy: connect to {addr} failed"))?;

    let authority = target.authority();
    let mut req = format!(
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nProxy-Connection: keep-alive\r\n"
    );
    if let Some(user) = &proxy.username {
        let pass = proxy.password.clone().unwrap_or_default();
        let token = base64_encode(format!("{user}:{pass}").as_bytes());
        req.push_str(&format!("Proxy-Authorization: Basic {token}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await?;

    let mut buf: Vec<u8> = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    let header_end = loop {
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEADER {
            bail!("http proxy: response header too large");
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            bail!("http proxy: connection closed during CONNECT");
        }
        buf.extend_from_slice(&chunk[..n]);
    };

    let head = String::from_utf8_lossy(&buf[..header_end]);
    let status_line = head.lines().next().unwrap_or_default();
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse::<u16>().ok())
        .with_context(|| format!("http proxy: malformed status line `{status_line}`"))?;
    if code != 200 {
        bail!("http proxy: CONNECT failed with status {code}");
    }
    Ok(stream)
}
