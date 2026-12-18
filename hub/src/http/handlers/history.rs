use laravel::config::Section;
use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::config::wirepulse::WirePulse;
use crate::models::Device;

const PER_PAGE: u64 = 100;

#[derive(Serialize, db::FromRow)]
pub struct LogRecord {
    id: i64,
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

#[laravel::query]
pub struct LogSearch {
    q: Option<String>,
    device: Option<String>,
    kind: Option<String>,
    protocol: Option<String>,
    method: Option<String>,
    direction: Option<String>,
    exposed: Option<bool>,
    from_ms: Option<i64>,
    to_ms: Option<i64>,
    #[default = 1]
    page: u64,
}

/// The stored log of every connection opened and closed, kept for `WIREPULSE_HISTORY_HOURS`.
pub async fn index(settings: Section<WirePulse>) -> laravel::Result<Page> {
    let devices: Vec<_> = Device::all()
        .await?
        .into_iter()
        .map(|d| serde_json::json!({ "id": d.agent_id, "name": d.label() }))
        .collect();

    Ok(inertia::render(
        "History",
        props! { devices, historyHours => settings.history_hours },
    ))
}

pub async fn search(Query(search): Query<LogSearch>) -> laravel::Result<Json<serde_json::Value>> {
    let query = filtered(&search);
    let total = query.clone().count().await?;
    let rows: Vec<LogRecord> = query
        .order_by(col("ts_ms").desc())
        .order_by(col("id").desc())
        .for_page(search.page.max(1), PER_PAGE)
        .get()
        .await?;

    Ok(Json(serde_json::json!({
        "rows": rows,
        "total": total,
        "page": search.page.max(1),
        "per_page": PER_PAGE,
    })))
}

fn filtered(search: &LogSearch) -> db::Builder {
    let mut query = db::table("connection_logs");

    for word in search.q.as_deref().unwrap_or_default().split_whitespace() {
        let word = word.to_string();
        query = query.filter(
            col("app").contains(word.clone())
                | col("device_name").contains(word.clone())
                | col("remote_host").contains(word.clone())
                | col("remote_ip").contains(word.clone())
                | col("local_ip").contains(word.clone())
                | col("http_path").contains(word.clone())
                | col("http_method").contains(word.clone())
                | col("app_protocol").contains(word.clone())
                | col("remote_port").eq(word.parse::<i64>().unwrap_or(-1))
                | col("local_port").eq(word.parse::<i64>().unwrap_or(-1)),
        );
    }

    query
        .when_some(nonempty(&search.device), |q, device| {
            q.filter(col("device_id").eq(device))
        })
        .when_some(nonempty(&search.kind), |q, kind| q.filter(col("kind").eq(kind)))
        .when_some(nonempty(&search.direction), |q, direction| {
            q.filter(col("direction").eq(direction))
        })
        .when_some(nonempty(&search.protocol), |q, protocol| match protocol.as_str() {
            "other" => {
                q.filter(col("app_protocol").is_null() | col("app_protocol").is_not_in(["http", "tls", "quic", "dns"]))
            }
            _ => q.filter(col("app_protocol").eq(protocol)),
        })
        .when_some(nonempty(&search.method), |q, method| match method.as_str() {
            "other" => q.filter(col("http_method").is_not_null() & col("http_method").is_not_in(["GET", "POST"])),
            _ => q.filter(col("http_method").eq(method)),
        })
        .when(search.exposed == Some(true), |q| {
            q.filter(col("app_protocol").eq("http") & col("remote_is_local").eq(false))
        })
        .when_some(search.from_ms, |q, from| q.filter(col("ts_ms").ge(from)))
        .when_some(search.to_ms, |q, to| q.filter(col("ts_ms").le(to)))
}

fn nonempty(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != "all")
        .map(str::to_string)
}
