//! Turns the flow table and socket owners into a report for the hub.

use std::collections::{BTreeMap, HashSet};

use netstat2::TcpState;
use wirepulse_protocol::{
    AppStat, CaptureMode, Connection, ConnectionEvent, ConnectionSample, DeviceInfo, Direction,
    EventKind, Report, Traffic, Transport, PROTOCOL_VERSION,
};

use crate::flows::{FlowKey, LocalAddrs, SharedTable, Table};
use crate::names::Resolver;
use crate::netinfo;
use crate::now_ms;
use crate::owners::Owners;
use crate::vitals::Vitals;

const MAX_CONNECTIONS: usize = 400;
const MAX_EVENTS: usize = 300;
const CLOSED_SAMPLES: usize = 500;

pub struct Reporter {
    table: SharedTable,
    locals: LocalAddrs,
    owners: Owners,
    vitals: Vitals,
    resolver: Resolver,
    mode: CaptureMode,
    device: DeviceInfo,
    last_tick_ms: u64,
    total_rx: u64,
    total_tx: u64,
    ticks: u64,
    wanted: HashSet<u64>,
    /// Captures of recently closed connections, so the dashboard can still inspect them from the log.
    closed: std::collections::VecDeque<ConnectionSample>,
}

impl Reporter {
    pub fn new(
        table: SharedTable,
        locals: LocalAddrs,
        mode: CaptureMode,
        device: DeviceInfo,
    ) -> Self {
        Self {
            resolver: Resolver::start(table.clone()),
            table,
            locals,
            owners: Owners::new(),
            vitals: Vitals::new(),
            mode,
            device,
            last_tick_ms: now_ms(),
            total_rx: 0,
            total_tx: 0,
            ticks: 0,
            wanted: HashSet::new(),
            closed: std::collections::VecDeque::new(),
        }
    }

    /// Include captured payload for these connections in the next report.
    pub fn want(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.wanted.extend(ids);
    }

    pub fn tick(&mut self) -> Report {
        self.ticks += 1;
        if self.ticks.is_multiple_of(30) {
            self.refresh_addresses();
        }
        self.owners.refresh();

        let now = now_ms();
        let elapsed = now.saturating_sub(self.last_tick_ms).max(1);
        self.last_tick_ms = now;

        let mut table = self.table.lock().expect("table lock");
        if self.mode == CaptureMode::Sockets {
            self.add_socket_flows(&mut table, now);
        }

        let Table { flows, names, .. } = &mut *table;
        let mut connections = Vec::with_capacity(flows.len());
        let mut events = Vec::new();
        let mut expired = Vec::new();
        let mut totals = Traffic::default();
        let mut samples = Vec::new();

        for (key, flow) in flows.iter_mut() {
            if self.wanted.remove(&flow.id) {
                samples.push(sample_of(flow));
            }

            let rx_delta = flow.rx_bytes - flow.reported_rx;
            let tx_delta = flow.tx_bytes - flow.reported_tx;
            flow.reported_rx = flow.rx_bytes;
            flow.reported_tx = flow.tx_bytes;
            self.total_rx += rx_delta;
            self.total_tx += tx_delta;

            let traffic = Traffic {
                rx_bps: rx_delta * 1000 / elapsed,
                tx_bps: tx_delta * 1000 / elapsed,
                rx_bytes: flow.rx_bytes,
                tx_bytes: flow.tx_bytes,
            };
            totals.rx_bps += traffic.rx_bps;
            totals.tx_bps += traffic.tx_bps;

            let mut owner = self.owners.lookup(
                key.transport,
                key.local_port,
                key.remote_ip,
                key.remote_port,
            );
            match (owner.pid, &flow.owner) {
                (Some(pid), _) => flow.owner = Some((pid, owner.name.clone(), owner.exe.clone())),
                (None, Some((pid, name, exe))) => {
                    owner = crate::owners::Owner {
                        pid: Some(*pid),
                        name: name.clone(),
                        exe: exe.clone(),
                    };
                }
                (None, None) => {}
            }
            let state = match key.transport {
                Transport::Tcp => {
                    self.owners
                        .tcp_state(key.local_port, key.remote_ip, key.remote_port)
                }
                Transport::Udp => None,
            };

            let remote_host = flow
                .host
                .clone()
                .or_else(|| names.get(&key.remote_ip).cloned());
            if remote_host.is_none() {
                self.resolver.request(key.remote_ip);
            }

            let direction = flow.direction.unwrap_or_else(|| self.guess_direction(key));
            let app_protocol = flow.app_protocol.clone().or_else(|| {
                let port = if direction == Direction::Inbound {
                    key.local_port
                } else {
                    key.remote_port
                };
                netinfo::protocol_for_port(key.transport, port).map(str::to_string)
            });

            let connection = Connection {
                id: flow.id,
                transport: key.transport,
                direction,
                local_ip: key.local_ip.to_string(),
                local_port: key.local_port,
                remote_ip: key.remote_ip.to_string(),
                remote_port: key.remote_port,
                remote_host,
                remote_is_local: netinfo::is_local(&key.remote_ip),
                app_protocol,
                http_method: flow.http_request.as_ref().map(|(m, _)| m.clone()),
                http_path: flow.http_request.as_ref().map(|(_, p)| p.clone()),
                app: owner.name,
                pid: owner.pid,
                state: state.map(|s| s.to_string()),
                traffic,
                first_seen_ms: flow.first_seen_ms,
                last_seen_ms: flow.last_seen_ms,
            };

            if !flow.announced {
                flow.announced = true;
                events.push(ConnectionEvent {
                    kind: EventKind::Opened,
                    ts_ms: flow.first_seen_ms,
                    connection: connection.clone(),
                });
            }

            let idle = now.saturating_sub(flow.last_seen_ms);
            let gone = match self.mode {
                CaptureMode::Sockets => idle > 3_000,
                CaptureMode::Full => {
                    (flow.finished && idle > 3_000)
                        || state == Some(TcpState::TimeWait) && idle > 3_000
                        || (key.transport == Transport::Tcp && idle > 90_000)
                        || (key.transport == Transport::Udp && idle > 30_000)
                }
            };
            if gone {
                if !flow.outbound.is_empty() || !flow.inbound.is_empty() {
                    if self.closed.len() >= CLOSED_SAMPLES {
                        self.closed.pop_front();
                    }
                    self.closed.push_back(sample_of(flow));
                }
                expired.push(*key);
                events.push(ConnectionEvent {
                    kind: EventKind::Closed,
                    ts_ms: now,
                    connection: connection.clone(),
                });
            }

            connections.push((owner.exe, connection));
        }

        for key in expired {
            flows.remove(&key);
        }
        for id in self.wanted.drain() {
            if let Some(sample) = self.closed.iter().find(|s| s.connection_id == id) {
                samples.push(sample.clone());
            }
        }
        if names.len() > 100_000 {
            names.clear();
        }
        drop(table);

        totals.rx_bytes = self.total_rx;
        totals.tx_bytes = self.total_tx;

        let apps = summarize_apps(&connections);
        let mut connections: Vec<Connection> = connections.into_iter().map(|(_, c)| c).collect();
        connections.sort_by(|a, b| {
            let rate = |c: &Connection| c.traffic.rx_bps + c.traffic.tx_bps;
            rate(b)
                .cmp(&rate(a))
                .then(b.last_seen_ms.cmp(&a.last_seen_ms))
        });
        connections.truncate(MAX_CONNECTIONS);
        events.sort_by_key(|e| e.ts_ms);
        if events.len() > MAX_EVENTS {
            events.drain(..events.len() - MAX_EVENTS);
        }

        Report {
            protocol: PROTOCOL_VERSION,
            device: self.device.clone(),
            ts_ms: now,
            interval_ms: elapsed,
            mode: self.mode,
            totals,
            apps,
            connections,
            events,
            samples,
            system: self.vitals.read(self.owners.process_count()),
        }
    }

    fn guess_direction(&self, key: &FlowKey) -> Direction {
        let inbound = match key.transport {
            Transport::Tcp => self.owners.listening_tcp.contains(&key.local_port),
            Transport::Udp => key.local_port < 1024 && key.remote_port >= 1024,
        };
        if inbound {
            Direction::Inbound
        } else {
            Direction::Outbound
        }
    }

    fn add_socket_flows(&self, table: &mut Table, now: u64) {
        for socket in &self.owners.tcp_sockets {
            if socket.remote_ip.is_unspecified() || socket.remote_ip.is_loopback() {
                continue;
            }
            if !matches!(
                socket.state,
                TcpState::Established | TcpState::SynSent | TcpState::SynReceived
            ) {
                continue;
            }
            let key = FlowKey {
                transport: Transport::Tcp,
                local_ip: socket.local_ip,
                local_port: socket.local_port,
                remote_ip: socket.remote_ip,
                remote_port: socket.remote_port,
            };
            let direction = if self.owners.listening_tcp.contains(&socket.local_port) {
                Direction::Inbound
            } else {
                Direction::Outbound
            };
            table.ensure_socket_flow(key, direction, now);
        }
    }

    fn refresh_addresses(&mut self) {
        let addrs = netinfo::local_addresses();
        self.device.addresses = public_addresses(&addrs);
        *self.locals.write().expect("locals lock") = addrs;
    }
}

/// Interface addresses worth showing: no loopback or link-local.
pub fn public_addresses(addrs: &HashSet<std::net::IpAddr>) -> Vec<String> {
    let mut list: Vec<String> = addrs
        .iter()
        .filter(|ip| !ip.is_loopback())
        .filter(|ip| match ip {
            std::net::IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) != 0xfe80,
            _ => true,
        })
        .map(|ip| ip.to_string())
        .collect();
    list.sort();
    list
}

fn summarize_apps(connections: &[(Option<String>, Connection)]) -> Vec<AppStat> {
    let mut apps: BTreeMap<&str, AppStat> = BTreeMap::new();
    for (exe, c) in connections {
        let app = apps.entry(c.app.as_str()).or_insert_with(|| AppStat {
            name: c.app.clone(),
            pids: Vec::new(),
            exe: exe.clone(),
            traffic: Traffic::default(),
            connections: 0,
            plaintext_http: false,
        });
        if let Some(pid) = c.pid {
            if !app.pids.contains(&pid) {
                app.pids.push(pid);
            }
        }
        if app.exe.is_none() {
            app.exe = exe.clone();
        }
        app.traffic.rx_bps += c.traffic.rx_bps;
        app.traffic.tx_bps += c.traffic.tx_bps;
        app.traffic.rx_bytes += c.traffic.rx_bytes;
        app.traffic.tx_bytes += c.traffic.tx_bytes;
        app.connections += 1;
        app.plaintext_http |= c.is_exposed_http();
    }
    let mut list: Vec<AppStat> = apps.into_values().collect();
    list.sort_by(|a, b| {
        (b.traffic.rx_bps + b.traffic.tx_bps).cmp(&(a.traffic.rx_bps + a.traffic.tx_bps))
    });
    list
}

fn sample_of(flow: &crate::flows::Flow) -> ConnectionSample {
    ConnectionSample {
        connection_id: flow.id,
        tx_packets: flow.tx_packets,
        rx_packets: flow.rx_packets,
        outbound_hex: hex(&flow.outbound),
        inbound_hex: hex(&flow.inbound),
        limit: crate::flows::SAMPLE_LIMIT as u32,
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}
