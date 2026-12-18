use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::timeout;

use super::{Interface, PollError, Reading, RouterSystem, Wan, client_entry, non_empty, sort_clients};

const SYSTEM: &[u32] = &[1, 3, 6, 1, 2, 1, 1];
const IF_TABLE: &[u32] = &[1, 3, 6, 1, 2, 1, 2, 2, 1];
const IF_X_TABLE: &[u32] = &[1, 3, 6, 1, 2, 1, 31, 1, 1, 1];
const IP_ADDRESS: &[u32] = &[1, 3, 6, 1, 2, 1, 4, 20, 1];
const ROUTE: &[u32] = &[1, 3, 6, 1, 2, 1, 4, 21, 1];
const CIDR_ROUTE: &[u32] = &[1, 3, 6, 1, 2, 1, 4, 24, 4, 1];
const ARP_MAC: &[u32] = &[1, 3, 6, 1, 2, 1, 4, 22, 1, 2];
const STORAGE: &[u32] = &[1, 3, 6, 1, 2, 1, 25, 2, 3, 1];
const STORAGE_RAM: &[u32] = &[1, 3, 6, 1, 2, 1, 25, 2, 1, 2];
const CPU_LOAD: &[u32] = &[1, 3, 6, 1, 2, 1, 25, 3, 3, 1, 2];

const LOOPBACK: i64 = 24;
const WIFI: i64 = 71;
const MAX_ROWS: usize = 4_096;
const ROWS_PER_REPLY: u8 = 20;
const ATTEMPTS: usize = 2;
const REPLY_TIMEOUT: Duration = Duration::from_millis(1_500);

/// Read a router through SNMP v2c, using only the standard MIBs.
pub async fn read(address: &str, community: &str) -> Result<Reading, PollError> {
    let agent = Agent::connect(address, community).await?;

    let system = agent.walk(SYSTEM).await?;
    if system.is_empty() {
        return Err(PollError::Other(
            "The router answered, but shares nothing with this community.".into(),
        ));
    }
    let if_table = agent.walk(IF_TABLE).await?;
    let if_x_table = agent.walk(IF_X_TABLE).await?;
    let ip_addresses = agent.walk(IP_ADDRESS).await?;
    let arp = agent.walk(ARP_MAC).await?;
    let storage = agent.walk(STORAGE).await?;
    let cpu = agent.walk(CPU_LOAD).await?;
    let routes = default_routes(&agent).await?;

    let names: HashMap<u32, String> = column(&if_table, 2)
        .into_iter()
        .chain(column(&if_x_table, 1))
        .filter_map(|(index, name)| Some((index, non_empty(&name.text())?)))
        .collect();
    let addresses = addresses(&ip_addresses);

    let wans: Vec<Wan> = routes
        .iter()
        .filter_map(|(index, gateway)| {
            let name = names.get(index)?;
            Some(Wan {
                name: name.clone(),
                device: name.clone(),
                up: true,
                addresses: addresses.get(index).cloned().unwrap_or_default(),
                gateway: (*gateway != Ipv4Addr::UNSPECIFIED).then(|| gateway.to_string()),
                ..Wan::default()
            })
        })
        .collect();

    let kinds = column(&if_table, 3);
    let macs = column(&if_table, 6);
    let status = column(&if_table, 8);
    let (rx32, tx32) = (column(&if_table, 10), column(&if_table, 16));
    let (rx64, tx64) = (column(&if_x_table, 6), column(&if_x_table, 10));
    let speeds = column(&if_x_table, 15);
    let count = |wide: &Column, narrow: &Column, index: &u32| {
        let value = wide.get(index).or_else(|| narrow.get(index));
        value.and_then(Value::number).unwrap_or_default()
    };

    let mut interfaces: Vec<Interface> = names
        .iter()
        .filter(|(index, _)| kinds.get(index).and_then(Value::integer) != Some(LOOPBACK))
        .map(|(index, name)| Interface {
            name: name.clone(),
            up: status.get(index).and_then(Value::integer) == Some(1),
            mac: macs.get(index).and_then(Value::mac),
            addresses: addresses.get(index).cloned().unwrap_or_default(),
            speed_mbps: speeds.get(index).and_then(Value::number).filter(|s| *s > 0),
            wireless: kinds.get(index).and_then(Value::integer) == Some(WIFI),
            is_wan: routes.iter().any(|(wan, _)| wan == index),
            rx_bytes: count(&rx64, &rx32, index),
            tx_bytes: count(&tx64, &tx32, index),
            ..Interface::default()
        })
        .collect();
    interfaces.sort_by(|a, b| (!a.is_wan, !a.up, &a.name).cmp(&(!b.is_wan, !b.up, &b.name)));

    let mut clients = Vec::new();
    for (oid, value) in &arp {
        let &[index, a, b, c, d] = &oid[ARP_MAC.len()..] else {
            continue;
        };
        let Some(mac) = value.mac() else { continue };
        if routes.iter().any(|(wan, _)| *wan == index) {
            continue;
        }
        let client = client_entry(&mut clients, &mac);
        client.ip = ipv4(&[a, b, c, d]).map(|ip| ip.to_string());
        client.interface = names.get(&index).cloned();
        client.online = Some(true);
    }
    sort_clients(&mut clients);

    let scalar = |id: u32| {
        system
            .iter()
            .find(|(oid, _)| oid[SYSTEM.len()..] == [id, 0])
            .map(|(_, v)| v)
    };
    let loads: Vec<f64> = cpu.iter().filter_map(|(_, v)| v.number()).map(|n| n as f64).collect();
    let memory = memory(&storage);

    Ok(Reading {
        system: RouterSystem {
            hostname: scalar(5).map(Value::text).unwrap_or_default(),
            os: scalar(1).map(Value::text).unwrap_or_default(),
            uptime_secs: scalar(3).and_then(Value::number).map(|ticks| ticks / 100),
            cpu_percent: (!loads.is_empty()).then(|| loads.iter().sum::<f64>() / loads.len() as f64),
            memory_total: memory.map(|(total, _)| total),
            memory_used: memory.map(|(_, used)| used),
            ..RouterSystem::default()
        },
        wans,
        interfaces,
        clients,
        notes: vec!["SNMP has no client names, Wi-Fi details or DHCP leases.".into()],
        ..Reading::default()
    })
}

/// "host" or "host:port", with SNMP's port 161 filled in.
pub fn target(address: &str) -> Option<String> {
    let address = address.trim();
    if let Ok(ip) = address.parse::<IpAddr>() {
        return Some(match ip {
            IpAddr::V4(ip) => format!("{ip}:161"),
            IpAddr::V6(ip) => format!("[{ip}]:161"),
        });
    }
    let (host, port) = address.rsplit_once(':').unwrap_or((address, "161"));
    let host_ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || "-._[]:".contains(c));
    (host_ok && port.parse::<u16>().is_ok_and(|p| p > 0)).then(|| format!("{host}:{port}"))
}

type Rows = Vec<(Vec<u32>, Value)>;
type Column = BTreeMap<u32, Value>;

/// One column of a table whose rows are numbered.
fn column(rows: &Rows, id: u32) -> Column {
    rows.iter()
        .filter_map(|(oid, value)| match oid[..] {
            [.., column, index] if column == id => Some((index, value.clone())),
            _ => None,
        })
        .collect()
}

fn ipv4(parts: &[u32]) -> Option<Ipv4Addr> {
    let octets: Vec<u8> = parts.iter().filter_map(|p| u8::try_from(*p).ok()).collect();
    <[u8; 4]>::try_from(octets).ok().map(Ipv4Addr::from)
}

/// Addresses by interface, as CIDR.
fn addresses(rows: &Rows) -> HashMap<u32, Vec<String>> {
    let field = |id: u32| {
        rows.iter().filter_map(move |(oid, value)| {
            let [column, ip @ ..] = &oid[IP_ADDRESS.len()..] else {
                return None;
            };
            (*column == id).then(|| Some((ipv4(ip)?, value)))?
        })
    };
    let masks: HashMap<Ipv4Addr, u32> = field(3)
        .filter_map(|(ip, v)| Some((ip, u32::from(v.address()?).count_ones())))
        .collect();

    let mut addresses: HashMap<u32, Vec<String>> = HashMap::new();
    for (ip, value) in field(2) {
        let Some(index) = value.number() else { continue };
        let prefix = masks.get(&ip).copied().unwrap_or(32);
        addresses
            .entry(index as u32)
            .or_default()
            .push(format!("{ip}/{prefix}"));
    }
    addresses
}

/// Interface and next hop of each default route, from whichever route table the router fills in.
async fn default_routes(agent: &Agent) -> Result<Vec<(u32, Ipv4Addr)>, PollError> {
    let under = |table: &[u32], column: u32| [table, &[column, 0, 0, 0, 0]].concat();

    // ipCidrRouteIfIndex, indexed by destination, mask, type of service and next hop.
    let modern = under(CIDR_ROUTE, 5);
    let mut routes: Vec<(u32, Ipv4Addr)> = agent
        .walk(&modern)
        .await?
        .iter()
        .filter_map(|(oid, value)| {
            let rest = &oid[modern.len()..];
            let is_default = rest.len() == 9 && rest[..4] == [0; 4];
            is_default.then(|| Some((value.number()? as u32, ipv4(&rest[5..])?)))?
        })
        .collect();

    if routes.is_empty() {
        let index = agent.walk(&under(ROUTE, 2)).await?;
        let hop = agent.walk(&under(ROUTE, 7)).await?;
        if let Some(index) = index.first().and_then(|(_, v)| v.number()) {
            let hop = hop
                .first()
                .and_then(|(_, v)| v.address())
                .unwrap_or(Ipv4Addr::UNSPECIFIED);
            routes.push((index as u32, hop));
        }
    }
    let mut seen = Vec::new();
    routes.retain(|(index, _)| {
        !seen.contains(index) && {
            seen.push(*index);
            true
        }
    });
    Ok(routes)
}

/// Total and used RAM. Linux agents count cache as used, and list it separately.
fn memory(storage: &Rows) -> Option<(u64, u64)> {
    let kinds = column(storage, 2);
    let names = column(storage, 3);
    let bytes = |column_id: u32, index: &u32| {
        let unit = column(storage, 4).get(index)?.number()?;
        column(storage, column_id).get(index)?.number()?.checked_mul(unit)
    };
    let ram = kinds
        .iter()
        .find(|(_, kind)| matches!(kind, Value::Oid(oid) if oid == STORAGE_RAM))
        .map(|(index, _)| *index)?;
    let cache: u64 = names
        .iter()
        .filter(|(_, name)| matches!(name.text().as_str(), "Cached memory" | "Memory buffers"))
        .filter_map(|(index, _)| bytes(6, index))
        .sum();
    let (total, used) = (bytes(5, &ram)?, bytes(6, &ram)?);
    Some((total, used.saturating_sub(cache)))
}

struct Agent {
    socket: UdpSocket,
    community: Vec<u8>,
}

impl Agent {
    async fn connect(address: &str, community: &str) -> Result<Self, PollError> {
        let target = tokio::net::lookup_host(address)
            .await
            .ok()
            .and_then(|mut found| found.next())
            .ok_or(PollError::Unreachable)?;
        let local = if target.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let socket = UdpSocket::bind(local).await.map_err(|_| PollError::Unreachable)?;
        socket.connect(target).await.map_err(|_| PollError::Unreachable)?;
        Ok(Self {
            socket,
            community: community.as_bytes().to_vec(),
        })
    }

    /// Every value under `base`, in order.
    async fn walk(&self, base: &[u32]) -> Result<Rows, PollError> {
        let mut rows: Rows = Vec::new();
        let mut from = base.to_vec();
        loop {
            let reply = self.get_bulk(&from).await?;
            if reply.is_empty() {
                return Ok(rows);
            }
            for (oid, value) in reply {
                // Leaving the table, reaching the end, or a router that repeats itself.
                let done = !oid.starts_with(base) || matches!(value, Value::End) || oid <= from;
                if done || rows.len() >= MAX_ROWS {
                    return Ok(rows);
                }
                from.clone_from(&oid);
                rows.push((oid, value));
            }
        }
    }

    async fn get_bulk(&self, oid: &[u32]) -> Result<Rows, PollError> {
        static NEXT_ID: AtomicI32 = AtomicI32::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) & 0x7fff_ffff;
        let request = encode_get_bulk(&self.community, id, oid);
        let mut buffer = vec![0; 65_535];

        for _ in 0..ATTEMPTS {
            self.socket.send(&request).await.map_err(|_| PollError::Unreachable)?;
            let answer = timeout(REPLY_TIMEOUT, async {
                loop {
                    let size = self
                        .socket
                        .recv(&mut buffer)
                        .await
                        .map_err(|_| PollError::Unreachable)?;
                    if let Some((reply_id, rows)) = decode_response(&buffer[..size])
                        && reply_id == i64::from(id)
                    {
                        return Ok(rows);
                    }
                }
            });
            if let Ok(result) = answer.await {
                return result;
            }
        }
        // SNMP routers ignore a wrong community rather than refuse it.
        Err(PollError::Other(
            "No SNMP answer. Check the address and the community, and that SNMP v2c is on for this network.".into(),
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Integer(i64),
    Unsigned(u64),
    Bytes(Vec<u8>),
    Address(Ipv4Addr),
    Oid(Vec<u32>),
    /// No such object, or the end of everything the router shares.
    End,
    Other,
}

impl Value {
    fn integer(&self) -> Option<i64> {
        match self {
            Value::Integer(n) => Some(*n),
            _ => None,
        }
    }

    fn number(&self) -> Option<u64> {
        match self {
            Value::Integer(n) => u64::try_from(*n).ok(),
            Value::Unsigned(n) => Some(*n),
            _ => None,
        }
    }

    fn text(&self) -> String {
        match self {
            Value::Bytes(bytes) => String::from_utf8_lossy(bytes).trim_end_matches('\0').to_string(),
            _ => String::new(),
        }
    }

    fn mac(&self) -> Option<String> {
        match self {
            Value::Bytes(b) if b.len() == 6 && b.iter().any(|b| *b != 0) => {
                Some(b.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":"))
            }
            _ => None,
        }
    }

    fn address(&self) -> Option<Ipv4Addr> {
        match self {
            Value::Address(ip) => Some(*ip),
            _ => None,
        }
    }
}

const INTEGER: u8 = 0x02;
const OCTETS: u8 = 0x04;
const NULL: u8 = 0x05;
const OBJECT_ID: u8 = 0x06;
const SEQUENCE: u8 = 0x30;
const IP_ADDRESS_TAG: u8 = 0x40;
const RESPONSE: u8 = 0xa2;
const GET_BULK: u8 = 0xa5;

fn encode_get_bulk(community: &[u8], id: i32, oid: &[u32]) -> Vec<u8> {
    let binding = tlv(SEQUENCE, &[tlv(OBJECT_ID, &encode_oid(oid)), tlv(NULL, &[])].concat());
    let request = [
        tlv(INTEGER, &id.to_be_bytes()),
        tlv(INTEGER, &[0]),
        tlv(INTEGER, &[ROWS_PER_REPLY]),
        tlv(SEQUENCE, &binding),
    ]
    .concat();
    let message = [tlv(INTEGER, &[1]), tlv(OCTETS, community), tlv(GET_BULK, &request)].concat();
    tlv(SEQUENCE, &message)
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match content.len() {
        n @ 0..=127 => out.push(n as u8),
        n => out.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    out.extend(content);
    out
}

fn encode_oid(oid: &[u32]) -> Vec<u8> {
    let mut out = vec![(oid[0] * 40 + oid[1]) as u8];
    for &part in &oid[2..] {
        let mut groups = vec![(part & 0x7f) as u8];
        let mut rest = part >> 7;
        while rest > 0 {
            groups.push((rest & 0x7f) as u8 | 0x80);
            rest >>= 7;
        }
        out.extend(groups.iter().rev());
    }
    out
}

/// The request id and values of a response. None for anything malformed.
fn decode_response(packet: &[u8]) -> Option<(i64, Rows)> {
    let mut message = Reader(packet).enter(SEQUENCE)?;
    message.next()?;
    message.next()?;
    let mut body = message.enter(RESPONSE)?;
    let id = signed(body.enter(INTEGER)?.0)?;
    let error = signed(body.enter(INTEGER)?.0)?;
    body.next()?;
    if error != 0 {
        return Some((id, Vec::new()));
    }

    let mut bindings = body.enter(SEQUENCE)?;
    let mut rows = Vec::new();
    while !bindings.0.is_empty() {
        let mut binding = bindings.enter(SEQUENCE)?;
        let oid = decode_oid(binding.enter(OBJECT_ID)?.0)?;
        let (tag, content) = binding.next()?;
        rows.push((oid, decode_value(tag, content)?));
    }
    Some((id, rows))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn next(&mut self) -> Option<(u8, &'a [u8])> {
        let (&tag, rest) = self.0.split_first()?;
        let (&first, mut rest) = rest.split_first()?;
        let mut length = usize::from(first);
        if first & 0x80 != 0 {
            let bytes = usize::from(first & 0x7f);
            if bytes == 0 || bytes > 3 || rest.len() < bytes {
                return None;
            }
            length = rest[..bytes].iter().fold(0, |n, b| n << 8 | usize::from(*b));
            rest = &rest[bytes..];
        }
        if rest.len() < length {
            return None;
        }
        let (content, rest) = rest.split_at(length);
        self.0 = rest;
        Some((tag, content))
    }

    fn enter(&mut self, expected: u8) -> Option<Reader<'a>> {
        let (tag, content) = self.next()?;
        (tag == expected).then_some(Reader(content))
    }
}

fn signed(bytes: &[u8]) -> Option<i64> {
    let first = *bytes.first()?;
    let start = if first & 0x80 != 0 { -1 } else { 0 };
    (bytes.len() <= 8).then(|| bytes.iter().fold(start, |n, b| n << 8 | i64::from(*b)))
}

fn unsigned(bytes: &[u8]) -> Option<u64> {
    (bytes.len() <= 9).then(|| bytes.iter().fold(0, |n, b| n << 8 | u64::from(*b)))
}

fn decode_oid(bytes: &[u8]) -> Option<Vec<u32>> {
    let (&first, rest) = bytes.split_first()?;
    let mut oid = vec![u32::from(first / 40), u32::from(first % 40)];
    let mut part: u32 = 0;
    for byte in rest {
        part = part.checked_mul(128)? | u32::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            oid.push(part);
            part = 0;
        }
    }
    Some(oid)
}

fn decode_value(tag: u8, content: &[u8]) -> Option<Value> {
    Some(match tag {
        INTEGER => Value::Integer(signed(content)?),
        OCTETS => Value::Bytes(content.to_vec()),
        OBJECT_ID => Value::Oid(decode_oid(content)?),
        IP_ADDRESS_TAG => Value::Address(Ipv4Addr::from(<[u8; 4]>::try_from(content).ok()?)),
        // Counter32, Gauge32, TimeTicks and Counter64.
        0x41..=0x43 | 0x46 => Value::Unsigned(unsigned(content)?),
        0x80..=0x82 => Value::End,
        _ => Value::Other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(id: i32, rows: &[(&[u32], Vec<u8>)]) -> Vec<u8> {
        let bindings: Vec<u8> = rows
            .iter()
            .flat_map(|(oid, value)| tlv(SEQUENCE, &[tlv(OBJECT_ID, &encode_oid(oid)), value.clone()].concat()))
            .collect();
        let body = [
            tlv(INTEGER, &id.to_be_bytes()),
            tlv(INTEGER, &[0]),
            tlv(INTEGER, &[0]),
            tlv(SEQUENCE, &bindings),
        ]
        .concat();
        tlv(
            SEQUENCE,
            &[tlv(INTEGER, &[1]), tlv(OCTETS, b"public"), tlv(RESPONSE, &body)].concat(),
        )
    }

    #[test]
    fn responses_are_decoded() {
        let oid: &[u32] = &[1, 3, 6, 1, 2, 1, 31, 1, 1, 1, 6, 4_000_000_000];
        let packet = response(
            77,
            &[
                (oid, tlv(0x46, &[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])),
                (&[1, 3, 6, 1, 2], tlv(INTEGER, &[0xff])),
                (&[1, 3, 6, 1, 3], tlv(0x82, &[])),
            ],
        );
        let (id, rows) = decode_response(&packet).unwrap();

        assert_eq!(id, 77);
        assert_eq!(rows[0], (oid.to_vec(), Value::Unsigned(u64::MAX)));
        assert_eq!(rows[1].1, Value::Integer(-1));
        assert_eq!(rows[2].1, Value::End);
    }

    #[test]
    fn damaged_packets_are_rejected_without_panicking() {
        let packet = response(1, &[(&[1, 3, 6, 1, 2, 1], tlv(OCTETS, &[7; 300]))]);
        for length in 0..packet.len() {
            assert!(decode_response(&packet[..length]).is_none());
        }
        for index in 0..packet.len() {
            let mut damaged = packet.clone();
            damaged[index] ^= 0xff;
            let _ = decode_response(&damaged);
        }
    }

    #[test]
    fn targets_get_the_snmp_port() {
        assert_eq!(target("192.168.1.1").as_deref(), Some("192.168.1.1:161"));
        assert_eq!(target("router.lan:1161").as_deref(), Some("router.lan:1161"));
        assert_eq!(target("fe80::1").as_deref(), Some("[fe80::1]:161"));
        assert_eq!(target("http://192.168.1.1"), None);
        assert_eq!(target("192.168.1.1:0"), None);
    }
}
