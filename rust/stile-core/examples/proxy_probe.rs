//! Development probe: open a connection through a SOCKS5/HTTP proxy using the
//! same client code as the engine, then issue a tiny HTTP request.
//!
//! ```text
//! cargo run -p stile-core --example proxy_probe -- \
//!     socks5://192.168.31.101:19998 example.com 80
//! ```

use std::env;
use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use stile_core::config::{ProxyConfig, ProxyKind};
use stile_core::proxy::{self, Target};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    let url = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "socks5://127.0.0.1:1080".to_string());
    let host = args.get(2).cloned().unwrap_or_else(|| "example.com".to_string());
    let port: u16 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(80);

    let proxy = parse_proxy(&url)?;
    println!("proxy: {:?} {}:{}", proxy.kind, proxy.server, proxy.port);
    println!("target: {host}:{port}");

    let target = if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        Target::Ip(SocketAddr::new(ip, port))
    } else {
        Target::Domain(host.clone(), port)
    };

    let started = std::time::Instant::now();
    let mut stream = tokio::time::timeout(
        Duration::from_secs(15),
        proxy::connect(&proxy, &target, None),
    )
    .await
    .context("proxy connect timed out")?
    .context("proxy connect failed")?;
    println!("connected in {:?}", started.elapsed());

    let request = format!("GET / HTTP/1.0\r\nHost: {host}\r\nUser-Agent: stile-probe\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;

    let mut buf = vec![0u8; 2048];
    let n = tokio::time::timeout(Duration::from_secs(15), stream.read(&mut buf))
        .await
        .context("read timed out")??;
    if n == 0 {
        bail!("proxy closed the connection without data");
    }
    let body = String::from_utf8_lossy(&buf[..n]);
    println!("--- first response line ---");
    println!("{}", body.lines().next().unwrap_or("<empty>"));
    Ok(())
}

fn parse_proxy(input: &str) -> Result<ProxyConfig> {
    let (scheme, rest) = match input.split_once("://") {
        Some((s, r)) => (s, r),
        None => ("socks5", input),
    };
    let kind = match scheme {
        "socks5" | "socks5h" => ProxyKind::Socks5,
        "http" | "https" => ProxyKind::Http,
        other => bail!("unsupported scheme `{other}`"),
    };
    let (creds, hostport) = match rest.rsplit_once('@') {
        Some((c, h)) => (Some(c), h),
        None => (None, rest),
    };
    let (username, password) = match creds {
        Some(c) => match c.split_once(':') {
            Some((u, p)) => (Some(u.to_string()), Some(p.to_string())),
            None => (Some(c.to_string()), None),
        },
        None => (None, None),
    };
    let (server, port) = if let Some(rest) = hostport.strip_prefix('[') {
        let (h, tail) = rest.split_once(']').context("bad IPv6 address")?;
        let p = tail.strip_prefix(':').context("missing port")?.parse()?;
        (h.to_string(), p)
    } else {
        let (h, p) = hostport.rsplit_once(':').context("expected host:port")?;
        (h.to_string(), p.parse()?)
    };
    Ok(ProxyConfig {
        kind,
        server,
        port,
        username,
        password,
        udp: true,
    })
}
