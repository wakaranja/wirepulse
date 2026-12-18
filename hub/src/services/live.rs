use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, RwLock};

use laravel::container::singleton;
use serde::Serialize;
use wirepulse_protocol::{
    AppStat, CaptureMode, Connection, ConnectionEvent, ConnectionSample, EventKind, Report, SystemStats, Traffic,
};

use crate::models::Device;

const LOG_CAPACITY: usize = 3_000;
const LOG_SENT: usize = 150;
const TOP_APPS: usize = 6;
const PERSIST_EVERY_MS: u64 = 30_000;

/// The latest report from every agent, plus a rolling log of opened and closed connections.
/// Everything here lives in memory: it is the live view, not history...
pub struct LiveNetwork {
    devices: RwLock<HashMap<String, LiveDevice>>,
    log: RwLock<VecDeque<LogEntry>>,
    /// Device id of the agent the hub runs on its own machine.
    hub_device: RwLock<Option<String>>,
    /// Connections the dashboard wants captured payload for, per device, sent in the next reply.
    sample_requests: Mutex<HashMap<String, HashSet<u64>>>,
    samples: Mutex<HashMap<(String, u64), ConnectionSample>>,
}

struct LiveDevice {
    report: Report,
    received_ms: u64,
    persisted_ms: u64,
}

#[derive(Clone, Serialize)]
pub struct LogEntry {
    pub device_id: String,
    pub device_name: String,
    pub kind: EventKind,
    pub ts_ms: u64,
    pub connection: Connection,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub ts_ms: u64,
    pub totals: Traffic,
    pub exposed_http: usize,
    pub devices: Vec<DeviceSummary>,
    pub device: Option<DeviceDetail>,
    pub log: Vec<LogEntry>,
}

#[derive(Serialize)]
pub struct DeviceSummary {
    pub id: String,
    pub name: String,
    pub hostname: String,
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub agent_version: String,
    pub addresses: Vec<String>,
    pub online: bool,
    /// This device runs the hub.
    pub is_hub: bool,
    pub last_seen_ms: u64,
    pub mode: Option<CaptureMode>,
    pub totals: Traffic,
    pub app_count: usize,
    pub connection_count: usize,
    pub exposed_http: usize,
    /// Rates on unencrypted HTTP connections to the internet.
    pub exposed_rx_bps: u64,
    pub exposed_tx_bps: u64,
    pub top_apps: Vec<AppRate>,
    /// CPU, memory, heat, storage and battery from the latest report. Kept while a device is
    /// offline, so the dashboard can show its last known state.
    pub system: Option<SystemStats>,
}

#[derive(Serialize)]
pub struct AppRate {
    pub name: String,
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub plaintext_http: bool,
}

#[derive(Serialize)]
pub struct DeviceDetail {
    pub id: String,
    pub apps: Vec<AppStat>,
    pub connections: Vec<Connection>,
}

#[singleton]
async fn live_network() -> laravel::Result<LiveNetwork> {
    Ok(LiveNetwork {
        devices: RwLock::default(),
        log: RwLock::default(),
        hub_device: RwLock::default(),
        sample_requests: Mutex::default(),
        samples: Mutex::default(),
    })
}

impl LiveNetwork {
    /// Store a report and append its events to the log. Returns true when the device's
    /// database row is due for a refresh.
    pub fn record(&self, report: Report, now_ms: u64) -> bool {
        let name = report
            .device
            .name
            .clone()
            .unwrap_or_else(|| report.device.hostname.clone());
        let device_id = report.device.id.clone();

        {
            let mut log = self.log.write().expect("log lock");
            for ConnectionEvent {
                kind,
                ts_ms,
                connection,
            } in &report.events
            {
                log.push_back(LogEntry {
                    device_id: device_id.clone(),
                    device_name: name.clone(),
                    kind: *kind,
                    ts_ms: *ts_ms,
                    connection: connection.clone(),
                });
            }
            while log.len() > LOG_CAPACITY {
                log.pop_front();
            }
        }

        if !report.samples.is_empty() {
            let mut samples = self.samples.lock().expect("samples lock");
            if samples.len() > 200 {
                samples.clear();
            }
            for sample in &report.samples {
                samples.insert((device_id.clone(), sample.connection_id), sample.clone());
            }
        }

        let mut devices = self.devices.write().expect("devices lock");
        let entry = devices.entry(device_id).or_insert(LiveDevice {
            report: report.clone(),
            received_ms: now_ms,
            persisted_ms: 0,
        });
        entry.report = report;
        entry.received_ms = now_ms;
        let due = now_ms.saturating_sub(entry.persisted_ms) >= PERSIST_EVERY_MS;
        if due {
            entry.persisted_ms = now_ms;
        }
        due
    }

    /// Ask the device's agent for a connection's captured payload in its next report.
    pub fn request_sample(&self, agent_id: &str, connection_id: u64) {
        self.samples
            .lock()
            .expect("samples lock")
            .remove(&(agent_id.to_string(), connection_id));
        self.sample_requests
            .lock()
            .expect("requests lock")
            .entry(agent_id.to_string())
            .or_default()
            .insert(connection_id);
    }

    /// The requests waiting for this agent, cleared as they are handed over.
    pub fn take_sample_requests(&self, agent_id: &str) -> Vec<u64> {
        self.sample_requests
            .lock()
            .expect("requests lock")
            .remove(agent_id)
            .map(|ids| ids.into_iter().collect())
            .unwrap_or_default()
    }

    pub fn sample(&self, agent_id: &str, connection_id: u64) -> Option<ConnectionSample> {
        self.samples
            .lock()
            .expect("samples lock")
            .get(&(agent_id.to_string(), connection_id))
            .cloned()
    }

    /// The connection as last reported, if it is still open.
    pub fn connection(&self, agent_id: &str, connection_id: u64) -> Option<Connection> {
        let devices = self.devices.read().expect("devices lock");
        devices
            .get(agent_id)?
            .report
            .connections
            .iter()
            .find(|c| c.id == connection_id)
            .cloned()
    }

    pub fn set_hub_device(&self, agent_id: &str) {
        let mut hub = self.hub_device.write().expect("hub lock");
        if hub.as_deref() != Some(agent_id) {
            *hub = Some(agent_id.to_string());
        }
    }

    pub fn forget(&self, agent_id: &str) {
        self.devices.write().expect("devices lock").remove(agent_id);
        self.log
            .write()
            .expect("log lock")
            .retain(|entry| entry.device_id != agent_id);
    }

    /// Everything the dashboard draws, optionally with full detail for one device and a log
    /// narrowed to that device (and app).
    pub fn snapshot(
        &self,
        known: &[Device],
        focus: Option<&str>,
        app: Option<&str>,
        now_ms: u64,
        offline_after_ms: u64,
    ) -> Snapshot {
        let devices = self.devices.read().expect("devices lock");
        let mut summaries = Vec::new();
        let mut totals = Traffic::default();
        let mut exposed_http = 0;

        for (id, live) in devices.iter() {
            let online = now_ms.saturating_sub(live.received_ms) <= offline_after_ms;
            let summary = summarize(id, live, online, known);
            if online {
                totals.rx_bps += summary.totals.rx_bps;
                totals.tx_bps += summary.totals.tx_bps;
                exposed_http += summary.exposed_http;
            }
            totals.rx_bytes += summary.totals.rx_bytes;
            totals.tx_bytes += summary.totals.tx_bytes;
            summaries.push(summary);
        }

        for device in known.iter().filter(|d| !devices.contains_key(&d.agent_id)) {
            summaries.push(offline_summary(device));
        }

        let hub = self.hub_device.read().expect("hub lock");
        for summary in &mut summaries {
            summary.is_hub = hub.as_deref() == Some(summary.id.as_str());
        }

        summaries.sort_by(|a, b| {
            b.is_hub
                .cmp(&a.is_hub)
                .then(b.online.cmp(&a.online))
                .then((b.totals.rx_bps + b.totals.tx_bps).cmp(&(a.totals.rx_bps + a.totals.tx_bps)))
                .then(a.name.cmp(&b.name))
        });

        let device = focus.and_then(|id| devices.get(id)).map(|live| DeviceDetail {
            id: live.report.device.id.clone(),
            apps: live.report.apps.clone(),
            connections: live.report.connections.clone(),
        });

        let log = self.log.read().expect("log lock");
        let log = log
            .iter()
            .rev()
            .filter(|entry| focus.is_none_or(|id| entry.device_id == id))
            .filter(|entry| app.is_none_or(|name| entry.connection.app == name))
            .take(LOG_SENT)
            .cloned()
            .collect();

        Snapshot {
            ts_ms: now_ms,
            totals,
            exposed_http,
            devices: summaries,
            device,
            log,
        }
    }
}

fn summarize(id: &str, live: &LiveDevice, online: bool, known: &[Device]) -> DeviceSummary {
    let report = &live.report;
    let stored_name = known.iter().find(|d| d.agent_id == id).and_then(|d| d.name.clone());
    let name = stored_name
        .or_else(|| report.device.name.clone())
        .unwrap_or_else(|| report.device.hostname.clone());

    let exposed: Vec<&Connection> = report.connections.iter().filter(|c| c.is_exposed_http()).collect();
    let mut totals = report.totals;
    if !online {
        totals.rx_bps = 0;
        totals.tx_bps = 0;
    }

    DeviceSummary {
        id: id.to_string(),
        name,
        hostname: report.device.hostname.clone(),
        os: report.device.os.clone(),
        os_version: report.device.os_version.clone(),
        arch: report.device.arch.clone(),
        agent_version: report.device.agent_version.clone(),
        addresses: report.device.addresses.clone(),
        online,
        is_hub: false,
        last_seen_ms: live.received_ms,
        mode: Some(report.mode),
        totals,
        app_count: report.apps.len(),
        connection_count: report.connections.len(),
        exposed_http: exposed.len(),
        exposed_rx_bps: if online {
            exposed.iter().map(|c| c.traffic.rx_bps).sum()
        } else {
            0
        },
        exposed_tx_bps: if online {
            exposed.iter().map(|c| c.traffic.tx_bps).sum()
        } else {
            0
        },
        top_apps: report
            .apps
            .iter()
            .take(TOP_APPS)
            .map(|a| AppRate {
                name: a.name.clone(),
                rx_bps: if online { a.traffic.rx_bps } else { 0 },
                tx_bps: if online { a.traffic.tx_bps } else { 0 },
                plaintext_http: a.plaintext_http,
            })
            .collect(),
        system: report.system.clone(),
    }
}

fn offline_summary(device: &Device) -> DeviceSummary {
    DeviceSummary {
        id: device.agent_id.clone(),
        name: device.label().to_string(),
        hostname: device.hostname.clone(),
        os: device.os.clone(),
        os_version: device.os_version.clone(),
        arch: device.arch.clone(),
        agent_version: device.agent_version.clone(),
        addresses: device
            .addresses
            .split(',')
            .filter(|a| !a.is_empty())
            .map(str::to_string)
            .collect(),
        online: false,
        is_hub: false,
        last_seen_ms: device.last_seen_at.as_millisecond().max(0) as u64,
        mode: None,
        totals: Traffic::default(),
        app_count: 0,
        connection_count: 0,
        exposed_http: 0,
        exposed_rx_bps: 0,
        exposed_tx_bps: 0,
        top_apps: Vec::new(),
        system: None,
    }
}
