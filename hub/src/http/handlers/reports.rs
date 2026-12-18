use std::collections::BTreeMap;

use laravel::config::Section;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use crate::config::wirepulse::WirePulse;
use crate::models::Device;
use crate::support::now_ms;

/// Points on the traffic-over-time chart, whatever the period.
const TIMELINE_POINTS: i64 = 144;

#[laravel::query]
pub struct Period {
    #[default = 24]
    hours: i64,
}

#[derive(Serialize, db::FromRow)]
struct AppBytes {
    device_id: String,
    app: String,
    rx: i64,
    tx: i64,
    exposed: i64,
}

#[derive(Serialize, db::FromRow)]
struct DeviceConnections {
    device_id: String,
    connections: i64,
    insecure: i64,
}

#[derive(Serialize, db::FromRow)]
struct Destination {
    destination: String,
    local: i64,
    connections: i64,
    devices: i64,
    rx: i64,
    tx: i64,
    insecure: i64,
    apps: Option<String>,
    methods: Option<String>,
    device_names: Option<String>,
}

#[derive(Serialize, db::FromRow)]
struct Point {
    t: i64,
    device_id: String,
    rx: i64,
    tx: i64,
}

#[derive(Serialize, db::FromRow)]
struct TopApp {
    app: String,
    rx: i64,
    tx: i64,
    devices: i64,
}

#[derive(Serialize, db::FromRow)]
struct ProtocolShare {
    protocol: String,
    connections: i64,
    bytes: i64,
}

#[derive(Serialize)]
struct DeviceReport {
    id: String,
    name: String,
    rx: i64,
    tx: i64,
    exposed: i64,
    connections: i64,
    insecure_connections: i64,
    apps: Vec<AppBytes>,
}

pub async fn index(settings: Section<WirePulse>) -> Page {
    inertia::render("Reports", props! { historyHours => settings.history_hours })
}

/// Everything the reports page draws for the last `hours` hours, from the stored history.
pub async fn show(
    Query(period): Query<Period>,
    settings: Section<WirePulse>,
) -> laravel::Result<Json<serde_json::Value>> {
    let hours = period.hours.clamp(1, settings.history_hours.max(1) as i64);
    let now = now_ms() as i64;
    let since = now - hours * 3_600_000;
    let bucket = ((hours * 3_600_000) / TIMELINE_POINTS).max(60_000) / 60_000 * 60_000;

    let app_bytes: Vec<AppBytes> = db::query!(
        "SELECT device_id, app, SUM(rx_bytes) AS rx, SUM(tx_bytes) AS tx,
                SUM(exposed_rx_bytes + exposed_tx_bytes) AS exposed
         FROM traffic_minutes WHERE minute_ms >= {since}
         GROUP BY device_id, app"
    )
    .select_as()
    .await?;

    let connections: Vec<DeviceConnections> = db::query!(
        "SELECT device_id, COUNT(*) AS connections,
                SUM(CASE WHEN app_protocol = 'http' AND remote_is_local = 0 THEN 1 ELSE 0 END) AS insecure
         FROM connection_logs WHERE kind = 'opened' AND ts_ms >= {since}
         GROUP BY device_id"
    )
    .select_as()
    .await?;

    let destinations: Vec<Destination> = db::query!(
        "SELECT COALESCE(remote_host, remote_ip) AS destination, MAX(remote_is_local) AS local,
                COUNT(*) AS connections, COUNT(DISTINCT device_id) AS devices,
                SUM(rx_bytes) AS rx, SUM(tx_bytes) AS tx,
                SUM(CASE WHEN app_protocol = 'http' AND remote_is_local = 0 THEN 1 ELSE 0 END) AS insecure,
                GROUP_CONCAT(DISTINCT app) AS apps, GROUP_CONCAT(DISTINCT http_method) AS methods,
                GROUP_CONCAT(DISTINCT device_name) AS device_names
         FROM connection_logs WHERE kind = 'closed' AND ts_ms >= {since}
         GROUP BY COALESCE(remote_host, remote_ip)
         ORDER BY SUM(rx_bytes + tx_bytes) DESC
         LIMIT 25"
    )
    .select_as()
    .await?;

    let insecure_destinations: Vec<Destination> = db::query!(
        "SELECT COALESCE(remote_host, remote_ip) AS destination, 0 AS local,
                COUNT(*) AS connections, COUNT(DISTINCT device_id) AS devices,
                SUM(rx_bytes) AS rx, SUM(tx_bytes) AS tx, COUNT(*) AS insecure,
                GROUP_CONCAT(DISTINCT app) AS apps, GROUP_CONCAT(DISTINCT http_method) AS methods,
                GROUP_CONCAT(DISTINCT device_name) AS device_names
         FROM connection_logs
         WHERE kind = 'closed' AND ts_ms >= {since} AND app_protocol = 'http' AND remote_is_local = 0
         GROUP BY COALESCE(remote_host, remote_ip)
         ORDER BY COUNT(*) DESC
         LIMIT 15"
    )
    .select_as()
    .await?;

    let timeline: Vec<Point> = db::query!(
        "SELECT (minute_ms / {bucket}) * {bucket} AS t, device_id, SUM(rx_bytes) AS rx, SUM(tx_bytes) AS tx
         FROM traffic_minutes WHERE minute_ms >= {since}
         GROUP BY t, device_id ORDER BY t"
    )
    .select_as()
    .await?;

    let hourly: Vec<Point> = db::query!(
        "SELECT (minute_ms / 3600000) * 3600000 AS t, device_id, SUM(rx_bytes) AS rx, SUM(tx_bytes) AS tx
         FROM traffic_minutes WHERE minute_ms >= {since}
         GROUP BY t, device_id ORDER BY t"
    )
    .select_as()
    .await?;

    let top_apps: Vec<TopApp> = db::query!(
        "SELECT app, SUM(rx_bytes) AS rx, SUM(tx_bytes) AS tx, COUNT(DISTINCT device_id) AS devices
         FROM traffic_minutes WHERE minute_ms >= {since}
         GROUP BY app ORDER BY SUM(rx_bytes + tx_bytes) DESC LIMIT 15"
    )
    .select_as()
    .await?;

    let protocols: Vec<ProtocolShare> = db::query!(
        "SELECT COALESCE(app_protocol, 'other') AS protocol, COUNT(*) AS connections,
                SUM(rx_bytes + tx_bytes) AS bytes
         FROM connection_logs WHERE kind = 'closed' AND ts_ms >= {since}
         GROUP BY COALESCE(app_protocol, 'other') ORDER BY COUNT(*) DESC"
    )
    .select_as()
    .await?;

    let names: BTreeMap<String, String> = Device::all()
        .await?
        .into_iter()
        .map(|d| (d.agent_id.clone(), d.label().to_string()))
        .collect();
    let devices = device_reports(app_bytes, connections, &names);

    Ok(Json(json!({
        "hours": hours,
        "since_ms": since,
        "now_ms": now,
        "bucket_ms": bucket,
        "totals": {
            "rx": devices.iter().map(|d| d.rx).sum::<i64>(),
            "tx": devices.iter().map(|d| d.tx).sum::<i64>(),
            "exposed": devices.iter().map(|d| d.exposed).sum::<i64>(),
            "connections": devices.iter().map(|d| d.connections).sum::<i64>(),
            "insecure_connections": devices.iter().map(|d| d.insecure_connections).sum::<i64>(),
            "devices": devices.len(),
        },
        "devices": devices,
        "names": names,
        "destinations": destinations,
        "insecure_destinations": insecure_destinations,
        "timeline": timeline,
        "hourly": hourly,
        "top_apps": top_apps,
        "protocols": protocols,
    })))
}

fn device_reports(
    app_bytes: Vec<AppBytes>,
    connections: Vec<DeviceConnections>,
    names: &BTreeMap<String, String>,
) -> Vec<DeviceReport> {
    let mut devices: BTreeMap<String, DeviceReport> = BTreeMap::new();
    let entry = |id: &str| -> DeviceReport {
        DeviceReport {
            id: id.to_string(),
            name: names.get(id).cloned().unwrap_or_else(|| id.chars().take(8).collect()),
            rx: 0,
            tx: 0,
            exposed: 0,
            connections: 0,
            insecure_connections: 0,
            apps: Vec::new(),
        }
    };

    for app in app_bytes {
        let device = devices
            .entry(app.device_id.clone())
            .or_insert_with(|| entry(&app.device_id));
        device.rx += app.rx;
        device.tx += app.tx;
        device.exposed += app.exposed;
        device.apps.push(app);
    }
    for row in connections {
        let device = devices
            .entry(row.device_id.clone())
            .or_insert_with(|| entry(&row.device_id));
        device.connections = row.connections;
        device.insecure_connections = row.insecure;
    }

    let mut list: Vec<DeviceReport> = devices.into_values().collect();
    for device in &mut list {
        device.apps.sort_by_key(|a| -(a.rx + a.tx));
    }
    list.sort_by_key(|d| -(d.rx + d.tx));
    list
}
