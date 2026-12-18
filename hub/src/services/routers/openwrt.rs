use std::collections::HashSet;
use std::net::Ipv4Addr;

use laravel::http::client::Client as HttpClient;
use serde_json::{Map, Value, json};

use super::http::send;
use super::{
    Client, Interface, PollError, Reading, RouterSystem, Wan, WifiNetwork, client_entry, in_subnet, non_empty,
    normal_mac, sort_clients,
};

const NO_SESSION: &str = "00000000000000000000000000000000";
const ACCESS_DENIED: i64 = -32002;

/// Read an OpenWrt router through `/ubus`, the JSON-RPC endpoint LuCI itself uses. `session` is
/// reused between polls, and replaced here once the router forgets it...
pub async fn read(
    http: &HttpClient,
    base: &str,
    username: &str,
    password: &str,
    session: &mut Option<String>,
) -> Result<Reading, PollError> {
    let calls = [
        ("system", "board", json!({})),
        ("system", "info", json!({})),
        ("network.interface", "dump", json!({})),
        ("luci-rpc", "getNetworkDevices", json!({})),
        ("luci-rpc", "getDHCPLeases", json!({})),
        ("luci-rpc", "getHostHints", json!({})),
        ("file", "read", json!({ "path": "/proc/stat" })),
        ("file", "read", json!({ "path": "/proc/net/arp" })),
        (
            "file",
            "read",
            json!({ "path": "/proc/sys/net/netfilter/nf_conntrack_count" }),
        ),
        (
            "file",
            "read",
            json!({ "path": "/proc/sys/net/netfilter/nf_conntrack_max" }),
        ),
        (
            "file",
            "read",
            json!({ "path": "/sys/class/thermal/thermal_zone0/temp" }),
        ),
    ];

    let mut answers = None;
    if let Some(id) = session.as_deref() {
        let reply = call(http, base, id, &calls).await?;
        // An expired session is refused everywhere, this call included.
        answers = matches!(reply[0], Answer::Ok(_)).then_some(reply);
    }
    let answers = match answers {
        Some(answers) => answers,
        None => {
            *session = None;
            let id = login(http, base, username, password).await?;
            let reply = call(http, base, &id, &calls).await?;
            if !matches!(reply[0], Answer::Ok(_)) {
                return Err(PollError::Other(
                    "Signed in, but this user may not read the router's status. Run the setup commands again.".into(),
                ));
            }
            *session = Some(id);
            reply
        }
    };
    let [
        board,
        info,
        dump,
        devices,
        leases,
        hints,
        stat,
        arp,
        tracked,
        tracked_max,
        thermal,
    ] = <[Answer; 11]>::try_from(answers).map_err(|_| unexpected())?;

    let mut notes = Vec::new();
    if matches!(devices, Answer::Missing) {
        notes.push("Interfaces and clients need the rpcd-mod-luci package on the router.".into());
    }
    if matches!(stat, Answer::Denied) || matches!(arp, Answer::Denied) {
        notes.push(
            "This user can't read CPU use or the list of connected wired clients. The read-only user from the setup commands can."
                .into(),
        );
    }

    let wans = wans(&dump.value());
    let wan_devices: HashSet<String> = wans.iter().map(|w| w.device.clone()).collect();
    let interfaces = interfaces(&devices.value(), &wan_devices);
    let own_macs: HashSet<&str> = interfaces.iter().filter_map(|i| i.mac.as_deref()).collect();

    let mut clients = leases_of(&leases.value());
    add_arp(&mut clients, &arp.text(), &wan_devices);
    let arp_readable = matches!(arp, Answer::Ok(_));
    add_hints(
        &mut clients,
        &hints.value(),
        &lan_subnets(&dump.value(), &wan_devices),
        arp_readable,
    );

    let wireless: Vec<&str> = interfaces
        .iter()
        .filter(|i| i.wireless && i.up)
        .map(|i| i.name.as_str())
        .collect();
    let mut wifi = Vec::new();
    if !wireless.is_empty() {
        let calls: Vec<_> = wireless
            .iter()
            .flat_map(|device| ["info", "assoclist"].map(|m| ("iwinfo", m, json!({ "device": device }))))
            .collect();
        let id = session.as_deref().unwrap_or(NO_SESSION);
        let answers = call(http, base, id, &calls).await?;
        for (device, pair) in wireless.iter().zip(answers.chunks(2)) {
            let stations = add_stations(&mut clients, device, &pair[1].value());
            let info = pair[0].value();
            wifi.push(WifiNetwork {
                device: (*device).to_string(),
                ssid: info["ssid"].as_str().and_then(non_empty),
                channel: info["channel"].as_u64(),
                frequency_mhz: info["frequency"].as_u64(),
                clients: stations,
            });
        }
    }

    clients.retain(|c| !own_macs.contains(c.mac.as_str()));
    sort_clients(&mut clients);

    Ok(Reading {
        system: RouterSystem {
            connections: tracked.text().trim().parse().ok(),
            connections_max: tracked_max.text().trim().parse().ok(),
            celsius: thermal.text().trim().parse::<f64>().ok().map(|t| t / 1000.0),
            cpu_ticks: cpu_ticks(&stat.text()),
            ..system(&board.value(), &info.value())
        },
        wans,
        interfaces,
        wifi,
        clients,
        notes,
    })
}

enum Answer {
    Ok(Value),
    Denied,
    Missing,
}

impl Answer {
    fn value(&self) -> Value {
        match self {
            Answer::Ok(value) => value.clone(),
            _ => Value::Null,
        }
    }

    /// The contents of a file that `file.read` returned.
    fn text(&self) -> String {
        self.value()["data"].as_str().unwrap_or_default().to_string()
    }
}

async fn login(http: &HttpClient, base: &str, username: &str, password: &str) -> Result<String, PollError> {
    let credentials = json!({ "username": username, "password": password });
    let answers = call(http, base, NO_SESSION, &[("session", "login", credentials)]).await?;
    answers[0].value()["ubus_rpc_session"]
        .as_str()
        .map(str::to_string)
        .ok_or(PollError::Auth)
}

/// Make several ubus calls in one request. Answers come back in the order of the calls.
async fn call(
    http: &HttpClient,
    base: &str,
    session: &str,
    calls: &[(&str, &str, Value)],
) -> Result<Vec<Answer>, PollError> {
    let batch: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(id, (object, method, args))| {
            json!({ "jsonrpc": "2.0", "id": id, "method": "call", "params": [session, object, method, args] })
        })
        .collect();

    let response = send(http.post(format!("{base}/ubus")).json(batch)).await?;
    if response.status() == 404 {
        return Err(PollError::Other(
            "No ubus interface at this address. The router needs LuCI, or the uhttpd-mod-ubus package.".into(),
        ));
    }
    let replies: Vec<Value> = response.json().map_err(|_| unexpected())?;

    Ok((0..calls.len())
        .map(|id| replies.iter().find(|r| r["id"].as_u64() == Some(id as u64)))
        .map(|reply| {
            let Some(reply) = reply else { return Answer::Missing };
            match (reply["result"][0].as_i64(), reply["error"]["code"].as_i64()) {
                (Some(0), _) => Answer::Ok(reply["result"][1].clone()),
                (Some(6), _) | (_, Some(ACCESS_DENIED)) => Answer::Denied,
                _ => Answer::Missing,
            }
        })
        .collect())
}

fn unexpected() -> PollError {
    PollError::Other("This doesn't look like OpenWrt: the router sent an answer the hub can't read.".into())
}

fn system(board: &Value, info: &Value) -> RouterSystem {
    let total = info["memory"]["total"].as_u64();
    let available = info["memory"]["available"]
        .as_u64()
        .or_else(|| info["memory"]["free"].as_u64());
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();

    RouterSystem {
        hostname: text(&board["hostname"]),
        model: text(&board["model"]),
        os: text(&board["release"]["description"]),
        uptime_secs: info["uptime"].as_u64(),
        load_average: info["load"]
            .as_array()
            .filter(|load| load.len() == 3)
            .map(|load| [0, 1, 2].map(|i| load[i].as_f64().unwrap_or_default() / 65_536.0)),
        memory_total: total,
        memory_used: total.zip(available).map(|(total, free)| total.saturating_sub(free)),
        ..RouterSystem::default()
    }
}

/// Busy and total time from the first line of `/proc/stat`.
fn cpu_ticks(stat: &str) -> Option<(u64, u64)> {
    let fields: Vec<u64> = stat
        .lines()
        .find_map(|line| line.strip_prefix("cpu "))?
        .split_whitespace()
        .take(8)
        .filter_map(|n| n.parse().ok())
        .collect();
    let total: u64 = fields.iter().sum();
    let idle = fields.get(3)? + fields.get(4).copied().unwrap_or_default();
    Some((total.saturating_sub(idle), total))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn entries(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flat_map(Map::iter)
}

fn cidrs(interface: &Value) -> Vec<String> {
    ["ipv4-address", "ipv6-address"]
        .iter()
        .flat_map(|family| list(&interface[*family]))
        .filter_map(|a| Some(format!("{}/{}", a["address"].as_str()?, a["mask"])))
        .collect()
}

fn default_route(interface: &Value) -> Option<&Value> {
    list(&interface["route"])
        .iter()
        .find(|r| r["mask"] == 0 && matches!(r["target"].as_str(), Some("0.0.0.0" | "::")))
}

fn device_of(interface: &Value) -> Option<&str> {
    interface["l3_device"].as_str().or_else(|| interface["device"].as_str())
}

/// Interfaces holding a default route, plus any named like a WAN that is down.
fn wans(dump: &Value) -> Vec<Wan> {
    list(&dump["interface"])
        .iter()
        .filter(|i| {
            let name = i["interface"].as_str().unwrap_or_default();
            default_route(i).is_some() || (name.starts_with("wan") && i["up"] != true)
        })
        .map(|i| Wan {
            name: i["interface"].as_str().unwrap_or_default().to_string(),
            device: device_of(i).unwrap_or_default().to_string(),
            up: i["up"] == true,
            proto: i["proto"].as_str().map(str::to_string),
            addresses: cidrs(i),
            gateway: default_route(i).and_then(|r| r["nexthop"].as_str()).map(str::to_string),
            dns: list(&i["dns-server"])
                .iter()
                .filter_map(|d| d.as_str().map(str::to_string))
                .collect(),
            uptime_secs: i["uptime"].as_u64(),
        })
        .collect()
}

fn lan_subnets(dump: &Value, wan_devices: &HashSet<String>) -> Vec<(Ipv4Addr, u32)> {
    list(&dump["interface"])
        .iter()
        .filter(|i| device_of(i).is_some_and(|d| d != "lo" && !wan_devices.contains(d)))
        .flat_map(|i| list(&i["ipv4-address"]))
        .filter_map(|a| Some((a["address"].as_str()?.parse().ok()?, a["mask"].as_u64()? as u32)))
        .collect()
}

fn interfaces(devices: &Value, wan_devices: &HashSet<String>) -> Vec<Interface> {
    let mut interfaces: Vec<Interface> = entries(devices)
        .filter(|(name, _)| *name != "lo")
        .map(|(name, d)| Interface {
            name: name.clone(),
            // A port with no cable is "up" but has no carrier.
            up: d["up"] == true && d["link"]["carrier"] != false,
            mac: d["mac"].as_str().map(normal_mac),
            addresses: list(&d["ipaddrs"])
                .iter()
                .chain(list(&d["ip6addrs"]))
                .filter_map(|a| a["address"].as_str().map(str::to_string))
                .collect(),
            speed_mbps: d["link"]["speed"].as_u64().filter(|s| *s > 0),
            wireless: d["wireless"] == true,
            is_wan: wan_devices.contains(name),
            rx_bytes: d["stats"]["rx_bytes"].as_u64().unwrap_or_default(),
            tx_bytes: d["stats"]["tx_bytes"].as_u64().unwrap_or_default(),
            ..Interface::default()
        })
        .collect();
    interfaces.sort_by(|a, b| (!a.is_wan, !a.up, &a.name).cmp(&(!b.is_wan, !b.up, &b.name)));
    interfaces
}

fn leases_of(leases: &Value) -> Vec<Client> {
    let mut clients = Vec::new();
    for lease in list(&leases["dhcp_leases"]) {
        let Some(mac) = lease["macaddr"].as_str() else { continue };
        let client = client_entry(&mut clients, mac);
        client.ip = lease["ipaddr"].as_str().and_then(non_empty);
        client.hostname = lease["hostname"].as_str().and_then(non_empty);
        client.lease_secs = lease["expires"].as_u64();
        client.dhcp = true;
    }
    clients
}

fn add_arp(clients: &mut Vec<Client>, arp: &str, wan_devices: &HashSet<String>) {
    if arp.is_empty() {
        return;
    }
    for client in clients.iter_mut() {
        client.online = Some(false);
    }
    for line in arp.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let &[ip, _, flags, mac, _, device] = fields.as_slice() else {
            continue;
        };
        if wan_devices.contains(device) || mac == "00:00:00:00:00:00" {
            continue;
        }
        let client = client_entry(clients, mac);
        client.ip = client.ip.take().or_else(|| Some(ip.to_string()));
        client.interface = Some(device.to_string());
        // 0x2: the router has a confirmed hardware address for it.
        client.online = Some(flags != "0x0");
    }
}

/// Names and addresses LuCI has learned. Hosts outside the router's own networks are its uplink.
fn add_hints(clients: &mut Vec<Client>, hints: &Value, subnets: &[(Ipv4Addr, u32)], arp_readable: bool) {
    for (mac, hint) in entries(hints) {
        let ip = list(&hint["ipaddrs"])
            .iter()
            .filter_map(|ip| ip.as_str()?.parse::<Ipv4Addr>().ok())
            .find(|ip| {
                subnets
                    .iter()
                    .any(|(network, prefix)| in_subnet(*ip, *network, *prefix))
            });
        let known = clients.iter().any(|c| c.mac == normal_mac(mac));
        if !known && (ip.is_none() || arp_readable) {
            continue;
        }
        let client = client_entry(clients, mac);
        client.ip = client.ip.take().or_else(|| ip.map(|ip| ip.to_string()));
        client.hostname = client
            .hostname
            .take()
            .or_else(|| hint["name"].as_str().and_then(non_empty));
    }
}

fn add_stations(clients: &mut Vec<Client>, device: &str, assoc: &Value) -> usize {
    let stations = list(&assoc["results"]);
    for station in stations {
        let Some(mac) = station["mac"].as_str() else { continue };
        let client = client_entry(clients, mac);
        client.interface = Some(device.to_string());
        client.online = Some(true);
        client.signal_dbm = station["signal"].as_i64();
        // iwinfo counts in kilobits.
        client.rx_rate = station["rx"]["rate"].as_u64().map(|r| r * 1_000);
        client.tx_rate = station["tx"]["rate"].as_u64().map(|r| r * 1_000);
    }
    stations.len()
}
