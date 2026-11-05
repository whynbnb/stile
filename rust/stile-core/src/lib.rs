//! Stile — a cross-platform SOCKS5/HTTP proxy to TUN engine.
//!
//! The crate is deliberately UI-free: the Flutter app, the CLI and the FFI
//! layer are all thin shells around [`engine::run`].

pub mod config;
pub mod dns;
pub mod engine;
pub mod fakeip;
pub mod logging;
pub mod netio;
pub mod proxy;
pub mod routing;
pub mod stats;
pub mod tun;
pub mod util;

pub use config::{Config, DnsMode, ProxyKind};
pub use engine::{run, EngineOptions};
pub use stats::{Stats, StatsSnapshot};

/// Human readable engine version.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
