//! Address checks for the egress and preview proxies (decision 0041;
//! TM-007, TM-054). Pure functions: no resolution, no I/O.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Whether `ip` is an ordinary public unicast address: not loopback,
/// private (RFC 1918), link-local or metadata (`169.254.0.0/16`), carrier-
/// grade NAT, "this network", benchmarking, documentation, multicast,
/// broadcast, reserved, IPv6 unique-local or link-local, or an IPv4 address
/// hidden in an IPv6 one that is not itself public.
#[must_use]
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0                                   // "this network"
        || a == 10                             // RFC 1918
        || a == 127                            // loopback
        || (a == 100 && (64..=127).contains(&b)) // carrier-grade NAT
        || (a == 169 && b == 254)              // link-local, metadata
        || (a == 172 && (16..=31).contains(&b)) // RFC 1918
        || (a == 192 && b == 0 && c == 0)      // IETF protocol assignments
        || (a == 192 && b == 0 && c == 2)      // documentation
        || (a == 192 && b == 88 && c == 99)    // 6to4 relay
        || (a == 192 && b == 168)              // RFC 1918
        || (a == 198 && (b == 18 || b == 19))  // benchmarking
        || (a == 198 && b == 51 && c == 100)   // documentation
        || (a == 203 && b == 0 && c == 113)    // documentation
        || a >= 224) // multicast, reserved, broadcast
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let s = ip.segments();
    // Only global unicast (2000::/3) is public, minus documentation,
    // 6to4 and Teredo, which can wrap internal IPv4 addresses.
    (s[0] & 0xe000) == 0x2000
        && !(s[0] == 0x2001 && s[1] == 0x0db8)
        && s[0] != 0x2002
        && !(s[0] == 0x2001 && s[1] == 0)
}

/// An IPv4 network, `a.b.c.d/len`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    base: u32,
    mask: u32,
}

impl Cidr {
    /// Parse `a.b.c.d/len`; the base must have no host bits set.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (addr, len) = text.trim().split_once('/')?;
        let addr: Ipv4Addr = addr.parse().ok()?;
        let len: u32 = len.parse().ok()?;
        if len > 32 {
            return None;
        }
        let mask = if len == 0 { 0 } else { u32::MAX << (32 - len) };
        let base = u32::from(addr);
        (base & !mask == 0).then_some(Self { base, mask })
    }

    /// Whether `ip` is inside this network.
    #[must_use]
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & self.mask == self.base
    }
}

/// Parse a comma-separated list of networks; `None` if any entry is bad
/// or the list is empty.
#[must_use]
pub fn parse_cidrs(list: &str) -> Option<Vec<Cidr>> {
    let cidrs: Option<Vec<Cidr>> = list.split(',').map(Cidr::parse).collect();
    cidrs.filter(|c| !c.is_empty())
}

/// A host allow-list: exact names, or `.suffix` entries that match the
/// domain itself and every subdomain. Names compare case-insensitively.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAllowList {
    entries: Vec<String>,
}

impl HostAllowList {
    /// From a comma-separated list.
    #[must_use]
    pub fn parse(list: &str) -> Self {
        Self {
            entries: list
                .split(',')
                .map(|e| e.trim().trim_end_matches('.').to_ascii_lowercase())
                .filter(|e| !e.is_empty() && e != ".")
                .collect(),
        }
    }

    /// Whether `host` (a DNS name, not an address) is allowed.
    #[must_use]
    pub fn allows(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty()
            || host.len() > 253
            || host.parse::<IpAddr>().is_ok()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        {
            return false;
        }
        self.entries.iter().any(|e| match e.strip_prefix('.') {
            Some(domain) => host == domain || host.ends_with(e.as_str()),
            None => host == *e,
        })
    }

    /// Whether the list is empty (then nothing is allowed).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().expect("ip")
    }

    #[test]
    fn internal_and_special_addresses_are_not_public() {
        for s in [
            "0.0.0.0",
            "10.1.2.3",
            "127.0.0.1",
            "100.64.0.1",
            "169.254.169.254",
            "169.254.170.2",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fc00::1",
            "fd12::1",
            "fe80::1",
            "ff02::1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "2001:db8::1",
            "2002:a00:1::",
            "2001::1",
            "fd00:ec2::254",
        ] {
            assert!(!is_public(ip(s)), "{s} should not be public");
        }
    }

    #[test]
    fn ordinary_addresses_are_public() {
        for s in [
            "1.1.1.1",
            "140.82.121.4",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public(ip(s)), "{s} should be public");
        }
    }

    #[test]
    fn networks_parse_and_match() {
        let c = Cidr::parse("10.120.16.0/20").expect("cidr");
        assert!(c.contains(Ipv4Addr::new(10, 120, 16, 1)));
        assert!(c.contains(Ipv4Addr::new(10, 120, 31, 255)));
        assert!(!c.contains(Ipv4Addr::new(10, 120, 32, 0)));
        assert!(!c.contains(Ipv4Addr::new(169, 254, 169, 254)));
        assert_eq!(Cidr::parse("10.120.16.1/20"), None);
        assert_eq!(Cidr::parse("10.0.0.0/33"), None);
        assert_eq!(Cidr::parse("nonsense"), None);
        assert!(
            Cidr::parse("0.0.0.0/0")
                .expect("all")
                .contains(Ipv4Addr::new(8, 8, 8, 8))
        );
        assert_eq!(
            parse_cidrs("10.120.16.0/20, 10.120.32.0/20").map(|v| v.len()),
            Some(2)
        );
        assert_eq!(parse_cidrs(""), None);
        assert_eq!(parse_cidrs("10.0.0.0/8,bad"), None);
    }

    #[test]
    fn the_allow_list_matches_exact_names_and_suffixes_only() {
        let list = HostAllowList::parse("github.com, .crates.io,Registry.npmjs.org.");
        assert!(list.allows("github.com"));
        assert!(list.allows("GitHub.com."));
        assert!(!list.allows("api.github.com"));
        assert!(!list.allows("evilgithub.com"));
        assert!(!list.allows("github.com.evil.test"));
        assert!(list.allows("crates.io"));
        assert!(list.allows("index.crates.io"));
        assert!(!list.allows("notcrates.io"));
        assert!(list.allows("registry.npmjs.org"));
        assert!(!list.allows("169.254.169.254"));
        assert!(!list.allows("::1"));
        assert!(!list.allows(""));
        assert!(!list.allows("github.com:443"));
        assert!(!list.allows("git hub.com"));
        assert!(HostAllowList::parse(" , ").is_empty());
    }
}
