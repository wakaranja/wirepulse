//! Messages an agent sends to the hub, once per report interval.
//!
//! Rates are bytes per second averaged over the last interval. Byte counters
//! are totals since the agent (or the connection) was first seen.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

/// Path on the hub that agents POST reports to.
pub const REPORT_PATH: &str = "/api/agent/report";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub protocol: u32,
    pub device: DeviceInfo,
    /// Unix time in milliseconds when the report was taken.
    pub ts_ms: u64,
    pub interval_ms: u64,
    /// "full" when packets are captured, "sockets" when only the socket table is readable.
    pub mode: CaptureMode,
    pub totals: Traffic,
    pub apps: Vec<AppStat>,
    pub connections: Vec<Connection>,
    /// Connections that opened or closed since the previous report.
    pub events: Vec<ConnectionEvent>,
    /// Captured payload for the connections the hub asked about in its last reply.
    #[serde(default)]
    pub samples: Vec<ConnectionSample>,
    /// CPU, memory, temperature, storage and battery. Older agents leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemStats>,
}

/// How the device itself is doing, taken at report time.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemStats {
    /// CPU model, e.g. "Intel(R) Core(TM) i7-1165G7 @ 2.80GHz".
    pub cpu_brand: String,
    pub cpu_physical_cores: Option<u32>,
    pub cpu_logical_cores: u32,
    /// Current frequency of the first core, in MHz (0 when unknown).
    pub cpu_frequency_mhz: u64,
    /// Whole-machine CPU use, 0–100.
    pub cpu_usage: f32,
    /// Use of each logical core, 0–100.
    pub cpu_per_core: Vec<f32>,
    /// 1, 5 and 15 minute load averages. Not available on Windows.
    pub load_average: Option<[f64; 3]>,
    pub memory_total: u64,
    pub memory_used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub uptime_secs: u64,
    pub boot_time_secs: u64,
    pub kernel_version: String,
    pub process_count: u32,
    pub disks: Vec<DiskStat>,
    /// Temperature sensors, hottest first.
    pub temperatures: Vec<TemperatureReading>,
    /// The CPU's own temperature (package or die sensor), which drives the heat level. Falls back to
    /// the hottest sensor that reports a critical point. Unnamed board sensors are not used, since
    /// some report junk such as a steady 111 °C.
    #[serde(default)]
    pub cpu_celsius: Option<f32>,
    pub battery: Option<BatteryStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskStat {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    /// "ssd", "hdd" or "unknown".
    pub kind: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemperatureReading {
    pub label: String,
    pub celsius: f32,
    /// The temperature the hardware treats as critical, when it reports one.
    pub critical_celsius: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryStat {
    /// Charge, 0–100.
    pub percent: f32,
    /// "charging", "discharging", "full" or "unknown".
    pub state: String,
}

/// The first bytes each side of a connection sent, as the agent captured them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionSample {
    pub connection_id: u64,
    /// Packets this device sent and received on the connection.
    pub tx_packets: u64,
    pub rx_packets: u64,
    /// Payload this device sent, hex encoded, up to `limit` bytes.
    pub outbound_hex: String,
    /// Payload this device received, hex encoded, up to `limit` bytes.
    pub inbound_hex: String,
    pub limit: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    Full,
    Sockets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Stable random id the agent keeps on disk.
    pub id: String,
    pub hostname: String,
    /// Friendly name set with `--name`, if any.
    pub name: Option<String>,
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub agent_version: String,
    pub addresses: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Traffic {
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStat {
    /// Process name, or "unknown" when no owner could be found.
    pub name: String,
    pub pids: Vec<u32>,
    pub exe: Option<String>,
    pub traffic: Traffic,
    pub connections: u32,
    pub plaintext_http: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// This device opened the connection.
    Outbound,
    /// A remote host connected to a listening port on this device.
    Inbound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    /// Stable id for the life of the connection on this agent.
    pub id: u64,
    pub transport: Transport,
    pub direction: Direction,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_ip: String,
    pub remote_port: u16,
    /// Best name known for the remote end: DNS answer, TLS SNI, HTTP Host or reverse lookup.
    pub remote_host: Option<String>,
    /// True when the remote address is private, loopback, link-local or CGNAT (Tailscale).
    pub remote_is_local: bool,
    /// Application protocol guessed from the payload or port: http, tls, quic, dns, ssh...
    pub app_protocol: Option<String>,
    /// Method and path of the latest HTTP request seen on a plain-HTTP connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_path: Option<String>,
    pub app: String,
    pub pid: Option<u32>,
    pub state: Option<String>,
    pub traffic: Traffic,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
}

impl Connection {
    /// Unencrypted HTTP to a host outside the local network.
    pub fn is_exposed_http(&self) -> bool {
        !self.remote_is_local && self.app_protocol.as_deref() == Some("http")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Opened,
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionEvent {
    pub kind: EventKind,
    pub ts_ms: u64,
    pub connection: Connection,
}

/// The hub's reply to a report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportAck {
    pub ok: bool,
    /// The interval the hub would like reports at, in milliseconds.
    pub interval_ms: u64,
    /// Connection ids whose captured payload the hub wants in the next report.
    #[serde(default)]
    pub samples_wanted: Vec<u64>,
}
