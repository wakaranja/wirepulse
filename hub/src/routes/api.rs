use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::agent_reports;

pub fn routes(route: &mut Router) {
    route.get("/version", async || {
        Json(json!({ "wirepulse": env!("CARGO_PKG_VERSION"), "laravel": laravel::VERSION }))
    });
    route.post("/agent/report", agent_reports::store);
}
