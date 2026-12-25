//! Which of this computer's addresses people on the same Wi-Fi can reach, on macOS and Linux. `network.rs` asks
//! Windows for more detail.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// The address this computer uses towards the internet, when it is one of a home or office network. Never a
/// public one.
pub fn home_address() -> Option<Ipv4Addr> {
    // "Connecting" a socket of this kind sends nothing. It only makes the system choose the way it would take.
    // The address belongs to examples in documents and leads nowhere.
    const NOWHERE: (Ipv4Addr, u16) = (Ipv4Addr::new(192, 0, 2, 1), 9);
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(NOWHERE).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if address.is_private() => Some(address),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// Looks, and opens nothing.
    #[test]
    fn only_an_address_at_home_is_used() {
        if let Some(address) = super::home_address() {
            assert!(address.is_private());
        }
    }
}
