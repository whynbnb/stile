//! OS routing table management.
//!
//! Two things have to happen for the tunnel to work and not loop:
//!
//! 1. **Bypass routes** for the proxy server (and any user-supplied networks)
//!    via the original gateway, so our own upstream connections leave through
//!    the physical interface.
//! 2. **Split default routes** (`0.0.0.0/1` + `128.0.0.0/1`, and `::/1` +
//!    `8000::/1` when IPv6 is on) pointing at the TUN device. Using two /1
//!    routes overrides the default route without deleting it, which makes the
//!    change trivial to revert.
//!
//! Android is a no-op: `VpnService` owns the routing table and the host app
//! protects proxy sockets instead.

use anyhow::{bail, Context, Result};
use ipnet::{IpNet, Ipv4Net, Ipv6Net};
use std::net::{IpAddr, SocketAddr};
use std::process::Command;

use crate::config::Config;

fn host_net(ip: IpAddr) -> IpNet {
    match ip {
        IpAddr::V4(v4) => IpNet::V4(Ipv4Net::new(v4, 32).expect("valid host prefix")),
        IpAddr::V6(v6) => IpNet::V6(Ipv6Net::new(v6, 128).expect("valid host prefix")),
    }
}

/// Tracks the routes added by [`RouteGuard::apply`] and removes them on drop.
pub struct RouteGuard {
    teardown: Vec<(String, Vec<String>)>,
    enabled: bool,
}

impl RouteGuard {
    /// Apply the routing policy. Errors are returned so the caller can abort
    /// startup, but the guard always cleans up whatever it managed to add.
    ///
    /// `proxy_addrs` may be filtered in place to drop address families that
    /// have no default route (and therefore cannot be bypassed).
    pub fn apply(cfg: &Config, tun_name: &str, proxy_addrs: &mut Vec<SocketAddr>) -> Result<Self> {
        let mut guard = RouteGuard {
            teardown: Vec::new(),
            enabled: cfg.route.manage,
        };
        if !cfg.route.manage {
            tracing::info!("route management disabled; expecting the platform to route traffic");
            return Ok(guard);
        }

        if let Err(e) = imp::apply(
            &mut guard,
            tun_name,
            proxy_addrs,
            &cfg.route.bypass,
            cfg.route.auto_bypass_proxy,
            cfg.tun.enable_ipv6,
        ) {
            tracing::error!("route setup failed: {e:#}");
            guard.revert();
            return Err(e);
        }
        Ok(guard)
    }

    /// Add a route and remember how to undo it.
    pub fn add(
        &mut self,
        program: &str,
        args: &[String],
        revert_program: &str,
        revert_args: &[String],
    ) -> Result<()> {
        run(program, args).with_context(|| format!("`{program} {}` failed", args.join(" ")))?;
        tracing::debug!("route: {program} {}", args.join(" "));
        self.teardown
            .push((revert_program.to_string(), revert_args.to_vec()));
        Ok(())
    }

    pub fn revert(&mut self) {
        if !self.enabled {
            return;
        }
        for (program, args) in self.teardown.drain(..).rev() {
            let _ = Command::new(&program).args(&args).output();
            tracing::debug!("route revert: {program} {}", args.join(" "));
        }
    }
}

impl Drop for RouteGuard {
    fn drop(&mut self) {
        self.revert();
    }
}

fn run(program: &str, args: &[String]) -> Result<()> {
    let out = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("cannot execute `{program}`"))?;
    if !out.status.success() {
        bail!(
            "exit {}: {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

fn v(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct Gateway {
    gateway: IpAddr,
    #[allow(dead_code)]
    device: String,
}

// ---------------------------------------------------------------------------
// macOS
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    pub fn apply(
        guard: &mut RouteGuard,
        tun_name: &str,
        proxy_addrs: &mut Vec<SocketAddr>,
        bypass: &[IpNet],
        auto_bypass_proxy: bool,
        enable_ipv6: bool,
    ) -> Result<()> {
        let gw4 = default_gateway(4);
        let gw6 = default_gateway(6);
        if auto_bypass_proxy {
            filter_reachable_proxies(proxy_addrs, gw4.is_some(), gw6.is_some())?;
            for addr in proxy_addrs.iter() {
                let gw = if addr.is_ipv4() { gw4.as_ref() } else { gw6.as_ref() };
                bypass_net(guard, &host_net(addr.ip()), gw)?;
            }
        }
        for net in bypass {
            let gw = if matches!(net, IpNet::V4(_)) {
                gw4.as_ref()
            } else {
                gw6.as_ref()
            };
            if gw.is_none() {
                tracing::warn!("no default gateway for family; skipping bypass network {net}");
                continue;
            }
            bypass_net(guard, net, gw)?;
        }

        for net in ["0.0.0.0/1", "128.0.0.0/1"] {
            guard.add(
                "route",
                &v(&["-n", "add", "-net", net, "-interface", tun_name]),
                "route",
                &v(&["-n", "delete", "-net", net]),
            )?;
        }
        // Always capture IPv6 into the TUN. When IPv6 is disabled this acts as
        // a blackhole, preventing IPv6 traffic from leaking around the tunnel.
        for net in ["::/1", "8000::/1"] {
            let res = guard.add(
                "route",
                &v(&["-n", "add", "-inet6", "-net", net, "-interface", tun_name]),
                "route",
                &v(&["-n", "delete", "-inet6", "-net", net]),
            );
            if let Err(e) = res {
                if enable_ipv6 {
                    return Err(e);
                }
                tracing::debug!("cannot install IPv6 blackhole route {net}: {e:#}");
                // Fall back to a kernel blackhole route.
                let _ = guard.add(
                    "route",
                    &v(&["-n", "add", "-inet6", "-blackhole", net, "::1"]),
                    "route",
                    &v(&["-n", "delete", "-inet6", "-blackhole", net]),
                );
            }
        }
        Ok(())
    }

    fn bypass_net(guard: &mut RouteGuard, net: &IpNet, gw: Option<&Gateway>) -> Result<()> {
        let Some(gw) = gw else {
            bail!("no default gateway for bypass network {net}");
        };
        // IPv6 link-local gateways need their interface scope (e.g. %en0) for
        // the route command to accept them.
        let gw_s = match gw.gateway {
            IpAddr::V6(v6) if v6.is_unicast_link_local() && !gw.device.is_empty() => {
                format!("{v6}%{}", gw.device)
            }
            other => other.to_string(),
        };
        let mut add = v(&["-n", "add"]);
        let mut del = v(&["-n", "delete"]);
        let v6 = matches!(net, IpNet::V6(_));
        if v6 {
            add.push("-inet6".into());
            del.push("-inet6".into());
        }
        let bits = if v6 { 128 } else { 32 };
        let network = net.network().to_string();
        let is_host = net.prefix_len() == bits;
        let dst = if is_host {
            network.clone()
        } else {
            format!("{network}/{}", net.prefix_len())
        };
        if is_host {
            add.extend(v(&["-host", &dst, &gw_s]));
            del.extend(v(&["-host", &dst]));
        } else {
            add.extend(v(&["-net", &dst, &gw_s]));
            del.extend(v(&["-net", &dst]));
        }
        guard.add("route", &add, "route", &del)
    }

    fn default_gateway(family: u8) -> Option<Gateway> {
        let mut args = v(&["-n", "get"]);
        if family == 6 {
            args.push("-inet6".into());
        }
        args.push("default".into());
        let out = Command::new("route").args(&args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut gw = None;
        let mut dev = None;
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("gateway:") {
                let first = rest.trim().split('%').next().unwrap_or("");
                gw = first.parse().ok();
            } else if let Some(rest) = line.strip_prefix("interface:") {
                dev = Some(rest.trim().to_string());
            }
        }
        Some(Gateway {
            gateway: gw?,
            device: dev.unwrap_or_default(),
        })
    }
}

// ---------------------------------------------------------------------------
// Linux / Android-Linux
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod imp {
    use super::*;

    pub fn apply(
        guard: &mut RouteGuard,
        tun_name: &str,
        proxy_addrs: &mut Vec<SocketAddr>,
        bypass: &[IpNet],
        auto_bypass_proxy: bool,
        enable_ipv6: bool,
    ) -> Result<()> {
        let gw4 = default_gateway(4);
        let gw6 = default_gateway(6);
        if auto_bypass_proxy {
            filter_reachable_proxies(proxy_addrs, gw4.is_some(), gw6.is_some())?;
            for addr in proxy_addrs.iter() {
                let gw = if addr.is_ipv4() { gw4.as_ref() } else { gw6.as_ref() };
                bypass_net(guard, &host_net(addr.ip()), gw)?;
            }
        }
        for net in bypass {
            let gw = if matches!(net, IpNet::V4(_)) {
                gw4.as_ref()
            } else {
                gw6.as_ref()
            };
            if gw.is_none() {
                tracing::warn!("no default gateway for family; skipping bypass network {net}");
                continue;
            }
            bypass_net(guard, net, gw)?;
        }

        for net in ["0.0.0.0/1", "128.0.0.0/1"] {
            guard.add(
                "ip",
                &v(&["route", "add", net, "dev", tun_name]),
                "ip",
                &v(&["route", "del", net]),
            )?;
        }
        // Always capture IPv6 into the TUN. When IPv6 is disabled this acts as
        // a blackhole, preventing IPv6 traffic from leaking around the tunnel.
        for net in ["::/1", "8000::/1"] {
            let res = guard.add(
                "ip",
                &v(&["-6", "route", "add", net, "dev", tun_name]),
                "ip",
                &v(&["-6", "route", "del", net]),
            );
            if let Err(e) = res {
                if enable_ipv6 {
                    return Err(e);
                }
                tracing::debug!("cannot install IPv6 capture route {net}: {e:#}");
                if let Err(fallback) = guard.add(
                    "ip",
                    &v(&["-6", "route", "add", "blackhole", net]),
                    "ip",
                    &v(&["-6", "route", "del", "blackhole", net]),
                ) {
                    tracing::warn!(
                        "cannot install IPv6 blackhole fallback for {net}: {fallback:#}"
                    );
                }
            }
        }
        Ok(())
    }

    fn bypass_net(guard: &mut RouteGuard, net: &IpNet, gw: Option<&Gateway>) -> Result<()> {
        let Some(gw) = gw else {
            bail!("no default gateway for bypass network {net}");
        };
        let v6 = matches!(net, IpNet::V6(_));
        let dst = format!("{}/{}", net.network(), net.prefix_len());
        let mut add = v(&["route"]);
        let mut del = v(&["route"]);
        if v6 {
            add.push("-6".into());
            del.push("-6".into());
        }
        add.extend(v(&[
            "add",
            &dst,
            "via",
            &gw.gateway.to_string(),
            "dev",
            &gw.device,
        ]));
        del.extend(v(&["del", &dst]));
        guard.add("ip", &add, "ip", &del)
    }

    fn default_gateway(family: u8) -> Option<Gateway> {
        let flag = if family == 6 { "-6" } else { "-4" };
        let out = Command::new("ip")
            .args([flag, "route", "show", "default"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text.lines().next()?;
        let toks: Vec<&str> = line.split_whitespace().collect();
        let mut gw = None;
        let mut dev = None;
        let mut i = 0;
        while i < toks.len() {
            match toks[i] {
                "via" if i + 1 < toks.len() => {
                    gw = toks[i + 1].parse().ok();
                    i += 2;
                }
                "dev" if i + 1 < toks.len() => {
                    dev = Some(toks[i + 1].to_string());
                    i += 2;
                }
                _ => i += 1,
            }
        }
        Some(Gateway {
            gateway: gw?,
            device: dev?,
        })
    }
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod imp {
    use super::*;

    pub fn apply(
        guard: &mut RouteGuard,
        tun_name: &str,
        proxy_addrs: &mut Vec<SocketAddr>,
        bypass: &[IpNet],
        auto_bypass_proxy: bool,
        enable_ipv6: bool,
    ) -> Result<()> {
        let gw4 = default_gateway(4);
        let gw6 = default_gateway(6);
        if auto_bypass_proxy {
            filter_reachable_proxies(proxy_addrs, gw4.is_some(), gw6.is_some())?;
            for addr in proxy_addrs.iter() {
                let gw = if addr.is_ipv4() { gw4.as_ref() } else { gw6.as_ref() };
                bypass_net(guard, &host_net(addr.ip()), gw)?;
            }
        }
        for net in bypass {
            let gw = if matches!(net, IpNet::V4(_)) {
                gw4.as_ref()
            } else {
                gw6.as_ref()
            };
            if gw.is_none() {
                tracing::warn!("no default gateway for family; skipping bypass network {net}");
                continue;
            }
            bypass_net(guard, net, gw)?;
        }

        let idx = tun_ifindex(tun_name);
        let Some(idx) = idx else {
            tracing::warn!("cannot find interface index for `{tun_name}`; skipping split routes");
            return Ok(());
        };
        guard.add(
            "route",
            &v(&[
                "add",
                "0.0.0.0",
                "mask",
                "128.0.0.0",
                "0.0.0.0",
                "if",
                &idx.to_string(),
                "metric",
                "1",
            ]),
            "route",
            &v(&["delete", "0.0.0.0", "mask", "128.0.0.0"]),
        )?;
        guard.add(
            "route",
            &v(&[
                "add",
                "128.0.0.0",
                "mask",
                "128.0.0.0",
                "0.0.0.0",
                "if",
                &idx.to_string(),
                "metric",
                "1",
            ]),
            "route",
            &v(&["delete", "128.0.0.0", "mask", "128.0.0.0"]),
        )?;
        // Always capture IPv6 into the TUN. When IPv6 is disabled this acts as
        // a blackhole, preventing IPv6 traffic from leaking around the tunnel.
        for net in ["::/1", "8000::/1"] {
            let res = guard.add(
                "netsh",
                &v(&[
                    "interface",
                    "ipv6",
                    "add",
                    "route",
                    net,
                    &format!("interface={idx}"),
                ]),
                "netsh",
                &v(&[
                    "interface",
                    "ipv6",
                    "delete",
                    "route",
                    net,
                    &format!("interface={idx}"),
                ]),
            );
            if let Err(e) = res {
                if enable_ipv6 {
                    return Err(e);
                }
                tracing::warn!("cannot install IPv6 capture route {net}: {e:#}");
            }
        }
        Ok(())
    }

    fn bypass_net(guard: &mut RouteGuard, net: &IpNet, gw: Option<&Gateway>) -> Result<()> {
        let Some(gw) = gw else {
            bail!("no default gateway for bypass network {net}");
        };
        match net {
            IpNet::V4(v4) => {
                let network = v4.network().to_string();
                let mask = v4.netmask().to_string();
                guard.add(
                    "route",
                    &v(&[
                        "add",
                        &network,
                        "mask",
                        &mask,
                        &gw.gateway.to_string(),
                        "metric",
                        "1",
                    ]),
                    "route",
                    &v(&["delete", &network, "mask", &mask]),
                )
            }
            IpNet::V6(v6) => {
                let dst = format!("{}/{}", v6.network(), v6.prefix_len());
                guard.add(
                    "netsh",
                    &v(&[
                        "interface",
                        "ipv6",
                        "add",
                        "route",
                        &dst,
                        &gw.gateway.to_string(),
                        &format!("interface={}", gw.device),
                    ]),
                    "netsh",
                    &v(&["interface", "ipv6", "delete", "route", &dst]),
                )
            }
        }
    }

    fn default_gateway(family: u8) -> Option<Gateway> {
        let prefix = if family == 6 { "::/0" } else { "0.0.0.0/0" };
        let family_name = if family == 6 { "IPv6" } else { "IPv4" };
        let script = format!(
            "$r = Get-NetRoute -AddressFamily {family_name} -DestinationPrefix '{prefix}' | Sort-Object RouteMetric | Select-Object -First 1; \
             if ($r) {{ \"$($r.NextHop)|$($r.InterfaceIndex)\" }}"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text.trim();
        let mut parts = line.split('|');
        let gateway = parts.next()?.parse().ok()?;
        let device = parts.next()?.trim().to_string();
        Some(Gateway { gateway, device })
    }

    fn tun_ifindex(name: &str) -> Option<u32> {
        let script =
            format!("(Get-NetAdapter -Name '{name}' -ErrorAction SilentlyContinue).ifIndex");
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
}

// ---------------------------------------------------------------------------
// Fallback (Android and anything else): the platform owns routing.
// ---------------------------------------------------------------------------

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
mod imp {
    use super::*;

    pub fn apply(
        _guard: &mut RouteGuard,
        _tun_name: &str,
        _proxy_addrs: &mut Vec<SocketAddr>,
        _bypass: &[IpNet],
        _auto_bypass_proxy: bool,
        _enable_ipv6: bool,
    ) -> Result<()> {
        tracing::info!("route management is a no-op on this platform");
        Ok(())
    }
}

/// Drop proxy addresses whose address family has no default route. Without a
/// bypass route those connections would be captured by the TUN and loop.
/// Fails when no usable address remains and bypassing was requested.
fn filter_reachable_proxies(
    proxy_addrs: &mut Vec<SocketAddr>,
    has_v4: bool,
    has_v6: bool,
) -> Result<()> {
    let before = proxy_addrs.len();
    proxy_addrs.retain(|a| if a.is_ipv4() { has_v4 } else { has_v6 });
    proxy_addrs.sort();
    proxy_addrs.dedup();
    if before > 0 && proxy_addrs.is_empty() {
        bail!("no default route available to bypass the proxy endpoint");
    }
    if proxy_addrs.len() < before {
        tracing::warn!(
            "dropping proxy addresses without a matching default route ({} of {} remain)",
            proxy_addrs.len(),
            before
        );
    }
    Ok(())
}
