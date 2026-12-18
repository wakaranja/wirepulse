use std::collections::HashMap;
use std::sync::Mutex;

use laravel::config::Section;
use laravel::container::singleton;
use laravel::db;
use laravel::prelude::*;
use wirepulse_protocol::{EventKind, Report};

use crate::config::wirepulse::WirePulse;
use crate::support::now_ms;

const INSERT_CHUNK: usize = 500;

/// Buffers connection events and per-minute traffic from agent reports, and writes them to the
/// database in batches so a report never waits on a write...
pub struct History {
    logs: Mutex<Vec<LogRow>>,
    traffic: Mutex<HashMap<(i64, String, String), Bytes>>,
}

struct LogRow {
    ts_ms: i64,
    device_id: String,
    device_name: String,
    kind: String,
    connection_id: i64,
    app: String,
    pid: Option<i64>,
    transport: String,
    direction: String,
    local_ip: String,
    local_port: i64,
    remote_ip: String,
    remote_port: i64,
    remote_host: Option<String>,
    remote_is_local: bool,
    app_protocol: Option<String>,
    http_method: Option<String>,
    http_path: Option<String>,
    state: Option<String>,
    rx_bytes: i64,
    tx_bytes: i64,
    first_seen_ms: i64,
    last_seen_ms: i64,
}

#[derive(Default, Clone, Copy)]
struct Bytes {
    rx: i64,
    tx: i64,
    exposed_rx: i64,
    exposed_tx: i64,
}

struct TrafficRow {
    minute_ms: i64,
    device_id: String,
    app: String,
    rx: i64,
    tx: i64,
    exposed_rx: i64,
    exposed_tx: i64,
}

#[singleton]
async fn history() -> laravel::Result<History> {
    Ok(History {
        logs: Mutex::default(),
        traffic: Mutex::default(),
    })
}

impl History {
    pub fn record(&self, report: &Report, device_name: &str) {
        let device_id = &report.device.id;

        {
            let mut logs = self.logs.lock().expect("logs lock");
            for event in &report.events {
                let c = &event.connection;
                logs.push(LogRow {
                    ts_ms: event.ts_ms as i64,
                    device_id: device_id.clone(),
                    device_name: device_name.to_string(),
                    kind: match event.kind {
                        EventKind::Opened => "opened",
                        EventKind::Closed => "closed",
                    }
                    .to_string(),
                    connection_id: c.id as i64,
                    app: c.app.clone(),
                    pid: c.pid.map(i64::from),
                    transport: format!("{:?}", c.transport).to_lowercase(),
                    direction: format!("{:?}", c.direction).to_lowercase(),
                    local_ip: c.local_ip.clone(),
                    local_port: i64::from(c.local_port),
                    remote_ip: c.remote_ip.clone(),
                    remote_port: i64::from(c.remote_port),
                    remote_host: c.remote_host.clone(),
                    remote_is_local: c.remote_is_local,
                    app_protocol: c.app_protocol.clone(),
                    http_method: c.http_method.clone(),
                    http_path: c.http_path.clone(),
                    state: c.state.clone(),
                    rx_bytes: c.traffic.rx_bytes as i64,
                    tx_bytes: c.traffic.tx_bytes as i64,
                    first_seen_ms: c.first_seen_ms as i64,
                    last_seen_ms: c.last_seen_ms as i64,
                });
            }
        }

        let minute = (report.ts_ms as i64 / 60_000) * 60_000;
        let seconds = report.interval_ms as f64 / 1000.0;
        let mut exposed: HashMap<&str, (u64, u64)> = HashMap::new();
        for c in report.connections.iter().filter(|c| c.is_exposed_http()) {
            let entry = exposed.entry(c.app.as_str()).or_default();
            entry.0 += c.traffic.rx_bps;
            entry.1 += c.traffic.tx_bps;
        }

        let mut traffic = self.traffic.lock().expect("traffic lock");
        for app in &report.apps {
            let (erx, etx) = exposed.get(app.name.as_str()).copied().unwrap_or_default();
            let bytes = |bps: u64| (bps as f64 * seconds) as i64;
            let entry = traffic
                .entry((minute, device_id.clone(), app.name.clone()))
                .or_default();
            entry.rx += bytes(app.traffic.rx_bps);
            entry.tx += bytes(app.traffic.tx_bps);
            entry.exposed_rx += bytes(erx);
            entry.exposed_tx += bytes(etx);
        }
    }

    /// Write everything buffered so far.
    pub async fn flush(&self) -> laravel::Result<()> {
        let logs = std::mem::take(&mut *self.logs.lock().expect("logs lock"));
        for chunk in logs.chunks(INSERT_CHUNK) {
            db::query!(
                "INSERT INTO connection_logs (ts_ms, device_id, device_name, kind, connection_id, app, pid, transport,
                    direction, local_ip, local_port, remote_ip, remote_port, remote_host, remote_is_local, app_protocol,
                    http_method, http_path, state, rx_bytes, tx_bytes, first_seen_ms, last_seen_ms)
                 VALUES {...chunk(ts_ms, device_id, device_name, kind, connection_id, app, pid, transport, direction,
                    local_ip, local_port, remote_ip, remote_port, remote_host, remote_is_local, app_protocol, http_method,
                    http_path, state, rx_bytes, tx_bytes, first_seen_ms, last_seen_ms)}"
            )
            .insert()
            .await?;
        }

        let traffic: Vec<TrafficRow> = std::mem::take(&mut *self.traffic.lock().expect("traffic lock"))
            .into_iter()
            .map(|((minute_ms, device_id, app), b)| TrafficRow {
                minute_ms,
                device_id,
                app,
                rx: b.rx,
                tx: b.tx,
                exposed_rx: b.exposed_rx,
                exposed_tx: b.exposed_tx,
            })
            .collect();
        for chunk in traffic.chunks(INSERT_CHUNK) {
            db::query!(
                "INSERT INTO traffic_minutes (minute_ms, device_id, app, rx_bytes, tx_bytes, exposed_rx_bytes, exposed_tx_bytes)
                 VALUES {...chunk(minute_ms, device_id, app, rx, tx, exposed_rx, exposed_tx)}
                 ON CONFLICT (minute_ms, device_id, app) DO UPDATE SET
                    rx_bytes = traffic_minutes.rx_bytes + excluded.rx_bytes,
                    tx_bytes = traffic_minutes.tx_bytes + excluded.tx_bytes,
                    exposed_rx_bytes = traffic_minutes.exposed_rx_bytes + excluded.exposed_rx_bytes,
                    exposed_tx_bytes = traffic_minutes.exposed_tx_bytes + excluded.exposed_tx_bytes"
            )
            .insert()
            .await?;
        }

        Ok(())
    }
}

/// Tick: write buffered history to the database.
pub async fn flush(history: Inject<History>) -> laravel::Result<()> {
    history.flush().await
}

/// Tick: delete history older than the retention window.
pub async fn prune(settings: Section<WirePulse>) -> laravel::Result<()> {
    let cutoff = now_ms() as i64 - (settings.history_hours.max(1) * 3_600_000) as i64;
    delete_before(cutoff).await
}

/// Delete history recorded before `cutoff_ms` (Unix milliseconds).
pub async fn delete_before(cutoff_ms: i64) -> laravel::Result<()> {
    db::query!("DELETE FROM connection_logs WHERE ts_ms < {cutoff_ms}")
        .delete()
        .await?;
    db::query!("DELETE FROM traffic_minutes WHERE minute_ms < {cutoff_ms}")
        .delete()
        .await?;
    Ok(())
}
