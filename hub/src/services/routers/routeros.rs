use laravel::http::client::Client as HttpClient;
use serde_json::Value;

use super::http::send;
use super::{Interface, PollError, Reading, RouterSystem, Wan, client_entry, non_empty, normal_mac, sort_clients};

/// Read a MikroTik router through the RouterOS 7 REST API, where every value is a string...
pub async fn read(http: &HttpClient, base: &str, username: &str, password: &str) -> Result<Reading, PollError> {
    let router = Rest {
        http,
        base,
        username,
        password,
    };
    // Checked on its own first, so a wrong password costs one failed sign-in rather than a dozen.
    let resource = router.get("system/resource").await?.ok_or_else(|| {
        PollError::Other(
            "No REST API at this address. It needs RouterOS 7.1 or newer, with the www or www-ssl service on.".into(),
        )
    })?;

    let (identity, health, tracking, interfaces, addresses, routes, dns) = tokio::try_join!(
        router.get("system/identity"),
        router.get("system/health"),
        router.get("ip/firewall/connection/tracking"),
        router.get("interface"),
        router.get("ip/address"),
        router.get("ip/route"),
        router.get("ip/dns"),
    )?;
    // Which Wi-Fi table exists depends on the installed wireless package.
    let (leases, arp, wifi, wireless) = tokio::try_join!(
        router.get("ip/dhcp-server/lease"),
        router.get("ip/arp"),
        router.get("interface/wifi/registration-table"),
        router.get("interface/wireless/registration-table"),
    )?;
    let [
        identity,
        health,
        tracking,
        interfaces,
        addresses,
        routes,
        dns,
        leases,
        arp,
        wifi,
        wireless,
    ] = [
        identity, health, tracking, interfaces, addresses, routes, dns, leases, arp, wifi, wireless,
    ]
    .map(Option::unwrap_or_default);

    let wans = wans(&routes, &addresses, &dns);
    let is_wan = |name: &str| wans.iter().any(|w| w.device == name);
    let interfaces = interfaces_of(&interfaces, &addresses, &is_wan);

    let mut clients = Vec::new();
    for lease in list(&leases) {
        let Some(mac) = text(lease, "mac-address") else {
            continue;
        };
        let client = client_entry(&mut clients, &mac);
        client.ip = text(lease, "active-address").or_else(|| text(lease, "address"));
        client.hostname = text(lease, "host-name").or_else(|| text(lease, "comment"));
        client.lease_secs = text(lease, "expires-after").and_then(|t| duration(&t));
        client.online = Some(lease["status"] == "bound");
        client.dhcp = true;
    }
    for entry in list(&arp) {
        let (Some(mac), Some(interface)) = (text(entry, "mac-address"), text(entry, "interface")) else {
            continue;
        };
        if is_wan(&interface) {
            continue;
        }
        let client = client_entry(&mut clients, &mac);
        client.ip = client.ip.take().or_else(|| text(entry, "address"));
        client.hostname = client.hostname.take().or_else(|| text(entry, "comment"));
        client.interface = Some(interface);
        client.online = Some(client.online == Some(true) || flag(entry, "complete"));
    }
    for station in list(&wifi).iter().chain(list(&wireless)) {
        let Some(mac) = text(station, "mac-address") else {
            continue;
        };
        let client = client_entry(&mut clients, &mac);
        client.interface = text(station, "interface");
        client.online = Some(true);
        client.signal_dbm = text(station, "signal")
            .or_else(|| text(station, "signal-strength"))
            .and_then(|s| signal(&s));
        client.rx_rate = text(station, "rx-rate").and_then(|r| bit_rate(&r));
        client.tx_rate = text(station, "tx-rate").and_then(|r| bit_rate(&r));
    }
    sort_clients(&mut clients);

    let total = number(&resource, "total-memory");
    let free = number(&resource, "free-memory");
    Ok(Reading {
        system: RouterSystem {
            hostname: text(&identity, "name").unwrap_or_default(),
            model: text(&resource, "board-name").unwrap_or_default(),
            os: format!("RouterOS {}", text(&resource, "version").unwrap_or_default()),
            uptime_secs: text(&resource, "uptime").and_then(|t| duration(&t)),
            cpu_percent: text(&resource, "cpu-load").and_then(|l| l.parse().ok()),
            memory_total: total,
            memory_used: total.zip(free).map(|(total, free)| total.saturating_sub(free)),
            celsius: ["cpu-temperature", "temperature"]
                .iter()
                .find_map(|name| list(&health).iter().find(|h| h["name"] == *name))
                .and_then(|h| text(h, "value")?.parse().ok()),
            connections: number(&tracking, "total-entries"),
            connections_max: number(&tracking, "max-entries"),
            ..RouterSystem::default()
        },
        wans,
        interfaces,
        clients,
        ..Reading::default()
    })
}

struct Rest<'a> {
    http: &'a HttpClient,
    base: &'a str,
    username: &'a str,
    password: &'a str,
}

impl Rest<'_> {
    /// None when this router doesn't have the menu, such as Wi-Fi on a wired model.
    async fn get(&self, path: &str) -> Result<Option<Value>, PollError> {
        let response = send(
            self.http
                .get(format!("{}/rest/{path}", self.base))
                .basic_auth(self.username, self.password),
        )
        .await?;
        if response.status() == 401 {
            return Err(PollError::Auth);
        }
        if !response.successful() {
            return Ok(None);
        }
        response
            .json()
            .map(Some)
            .map_err(|_| PollError::Other("This doesn't look like RouterOS: its answer isn't JSON.".into()))
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().and_then(non_empty)
}

fn number(value: &Value, key: &str) -> Option<u64> {
    text(value, key)?.parse().ok()
}

fn flag(value: &Value, key: &str) -> bool {
    value[key] == "true" || value[key] == true
}

fn addresses_on(addresses: &Value, interface: &str) -> Vec<String> {
    list(addresses)
        .iter()
        .filter(|a| !flag(a, "disabled") && (a["interface"] == interface || a["actual-interface"] == interface))
        .filter_map(|a| text(a, "address"))
        .collect()
}

/// One WAN for each interface an active default route leaves by.
fn wans(routes: &Value, addresses: &Value, dns: &Value) -> Vec<Wan> {
    let servers: Vec<String> = ["servers", "dynamic-servers"]
        .iter()
        .filter_map(|key| text(dns, key))
        .flat_map(|s| s.split(',').filter_map(non_empty).collect::<Vec<_>>())
        .collect();

    let mut wans: Vec<Wan> = Vec::new();
    for route in list(routes) {
        if route["dst-address"] != "0.0.0.0/0" || !flag(route, "active") {
            continue;
        }
        // "192.168.1.1%ether1", or just the interface for PPPoE.
        let hop = text(route, "immediate-gw")
            .or_else(|| text(route, "gateway"))
            .unwrap_or_default();
        let (gateway, device) = match hop.split_once('%') {
            Some((gateway, device)) => (Some(gateway.to_string()), device.to_string()),
            None if hop.parse::<std::net::IpAddr>().is_ok() => continue,
            None => (None, hop),
        };
        if device.is_empty() || wans.iter().any(|w| w.device == device) {
            continue;
        }
        wans.push(Wan {
            name: device.clone(),
            addresses: addresses_on(addresses, &device),
            device,
            up: true,
            gateway,
            dns: servers.clone(),
            ..Wan::default()
        });
    }
    wans
}

fn interfaces_of(interfaces: &Value, addresses: &Value, is_wan: &dyn Fn(&str) -> bool) -> Vec<Interface> {
    let mut interfaces: Vec<Interface> = list(interfaces)
        .iter()
        .filter(|i| !flag(i, "disabled") && i["type"] != "loopback")
        .filter_map(|i| {
            let name = text(i, "name")?;
            Some(Interface {
                up: flag(i, "running"),
                mac: text(i, "mac-address").map(|m| normal_mac(&m)),
                addresses: addresses_on(addresses, &name),
                wireless: matches!(i["type"].as_str(), Some("wlan" | "wifi")),
                is_wan: is_wan(&name),
                rx_bytes: number(i, "rx-byte").unwrap_or_default(),
                tx_bytes: number(i, "tx-byte").unwrap_or_default(),
                name,
                ..Interface::default()
            })
        })
        .collect();
    interfaces.sort_by(|a, b| (!a.is_wan, !a.up, &a.name).cmp(&(!b.is_wan, !b.up, &b.name)));
    interfaces
}

/// Seconds in a RouterOS duration such as "1w2d3h4m5s".
fn duration(text: &str) -> Option<u64> {
    let mut total = 0;
    let mut digits = String::new();
    for c in text.chars() {
        let unit = match c {
            '0'..='9' => {
                digits.push(c);
                continue;
            }
            'w' => 604_800,
            'd' => 86_400,
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        total += digits.parse::<u64>().ok()?.checked_mul(unit)?;
        digits.clear();
    }
    digits.is_empty().then_some(total)
}

/// "-55" or "-55dBm@6Mbps".
fn signal(text: &str) -> Option<i64> {
    let end = text
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && *c == '-')))
        .map_or(text.len(), |(i, _)| i);
    text[..end].parse().ok()
}

/// "866.6Mbps-80MHz/2S/SGI" from the older wireless package, plain bits per second from the newer.
fn bit_rate(text: &str) -> Option<u64> {
    match text.split_once("Mbps") {
        Some((mbps, _)) => mbps.parse::<f64>().ok().map(|r| (r * 1_000_000.0) as u64),
        None => text.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::{bit_rate, duration, signal};

    #[test]
    fn routeros_values_are_parsed() {
        assert_eq!(duration("1w2d3h4m5s"), Some(788_645));
        assert_eq!(duration("9m3s"), Some(543));
        assert_eq!(duration("never"), None);
        assert_eq!(signal("-55dBm@6Mbps"), Some(-55));
        assert_eq!(signal("-49"), Some(-49));
        assert_eq!(bit_rate("866.6Mbps-80MHz/2S/SGI"), Some(866_600_000));
        assert_eq!(bit_rate("1200900000"), Some(1_200_900_000));
    }
}
