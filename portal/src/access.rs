//! Which client addresses may use the portal (loopback is always allowed), and which
//! names it answers to.
//!
//! Without `--allow` every private network is let in: the home network and whatever VPN
//! leads into it. `--allow` replaces that with the networks it names.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr};

/// IPv4 networks in CIDR form, e.g. `192.168.1.0/24`.
#[derive(Clone, Debug, Default)]
pub struct Allow {
    nets: Vec<(Ipv4Addr, u8)>,
}

/// The address ranges that are never routed on the internet: home and office networks
/// (RFC 1918) and the shared range (RFC 6598) that VPNs such as Tailscale hand out. A client
/// with one of these addresses is in the house or came in through a VPN.
const PRIVATE_NETWORKS: [(Ipv4Addr, u8); 4] = [
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
];

impl Allow {
    /// What is allowed when no network was named: every private one.
    pub fn private_networks() -> Self {
        Self {
            nets: PRIVATE_NETWORKS.to_vec(),
        }
    }

    /// No network was named with [`Allow::add`].
    pub fn is_empty(&self) -> bool {
        self.nets.is_empty()
    }

    pub fn add(&mut self, cidr: &str) -> Result<(), String> {
        let bad = || format!("--allow {cidr:?}: expected an IPv4 network like 192.168.1.0/24");
        let (addr, len) = cidr.split_once('/').ok_or_else(bad)?;
        let addr: Ipv4Addr = addr.parse().map_err(|_| bad())?;
        let len: u8 = len.parse().map_err(|_| bad())?;
        if len > 32 {
            return Err(bad());
        }
        self.nets.push((addr, len));
        Ok(())
    }

    pub fn permits(&self, ip: IpAddr) -> bool {
        let ip = match ip {
            IpAddr::V4(v4) => v4,
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => v4,
                None => return v6.is_loopback(),
            },
        };
        ip.is_loopback()
            || self.nets.iter().any(|&(net, len)| {
                let mask = u32::MAX.checked_shl(32 - u32::from(len)).unwrap_or(0);
                u32::from(ip) & mask == u32::from(net) & mask
            })
    }
}

impl fmt::Display for Allow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("loopback")?;
        for (net, len) in &self.nets {
            write!(f, ", {net}/{len}")?;
        }
        Ok(())
    }
}

/// Suffixes of names that exist only on a local network: nobody outside can make one
/// point at an address of ours.
const LOCAL_SUFFIXES: [&str; 5] = [".lan", ".local", ".localhost", ".internal", ".home.arpa"];

/// Whether `host` (a `Host` header: name or address, optional port) is a way to reach
/// this portal: an IP address, a name without dots, or one with a local suffix.
///
/// A page from the internet whose own name is made to resolve to the portal's address
/// (DNS rebinding) is the same site to the browser, so it could read the plan and send
/// changes from inside the home network. Its requests carry that public name here.
pub fn is_local_host(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        // "[::1]:8080"
        Some(rest) => rest.split_once(']').map_or(rest, |(address, _)| address),
        None => match host.rsplit_once(':') {
            Some((name, port)) if port.parse::<u16>().is_ok() => name,
            _ => host,
        },
    };
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    !name.is_empty()
        && (name.parse::<IpAddr>().is_ok()
            || !name.contains('.')
            || LOCAL_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_network_only() {
        let mut allow = Allow::default();
        allow.add("192.168.1.0/24").unwrap();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(allow.permits(ip("192.168.1.146")));
        assert!(allow.permits(ip("127.0.0.1")));
        assert!(allow.permits(ip("::ffff:192.168.1.20")));
        assert!(
            !allow.permits(ip("192.168.2.165")),
            "IoT network is refused"
        );
        assert!(!allow.permits(ip("8.8.8.8")));
        assert!(allow.add("192.168.1.0/33").is_err());
        assert!(allow.add("192.168.1.0").is_err());
    }

    #[test]
    fn private_networks_let_the_home_and_a_vpn_in() {
        let allow = Allow::private_networks();
        for inside in [
            "192.168.1.20",
            "10.1.0.2",
            "172.31.255.254",
            "100.100.1.1",
            "127.0.0.1",
        ] {
            assert!(allow.permits(inside.parse().unwrap()), "{inside}");
        }
        for outside in ["8.8.8.8", "172.32.0.1", "100.128.0.1", "192.169.0.1"] {
            assert!(!allow.permits(outside.parse().unwrap()), "{outside}");
        }
    }

    #[test]
    fn zero_length_allows_all() {
        let mut allow = Allow::default();
        allow.add("0.0.0.0/0").unwrap();
        assert!(allow.permits("10.1.2.3".parse().unwrap()));
    }

    #[test]
    fn only_addresses_and_local_names_are_this_portal() {
        for own in [
            "radar-portal.lan:8080",
            "radar-portal.lan",
            "192.168.1.171:8080",
            "radar-portal:8080",
            "localhost:8090",
            "[::1]:8080",
            "Portal.LAN.",
        ] {
            assert!(is_local_host(own), "{own}");
        }
        for foreign in [
            "evil.example.com",
            "evil.example.com:8080",
            "lan.example.org",
            "",
        ] {
            assert!(!is_local_host(foreign), "{foreign}");
        }
    }
}
