use std::collections::HashSet;
use std::net::IpAddr;

/// Addresses assigned to this machine's interfaces.
pub fn local_addresses() -> HashSet<IpAddr> {
    if_addrs::get_if_addrs()
        .map(|ifaces| ifaces.into_iter().map(|i| i.ip()).collect())
        .unwrap_or_default()
}

/// True for addresses that never leave the local network or the tailnet:
/// private ranges, loopback, link-local, CGNAT (Tailscale) and multicast.
pub fn is_local(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local(&IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Protocol name for a well-known port, used when the payload gave no clue.
pub fn protocol_for_port(
    transport: wirepulse_protocol::Transport,
    port: u16,
) -> Option<&'static str> {
    use wirepulse_protocol::Transport::*;
    Some(match (transport, port) {
        (Tcp, 80 | 8080) => "http",
        (Tcp, 443 | 8443) => "tls",
        (Udp, 443) => "quic",
        (_, 53) => "dns",
        (Tcp, 853) => "dot",
        (Tcp, 22) => "ssh",
        (Tcp, 25 | 465 | 587) => "smtp",
        (Tcp, 993) => "imaps",
        (Udp, 123) => "ntp",
        (Udp, 67 | 68) => "dhcp",
        (Udp, 5353) => "mdns",
        (Udp, 1900) => "ssdp",
        (Udp, 41641) => "tailscale",
        (Tcp, 3389) => "rdp",
        (Tcp, 445) => "smb",
        (Tcp, 3306) => "mysql",
        (Tcp, 5432) => "postgres",
        (Tcp, 6379) => "redis",
        _ => return None,
    })
}
