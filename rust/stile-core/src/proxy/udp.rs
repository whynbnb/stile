//! SOCKS5 UDP relay.
//!
//! A single `UDP ASSOCIATE` control connection can multiplex datagrams to many
//! destinations: each datagram is prefixed with the destination address and a
//! reply carries the source address. We keep a per-flow route table so replies
//! can be routed back into the owning [`IpStackUdpStream`] task.

use anyhow::{Context, Result};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::socks5::{self, ATYP_DOMAIN, ATYP_IPV4, ATYP_IPV6};
use super::Target;
use crate::config::ProxyConfig;
use crate::netio::{udp_bind, ProtectFn};

type RouteId = u64;

struct Route {
    target: Target,
    tx: mpsc::Sender<Vec<u8>>,
    last_active: Instant,
}

type Routes = Arc<Mutex<HashMap<RouteId, Route>>>;

pub struct UdpRelay {
    socket: Arc<UdpSocket>,
    routes: Routes,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    cancel: CancellationToken,
    _tasks: Vec<JoinHandle<()>>,
}

impl UdpRelay {
    pub async fn start(
        proxy: &ProxyConfig,
        proxy_addrs: &[SocketAddr],
        protect: Option<ProtectFn>,
        parent_cancel: CancellationToken,
    ) -> Result<Arc<Self>> {
        let mut last_err = None;
        let mut chosen = None;
        for addr in proxy_addrs {
            match tokio::time::timeout(
                Duration::from_secs(15),
                socks5::udp_associate_to(*addr, proxy, protect.as_ref()),
            )
            .await
            {
                Ok(Ok((control, relay_addr))) => {
                    chosen = Some((*addr, control, relay_addr));
                    break;
                }
                Ok(Err(e)) => {
                    tracing::debug!("udp relay: UDP ASSOCIATE to {addr} failed: {e:#}");
                    last_err = Some(e);
                }
                Err(_) => {
                    let e = anyhow::anyhow!("UDP ASSOCIATE to {addr} timed out");
                    tracing::debug!("{e:#}");
                    last_err = Some(e);
                }
            }
        }
        let Some((_proxy_addr, control, relay_addr)) = chosen else {
            return Err(last_err.unwrap_or_else(|| anyhow::anyhow!("no proxy address for UDP")));
        };

        let socket = udp_bind(
            if relay_addr.is_ipv6() {
                "[::]:0".parse().unwrap()
            } else {
                "0.0.0.0:0".parse().unwrap()
            },
            protect.as_ref(),
        )
        .await
        .context("udp relay: bind failed")?;
        socket
            .connect(relay_addr)
            .await
            .with_context(|| format!("udp relay: connect to {relay_addr} failed"))?;
        let socket = Arc::new(socket);

        let routes: Routes = Arc::new(Mutex::new(HashMap::new()));
        let cancel = parent_cancel.child_token();
        let alive = Arc::new(AtomicBool::new(true));

        // Keep the control connection alive; a close tears the association down.
        let ctrl_cancel = cancel.clone();
        let ctrl_alive = alive.clone();
        let ctrl = tokio::spawn(async move {
            let mut control = control;
            let mut buf = [0u8; 256];
            loop {
                tokio::select! {
                    _ = ctrl_cancel.cancelled() => break,
                    read = tokio::io::AsyncReadExt::read(&mut control, &mut buf) => {
                        match read {
                            Ok(0) | Err(_) => {
                                tracing::warn!("socks5 UDP association closed by proxy");
                                break;
                            }
                            Ok(_) => {}
                        }
                    }
                }
            }
            ctrl_alive.store(false, Ordering::Relaxed);
            ctrl_cancel.cancel();
        });

        let read_socket = socket.clone();
        let read_routes = routes.clone();
        let read_cancel = cancel.clone();
        let read_alive = alive.clone();
        let reader = tokio::spawn(async move {
            let mut buf = vec![0u8; 65535];
            loop {
                tokio::select! {
                    _ = read_cancel.cancelled() => break,
                    res = read_socket.recv(&mut buf) => {
                        match res {
                            Ok(n) => {
                                if let Some((src, off)) = parse_header(&buf[..n]) {
                                    let payload = buf[off..n].to_vec();
                                    dispatch_reply(&read_routes, src, payload);
                                } else {
                                    tracing::trace!("udp relay: malformed datagram from proxy");
                                }
                            }
                            Err(e) => {
                                tracing::warn!("udp relay: recv failed: {e}");
                                break;
                            }
                        }
                    }
                }
            }
            read_alive.store(false, Ordering::Relaxed);
            read_cancel.cancel();
        });

        Ok(Arc::new(UdpRelay {
            socket,
            routes,
            next_id: AtomicU64::new(1),
            alive,
            cancel,
            _tasks: vec![ctrl, reader],
        }))
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    /// Register a destination flow and receive its inbound datagrams.
    pub fn register(&self, target: Target) -> (RouteId, mpsc::Receiver<Vec<u8>>) {
        let (tx, rx) = mpsc::channel(256);
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut m) = self.routes.lock() {
            m.insert(
                id,
                Route {
                    target,
                    tx,
                    last_active: Instant::now(),
                },
            );
        }
        (id, rx)
    }

    pub fn unregister(&self, id: RouteId) {
        if let Ok(mut m) = self.routes.lock() {
            m.remove(&id);
        }
    }

    /// Send one datagram to `target` through the relay for flow `id`.
    pub async fn send(&self, id: RouteId, data: &[u8]) -> Result<()> {
        if !self.is_alive() {
            anyhow::bail!("udp relay is closed");
        }
        let mut buf = Vec::with_capacity(data.len() + 262);
        let target = {
            let mut routes = self
                .routes
                .lock()
                .map_err(|_| anyhow::anyhow!("udp relay route lock poisoned"))?;
            let route = routes
                .get_mut(&id)
                .ok_or_else(|| anyhow::anyhow!("udp relay flow not registered"))?;
            route.last_active = Instant::now();
            route.target.clone()
        };
        encode_header(&mut buf, &target)?;
        buf.extend_from_slice(data);
        self.socket
            .send(&buf)
            .await
            .context("udp relay: send failed")?;
        Ok(())
    }
}

impl Drop for UdpRelay {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        self.cancel.cancel();
    }
}

fn dispatch_reply(routes: &Routes, src: SocketAddr, payload: Vec<u8>) {
    let mut exact: Vec<(RouteId, mpsc::Sender<Vec<u8>>)> = Vec::new();
    let mut domain_best: Option<(RouteId, Instant, mpsc::Sender<Vec<u8>>)> = None;
    {
        let Ok(map) = routes.lock() else { return };
        for (id, route) in map.iter() {
            match &route.target {
                Target::Ip(addr) if *addr == src => {
                    exact.push((*id, route.tx.clone()));
                }
                Target::Domain(_, port) if *port == src.port() => {
                    let newer = domain_best
                        .as_ref()
                        .map(|(_, at, _)| route.last_active > *at)
                        .unwrap_or(true);
                    if newer {
                        domain_best = Some((*id, route.last_active, route.tx.clone()));
                    }
                }
                _ => {}
            }
        }
    }
    let targets = if !exact.is_empty() {
        exact
    } else if let Some((id, _, tx)) = domain_best {
        vec![(id, tx)]
    } else {
        tracing::trace!("udp relay: no route for {src}");
        return;
    };

    let mut closed = Vec::new();
    for (id, tx) in targets {
        // Bounded channel: drop datagrams instead of growing memory unboundedly
        // if the in-tunnel consumer is slow.
        if let Err(err) = tx.try_send(payload.clone()) {
            match err {
                mpsc::error::TrySendError::Closed(_) => closed.push(id),
                mpsc::error::TrySendError::Full(_) => {
                    tracing::trace!("udp relay: queue full for flow {id}, dropping datagram");
                }
            }
        }
    }
    if !closed.is_empty() {
        if let Ok(mut map) = routes.lock() {
            for id in closed {
                map.remove(&id);
            }
        }
    }
}

fn encode_header(buf: &mut Vec<u8>, target: &Target) -> Result<()> {
    buf.extend_from_slice(&[0x00, 0x00, 0x00]); // RSV + FRAG
    socks5::encode_target(buf, target)
}

/// Parse `RSV(2) FRAG(1) ATYP ADDR PORT` and return the source plus the payload offset.
fn parse_header(buf: &[u8]) -> Option<(SocketAddr, usize)> {
    if buf.len() < 4 {
        return None;
    }
    if buf[2] != 0x00 {
        return None; // fragmented datagrams are not supported
    }
    let atyp = buf[3];
    let mut off = 4;
    let ip = match atyp {
        ATYP_IPV4 => {
            if buf.len() < off + 4 {
                return None;
            }
            let ip = Ipv4Addr::new(buf[off], buf[off + 1], buf[off + 2], buf[off + 3]);
            off += 4;
            IpAddr::V4(ip)
        }
        ATYP_IPV6 => {
            if buf.len() < off + 16 {
                return None;
            }
            let mut o = [0u8; 16];
            o.copy_from_slice(&buf[off..off + 16]);
            off += 16;
            IpAddr::V6(Ipv6Addr::from(o))
        }
        ATYP_DOMAIN => {
            if buf.len() < off + 1 {
                return None;
            }
            let len = buf[off] as usize;
            off += 1;
            if buf.len() < off + len {
                return None;
            }
            let name = String::from_utf8_lossy(&buf[off..off + len]).into_owned();
            off += len;
            match name.parse::<IpAddr>() {
                Ok(ip) => ip,
                Err(_) => {
                    // Cannot route by name from the relay; ignore.
                    return None;
                }
            }
        }
        _ => return None,
    };
    if buf.len() < off + 2 {
        return None;
    }
    let port = u16::from_be_bytes([buf[off], buf[off + 1]]);
    off += 2;
    Some((SocketAddr::new(ip, port), off))
}

/// Build a datagram (used by tests).
pub fn build_datagram(addr: SocketAddr, payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(payload.len() + 22);
    encode_header(&mut buf, &Target::Ip(addr)).expect("valid target");
    buf.extend_from_slice(payload);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_header() {
        let addr: SocketAddr = "93.184.216.34:443".parse().unwrap();
        let dg = build_datagram(addr, b"hello");
        let (src, off) = parse_header(&dg).unwrap();
        assert_eq!(src, addr);
        assert_eq!(&dg[off..], b"hello");
    }

    #[test]
    fn round_trips_ipv6_header() {
        let addr: SocketAddr = "[2001:db8::1]:53".parse().unwrap();
        let dg = build_datagram(addr, b"x");
        let (src, off) = parse_header(&dg).unwrap();
        assert_eq!(src, addr);
        assert_eq!(&dg[off..], b"x");
    }

    #[test]
    fn rejects_fragmented() {
        let mut dg = build_datagram("1.2.3.4:1".parse().unwrap(), b"x");
        dg[2] = 1;
        assert!(parse_header(&dg).is_none());
    }

    #[test]
    fn encodes_domain_target() {
        let mut buf = Vec::new();
        encode_header(&mut buf, &Target::Domain("example.com".into(), 443)).unwrap();
        assert_eq!(&buf[..5], &[0, 0, 0, ATYP_DOMAIN, 11]);
        assert_eq!(&buf[5..16], b"example.com");
        assert_eq!(&buf[16..18], &443u16.to_be_bytes());
    }
}
