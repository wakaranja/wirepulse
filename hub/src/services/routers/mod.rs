//! Reads routers over the network: system health, interfaces, WAN, Wi-Fi and connected clients.
//! Every call is read-only. One adapter per router interface fills in the same [`Reading`].

pub mod gateway;
mod http;
pub mod monitor;
mod openwrt;
mod routeros;
mod snmp;

use std::net::Ipv4Addr;

use serde::Serialize;

pub use monitor::{RouterMonitor, poll};

/// What one poll of a router found. Anything the router doesn't offer stays empty.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Reading {
    pub system: RouterSystem,
    pub wans: Vec<Wan>,
    pub interfaces: Vec<Interface>,
    pub wifi: Vec<WifiNetwork>,
    pub clients: Vec<Client>,
    /// Parts the router refused or doesn't have, in words for the page.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RouterSystem {
    pub hostname: String,
    pub model: String,
    pub os: String,
    pub uptime_secs: Option<u64>,
    pub cpu_percent: Option<f64>,
    pub load_average: Option<[f64; 3]>,
    pub memory_total: Option<u64>,
    pub memory_used: Option<u64>,
    pub celsius: Option<f64>,
    pub connections: Option<u64>,
    pub connections_max: Option<u64>,
    /// Running CPU counters (busy, total), for routers that don't give a percentage.
    #[serde(skip)]
    pub cpu_ticks: Option<(u64, u64)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Wan {
    pub name: String,
    pub device: String,
    pub up: bool,
    pub proto: Option<String>,
    pub addresses: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    pub uptime_secs: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Interface {
    pub name: String,
    pub up: bool,
    pub mac: Option<String>,
    pub addresses: Vec<String>,
    pub speed_mbps: Option<u64>,
    pub wireless: bool,
    pub is_wan: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// Bytes per second since the previous poll.
    pub rx_bps: u64,
    pub tx_bps: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct WifiNetwork {
    pub device: String,
    pub ssid: Option<String>,
    pub channel: Option<u64>,
    pub frequency_mhz: Option<u64>,
    pub clients: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Client {
    pub mac: String,
    pub ip: Option<String>,
    pub hostname: Option<String>,
    pub interface: Option<String>,
    /// Whether the router sees it now. None when the router can't tell.
    pub online: Option<bool>,
    /// Address handed out by the router's DHCP server.
    pub dhcp: bool,
    pub lease_secs: Option<u64>,
    pub signal_dbm: Option<i64>,
    /// Wi-Fi link rates as the router measures them, in bits per second.
    pub rx_rate: Option<u64>,
    pub tx_rate: Option<u64>,
}

#[derive(Debug, thiserror::Error)]
pub enum PollError {
    #[error("The router didn't answer. Check the address, and that the hub can reach it.")]
    Unreachable,
    #[error("The router took too long to answer.")]
    Timeout,
    #[error("The router uses a certificate the hub doesn't trust. Turn on \"Accept a self-signed certificate\".")]
    Certificate,
    #[error("The router refused the username or password.")]
    Auth,
    #[error("The router redirects to {0}. Use that address instead.")]
    Redirect(String),
    #[error("{0}")]
    Other(String),
}

/// Uppercase, colon-separated, so the same client matches across tables.
fn normal_mac(mac: &str) -> String {
    mac.trim().replace('-', ":").to_ascii_uppercase()
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text != "*" && text != "?").then(|| text.to_string())
}

/// The entry for a client, added if it isn't there yet.
fn client_entry<'a>(clients: &'a mut Vec<Client>, mac: &str) -> &'a mut Client {
    let mac = normal_mac(mac);
    let index = clients.iter().position(|c| c.mac == mac).unwrap_or_else(|| {
        clients.push(Client {
            mac,
            ..Client::default()
        });
        clients.len() - 1
    });
    &mut clients[index]
}

/// Connected first, then by address.
fn sort_clients(clients: &mut [Client]) {
    clients.sort_by_key(|c| {
        let ip = c.ip.as_deref().and_then(|ip| ip.parse::<Ipv4Addr>().ok());
        (c.online != Some(true), ip.is_none(), ip, c.mac.clone())
    });
}

fn in_subnet(ip: Ipv4Addr, network: Ipv4Addr, prefix: u32) -> bool {
    let mask = u32::MAX.checked_shl(32 - prefix.min(32)).unwrap_or(0);
    u32::from(ip) & mask == u32::from(network) & mask
}
