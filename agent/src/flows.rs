//! The flow table that capture threads write to and the reporter reads from.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, RwLock};

use wirepulse_protocol::{Direction, Transport};

use crate::netinfo;
use crate::packet::{self, Parsed, Sniffed};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FlowKey {
    pub transport: Transport,
    pub local_ip: IpAddr,
    pub local_port: u16,
    pub remote_ip: IpAddr,
    pub remote_port: u16,
}

#[derive(Debug)]
pub struct Flow {
    pub id: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub reported_rx: u64,
    pub reported_tx: u64,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub direction: Option<Direction>,
    pub app_protocol: Option<String>,
    pub host: Option<String>,
    /// Latest HTTP request line seen on this connection: (method, path).
    pub http_request: Option<(String, String)>,
    pub payload_checked: bool,
    pub finished: bool,
    pub announced: bool,
    pub tx_packets: u64,
    pub rx_packets: u64,
    /// The first payload bytes in each direction, for the dashboard's connection inspector.
    pub outbound: Vec<u8>,
    pub inbound: Vec<u8>,
    /// Last known owner (pid, name, exe), kept so a closing socket doesn't turn "unknown"...
    pub owner: Option<(u32, String, Option<String>)>,
}

/// Bytes of payload kept per direction of each connection.
pub const SAMPLE_LIMIT: usize = 4096;

fn keep_payload(buffer: &mut Vec<u8>, payload: &[u8]) {
    let room = SAMPLE_LIMIT.saturating_sub(buffer.len());
    if room > 0 && !payload.is_empty() {
        buffer.extend_from_slice(&payload[..payload.len().min(room)]);
    }
}

#[derive(Default)]
pub struct Table {
    pub flows: HashMap<FlowKey, Flow>,
    /// Names learned from DNS answers, TLS SNI, HTTP Host headers and reverse lookups.
    pub names: HashMap<IpAddr, String>,
    next_id: u64,
}

pub type SharedTable = Arc<Mutex<Table>>;
pub type LocalAddrs = Arc<RwLock<HashSet<IpAddr>>>;

impl Table {
    pub fn record(
        &mut self,
        packet: &Parsed<'_>,
        wire_len: u64,
        locals: &HashSet<IpAddr>,
        now_ms: u64,
    ) {
        if packet.transport == Transport::Udp && matches!(packet.src_port, 53 | 5353) {
            for (ip, name) in packet::dns_answers(packet.payload) {
                self.names.insert(ip, name);
            }
        }

        let outgoing = locals.contains(&packet.src) || !locals.contains(&packet.dst);
        let key = if outgoing {
            FlowKey {
                transport: packet.transport,
                local_ip: packet.src,
                local_port: packet.src_port,
                remote_ip: packet.dst,
                remote_port: packet.dst_port,
            }
        } else {
            FlowKey {
                transport: packet.transport,
                local_ip: packet.dst,
                local_port: packet.dst_port,
                remote_ip: packet.src,
                remote_port: packet.src_port,
            }
        };

        let next_id = &mut self.next_id;
        let flow = self.flows.entry(key).or_insert_with(|| {
            *next_id += 1;
            Flow {
                id: *next_id,
                rx_bytes: 0,
                tx_bytes: 0,
                reported_rx: 0,
                reported_tx: 0,
                first_seen_ms: now_ms,
                last_seen_ms: now_ms,
                direction: None,
                app_protocol: None,
                host: None,
                http_request: None,
                payload_checked: false,
                finished: false,
                announced: false,
                owner: None,
                tx_packets: 0,
                rx_packets: 0,
                outbound: Vec::new(),
                inbound: Vec::new(),
            }
        });

        if outgoing {
            flow.tx_bytes += wire_len;
            flow.tx_packets += 1;
            keep_payload(&mut flow.outbound, packet.payload);
        } else {
            flow.rx_bytes += wire_len;
            flow.rx_packets += 1;
            keep_payload(&mut flow.inbound, packet.payload);
        }
        flow.last_seen_ms = now_ms;

        if packet.syn {
            flow.direction = Some(if outgoing {
                Direction::Outbound
            } else {
                Direction::Inbound
            });
            flow.finished = false;
        }
        if packet.fin_or_rst {
            flow.finished = true;
        }

        if !flow.payload_checked && !packet.payload.is_empty() {
            flow.payload_checked = true;
            if packet.transport == Transport::Tcp {
                match packet::sniff_tcp(packet.payload) {
                    Some(Sniffed::Http { host, request }) => {
                        flow.app_protocol = Some("http".into());
                        flow.host = host;
                        if request.is_some() {
                            flow.http_request = request;
                        }
                    }
                    Some(Sniffed::Tls { sni }) => {
                        flow.app_protocol = Some("tls".into());
                        flow.host = sni;
                    }
                    Some(Sniffed::Ssh) => flow.app_protocol = Some("ssh".into()),
                    None => flow.payload_checked = false,
                }
            }
        }

        // Keep-alive connections carry many requests: follow the latest one...
        if flow.payload_checked
            && flow.app_protocol.as_deref() == Some("http")
            && !packet.payload.is_empty()
        {
            if let Some(request) = packet::http_request(packet.payload) {
                flow.http_request = Some(request);
            }
        }

        if let Some(host) = flow.host.clone() {
            self.names.entry(key.remote_ip).or_insert(host);
        }
    }

    /// Flows seen only in the socket table (no packet capture), so they show up with zero traffic.
    pub fn ensure_socket_flow(&mut self, key: FlowKey, direction: Direction, now_ms: u64) {
        let next_id = &mut self.next_id;
        let flow = self.flows.entry(key).or_insert_with(|| {
            *next_id += 1;
            Flow {
                id: *next_id,
                rx_bytes: 0,
                tx_bytes: 0,
                reported_rx: 0,
                reported_tx: 0,
                first_seen_ms: now_ms,
                last_seen_ms: now_ms,
                direction: Some(direction),
                app_protocol: netinfo::protocol_for_port(key.transport, key.remote_port)
                    .map(str::to_string),
                host: None,
                http_request: None,
                payload_checked: true,
                finished: false,
                announced: false,
                owner: None,
                tx_packets: 0,
                rx_packets: 0,
                outbound: Vec::new(),
                inbound: Vec::new(),
            }
        });
        flow.last_seen_ms = now_ms;
    }
}
