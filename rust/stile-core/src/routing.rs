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
use std::net::{IpAddr, SocketAddr};
use std::process::Command;

use crate::config::Config;

/// Tracks the routes added by [`RouteGuard::apply`] and removes them on drop.
pub struct RouteGuard {
    teardown: Vec<(String, Vec<String>)>,
    enabled: bool,
}

impl RouteGuard {
    /// Apply the routing policy. Errors are returned so the caller can abort
    /// startup, but the guard always cleans up whatever it managed to add.
    pub fn apply(cfg: &Config, tun_name: &str, proxy_addrs: &[SocketAddr]) -> Result<Self> {
        let mut guard = RouteGuard {
            teardown: Vec::new(),
            enabled: cfg.route.manage,
        };
        if !cfg.route.manage {
            tracing::info!("route management disabled; expecting the platform to route traffic");
            return Ok(guard);
        }

        let mut bypass_v4: Vec<IpAddr> = Vec::new();
        let mut bypass_v6: Vec<IpAddr> = Vec::new();
        if cfg.route.auto_bypass_proxy {
            for addr in proxy_addrs {
                match addr.ip() {
                    IpAddr::V4(ip) => bypass_v4.push(IpAddr::V4(ip)),
                    IpAddr::V6(ip) => bypass_v6.push(IpAddr::V6(ip)),
                }
            }
        }
        for net in &cfg.route.bypass {
            match net {
                ipnet::IpNet::V4(n) => bypass_v4.push(IpAddr::V4(n.network())),
                ipnet::IpNet::V6(n) => bypass_v6.push(IpAddr::V6(n.network())),
            }
        }
        bypass_v4.sort();
        bypass_v4.dedup();
        bypass_v6.sort();
        bypass_v6.dedup();

        if let Err(e) = imp::apply(
            &mut guard,
            tun_name,
            &bypass_v4,
            &bypass_v6,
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
        bypass_v4: &[IpAddr],
        bypass_v6: &[IpAddr],
        enable_ipv6: bool,
    ) -> Result<()> {
        let gw4 = default_gateway(4);
        for ip in bypass_v4 {
            bypass_host(guard, *ip, gw4.as_ref(), false)?;
        }
        let gw6 = default_gateway(6);
        for ip in bypass_v6 {
            bypass_host(guard, *ip, gw6.as_ref(), true)?;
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
            }
        }
        Ok(())
    }

    fn bypass_host(
        guard: &mut RouteGuard,
        ip: IpAddr,
        gw: Option<&Gateway>,
        v6: bool,
    ) -> Result<()> {
        let Some(gw) = gw else {
            tracing::warn!("no default gateway for family, cannot bypass {ip}");
            return Ok(());
        };
        let ip_s = ip.to_string();
        let gw_s = gw.gateway.to_string();
        let mut add = v(&["-n", "add"]);
        let mut del = v(&["-n", "delete"]);
        if v6 {
            add.push("-inet6".into());
            del.push("-inet6".into());
        }
        add.extend(v(&["-host", &ip_s, &gw_s]));
        del.extend(v(&["-host", &ip_s]));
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
        bypass_v4: &[IpAddr],
        bypass_v6: &[IpAddr],
        enable_ipv6: bool,
    ) -> Result<()> {
        let gw4 = default_gateway(4);
        for ip in bypass_v4 {
            bypass_host(guard, *ip, gw4.as_ref(), false)?;
        }
        let gw6 = default_gateway(6);
        for ip in bypass_v6 {
            bypass_host(guard, *ip, gw6.as_ref(), true)?;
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
                tracing::debug!("cannot install IPv6 blackhole route {net}: {e:#}");
            }
        }
        Ok(())
    }

    fn bypass_host(
        guard: &mut RouteGuard,
        ip: IpAddr,
        gw: Option<&Gateway>,
        v6: bool,
    ) -> Result<()> {
        let Some(gw) = gw else {
            tracing::warn!("no default gateway, cannot bypass {ip}");
            return Ok(());
        };
        let prefix = if v6 { "/128" } else { "/32" };
        let dst = format!("{ip}{prefix}");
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
        bypass_v4: &[IpAddr],
        bypass_v6: &[IpAddr],
        enable_ipv6: bool,
    ) -> Result<()> {
        let gw4 = default_gateway(4);
        for ip in bypass_v4 {
            bypass_host(guard, *ip, gw4.as_ref())?;
        }
        let gw6 = default_gateway(6);
        for ip in bypass_v6 {
            bypass_host(guard, *ip, gw6.as_ref())?;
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
                tracing::debug!("cannot install IPv6 blackhole route {net}: {e:#}");
            }
        }
        Ok(())
    }

    fn bypass_host(guard: &mut RouteGuard, ip: IpAddr, gw: Option<&Gateway>) -> Result<()> {
        let Some(gw) = gw else {
            tracing::warn!("no default gateway, cannot bypass {ip}");
            return Ok(());
        };
        let ip_s = ip.to_string();
        match ip {
            IpAddr::V4(_) => guard.add(
                "route",
                &v(&[
                    "add",
                    &ip_s,
                    "mask",
                    "255.255.255.255",
                    &gw.gateway.to_string(),
                    "metric",
                    "1",
                ]),
                "route",
                &v(&["delete", &ip_s]),
            ),
            IpAddr::V6(_) => guard.add(
                "netsh",
                &v(&[
                    "interface",
                    "ipv6",
                    "add",
                    "route",
                    &format!("{ip_s}/128"),
                    &gw.gateway.to_string(),
                    &format!("interface={}", gw.device),
                ]),
                "netsh",
                &v(&[
                    "interface",
                    "ipv6",
                    "delete",
                    "route",
                    &format!("{ip_s}/128"),
                ]),
            ),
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
        _bypass_v4: &[IpAddr],
        _bypass_v6: &[IpAddr],
        _enable_ipv6: bool,
    ) -> Result<()> {
        tracing::info!("route management is a no-op on this platform");
        Ok(())
    }
}
