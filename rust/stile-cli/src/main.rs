//! `stile` — run the engine from the command line (desktop testing / debugging).
//!
//! Requires elevated privileges to create the TUN device and edit routes:
//!
//! ```text
//! sudo ./stile --proxy socks5://127.0.0.1:1080
//! ```

use anyhow::{bail, Context, Result};
use clap::Parser;
use ipnet::IpNet;
use std::net::Ipv4Addr;
use stile_core::config::{
    Config, DnsConfig, DnsMode, ProxyConfig, ProxyKind, RouteConfig, TunConfig,
};
use stile_core::{run, EngineOptions, Stats};
use tokio_util::sync::CancellationToken;

#[derive(Parser, Debug)]
#[command(name = "stile", version, about = "SOCKS5/HTTP proxy to TUN")]
struct Args {
    /// Proxy URL, e.g. `socks5://user:pass@127.0.0.1:1080` or `http://host:3128`.
    #[arg(long, default_value = "socks5://127.0.0.1:1080")]
    proxy: String,
    /// TUN interface name (OS default when omitted).
    #[arg(long)]
    tun_name: Option<String>,
    /// Interface MTU.
    #[arg(long, default_value_t = 1400)]
    mtu: u16,
    /// DNS mode: fake-ip, tunnel or disabled.
    #[arg(long, default_value = "fake-ip")]
    dns: String,
    /// Upstream resolver for `--dns tunnel`.
    #[arg(long, default_value = "1.1.1.1:53")]
    dns_server: String,
    /// Enable IPv6 (dual stack).
    #[arg(long, default_value_t = false)]
    ipv6: bool,
    /// Do not touch the OS routing table.
    #[arg(long, default_value_t = false)]
    no_route: bool,
    /// Extra bypass network (repeatable), e.g. `--bypass 192.168.0.0/16`.
    #[arg(long = "bypass")]
    bypass: Vec<IpNet>,
    /// Log filter, e.g. `debug` or `stile_core=trace`.
    #[arg(long, default_value = "info")]
    log: String,
    /// Print the effective config and exit.
    #[arg(long, default_value_t = false)]
    dry_run: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    let proxy = parse_proxy(&args.proxy)?;
    let dns_mode = match args.dns.as_str() {
        "fake-ip" | "fakeip" => DnsMode::FakeIp,
        "tunnel" => DnsMode::Tunnel,
        "disabled" | "off" | "none" => DnsMode::Disabled,
        other => bail!("unknown --dns mode `{other}`"),
    };

    let cfg = Config {
        proxy,
        dns: DnsConfig {
            mode: dns_mode,
            server: args.dns_server,
            ..Default::default()
        },
        tun: TunConfig {
            name: args.tun_name,
            address: Ipv4Addr::new(10, 0, 0, 1),
            mtu: args.mtu,
            enable_ipv6: args.ipv6,
            ..Default::default()
        },
        route: RouteConfig {
            manage: !args.no_route,
            bypass: args.bypass,
            ..Default::default()
        },
        log_level: args.log.clone(),
    };
    cfg.validate()?;

    if args.dry_run {
        println!("{}", serde_json::to_string_pretty(&cfg)?);
        return Ok(());
    }

    eprintln!("stile {} starting, ctrl-c to stop", stile_core::version());
    let cancel = CancellationToken::new();
    let stats = Stats::new();
    let mut opts = EngineOptions::new(stats.clone());
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    opts.ready = Some(ready_tx);

    let mut engine = tokio::spawn({
        let cancel = cancel.clone();
        async move { run(cfg, cancel, opts).await }
    });

    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            eprintln!("\nshutting down...");
            cancel.cancel();
        }
        r = ready_rx => {
            match r {
                Ok(name) => eprintln!("tunnel is up on {name}"),
                Err(_) => eprintln!("engine exited during startup"),
            }
            tokio::select! {
                _ = tokio::signal::ctrl_c() => { eprintln!("\nshutting down..."); cancel.cancel(); }
                r = &mut engine => {
                    r.context("engine task panicked")??;
                    return Ok(());
                }
            }
        }
    }

    engine.await.context("engine task panicked")??;
    let snap = stats.snapshot();
    eprintln!(
        "done: tcp {} total / {} active, udp {} total, dns {}, rx {} B, tx {} B",
        snap.tcp_connections_total,
        snap.active_tcp,
        snap.udp_sessions_total,
        snap.dns_queries_total,
        snap.rx_bytes,
        snap.tx_bytes
    );
    Ok(())
}

/// Parse `scheme://[user[:pass]@]host:port` (scheme defaults to socks5).
fn parse_proxy(input: &str) -> Result<ProxyConfig> {
    let (scheme, rest) = match input.split_once("://") {
        Some((s, r)) => (s, r),
        None => ("socks5", input),
    };
    let kind = match scheme {
        "socks5" | "socks5h" => ProxyKind::Socks5,
        "http" | "https" => ProxyKind::Http,
        other => bail!("unsupported proxy scheme `{other}`"),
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
        let (host, tail) = rest
            .split_once(']')
            .context("malformed IPv6 proxy address")?;
        let port = tail
            .strip_prefix(':')
            .context("missing port in proxy address")?
            .parse()
            .context("invalid proxy port")?;
        (host.to_string(), port)
    } else {
        let (host, port) = hostport
            .rsplit_once(':')
            .context("proxy address must be host:port")?;
        (
            host.to_string(),
            port.parse().context("invalid proxy port")?,
        )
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
