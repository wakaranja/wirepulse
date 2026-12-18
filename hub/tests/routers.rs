use app::models::{NetworkRouter, RouterKind, User};
use laravel::http::client::{self, Request};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

const SESSION: &str = "0123456789abcdef0123456789abcdef";

/// Answers ubus calls with the shapes OpenWrt 23.05 returns.
fn openwrt(request: &Request) -> client::FakeResponse {
    let replies: Vec<Value> = request
        .data()
        .as_array()
        .unwrap()
        .iter()
        .map(|call| {
            let params = &call["params"];
            let method = format!("{}.{}", params[1].as_str().unwrap(), params[2].as_str().unwrap());
            let result = match method.as_str() {
                "session.login" if params[3]["password"] == "secret-pw" => json!([0, { "ubus_rpc_session": SESSION }]),
                "session.login" => json!([6]),
                _ if params[0] != SESSION => {
                    return json!({ "jsonrpc": "2.0", "id": call["id"], "error": { "code": -32002, "message": "Access denied" } });
                }
                _ => ubus(&method, &params[3]),
            };
            json!({ "jsonrpc": "2.0", "id": call["id"], "result": result })
        })
        .collect();
    client::response().json(replies)
}

fn ubus(method: &str, args: &Value) -> Value {
    match method {
        "system.board" => json!([0, { "hostname": "attic", "model": "Test AP",
            "release": { "description": "OpenWrt 23.05.5" } }]),
        "system.info" => {
            json!([0, { "uptime": 90, "load": [65536, 0, 0], "memory": { "total": 1000, "available": 400 } }])
        }
        "network.interface.dump" => json!([0, { "interface": [
            { "interface": "wan", "up": true, "l3_device": "eth0", "proto": "dhcp", "uptime": 80,
              "ipv4-address": [{ "address": "203.0.113.9", "mask": 24 }], "ipv6-address": [], "dns-server": ["1.1.1.1"],
              "route": [{ "target": "0.0.0.0", "mask": 0, "nexthop": "203.0.113.1" }] },
            { "interface": "lan", "up": true, "l3_device": "br-lan", "proto": "static", "route": [],
              "ipv4-address": [{ "address": "192.168.1.1", "mask": 24 }] }
        ] }]),
        "luci-rpc.getNetworkDevices" => json!([0, {
            "eth0": { "up": true, "wireless": false, "mac": "AA:00:00:00:00:01", "stats": { "rx_bytes": 500, "tx_bytes": 50 } },
            "br-lan": { "up": true, "wireless": false, "mac": "AA:00:00:00:00:02", "stats": { "rx_bytes": 5, "tx_bytes": 5 } },
            "phy0-ap0": { "up": true, "wireless": true, "mac": "AA:00:00:00:00:03", "stats": { "rx_bytes": 5, "tx_bytes": 5 } }
        }]),
        "luci-rpc.getDHCPLeases" => json!([0, { "dhcp_leases": [
            { "expires": 3600, "hostname": "phone", "macaddr": "bb:00:00:00:00:01", "ipaddr": "192.168.1.20" },
            { "expires": 60, "hostname": "gone", "macaddr": "BB:00:00:00:00:02", "ipaddr": "192.168.1.21" }
        ] }]),
        "luci-rpc.getHostHints" => json!([0, {
            "CC:00:00:00:00:01": { "ipaddrs": ["203.0.113.1"], "ip6addrs": [] },
            "AA:00:00:00:00:02": { "ipaddrs": ["192.168.1.1"], "ip6addrs": [] }
        }]),
        "file.read" if args["path"] == "/proc/net/arp" => json!([0, { "data":
            "IP address HW type Flags HW address Mask Device\n\
             192.168.1.20 0x1 0x2 bb:00:00:00:00:01 * br-lan\n\
             192.168.1.30 0x1 0x2 bb:00:00:00:00:03 * br-lan\n\
             203.0.113.1 0x1 0x2 cc:00:00:00:00:01 * eth0\n" }]),
        "file.read" if args["path"] == "/proc/stat" => json!([0, { "data": "cpu  10 0 10 80 0 0 0 0 0 0\n" }]),
        "iwinfo.info" => json!([0, { "ssid": "Home", "channel": 36, "frequency": 5180 }]),
        "iwinfo.assoclist" => json!([0, { "results": [
            { "mac": "BB:00:00:00:00:01", "signal": -51, "rx": { "rate": 866700 }, "tx": { "rate": 780000 } }
        ] }]),
        _ => json!([6]),
    }
}

/// RouterOS 7 REST, following MikroTik's documentation: every value is a string.
fn routeros(request: &Request) -> client::FakeResponse {
    if !request.header("authorization").is_some_and(|h| h.starts_with("Basic ")) {
        return client::response()
            .status(401)
            .json(json!({ "error": 401, "message": "Unauthorized" }));
    }
    let body = match request.url().split("/rest/").nth(1).unwrap() {
        "system/resource" => {
            json!({ "board-name": "hAP ax2", "version": "7.16.2 (stable)", "uptime": "1d2h", "cpu-load": "7",
            "free-memory": "600", "total-memory": "1000" })
        }
        "system/identity" => json!({ "name": "MikroTik" }),
        "interface" => json!([
            { "name": "ether1", "type": "ether", "running": "true", "disabled": "false", "rx-byte": "900", "tx-byte": "90" },
            { "name": "bridge", "type": "bridge", "running": "true", "disabled": "false", "rx-byte": "1", "tx-byte": "2" }
        ]),
        "ip/address" => json!([{ "address": "203.0.113.9/24", "interface": "ether1", "disabled": "false" }]),
        "ip/route" => {
            json!([{ "dst-address": "0.0.0.0/0", "gateway": "203.0.113.1", "immediate-gw": "203.0.113.1%ether1",
            "active": "true" }])
        }
        "ip/dns" => json!({ "servers": "", "dynamic-servers": "9.9.9.9" }),
        "ip/dhcp-server/lease" => json!([{ "mac-address": "BB:00:00:00:00:01", "active-address": "192.168.88.20",
            "host-name": "laptop", "status": "bound", "expires-after": "9m3s" }]),
        "interface/wifi/registration-table" => json!([{ "mac-address": "BB:00:00:00:00:01", "interface": "wifi1",
            "signal": "-49", "rx-rate": "1200900000", "tx-rate": "1200900000" }]),
        "ip/arp" => json!([{ "mac-address": "CC:00:00:00:00:01", "address": "203.0.113.1", "interface": "ether1",
            "complete": "true" }]),
        _ => {
            return client::response()
                .status(400)
                .json(json!({ "error": 400, "message": "Bad Request" }));
        }
    };
    client::response().json(body)
}

fn form(kind: &str, password: Option<&str>) -> Value {
    json!({ "name": "Attic", "kind": kind, "address": "192.168.1.1", "username": "wirepulse",
            "password": password, "accept_invalid_certs": false })
}

async fn readings(app: &Application, user: &User) -> Value {
    app.get("/routers/data").acting_as(user).await.assert_ok().json()
}

#[laravel::test]
async fn guests_cannot_see_or_add_routers(app: Application) {
    app.get("/routers").await.assert_redirect_to("/login");
    app.get("/routers/data")
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
    app.post("/routers")
        .json(form("openwrt", Some("secret-pw")))
        .await
        .assert_unauthorized();
    app.assert_database_count("network_routers", 0).await;
}

#[laravel::test]
async fn adding_an_openwrt_router_reads_it_and_keeps_the_password_private(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake().with("192.168.1.1/ubus", openwrt);

    app.post("/routers")
        .acting_as(&user)
        .json(form("openwrt", Some("secret-pw")))
        .await
        .assert_redirect();

    let stored = laravel::db::query!("SELECT secret FROM network_routers")
        .scalar::<String>()
        .await?
        .unwrap();
    assert!(!stored.contains("secret-pw"));

    let body = readings(&app, &user).await;
    assert!(!body.to_string().contains("secret-pw"));
    assert!(!body.to_string().contains(SESSION));

    let state = &body["routers"][0]["state"];
    let reading = &state["reading"];
    assert_eq!(state["error"], Value::Null);
    assert_eq!(reading["system"]["hostname"], "attic");
    assert_eq!(reading["system"]["memory_used"], 600);
    assert_eq!(reading["wans"][0]["gateway"], "203.0.113.1");
    assert_eq!(reading["interfaces"][0]["name"], "eth0");
    assert_eq!(reading["wifi"][0]["ssid"], "Home");

    // The router itself and its uplink aren't clients.
    let clients = reading["clients"].as_array().unwrap();
    let seen: Vec<_> = clients
        .iter()
        .map(|c| (c["ip"].as_str().unwrap(), c["online"].clone()))
        .collect();
    assert_eq!(
        seen,
        [
            ("192.168.1.20", json!(true)),
            ("192.168.1.30", json!(true)),
            ("192.168.1.21", json!(false)),
        ]
    );
    assert_eq!(clients[0]["signal_dbm"], -51);
    assert_eq!(clients[0]["rx_rate"], 866_700_000);

    // The next poll reuses the session instead of signing in again.
    app.tick("routers-poll").await?;
    let logins = http
        .sent()
        .iter()
        .filter(|r| r.data()[0]["params"][2] == "login")
        .count();
    assert_eq!(logins, 1);
    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_reported(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = client::fake().with("192.168.1.1/ubus", openwrt);

    app.post("/routers")
        .acting_as(&user)
        .json(form("openwrt", Some("wrong")))
        .await
        .assert_redirect();

    let body = readings(&app, &user).await;
    let error = body["routers"][0]["state"]["error"].as_str().unwrap();
    assert!(error.contains("refused"), "{error}");
    Ok(())
}

#[laravel::test]
async fn a_routeros_router_is_read_through_its_rest_api(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = client::fake().with("192.168.1.1/rest/*", routeros);

    app.post("/routers")
        .acting_as(&user)
        .json(form("routeros", Some("secret-pw")))
        .await
        .assert_redirect();

    let body = readings(&app, &user).await;
    let state = &body["routers"][0]["state"];
    let reading = &state["reading"];
    assert_eq!(state["error"], Value::Null);
    assert_eq!(reading["system"]["uptime_secs"], 93_600);
    assert_eq!(reading["system"]["cpu_percent"], 7.0);
    assert_eq!(reading["wans"][0]["device"], "ether1");
    assert_eq!(reading["wans"][0]["addresses"][0], "203.0.113.9/24");
    assert_eq!(reading["wans"][0]["dns"][0], "9.9.9.9");
    assert_eq!(reading["clients"].as_array().unwrap().len(), 1);
    assert_eq!(reading["clients"][0]["hostname"], "laptop");
    assert_eq!(reading["clients"][0]["signal_dbm"], -49);
    Ok(())
}

#[laravel::test]
async fn the_saved_password_is_not_sent_to_a_new_address(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake().with("*", openwrt);
    let router = create!(NetworkRouter {
        name: "Attic",
        kind: RouterKind::Openwrt,
        address: "http://192.168.1.1",
        username: Some("wirepulse".to_string()),
        secret: "secret-pw".to_string(),
        accept_invalid_certs: false,
    })
    .await?;
    let url = format!("/routers/{}", router.id);

    let mut moved = form("openwrt", None);
    moved["address"] = json!("192.168.1.99");
    app.put(&url)
        .acting_as(&user)
        .json(moved)
        .await
        .assert_invalid(&["password"]);
    http.assert_nothing_sent();

    let mut renamed = form("openwrt", None);
    renamed["name"] = json!("Loft");
    app.put(&url).acting_as(&user).json(renamed).await.assert_redirect();
    let saved = NetworkRouter::find_or_fail(router.id).await?;
    assert_eq!(saved.name, "Loft");
    assert_eq!(saved.secret.as_str(), "secret-pw");

    app.delete(&url).acting_as(&user).await.assert_redirect();
    app.assert_database_count("network_routers", 0).await;
    Ok(())
}

#[laravel::test]
async fn addresses_must_be_plain_hosts(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mut bad = form("openwrt", Some("secret-pw"));
    bad["address"] = json!("http://192.168.1.1/cgi-bin/luci");

    app.post("/routers")
        .acting_as(&user)
        .json(bad)
        .await
        .assert_invalid(&["address"]);
    app.assert_database_count("network_routers", 0).await;
    Ok(())
}
