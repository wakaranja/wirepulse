//! Just enough packet parsing to account bytes per flow and recognise
//! DNS answers, TLS SNI and plaintext HTTP.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use wirepulse_protocol::Transport;

pub struct Parsed<'a> {
    pub transport: Transport,
    pub src: IpAddr,
    pub dst: IpAddr,
    pub src_port: u16,
    pub dst_port: u16,
    /// Set on a TCP segment with SYN and without ACK: the first packet of a new connection.
    pub syn: bool,
    pub fin_or_rst: bool,
    pub payload: &'a [u8],
}

/// Strip the link layer for the capture's datalink type and return the IP packet.
pub fn ip_payload(linktype: i32, data: &[u8]) -> Option<&[u8]> {
    match linktype {
        // Ethernet, with optional 802.1Q / QinQ tags.
        1 => {
            let mut offset = 12;
            loop {
                let ethertype = u16::from_be_bytes([*data.get(offset)?, *data.get(offset + 1)?]);
                match ethertype {
                    0x8100 | 0x88a8 => offset += 4,
                    0x0800 | 0x86dd => return data.get(offset + 2..),
                    _ => return None,
                }
            }
        }
        // BSD loopback / NULL: 4 byte address family header.
        0 | 108 => data.get(4..),
        // Raw IP.
        12 | 14 | 101 | 228 | 229 => Some(data),
        // Linux cooked capture v1 (16 bytes) and v2 (20 bytes).
        113 => {
            let proto = u16::from_be_bytes([*data.get(14)?, *data.get(15)?]);
            matches!(proto, 0x0800 | 0x86dd)
                .then(|| data.get(16..))
                .flatten()
        }
        276 => {
            let proto = u16::from_be_bytes([*data.first()?, *data.get(1)?]);
            matches!(proto, 0x0800 | 0x86dd)
                .then(|| data.get(20..))
                .flatten()
        }
        _ => None,
    }
}

pub fn parse(ip: &[u8]) -> Option<Parsed<'_>> {
    let version = ip.first()? >> 4;
    let (src, dst, next, rest) = match version {
        4 => {
            let ihl = ((ip[0] & 0x0f) as usize) * 4;
            if ip.len() < 20 || ihl < 20 {
                return None;
            }
            let fragment_offset = u16::from_be_bytes([ip[6], ip[7]]) & 0x1fff;
            if fragment_offset != 0 {
                return None;
            }
            let src = IpAddr::V4(Ipv4Addr::new(ip[12], ip[13], ip[14], ip[15]));
            let dst = IpAddr::V4(Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]));
            (src, dst, ip[9], ip.get(ihl..)?)
        }
        6 => {
            if ip.len() < 40 {
                return None;
            }
            let src = IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&ip[8..24]).ok()?));
            let dst = IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&ip[24..40]).ok()?));
            let (next, rest) = skip_ipv6_extensions(ip[6], &ip[40..])?;
            (src, dst, next, rest)
        }
        _ => return None,
    };

    match next {
        6 => {
            if rest.len() < 20 {
                return None;
            }
            let data_offset = ((rest[12] >> 4) as usize) * 4;
            let flags = rest[13];
            Some(Parsed {
                transport: Transport::Tcp,
                src,
                dst,
                src_port: u16::from_be_bytes([rest[0], rest[1]]),
                dst_port: u16::from_be_bytes([rest[2], rest[3]]),
                syn: flags & 0x02 != 0 && flags & 0x10 == 0,
                fin_or_rst: flags & 0x05 != 0,
                payload: rest.get(data_offset..).unwrap_or(&[]),
            })
        }
        17 => {
            if rest.len() < 8 {
                return None;
            }
            Some(Parsed {
                transport: Transport::Udp,
                src,
                dst,
                src_port: u16::from_be_bytes([rest[0], rest[1]]),
                dst_port: u16::from_be_bytes([rest[2], rest[3]]),
                syn: false,
                fin_or_rst: false,
                payload: &rest[8..],
            })
        }
        _ => None,
    }
}

fn skip_ipv6_extensions(mut next: u8, mut rest: &[u8]) -> Option<(u8, &[u8])> {
    for _ in 0..8 {
        match next {
            0 | 43 | 60 => {
                let len = (*rest.get(1)? as usize + 1) * 8;
                next = rest[0];
                rest = rest.get(len..)?;
            }
            44 => {
                next = *rest.first()?;
                rest = rest.get(8..)?;
            }
            _ => return Some((next, rest)),
        }
    }
    None
}

/// What the first payload bytes of a flow say about its protocol.
pub enum Sniffed {
    Http {
        host: Option<String>,
        request: Option<(String, String)>,
    },
    Tls {
        sni: Option<String>,
    },
    Ssh,
}

pub fn sniff_tcp(payload: &[u8]) -> Option<Sniffed> {
    if payload.len() < 4 {
        return None;
    }
    if payload[0] == 0x16 && payload[1] == 0x03 {
        return Some(Sniffed::Tls {
            sni: tls_sni(payload),
        });
    }
    if payload.starts_with(b"SSH-") {
        return Some(Sniffed::Ssh);
    }
    const METHODS: [&[u8]; 9] = [
        b"GET ",
        b"POST ",
        b"PUT ",
        b"HEAD ",
        b"DELETE ",
        b"PATCH ",
        b"OPTIONS ",
        b"CONNECT ",
        b"HTTP/1.",
    ];
    if METHODS.iter().any(|m| payload.starts_with(m)) {
        return Some(Sniffed::Http {
            host: http_host(payload),
            request: http_request(payload),
        });
    }
    None
}

/// Method and path from an HTTP request line ("POST /login?next=/ HTTP/1.1").
pub fn http_request(payload: &[u8]) -> Option<(String, String)> {
    let line_end = payload
        .iter()
        .take(4096)
        .position(|&b| b == b'\r' || b == b'\n')?;
    let line = std::str::from_utf8(&payload[..line_end]).ok()?;
    let mut parts = line.split(' ');
    let method = parts.next()?;
    let path = parts.next()?;
    let version = parts.next()?;
    if !version.starts_with("HTTP/")
        || method.is_empty()
        || !method.bytes().all(|b| b.is_ascii_uppercase())
    {
        return None;
    }
    let path: String = path.chars().take(1024).collect();
    Some((method.to_string(), path))
}

fn http_host(payload: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(&payload[..payload.len().min(2048)]).ok()?;
    text.lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("host")
                .then(|| value.trim().to_string())
        })
        .map(|host| {
            host.rsplit_once(':')
                .map(|(h, _)| h.to_string())
                .unwrap_or(host)
        })
}

/// Server name from a TLS ClientHello, if the record holds one.
pub fn tls_sni(record: &[u8]) -> Option<String> {
    // Record header (5) + handshake header (4) + version (2) + random (32).
    if *record.get(5)? != 0x01 {
        return None;
    }
    let mut p = 5 + 4 + 2 + 32;
    let session_len = *record.get(p)? as usize;
    p += 1 + session_len;
    let cipher_len = u16::from_be_bytes([*record.get(p)?, *record.get(p + 1)?]) as usize;
    p += 2 + cipher_len;
    let compression_len = *record.get(p)? as usize;
    p += 1 + compression_len;
    let extensions_len = u16::from_be_bytes([*record.get(p)?, *record.get(p + 1)?]) as usize;
    p += 2;
    let end = (p + extensions_len).min(record.len());

    while p + 4 <= end {
        let kind = u16::from_be_bytes([record[p], record[p + 1]]);
        let len = u16::from_be_bytes([record[p + 2], record[p + 3]]) as usize;
        p += 4;
        if kind == 0 {
            // server_name list: list length (2), type (1), name length (2), name.
            let name_len = u16::from_be_bytes([*record.get(p + 3)?, *record.get(p + 4)?]) as usize;
            let name = record.get(p + 5..p + 5 + name_len)?;
            return std::str::from_utf8(name).ok().map(str::to_string);
        }
        p += len;
    }
    None
}

/// Address-to-name pairs from the answer section of a DNS response.
pub fn dns_answers(msg: &[u8]) -> Vec<(IpAddr, String)> {
    let mut found = Vec::new();
    let Some(header) = msg.get(..12) else {
        return found;
    };
    if header[2] & 0x80 == 0 {
        return found;
    }
    let questions = u16::from_be_bytes([header[4], header[5]]);
    let answers = u16::from_be_bytes([header[6], header[7]]);

    let mut p = 12;
    let mut asked = None;
    for _ in 0..questions {
        let Some((name, next)) = read_name(msg, p) else {
            return found;
        };
        asked.get_or_insert(name);
        p = next + 4;
    }

    for _ in 0..answers {
        let Some((owner, next)) = read_name(msg, p) else {
            break;
        };
        let Some(fixed) = msg.get(next..next + 10) else {
            break;
        };
        let kind = u16::from_be_bytes([fixed[0], fixed[1]]);
        let len = u16::from_be_bytes([fixed[8], fixed[9]]) as usize;
        let data_start = next + 10;
        let Some(data) = msg.get(data_start..data_start + len) else {
            break;
        };
        let name = asked.clone().unwrap_or(owner);
        match (kind, len) {
            (1, 4) => found.push((
                IpAddr::V4(Ipv4Addr::new(data[0], data[1], data[2], data[3])),
                name,
            )),
            (28, 16) => {
                if let Ok(bytes) = <[u8; 16]>::try_from(data) {
                    found.push((IpAddr::V6(Ipv6Addr::from(bytes)), name));
                }
            }
            _ => {}
        }
        p = data_start + len;
    }
    found
}

fn read_name(msg: &[u8], mut p: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut end = None;
    for _ in 0..64 {
        let len = *msg.get(p)? as usize;
        if len == 0 {
            return Some((labels.join("."), end.unwrap_or(p + 1)));
        }
        if len & 0xc0 == 0xc0 {
            let pointer = ((len & 0x3f) << 8) | *msg.get(p + 1)? as usize;
            end.get_or_insert(p + 2);
            p = pointer;
            continue;
        }
        let label = msg.get(p + 1..p + 1 + len)?;
        labels.push(String::from_utf8_lossy(label).into_owned());
        p += 1 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_http_host() {
        let req = b"GET /x HTTP/1.1\r\nHost: example.com:8080\r\nAccept: */*\r\n\r\n";
        match sniff_tcp(req) {
            Some(Sniffed::Http { host, request }) => {
                assert_eq!(host.as_deref(), Some("example.com"));
                assert_eq!(request, Some(("GET".to_string(), "/x".to_string())));
            }
            _ => panic!("not http"),
        }
    }

    #[test]
    fn reads_dns_answer() {
        // Response for example.com A 93.184.216.34 with a compressed owner name.
        let mut msg = vec![0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0];
        msg.extend_from_slice(b"\x07example\x03com\x00\x00\x01\x00\x01");
        msg.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 93, 184, 216, 34]);
        let answers = dns_answers(&msg);
        assert_eq!(
            answers,
            vec![("93.184.216.34".parse().unwrap(), "example.com".to_string())]
        );
    }
}
