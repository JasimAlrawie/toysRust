//! The network adapters, as Windows lists them.
use super::network::Adapter;
use windows::Win32::{NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp}, Networking::WinSock::*};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

fn address(a: &SOCKET_ADDRESS) -> Option<IpAddr> {
    if a.lpSockaddr.is_null() {
        return None;
    }
    unsafe {
        match (*a.lpSockaddr).sa_family {
            AF_INET => Some(Ipv4Addr::from((*(a.lpSockaddr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr.to_ne_bytes()).into()),
            AF_INET6 => Some(Ipv6Addr::from((*(a.lpSockaddr as *const SOCKADDR_IN6)).sin6_addr.u.Byte).into()),
            _ => None,
        }
    }
}

/// Every adapter but the loopback.
pub fn list() -> Vec<Adapter> {
    const LOOPBACK: u32 = 24;
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_INCLUDE_WINS_INFO;
    // u64 so that the entries are aligned.
    let mut buf = vec![0u64; 4096];
    let mut size = (buf.len() * 8) as u32;
    let mut result = unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(buf.as_mut_ptr() as *mut _), &mut size) };
    if result != 0 && size as usize > buf.len() * 8 {
        buf.resize(size as usize / 8 + 1, 0);
        result = unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(buf.as_mut_ptr() as *mut _), &mut size) };
    }
    let mut out = vec![];
    if result != 0 {
        return out;
    }
    macro_rules! each {
        ($first:expr) => {
            std::iter::successors(unsafe { $first.as_ref() }, |a| unsafe { a.Next.as_ref() })
        };
    }
    for a in each!(buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH) {
        if a.IfType == LOOPBACK {
            continue;
        }
        let mut new = Adapter {
            connection: unsafe { a.FriendlyName.to_string() }.unwrap_or_default(),
            description: unsafe { a.Description.to_string() }.unwrap_or_default(),
            mac: a.PhysicalAddress.iter().take(a.PhysicalAddressLength as usize).map(|b| format!("{b:02X}")).collect(),
            kind: a.IfType,
            bits_per_second: a.ReceiveLinkSpeed,
            up: a.OperStatus == IfOperStatusUp,
            ..Default::default()
        };
        if new.up {
            new.suffix = unsafe { a.DnsSuffix.to_string() }.unwrap_or_default();
            for u in each!(a.FirstUnicastAddress) {
                match address(&u.Address) {
                    Some(IpAddr::V4(ip)) => {
                        new.ipv4 = ip.to_string();
                        new.mask = Ipv4Addr::from(u32::MAX.checked_shl(32 - u.OnLinkPrefixLength.min(32) as u32).unwrap_or(0)).to_string();
                    }
                    Some(ip) => new.ipv6.push(ip.to_string()),
                    None => {}
                }
            }
            let text = |a: &SOCKET_ADDRESS| address(a).map(|ip| ip.to_string());
            new.gateways = each!(a.FirstGatewayAddress).filter_map(|g| text(&g.Address)).collect();
            new.dns = each!(a.FirstDnsServerAddress).filter_map(|g| text(&g.Address)).collect();
            new.wins = each!(a.FirstWinsServerAddress).filter_map(|g| text(&g.Address)).collect();
            new.dhcp = text(&a.Dhcpv4Server).into_iter().collect();
        }
        out.push(new);
    }
    out
}
