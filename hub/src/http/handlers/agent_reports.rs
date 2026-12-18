use laravel::config::Section;
use laravel::model::create;
use laravel::prelude::*;
use serde_json::json;
use wirepulse_protocol::{PROTOCOL_VERSION, Report, ReportAck};

use crate::config::wirepulse::WirePulse;
use crate::models::Device;
use crate::services::history::History;
use crate::services::live::LiveNetwork;
use crate::support::now_ms;

const MAX_REPORT_BYTES: usize = 8 * 1024 * 1024;
const REPORT_INTERVAL_MS: u64 = 1_000;

pub async fn store(
    settings: Section<WirePulse>,
    live: Inject<LiveNetwork>,
    history: Inject<History>,
    request: Request,
) -> laravel::Result<Response> {
    if !is_agent(&request, &settings.agent_key) {
        return Ok((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "invalid agent key" })),
        )
            .into_response());
    }

    let body = laravel::axum::body::to_bytes(request.into_http().into_body(), MAX_REPORT_BYTES)
        .await
        .map_err(|_| laravel::abort(413))?;
    let report: Report = match serde_json::from_slice(&body) {
        Ok(report) => report,
        Err(err) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response());
        }
    };
    if report.protocol != PROTOCOL_VERSION {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "agent protocol differs from hub" })),
        )
            .into_response());
    }

    let device = report.device.clone();
    let device_name = device.name.clone().unwrap_or_else(|| device.hostname.clone());
    history.record(&report, &device_name);
    let samples_wanted = live.take_sample_requests(&device.id);
    if live.record(report, now_ms()) {
        Device::update_or_create(
            Device::agent_id.eq(&device.id),
            create!(Device {
                hostname: &device.hostname,
                name: device.name.clone(),
                os: &device.os,
                os_version: &device.os_version,
                arch: &device.arch,
                agent_version: &device.agent_version,
                addresses: device.addresses.join(","),
                last_seen_at: laravel::now(),
                ..
            }),
        )
        .await?;
    }

    Ok(Json(ReportAck {
        ok: true,
        interval_ms: REPORT_INTERVAL_MS,
        samples_wanted,
    })
    .into_response())
}

fn is_agent(request: &Request, key: &str) -> bool {
    let Some(token) = request.bearer_token() else {
        return false;
    };
    let (a, b) = (token.as_bytes(), key.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
