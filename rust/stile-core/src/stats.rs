//! Runtime traffic counters shared across all sessions.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Stats {
    /// Bytes read from the TUN device (client -> upstream).
    pub rx_bytes: AtomicU64,
    /// Bytes written to the TUN device (upstream -> client).
    pub tx_bytes: AtomicU64,
    /// Bytes read from upstream sockets.
    pub upstream_rx_bytes: AtomicU64,
    /// Bytes written to upstream sockets.
    pub upstream_tx_bytes: AtomicU64,
    pub tcp_connections_total: AtomicU64,
    pub udp_sessions_total: AtomicU64,
    pub dns_queries_total: AtomicU64,
    pub active_tcp: AtomicI64,
    pub active_udp: AtomicI64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsSnapshot {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub upstream_rx_bytes: u64,
    pub upstream_tx_bytes: u64,
    pub tcp_connections_total: u64,
    pub udp_sessions_total: u64,
    pub dns_queries_total: u64,
    pub active_tcp: i64,
    pub active_udp: i64,
}

impl Stats {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn snapshot(&self) -> StatsSnapshot {
        StatsSnapshot {
            rx_bytes: self.rx_bytes.load(Ordering::Relaxed),
            tx_bytes: self.tx_bytes.load(Ordering::Relaxed),
            upstream_rx_bytes: self.upstream_rx_bytes.load(Ordering::Relaxed),
            upstream_tx_bytes: self.upstream_tx_bytes.load(Ordering::Relaxed),
            tcp_connections_total: self.tcp_connections_total.load(Ordering::Relaxed),
            udp_sessions_total: self.udp_sessions_total.load(Ordering::Relaxed),
            dns_queries_total: self.dns_queries_total.load(Ordering::Relaxed),
            active_tcp: self.active_tcp.load(Ordering::Relaxed),
            active_udp: self.active_udp.load(Ordering::Relaxed),
        }
    }
}
