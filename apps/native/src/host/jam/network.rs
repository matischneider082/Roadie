//! Which of this computer's addresses people on the same Wi-Fi can reach.

use std::net::Ipv4Addr;
use windows::Win32::{
    Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR},
    NetworkManagement::{
        IpHelper::{
            GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
            GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IF_TYPE_ETHERNET_CSMACD,
            IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
        },
        Ndis::IfOperStatusUp,
    },
    Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS},
};

/// A network adapter that is switched on and connected.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Adapter {
    addresses: Vec<Ipv4Addr>,
    /// It leads somewhere: a router answers on the other side. Adapters made by virtual machines have none.
    has_router: bool,
    /// Windows prefers the lowest.
    metric: u32,
}

/// The address of the adapter in use, when it is one of a home or office network. Never a public one.
pub fn home_address() -> Option<Ipv4Addr> {
    choose(&adapters())
}

fn choose(adapters: &[Adapter]) -> Option<Ipv4Addr> {
    let mut leading: Vec<&Adapter> = adapters.iter().filter(|a| a.has_router).collect();
    leading.sort_by_key(|a| a.metric);
    let private = |a: &&Adapter| a.addresses.iter().copied().find(Ipv4Addr::is_private);
    leading.iter().find_map(private)
}

fn adapters() -> Vec<Adapter> {
    const MOST_BYTES: u32 = 4 << 20;
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024u32;
    // The list can grow between asking for its size and fetching it.
    for _ in 0..4 {
        // In units of eight bytes, which is how the structures want to be aligned.
        let mut room = vec![0u64; (size as usize).div_ceil(8)];
        let first = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `first` points to `size` writable bytes with the alignment the structure needs.
        let result =
            unsafe { GetAdaptersAddresses(AF_INET.0.into(), flags, None, Some(first), &mut size) };
        if result == NO_ERROR.0 {
            // SAFETY: Windows has filled `room` with a list whose links all point into it, and `room`
            // outlives the walk.
            return unsafe { walk(first) };
        }
        if result != ERROR_BUFFER_OVERFLOW.0 || size > MOST_BYTES {
            break;
        }
    }
    vec![]
}

/// # Safety
/// `next` must be null or the start of a list made by `GetAdaptersAddresses` that is still in memory.
unsafe fn walk(mut next: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Adapter> {
    let mut found = vec![];
    while let Some(adapter) = next.as_ref() {
        next = adapter.Next;
        let wired = adapter.IfType == IF_TYPE_ETHERNET_CSMACD;
        if adapter.OperStatus != IfOperStatusUp || !(wired || adapter.IfType == IF_TYPE_IEEE80211) {
            continue;
        }
        let mut addresses = vec![];
        let mut unicast = adapter.FirstUnicastAddress;
        while let Some(entry) = unicast.as_ref() {
            addresses.extend(ipv4(&entry.Address));
            unicast = entry.Next;
        }
        let mut has_router = false;
        let mut gateway = adapter.FirstGatewayAddress;
        while let Some(entry) = gateway.as_ref() {
            has_router |= ipv4(&entry.Address).is_some_and(|a| !a.is_unspecified());
            gateway = entry.Next;
        }
        found.push(Adapter {
            addresses,
            has_router,
            metric: adapter.Ipv4Metric,
        });
    }
    found
}

/// # Safety
/// The address must point to as many bytes as it says, or be null.
unsafe fn ipv4(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    let size = usize::try_from(address.iSockaddrLength).ok()?;
    let is_v4 = address.lpSockaddr.as_ref()?.sa_family == AF_INET;
    if !is_v4 || size < std::mem::size_of::<SOCKADDR_IN>() {
        return None;
    }
    let v4 = address.lpSockaddr.cast::<SOCKADDR_IN>().read_unaligned();
    // Already in network order, which is the order of the written address.
    Some(Ipv4Addr::from(v4.sin_addr.S_un.S_addr.to_ne_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(address: [u8; 4], has_router: bool, metric: u32) -> Adapter {
        Adapter {
            addresses: vec![address.into()],
            has_router,
            metric,
        }
    }

    #[test]
    fn the_adapter_in_use_is_chosen() {
        let virtual_switch = adapter([172, 28, 0, 1], false, 5);
        let cable = adapter([192, 168, 1, 20], true, 25);
        let wifi = adapter([192, 168, 1, 21], true, 40);
        let all = [virtual_switch.clone(), wifi, cable];
        assert_eq!(choose(&all), Some([192, 168, 1, 20].into()));
        assert_eq!(choose(&[virtual_switch]), None);
        assert_eq!(choose(&[]), None);
    }

    #[test]
    fn a_public_address_is_never_used() {
        let public = adapter([203, 0, 113, 9], true, 5);
        let left_alone = adapter([169, 254, 3, 4], true, 6);
        assert_eq!(choose(&[public.clone(), left_alone]), None);
        let both = Adapter {
            addresses: vec![[203, 0, 113, 9].into(), [10, 0, 0, 7].into()],
            ..public
        };
        assert_eq!(choose(&[both]), Some([10, 0, 0, 7].into()));
    }

    /// Looks, and opens nothing.
    #[test]
    fn this_computers_adapters_can_be_read() {
        for adapter in adapters() {
            assert!(adapter.addresses.iter().all(|a| !a.is_unspecified()));
        }
        if let Some(address) = home_address() {
            assert!(address.is_private());
        }
    }
}
