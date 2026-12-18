use laravel::prelude::*;
use laravel::task;
use serde_json::json;

use crate::services::live::LiveNetwork;

const WAIT_STEPS: u32 = 16;

/// Ask the device's agent for the payload it captured on a connection, and wait for its next
/// report (about a second) to bring it back.
pub async fn show(
    Params((agent_id, connection_id)): Params<(String, u64)>,
    live: Inject<LiveNetwork>,
) -> laravel::Result<Response> {
    let connection = live.connection(&agent_id, connection_id);
    live.request_sample(&agent_id, connection_id);

    for _ in 0..WAIT_STEPS {
        task::sleep(250.milliseconds()).await;
        if let Some(sample) = live.sample(&agent_id, connection_id) {
            return Ok(Json(json!({ "connection": connection, "sample": sample })).into_response());
        }
    }

    Ok(Json(json!({ "connection": connection, "sample": null })).into_response())
}
