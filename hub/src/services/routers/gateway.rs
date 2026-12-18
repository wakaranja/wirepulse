use std::net::Ipv4Addr;

use laravel::http::client::{Client, Response, reqwest};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::RouterKind;

/// The router this machine reaches the internet through, and how the hub could read it.
#[derive(Serialize)]
pub struct Gateway {
    pub ip: Ipv4Addr,
    pub address: String,
    /// None when neither OpenWrt nor RouterOS answered. SNMP can't be told without its community.
    pub kind: Option<RouterKind>,
    /// What its web page calls itself.
    pub server: Option<String>,
}

/// Look at the default gateway without signing in to it.
pub async fn detect() -> Option<Gateway> {
    let ip = default_gateway(&tokio::fs::read_to_string("/proc/net/route").await.ok()?)?;
    let http = Client::new()
        .timeout(3.seconds())
        .connect_timeout(2.seconds())
        .user_agent("WirePulse")
        .configure_transport(|transport| {
            // Nothing secret is sent here, so any certificate will do.
            transport
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .danger_accept_invalid_certs(true)
        });

    let mut server = None;
    for scheme in ["http", "https"] {
        let address = format!("{scheme}://{ip}");
        let ubus = http.post(format!("{address}/ubus")).json(json!([{
            "jsonrpc": "2.0", "id": 1, "method": "list", "params": ["00000000000000000000000000000000", "session"]
        }]));
        let (ubus, rest) = tokio::join!(ubus, http.get(format!("{address}/rest/system/resource")));
        let (ubus, rest) = (ubus.ok(), rest.ok());

        let kind = if ubus.as_ref().is_some_and(is_ubus) {
            Some(RouterKind::Openwrt)
        } else if rest.as_ref().is_some_and(is_routeros) {
            Some(RouterKind::Routeros)
        } else {
            None
        };
        server = server.or_else(|| {
            let name = ubus.as_ref().or(rest.as_ref())?.header("server")?;
            Some(name.chars().take(80).collect())
        });
        if kind.is_some() {
            return Some(Gateway {
                ip,
                address,
                kind,
                server,
            });
        }
    }

    Some(Gateway {
        ip,
        address: format!("http://{ip}"),
        kind: None,
        server,
    })
}

fn is_ubus(response: &Response) -> bool {
    response.json::<Value>().is_ok_and(|body| body[0]["jsonrpc"] == "2.0")
}

fn is_routeros(response: &Response) -> bool {
    response.status() == 401 && response.json::<Value>().is_ok_and(|body| body["error"] == 401)
}

/// The gateway of the preferred default route, from Linux's hexadecimal route table.
fn default_gateway(routes: &str) -> Option<Ipv4Addr> {
    routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (destination, gateway, metric, mask) =
                (*fields.get(1)?, *fields.get(2)?, *fields.get(6)?, *fields.get(7)?);
            if destination != "00000000" || mask != "00000000" || gateway == "00000000" {
                return None;
            }
            let ip = Ipv4Addr::from(u32::from_str_radix(gateway, 16).ok()?.to_ne_bytes());
            Some((metric.parse::<u32>().ok()?, ip))
        })
        .min_by_key(|(metric, _)| *metric)
        .map(|(_, ip)| ip)
}

#[cfg(test)]
mod tests {
    use super::default_gateway;

    #[test]
    #[cfg(target_endian = "little")]
    fn the_preferred_default_route_wins() {
        let routes = "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\n\
            wlan0 00000000 0100000A 0003 0 0 600 00000000 0 0 0\n\
            eth0 00000000 0101A8C0 0003 0 0 100 00000000 0 0 0\n\
            eth0 0001A8C0 00000000 0001 0 0 100 00FFFFFF 0 0 0\n";
        assert_eq!(default_gateway(routes), Some([192, 168, 1, 1].into()));
        assert_eq!(default_gateway("Iface\n"), None);
    }
}
