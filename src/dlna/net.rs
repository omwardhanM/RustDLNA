use if_addrs::IfAddr;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanInterface {
    pub name: String,
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub is_virtual: bool,
}

pub fn list_lan_interfaces() -> Vec<LanInterface> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for iface in ifaces {
        if iface.is_loopback() {
            continue;
        }
        let IfAddr::V4(v4) = iface.addr else {
            continue;
        };
        let ip = v4.ip;
        if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
            continue;
        }

        let is_virtual = looks_virtual_iface(&iface.name);
        out.push(LanInterface {
            name: iface.name,
            ip,
            mask: v4.netmask,
            is_virtual,
        });
    }

    // Prefer physical LAN/Wi-Fi adapters first, then virtual/VPN ones
    out.sort_by(|a, b| {
        a.is_virtual
            .cmp(&b.is_virtual)
            .then_with(|| prefer_rfc1918_score(b.ip).cmp(&prefer_rfc1918_score(a.ip)))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

pub fn select_interfaces(preferred_name: Option<&str>) -> Vec<LanInterface> {
    let all = list_lan_interfaces();
    if let Some(pref) = preferred_name {
        let filtered: Vec<LanInterface> = all
            .iter()
            .filter(|i| i.name == pref || i.ip.to_string() == pref)
            .cloned()
            .collect();
        if !filtered.is_empty() {
            return filtered;
        }
    }

    let physical: Vec<LanInterface> = all.iter().filter(|i| !i.is_virtual).cloned().collect();
    if !physical.is_empty() { physical } else { all }
}

pub fn resolve_base_url(
    host_header: Option<&str>,
    local_socket: SocketAddr,
    fallback_ips: &[Ipv4Addr],
    port: u16,
) -> String {
    if let Some(host) = host_header {
        let trimmed = host.trim();
        if !trimmed.is_empty() && !trimmed.starts_with("127.") && !trimmed.starts_with("localhost")
        {
            if trimmed.contains(':') {
                return format!("http://{trimmed}");
            }
            return format!("http://{trimmed}:{port}");
        }
    }

    if let IpAddr::V4(v4) = local_socket.ip()
        && !v4.is_unspecified()
        && !v4.is_loopback()
    {
        return format!("http://{v4}:{port}");
    }

    if let Some(ip) = fallback_ips.first() {
        return format!("http://{ip}:{port}");
    }

    format!("http://127.0.0.1:{port}")
}

/// Chooses the local interface IP on the same subnet as `peer_ip` (netmask -> /24 -> /16 -> first).
pub fn pick_ip_for_peer(peer_ip: IpAddr, interfaces: &[LanInterface]) -> Option<Ipv4Addr> {
    if interfaces.is_empty() {
        return None;
    }
    if let IpAddr::V4(peer_v4) = peer_ip {
        let peer_bits = u32::from(peer_v4);
        if let Some(same_subnet) = interfaces.iter().find(|i| {
            let mask_bits = u32::from(i.mask);
            mask_bits != 0 && (u32::from(i.ip) & mask_bits) == (peer_bits & mask_bits)
        }) {
            return Some(same_subnet.ip);
        }

        let po = peer_v4.octets();
        if let Some(same24) = interfaces.iter().find(|i| i.ip.octets()[..3] == po[..3]) {
            return Some(same24.ip);
        }
        if let Some(same16) = interfaces.iter().find(|i| i.ip.octets()[..2] == po[..2]) {
            return Some(same16.ip);
        }
    }
    Some(interfaces[0].ip)
}

fn looks_virtual_iface(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let prefixes = [
        "docker",
        "br-",
        "veth",
        "virbr",
        "vmnet",
        "vbox",
        "tun",
        "tap",
        "wg",
        "tailscale",
        "zt",
        "podman",
        "cni",
        "flannel",
        "kube",
    ];
    prefixes.iter().any(|p| lower.starts_with(p))
}

fn prefer_rfc1918_score(ip: Ipv4Addr) -> u8 {
    let o = ip.octets();
    if o[0] == 192 && o[1] == 168 {
        3
    } else if o[0] == 10 {
        2
    } else if o[0] == 172 && (16..=31).contains(&o[1]) {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_interface_by_real_subnet_mask() {
        let ifaces = vec![
            LanInterface {
                name: "eth0".into(),
                ip: Ipv4Addr::new(192, 168, 1, 10),
                mask: Ipv4Addr::new(255, 255, 255, 0),
                is_virtual: false,
            },
            LanInterface {
                name: "wlan0".into(),
                ip: Ipv4Addr::new(10, 20, 0, 5),
                mask: Ipv4Addr::new(255, 255, 252, 0), // /22 spans 10.20.0.0 - 10.20.3.255
                is_virtual: false,
            },
        ];

        assert_eq!(
            pick_ip_for_peer(IpAddr::V4(Ipv4Addr::new(10, 20, 3, 44)), &ifaces),
            Some(Ipv4Addr::new(10, 20, 0, 5))
        );
        assert_eq!(
            pick_ip_for_peer(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99)), &ifaces),
            Some(Ipv4Addr::new(192, 168, 1, 10))
        );
        assert_eq!(
            pick_ip_for_peer(IpAddr::V4(Ipv4Addr::new(172, 16, 5, 1)), &ifaces),
            Some(Ipv4Addr::new(192, 168, 1, 10))
        );
    }
}
