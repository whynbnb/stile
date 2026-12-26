//! Fake-IP pool.
//!
//! Maps domain names to addresses from reserved ranges (198.18.0.0/15 by
//! default) and back. When a connection arrives at a fake address the engine
//! forwards the *domain name* to the upstream proxy instead of an IP, so the
//! proxy performs the real DNS resolution. The client never talks to a real
//! resolver, which makes DNS leaks impossible.

use ipnet::{Ipv4Net, Ipv6Net};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Entry {
    domain: String,
    at: Instant,
}

#[derive(Debug)]
struct Inner {
    forward: HashMap<IpAddr, Entry>,
    reverse: HashMap<String, IpAddr>,
    order: VecDeque<IpAddr>,
    next_v4: u32,
    next_v6: u128,
}

/// Thread-safe fake-IP allocator.
#[derive(Debug)]
pub struct FakeIp {
    v4: Ipv4Net,
    v6: Ipv6Net,
    ttl: Duration,
    max: usize,
    inner: Mutex<Inner>,
}

impl FakeIp {
    pub fn new(v4: Ipv4Net, v6: Ipv6Net, ttl: Duration, max: usize) -> Self {
        FakeIp {
            v4,
            v6,
            ttl,
            max: max.max(16),
            inner: Mutex::new(Inner {
                forward: HashMap::new(),
                reverse: HashMap::new(),
                order: VecDeque::new(),
                next_v4: 1,
                next_v6: 1,
            }),
        }
    }

    /// True if `ip` belongs to a configured fake range.
    pub fn contains(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v4) => self.v4.contains(&v4),
            IpAddr::V6(v6) => self.v6.contains(&v6),
        }
    }

    /// Reverse lookup: fake address -> domain. Expired entries are removed
    /// eagerly so stale addresses do not linger forever.
    pub fn domain_of(&self, ip: IpAddr) -> Option<String> {
        let mut g = self.inner.lock().ok()?;
        let expired = g
            .forward
            .get(&ip)
            .map(|e| e.at.elapsed() > self.ttl)
            .unwrap_or(false);
        if expired {
            if let Some(e) = g.forward.remove(&ip) {
                let family = if ip.is_ipv6() { "6" } else { "4" };
                g.reverse.remove(&format!("{family}|{}", e.domain));
            }
            return None;
        }
        g.forward.get(&ip).map(|e| e.domain.clone())
    }

    /// Allocate (or reuse) a fake address for `domain`.
    pub fn alloc(&self, domain: &str, want_v6: bool) -> IpAddr {
        let domain = domain.trim_end_matches('.').to_ascii_lowercase();
        let key = format!("{}|{}", if want_v6 { "6" } else { "4" }, domain);

        let mut g = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        // Opportunistic eviction keeps the map bounded without a background task.
        g.evict(self.ttl, self.max);

        if let Some(ip) = g.reverse.get(&key).copied() {
            // Refresh the timestamp so an actively used mapping is not evicted.
            if let Some(entry) = g.forward.get_mut(&ip) {
                entry.at = Instant::now();
            }
            return ip;
        }

        let ip = if want_v6 {
            self.next_v6(&mut g)
        } else {
            self.next_v4(&mut g)
        };
        g.forward.insert(
            ip,
            Entry {
                domain,
                at: Instant::now(),
            },
        );
        g.reverse.insert(key, ip);
        g.order.push_back(ip);
        ip
    }

    fn next_v4(&self, g: &mut Inner) -> IpAddr {
        let base = u32::from(self.v4.network());
        let broadcast = u32::from(self.v4.broadcast());
        let span = broadcast.saturating_sub(base);
        if span < 4 {
            // Degenerate range: fall back to sequential, collisions be damned.
            let c = base.wrapping_add(g.next_v4);
            g.next_v4 = g.next_v4.wrapping_add(1);
            return IpAddr::V4(Ipv4Addr::from(c));
        }
        let usable = span - 1; // exclude network and broadcast
        for _ in 0..usable {
            let offset = if g.next_v4 == 0 || g.next_v4 >= span {
                1
            } else {
                g.next_v4
            };
            g.next_v4 = if offset + 1 >= span { 1 } else { offset + 1 };
            let c = base.wrapping_add(offset);
            let ip = IpAddr::V4(Ipv4Addr::from(c));
            if !g.forward.contains_key(&ip) {
                return ip;
            }
        }
        // Pool exhausted; caller will evict on the next allocation.
        IpAddr::V4(Ipv4Addr::from(base + 1))
    }

    fn next_v6(&self, g: &mut Inner) -> IpAddr {
        let base = u128::from(self.v6.network());
        let broadcast = u128::from(self.v6.broadcast());
        let span = broadcast.saturating_sub(base);
        if span < 4 {
            let c = base.wrapping_add(g.next_v6);
            g.next_v6 = g.next_v6.wrapping_add(1);
            return IpAddr::V6(Ipv6Addr::from(c));
        }
        let usable = span - 1;
        for _ in 0..usable {
            let offset = if g.next_v6 == 0 || g.next_v6 >= span {
                1
            } else {
                g.next_v6
            };
            g.next_v6 = if offset + 1 >= span { 1 } else { offset + 1 };
            let c = base.wrapping_add(offset);
            let ip = IpAddr::V6(Ipv6Addr::from(c));
            if !g.forward.contains_key(&ip) {
                return ip;
            }
        }
        IpAddr::V6(Ipv6Addr::from(base + 1))
    }
}

impl Inner {
    fn evict(&mut self, ttl: Duration, max: usize) {
        let now = Instant::now();
        while let Some(front) = self.order.front().copied() {
            let expired = self
                .forward
                .get(&front)
                .map(|e| now.duration_since(e.at) > ttl)
                .unwrap_or(true);
            if expired || self.forward.len() > max {
                self.order.pop_front();
                if let Some(e) = self.forward.remove(&front) {
                    self.reverse.remove(&format!(
                        "{}|{}",
                        if front.is_ipv6() { "6" } else { "4" },
                        e.domain
                    ));
                }
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> FakeIp {
        FakeIp::new(
            "198.18.0.0/15".parse().unwrap(),
            "fdfe:dcba:9876::/48".parse().unwrap(),
            Duration::from_secs(600),
            1024,
        )
    }

    #[test]
    fn allocates_stable_addresses() {
        let p = pool();
        let a = p.alloc("example.com", false);
        let b = p.alloc("example.com", false);
        assert_eq!(a, b);
        assert!(p.contains(a));
        assert_eq!(p.domain_of(a).as_deref(), Some("example.com"));
    }

    #[test]
    fn v4_and_v6_are_distinct() {
        let p = pool();
        let a = p.alloc("example.com", false);
        let b = p.alloc("example.com", true);
        assert!(a.is_ipv4());
        assert!(b.is_ipv6());
        assert_ne!(a, b);
    }
}
