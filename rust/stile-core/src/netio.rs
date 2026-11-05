//! Socket helpers that are aware of the optional platform "protect" hook.
//!
//! On Android the proxy sockets must be excluded from the VPN via
//! `VpnService.protect(fd)` *before* they are connected, otherwise the tunnel
//! routes into itself. On desktop the same goal is achieved with a bypass
//! route, so `protect` is `None`.

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::{TcpSocket, TcpStream, UdpSocket};

/// Callback into the host application that protects a raw file descriptor.
pub type ProtectFn = Arc<dyn Fn(i32) -> bool + Send + Sync + 'static>;

#[inline]
pub fn apply_protect(fd: i32, protect: Option<&ProtectFn>) {
    if let Some(p) = protect {
        let _ = p(fd);
    }
}

/// Connect a TCP socket, running the protect hook before `connect(2)`.
pub async fn tcp_connect(
    addr: SocketAddr,
    protect: Option<&ProtectFn>,
) -> std::io::Result<TcpStream> {
    let socket = match addr {
        SocketAddr::V4(_) => TcpSocket::new_v4()?,
        SocketAddr::V6(_) => TcpSocket::new_v6()?,
    };
    #[cfg(unix)]
    apply_protect(std::os::fd::AsRawFd::as_raw_fd(&socket), protect);
    #[cfg(not(unix))]
    let _ = protect;
    socket.connect(addr).await
}

/// Bind a UDP socket, running the protect hook on the bound descriptor.
pub async fn udp_bind(addr: SocketAddr, protect: Option<&ProtectFn>) -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind(addr).await?;
    #[cfg(unix)]
    apply_protect(std::os::fd::AsRawFd::as_raw_fd(&socket), protect);
    #[cfg(not(unix))]
    let _ = protect;
    Ok(socket)
}
