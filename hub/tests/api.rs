use app::models::Device;
use laravel::testing::prelude::*;

fn report() -> serde_json::Value {
    json!({
        "protocol": 1,
        "device": {
            "id": "abc123", "hostname": "laptop", "name": null, "os": "Linux", "os_version": "24.04",
            "arch": "x86_64", "agent_version": "0.1.0", "addresses": ["192.168.1.5"]
        },
        "ts_ms": 1, "interval_ms": 1000, "mode": "full",
        "totals": { "rx_bps": 10, "tx_bps": 5, "rx_bytes": 100, "tx_bytes": 50 },
        "apps": [], "connections": [], "events": []
    })
}

#[laravel::test]
async fn the_api_reports_its_version(app: Application) {
    app.get("/api/version").await.assert_ok();
}

#[laravel::test]
async fn reports_without_the_agent_key_are_rejected(app: Application) {
    app.post("/api/agent/report").json(report()).await.assert_unauthorized();

    app.post("/api/agent/report")
        .header("authorization", "Bearer wrong-key")
        .json(report())
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn a_first_report_registers_the_device(app: Application) {
    app.post("/api/agent/report")
        .header("authorization", "Bearer test-agent-key")
        .json(report())
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "interval_ms": 1000 }));

    let device = Device::first_where(Device::agent_id.eq("abc123"))
        .await
        .unwrap()
        .expect("device row");
    assert_eq!(device.hostname, "laptop");
}

#[laravel::test]
async fn guests_are_sent_to_setup_before_any_account_exists(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
    app.get("/login").await.assert_redirect_to("/setup");
    app.get("/setup")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Setup");
    app.get("/live")
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn reports_are_kept_in_history_and_old_rows_are_pruned(app: Application) {
    let now = laravel::now().timestamp().as_millisecond();
    let mut body = report();
    body["ts_ms"] = json!(now);
    body["apps"] = json!([{
        "name": "curl", "pids": [7], "exe": null, "connections": 1, "plaintext_http": true,
        "traffic": { "rx_bps": 1000, "tx_bps": 100, "rx_bytes": 1000, "tx_bytes": 100 }
    }]);
    body["events"] = json!([{
        "kind": "closed", "ts_ms": now,
        "connection": {
            "id": 9, "transport": "tcp", "direction": "outbound", "local_ip": "192.168.1.5", "local_port": 50000,
            "remote_ip": "93.184.216.34", "remote_port": 80, "remote_host": "example.com", "remote_is_local": false,
            "app_protocol": "http", "http_method": "POST", "http_path": "/login", "app": "curl", "pid": 7,
            "state": null, "first_seen_ms": now, "last_seen_ms": now,
            "traffic": { "rx_bps": 0, "tx_bps": 0, "rx_bytes": 1000, "tx_bytes": 100 }
        }
    }]);

    app.post("/api/agent/report")
        .header("authorization", "Bearer test-agent-key")
        .json(body)
        .await
        .assert_ok();

    let history = laravel::resolve::<app::services::history::History>().await.unwrap();
    history.flush().await.unwrap();

    let logs = laravel::db::query!("SELECT COUNT(*) FROM connection_logs WHERE http_method = 'POST'")
        .scalar::<i64>()
        .await
        .unwrap();
    let traffic = laravel::db::query!("SELECT SUM(rx_bytes) FROM traffic_minutes")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(logs, Some(1));
    assert_eq!(traffic, Some(1000));

    let old = now - 3 * 24 * 3_600_000;
    laravel::db::query!("UPDATE connection_logs SET ts_ms = {old}")
        .update()
        .await
        .unwrap();
    app::services::history::delete_before(now - 24 * 3_600_000)
        .await
        .unwrap();
    let left = laravel::db::query!("SELECT COUNT(*) FROM connection_logs")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(left, Some(0));
}

#[laravel::test]
async fn system_stats_reach_the_dashboard_and_older_agents_still_work(app: Application) {
    let mut body = report();
    body["system"] = json!({
        "cpu_brand": "Test CPU", "cpu_physical_cores": 4, "cpu_logical_cores": 8, "cpu_frequency_mhz": 2800,
        "cpu_usage": 42.5, "cpu_per_core": [40.0, 45.0], "load_average": [1.0, 0.5, 0.25],
        "memory_total": 16_000, "memory_used": 8_000, "swap_total": 0, "swap_used": 0,
        "uptime_secs": 60, "boot_time_secs": 1, "kernel_version": "6.8", "process_count": 300,
        "disks": [{ "name": "/dev/sda1", "mount_point": "/", "file_system": "ext4", "kind": "ssd",
                    "total_bytes": 100, "available_bytes": 10, "removable": false }],
        "temperatures": [{ "label": "Package id 0", "celsius": 71.0, "critical_celsius": 100.0 }],
        "cpu_celsius": 71.0,
        "battery": null
    });
    app.post("/api/agent/report")
        .header("authorization", "Bearer test-agent-key")
        .json(body)
        .await
        .assert_ok();

    let mut older = report();
    older["device"]["id"] = json!("old-agent");
    app.post("/api/agent/report")
        .header("authorization", "Bearer test-agent-key")
        .json(older)
        .await
        .assert_ok();

    let live = laravel::resolve::<app::services::live::LiveNetwork>().await.unwrap();
    let now = laravel::now().timestamp().as_millisecond() as u64;
    let snapshot = serde_json::to_value(live.snapshot(&[], None, None, now, 10_000)).unwrap();
    let device = |id: &str| {
        snapshot["devices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == id)
            .cloned()
            .unwrap()
    };

    assert_eq!(device("abc123")["system"]["cpu_usage"], json!(42.5));
    assert_eq!(device("abc123")["system"]["cpu_celsius"], json!(71.0));
    assert_eq!(device("abc123")["system"]["disks"][0]["mount_point"], json!("/"));
    assert_eq!(device("old-agent")["system"], json!(null));
}
