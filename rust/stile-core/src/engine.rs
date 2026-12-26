//! The Stile engine.
//!
//! Data flow:
//!
//! ```text
//!   apps ──route──▶ TUN ──ipstack──▶ IpStackStream
//!                                        │
//!                       ┌────────────────┼─────────────────┐
//!                       ▼                ▼                 ▼
//!                    DNS :53       TCP (any port)     UDP (any port)
//!                  fake-IP /       SOCKS5/HTTP        SOCKS5 UDP
//!                  tunnelled        CONNECT            ASSOCIATE
//! ```
//!
//! `ipstack` terminates TCP/UDP in userspace and hands us stream-like objects;
//! everything past that point is proxied in Rust.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ipstack::{
    IpStack, IpStackConfig, IpStackStream, IpStackTcpStream, IpStackUdpStream, TcpConfig,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::config::{Config, DnsMode, ProxyKind};
use crate::dns;
use crate::fakeip::FakeIp;
use crate::netio::ProtectFn;
use crate::proxy::{self, udp::UdpRelay, Target};
use crate::routing::RouteGuard;
use crate::stats::Stats;
use crate::tun;

/// Hard cap on concurrent sessions to bound memory under a SYN flood.
const MAX_SESSIONS: usize = 4096;
/// Upper bound for connecting to the proxy and completing its handshake.
const PROXY_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Upper bound for a remote DNS-over-TCP exchange through the proxy.
const DNS_FORWARD_TIMEOUT: Duration = Duration::from_secs(10);

/// Options that only the embedding application can supply.
pub struct EngineOptions {
    /// Pre-existing TUN descriptor (Android `VpnService`, `NEPacketTunnelProvider`).
    pub tun_fd: Option<i32>,
    /// Android `VpnService.protect` bridge. `None` on desktop.
    pub protect: Option<ProtectFn>,
    pub stats: Arc<Stats>,
    /// Optional channel used to report the TUN interface name once it is up.
    pub ready: Option<tokio::sync::oneshot::Sender<String>>,
}

impl EngineOptions {
    pub fn new(stats: Arc<Stats>) -> Self {
        EngineOptions {
            tun_fd: None,
            protect: None,
            stats,
            ready: None,
        }
    }
}

struct Ctx {
    cfg: Arc<Config>,
    stats: Arc<Stats>,
    protect: Option<ProtectFn>,
    fakeip: Option<Arc<FakeIp>>,
    resolver: Option<SocketAddr>,
    proxy_addrs: Vec<SocketAddr>,
    next_proxy: AtomicUsize,
    relay: AsyncMutex<Option<Arc<UdpRelay>>>,
    cancel: CancellationToken,
}

impl Ctx {
    /// Lazily start the SOCKS5 UDP relay on first UDP flow; restart it if the
    /// previous association died.
    async fn udp_relay(&self) -> Option<Arc<UdpRelay>> {
        if self.cfg.proxy.kind != ProxyKind::Socks5 || !self.cfg.proxy.udp {
            return None;
        }
        let mut slot = self.relay.lock().await;
        if let Some(relay) = slot.as_ref() {
            if relay.is_alive() {
                return Some(relay.clone());
            }
        }
        match UdpRelay::start(
            &self.cfg.proxy,
            &self.proxy_addrs,
            self.protect.clone(),
            self.cancel.clone(),
        )
        .await
        {
            Ok(relay) => {
                *slot = Some(relay.clone());
                Some(relay)
            }
            Err(e) => {
                tracing::debug!("udp relay start failed: {e:#}");
                *slot = None;
                None
            }
        }
    }

    /// Connect to the proxy using the addresses resolved before the tunnel came
    /// up, trying each in turn and rotating the start point for load spreading.
    async fn connect_proxy(&self, target: &Target) -> Result<proxy::ProxyStream> {
        let len = self.proxy_addrs.len();
        if len == 0 {
            bail!("no proxy address available");
        }
        let start = self.next_proxy.fetch_add(1, Ordering::Relaxed) % len;
        let mut last_err = None;
        for i in 0..len {
            let addr = self.proxy_addrs[(start + i) % len];
            match tokio::time::timeout(
                PROXY_CONNECT_TIMEOUT,
                proxy::connect_to(addr, &self.cfg.proxy, target, self.protect.as_ref()),
            )
            .await
            {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(e)) => {
                    tracing::debug!("proxy connect via {addr} failed: {e:#}");
                    last_err = Some(e);
                }
                Err(_) => {
                    let e = anyhow::anyhow!("proxy connect via {addr} timed out");
                    tracing::debug!("{e:#}");
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow::anyhow!("proxy connection failed")))
    }

    /// Map a destination socket address to a proxy target, unwrapping fake IPs.
    /// Returns `None` when the destination is a fake address whose mapping has
    /// expired or been evicted.
    fn target_for(&self, peer: SocketAddr) -> Option<Target> {
        if let Some(fake) = &self.fakeip {
            if fake.contains(peer.ip()) {
                if let Some(domain) = fake.domain_of(peer.ip()) {
                    return Some(Target::Domain(domain, peer.port()));
                }
                tracing::debug!("fake-IP {peer} has no live mapping; dropping flow");
                return None;
            }
        }
        Some(Target::Ip(peer))
    }
}

/// Run the engine until `cancel` is triggered. Returns after the TUN device and
/// routing changes have been torn down.
pub async fn run(mut cfg: Config, cancel: CancellationToken, opts: EngineOptions) -> Result<()> {
    cfg.validate()?;
    // When the host supplies the TUN descriptor (Android VpnService, macOS
    // NetworkExtension) it also owns the interface addresses and routes.
    if opts.tun_fd.is_some() {
        cfg.route.manage = false;
    }
    crate::logging::init(&cfg.log_level);

    // Resolve the proxy *before* the tunnel is up: afterwards the system
    // resolver may be routed into the very tunnel we are building. This must
    // succeed: without cached addresses we could neither bypass nor connect.
    let mut proxy_addrs = proxy::resolve_host(&cfg.proxy.server, cfg.proxy.port)
        .await
        .context("could not resolve proxy host before tunnel setup")?;

    let tun_dev = match opts.tun_fd {
        Some(fd) => tun::create_from_fd(fd, &cfg.tun)?,
        None => tun::create(&cfg.tun)?,
    };
    let tun_name = tun_dev.name.clone();
    tracing::info!(
        "TUN `{tun_name}` up (mtu {}, ipv6 {})",
        cfg.tun.mtu,
        cfg.tun.enable_ipv6
    );

    let _guard = RouteGuard::apply(&cfg, &tun_name, &mut proxy_addrs)?;

    if let Some(tx) = opts.ready {
        let _ = tx.send(tun_name.clone());
    }

    let mut stack_cfg = IpStackConfig::default();
    stack_cfg.mtu(cfg.tun.mtu)?;
    stack_cfg.packet_information(false);
    stack_cfg.udp_timeout(Duration::from_secs(60));
    {
        let mut tcp = TcpConfig::default();
        tcp.timeout = Duration::from_secs(300);
        stack_cfg.with_tcp_config(tcp);
    }
    let mut ipstack = IpStack::new(stack_cfg, tun_dev.device);

    let fakeip = if cfg.dns.mode == DnsMode::FakeIp {
        Some(Arc::new(FakeIp::new(
            cfg.dns.fake_ipv4,
            cfg.dns.fake_ipv6,
            Duration::from_secs(cfg.dns.fake_ip_ttl as u64),
            cfg.dns.fake_ip_max,
        )))
    } else {
        None
    };

    let ctx_resolver = cfg.dns.server.parse::<SocketAddr>().ok();
    let ctx = Arc::new(Ctx {
        cfg: Arc::new(cfg),
        stats: opts.stats.clone(),
        protect: opts.protect,
        fakeip,
        resolver: ctx_resolver,
        proxy_addrs,
        next_proxy: AtomicUsize::new(0),
        relay: AsyncMutex::new(None),
        cancel: cancel.clone(),
    });

    tracing::info!(
        "engine ready: proxy {}://{}:{} dns={:?}",
        ctx.cfg.proxy.kind,
        ctx.cfg.proxy.server,
        ctx.cfg.proxy.port,
        ctx.cfg.dns.mode
    );
    if ctx.cfg.proxy.kind == ProxyKind::Http {
        tracing::warn!("HTTP proxy selected: UDP (QUIC, games) will not be tunnelled");
    }

    // Best-effort reachability probe so a wrong address shows up in the UI logs
    // immediately instead of as silent mid-session failures.
    if let Some(addr) = ctx.proxy_addrs.first().copied() {
        let protect = ctx.protect.clone();
        tokio::spawn(async move {
            match tokio::time::timeout(
                Duration::from_secs(5),
                crate::netio::tcp_connect(addr, protect.as_ref()),
            )
            .await
            {
                Ok(Ok(_)) => tracing::info!("proxy endpoint {addr} is reachable"),
                Ok(Err(e)) => tracing::warn!("proxy endpoint {addr} is NOT reachable: {e}"),
                Err(_) => tracing::warn!("proxy endpoint {addr} connect timed out"),
            }
        });
    }

    let mut sessions: JoinSet<()> = JoinSet::new();
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                tracing::info!("shutdown requested");
                break;
            }
            accepted = ipstack.accept() => {
                match accepted {
                    Ok(IpStackStream::Tcp(stream)) => {
                        if sessions.len() >= MAX_SESSIONS {
                            tracing::warn!("session limit reached, dropping TCP connection");
                            continue;
                        }
                        let ctx = ctx.clone();
                        sessions.spawn(async move { handle_tcp(ctx, stream).await });
                    }
                    Ok(IpStackStream::Udp(stream)) => {
                        if sessions.len() >= MAX_SESSIONS {
                            continue;
                        }
                        let ctx = ctx.clone();
                        sessions.spawn(async move { handle_udp(ctx, stream).await });
                    }
                    Ok(IpStackStream::UnknownTransport(t)) => {
                        tracing::trace!("ignoring transport {:?}", t.ip_protocol());
                    }
                    Ok(IpStackStream::UnknownNetwork(bytes)) => {
                        tracing::trace!("ignoring {} bytes of unparsable packet", bytes.len());
                    }
                    Err(e) => {
                        tracing::debug!("ipstack accept stopped: {e}");
                        break;
                    }
                }
            }
            Some(_) = sessions.join_next(), if !sessions.is_empty() => {}
        }
    }

    sessions.shutdown().await;
    drop(ipstack);
    tracing::info!("engine stopped");
    Ok(())
}

// ---------------------------------------------------------------------------
// TCP
// ---------------------------------------------------------------------------

async fn handle_tcp(ctx: Arc<Ctx>, stream: IpStackTcpStream) {
    let peer = stream.peer_addr();
    if peer.is_ipv6() && !ctx.cfg.tun.enable_ipv6 {
        tracing::trace!("dropping IPv6 TCP flow to {peer} (IPv6 disabled)");
        return;
    }
    ctx.stats.active_tcp.fetch_add(1, Relaxed);
    ctx.stats.tcp_connections_total.fetch_add(1, Relaxed);
    if let Err(e) = handle_tcp_inner(&ctx, stream, peer).await {
        tracing::debug!("tcp {peer}: {e:#}");
    }
    ctx.stats.active_tcp.fetch_sub(1, Relaxed);
}

async fn handle_tcp_inner(ctx: &Ctx, client: IpStackTcpStream, peer: SocketAddr) -> Result<()> {
    if peer.port() == 53 && ctx.cfg.dns.mode != DnsMode::Disabled {
        return dns_over_tcp(ctx, client).await;
    }

    let Some(target) = ctx.target_for(peer) else {
        return Ok(());
    };
    let upstream = ctx
        .connect_proxy(&target)
        .await
        .with_context(|| format!("proxy connect to {target:?}"))?;
    tracing::debug!("tcp {peer} -> {} ({})", target.host(), ctx.cfg.proxy.kind);

    let (mut cr, mut cw) = tokio::io::split(client);
    let (mut ur, mut uw) = tokio::io::split(upstream);
    let to_upstream = proxy::copy_direction(
        &mut cr,
        &mut uw,
        &ctx.stats.rx_bytes,
        &ctx.stats.upstream_tx_bytes,
    );
    let to_client = proxy::copy_direction(
        &mut ur,
        &mut cw,
        &ctx.stats.tx_bytes,
        &ctx.stats.upstream_rx_bytes,
    );
    let _ = tokio::join!(to_upstream, to_client);
    Ok(())
}

// ---------------------------------------------------------------------------
// UDP
// ---------------------------------------------------------------------------

async fn handle_udp(ctx: Arc<Ctx>, stream: IpStackUdpStream) {
    let peer = stream.peer_addr();
    if peer.is_ipv6() && !ctx.cfg.tun.enable_ipv6 {
        tracing::trace!("dropping IPv6 UDP flow to {peer} (IPv6 disabled)");
        return;
    }
    ctx.stats.active_udp.fetch_add(1, Relaxed);
    ctx.stats.udp_sessions_total.fetch_add(1, Relaxed);
    let result = if peer.port() == 53 && ctx.cfg.dns.mode != DnsMode::Disabled {
        dns_over_udp(&ctx, stream).await
    } else if let Some(target) = ctx.target_for(peer) {
        forward_udp(&ctx, stream, target).await
    } else {
        Ok(())
    };
    if let Err(e) = result {
        tracing::debug!("udp {peer}: {e:#}");
    }
    ctx.stats.active_udp.fetch_sub(1, Relaxed);
}

async fn forward_udp(ctx: &Ctx, stream: IpStackUdpStream, target: Target) -> Result<()> {
    let Some(relay) = ctx.udp_relay().await else {
        tracing::debug!("udp {target:?}: dropped (no UDP support through this proxy)");
        return Ok(());
    };

    let (mut reader, mut writer) = tokio::io::split(stream);
    let (route_id, mut rx) = relay.register(target);
    let mut buf = vec![0u8; 65535];

    let result: Result<()> = loop {
        tokio::select! {
            _ = ctx.cancel.cancelled() => break Ok(()),
            read = reader.read(&mut buf) => {
                match read {
                    Ok(0) => break Ok(()),
                    Ok(n) => {
                        ctx.stats.rx_bytes.fetch_add(n as u64, Relaxed);
                        if let Err(e) = relay.send(route_id, &buf[..n]).await {
                            break Err(e);
                        }
                    }
                    Err(e) => break Err(e.into()),
                }
            }
            datagram = rx.recv() => {
                match datagram {
                    Some(data) => {
                        ctx.stats.tx_bytes.fetch_add(data.len() as u64, Relaxed);
                        if let Err(e) = writer.write_all(&data).await {
                            break Err(e.into());
                        }
                    }
                    None => break Ok(()),
                }
            }
        }
    };
    relay.unregister(route_id);
    result
}

// ---------------------------------------------------------------------------
// DNS
// ---------------------------------------------------------------------------

async fn dns_over_udp(ctx: &Ctx, mut stream: IpStackUdpStream) -> Result<()> {
    let mut buf = vec![0u8; 4096];
    loop {
        let n = match stream.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break, // timeout
        };
        ctx.stats.dns_queries_total.fetch_add(1, Relaxed);
        if let Some(resp) = answer_dns(ctx, &buf[..n]).await {
            if stream.write_all(&resp).await.is_err() {
                break;
            }
        }
    }
    Ok(())
}

async fn dns_over_tcp(ctx: &Ctx, mut stream: IpStackTcpStream) -> Result<()> {
    loop {
        let mut len = [0u8; 2];
        if stream.read_exact(&mut len).await.is_err() {
            break;
        }
        let n = u16::from_be_bytes(len) as usize;
        if n == 0 || n > 8192 {
            break;
        }
        let mut msg = vec![0u8; n];
        if stream.read_exact(&mut msg).await.is_err() {
            break;
        }
        ctx.stats.dns_queries_total.fetch_add(1, Relaxed);
        if let Some(resp) = answer_dns(ctx, &msg).await {
            if stream.write_all(&dns::tcp_frame(&resp)).await.is_err() {
                break;
            }
        }
    }
    Ok(())
}

/// Answer a DNS query according to the configured mode.
async fn answer_dns(ctx: &Ctx, query: &[u8]) -> Option<Vec<u8>> {
    let q = dns::parse_query(query)?;
    let is_in = q.qclass == dns::CLASS_IN;

    if ctx.cfg.dns.mode == DnsMode::FakeIp {
        if is_in && q.qtype == dns::TYPE_A {
            let fake = ctx.fakeip.as_ref()?;
            let ip = fake.alloc(&q.name, false);
            tracing::trace!("dns {} A -> {ip}", q.name);
            return Some(dns::build_response(
                query,
                &q,
                &[ip],
                ctx.cfg.dns.fake_ip_ttl,
            ));
        }
        if is_in && q.qtype == dns::TYPE_AAAA {
            if ctx.cfg.tun.enable_ipv6 {
                let fake = ctx.fakeip.as_ref()?;
                let ip = fake.alloc(&q.name, true);
                tracing::trace!("dns {} AAAA -> {ip}", q.name);
                return Some(dns::build_response(
                    query,
                    &q,
                    &[ip],
                    ctx.cfg.dns.fake_ip_ttl,
                ));
            }
            // IPv6 is explicitly disabled -> NODATA so clients fall back to A.
            return Some(dns::build_response(
                query,
                &q,
                &[],
                ctx.cfg.dns.fake_ip_ttl,
            ));
        }
    }

    // Everything else (MX, TXT, SVCB, A in tunnel mode, ...) is resolved
    // remotely through the proxy.
    match tokio::time::timeout(DNS_FORWARD_TIMEOUT, forward_dns(ctx, query)).await {
        Ok(Ok(resp)) => Some(resp),
        Ok(Err(e)) => {
            tracing::debug!("dns forward for {} failed: {e:#}", q.name);
            Some(dns::build_error(query, &q, dns::RCODE_SERVFAIL))
        }
        Err(_) => {
            tracing::debug!("dns forward for {} timed out", q.name);
            Some(dns::build_error(query, &q, dns::RCODE_SERVFAIL))
        }
    }
}

/// Resolve a query remotely using DNS-over-TCP through the proxy.
async fn forward_dns(ctx: &Ctx, query: &[u8]) -> Result<Vec<u8>> {
    let resolver = ctx.resolver.context("no DNS resolver configured")?;
    let mut upstream = ctx
        .connect_proxy(&Target::Ip(resolver))
        .await
        .context("dns: proxy connect")?;
    upstream
        .write_all(&dns::tcp_frame(query))
        .await
        .context("dns: write query")?;
    let mut len = [0u8; 2];
    upstream
        .read_exact(&mut len)
        .await
        .context("dns: read length")?;
    let n = u16::from_be_bytes(len) as usize;
    if n == 0 || n > 8192 {
        bail!("dns: implausible response length {n}");
    }
    let mut resp = vec![0u8; n];
    upstream
        .read_exact(&mut resp)
        .await
        .context("dns: read body")?;
    Ok(resp)
}
