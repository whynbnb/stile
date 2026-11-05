//! TUN device creation.
//!
//! Frame format differs per OS but the `tun` crate normalises it for us:
//!
//! * Linux / Android: raw IP packets (`IFF_NO_PI`).
//! * macOS: the kernel `utun` 4-byte address-family header is stripped/added
//!   by the crate, so the stack still sees raw IP.
//! * Windows: wintun delivers raw IP packets.
//!
//! Because of that the netstack is always configured with
//! `packet_information = false`.

use anyhow::{Context, Result};

use crate::config::TunConfig;

pub struct TunDevice {
    pub device: tun::AsyncDevice,
    pub name: String,
}

/// Create and configure a new TUN interface.
pub fn create(cfg: &TunConfig) -> Result<TunDevice> {
    build(cfg, None)
}

/// Wrap a pre-existing TUN file descriptor (Android `VpnService`, macOS
/// `NEPacketTunnelProvider`, ...).
pub fn create_from_fd(fd: i32, cfg: &TunConfig) -> Result<TunDevice> {
    build(cfg, Some(fd))
}

fn build(cfg: &TunConfig, fd: Option<i32>) -> Result<TunDevice> {
    let mut c = tun::Configuration::default();
    c.mtu(cfg.mtu);

    // When a descriptor is supplied the interface is already configured by the
    // host platform; re-applying addresses would fail or fight the OS.
    if fd.is_none() {
        if let Some(name) = &cfg.name {
            c.tun_name(name);
        }
        c.address(cfg.address).netmask(cfg.netmask).up();
        if cfg.enable_ipv6 {
            c.address(std::net::IpAddr::V6(cfg.address_v6));
        }
    }

    // On macOS the utun device always carries packet information; let the crate
    // strip/prepend it (it also picks the correct AF_INET6 value).
    #[cfg(target_os = "macos")]
    c.platform_config(|p| {
        p.enable_routing(false);
        p.packet_information(true);
    });

    #[cfg(unix)]
    if let Some(fd) = fd {
        c.raw_fd(fd);
    }
    #[cfg(not(unix))]
    let _ = fd;

    let device = tun::create_as_async(&c).context("failed to create TUN device")?;
    let name = {
        use tun::AbstractDevice;
        device
            .tun_name()
            .unwrap_or_else(|_| cfg.name.clone().unwrap_or_else(|| "tun".to_string()))
    };
    Ok(TunDevice { device, name })
}
