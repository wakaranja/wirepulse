use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use laravel::container::singleton;
use laravel::prelude::*;
use laravel::task;
use serde::Serialize;

use super::http::{self, Http};
use super::{PollError, Reading, openwrt, routeros, snmp};
use crate::models::{NetworkRouter, RouterKind};
use crate::support::now_ms;

const HISTORY_POINTS: usize = 120;
/// Wait longer after a failure, so a wrong password doesn't hammer the router.
const RETRY_AFTER_MS: u64 = 30_000;
const CONCURRENT_POLLS: usize = 8;

/// The latest reading from every router the hub polls, kept in memory like the live map.
pub struct RouterMonitor {
    http: Http,
    states: Mutex<HashMap<u64, RouterState>>,
}

#[derive(Clone, Default, Serialize)]
pub struct RouterState {
    /// When the last successful poll finished.
    pub read_ms: Option<u64>,
    pub tried_ms: Option<u64>,
    pub error: Option<String>,
    pub reading: Option<Reading>,
    /// Internet traffic, oldest first.
    pub history: VecDeque<HistoryPoint>,
    #[serde(skip)]
    session: Option<String>,
}

#[derive(Clone, Copy, Serialize)]
pub struct HistoryPoint {
    pub ts_ms: u64,
    pub rx_bps: u64,
    pub tx_bps: u64,
}

#[singleton]
async fn router_monitor() -> laravel::Result<RouterMonitor> {
    Ok(RouterMonitor {
        http: Http::new(),
        states: Mutex::default(),
    })
}

/// Tick: read every router that is due.
pub async fn poll(monitor: Inject<RouterMonitor>) -> laravel::Result<()> {
    let routers = NetworkRouter::all().await?;
    let ids: HashSet<u64> = routers.iter().map(|r| r.id).collect();
    let now = now_ms();
    let due: Vec<NetworkRouter> = {
        let mut states = monitor.states.lock().expect("routers lock");
        states.retain(|id, _| ids.contains(id));
        routers
            .into_iter()
            .filter(|r| states.get(&r.id).is_none_or(|s| s.is_due(now)))
            .collect()
    };

    let monitor = &monitor;
    task::map(due, CONCURRENT_POLLS, async |router| {
        monitor.read(&router).await;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok(())
}

impl RouterMonitor {
    pub fn state(&self, id: u64) -> RouterState {
        let states = self.states.lock().expect("routers lock");
        states.get(&id).cloned().unwrap_or_default()
    }

    pub fn forget(&self, id: u64) {
        self.states.lock().expect("routers lock").remove(&id);
    }

    /// Poll one router now and keep what it said.
    pub async fn read(&self, router: &NetworkRouter) {
        let mut session = self.state(router.id).session;
        let result = task::timeout(8.seconds(), self.fetch(router, &mut session))
            .await
            .unwrap_or(Err(PollError::Timeout));

        let mut states = self.states.lock().expect("routers lock");
        let state = states.entry(router.id).or_default();
        state.session = session;
        state.record(result, now_ms());
    }

    async fn fetch(&self, router: &NetworkRouter, session: &mut Option<String>) -> Result<Reading, PollError> {
        let client = self.http.client(router.accept_invalid_certs);
        let username = router.username.as_deref().unwrap_or_default();
        match router.kind {
            RouterKind::Openwrt => openwrt::read(client, &router.address, username, &router.secret, session).await,
            RouterKind::Routeros => routeros::read(client, &router.address, username, &router.secret).await,
            RouterKind::Snmp => snmp::read(&router.address, &router.secret).await,
        }
    }
}

/// The form of an address the adapters expect, or None when it isn't one.
pub fn normal_address(kind: RouterKind, address: &str) -> Option<String> {
    match kind {
        RouterKind::Snmp => snmp::target(address),
        RouterKind::Openwrt | RouterKind::Routeros => http::base_url(address),
    }
}

impl RouterState {
    fn is_due(&self, now: u64) -> bool {
        let wait = if self.error.is_some() { RETRY_AFTER_MS } else { 0 };
        self.tried_ms.is_none_or(|tried| now.saturating_sub(tried) >= wait)
    }

    fn record(&mut self, result: Result<Reading, PollError>, now: u64) {
        self.tried_ms = Some(now);
        match result {
            Ok(mut reading) => {
                if let Some((previous, then)) = self.reading.as_ref().zip(self.read_ms) {
                    compare(&mut reading, previous, now.saturating_sub(then));
                    self.remember_traffic(&reading, now);
                }
                self.reading = Some(reading);
                self.read_ms = Some(now);
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn remember_traffic(&mut self, reading: &Reading, now: u64) {
        if !reading.interfaces.iter().any(|i| i.is_wan) {
            return;
        }
        let wans = || reading.interfaces.iter().filter(|i| i.is_wan);
        self.history.push_back(HistoryPoint {
            ts_ms: now,
            rx_bps: wans().map(|i| i.rx_bps).sum(),
            tx_bps: wans().map(|i| i.tx_bps).sum(),
        });
        while self.history.len() > HISTORY_POINTS {
            self.history.pop_front();
        }
    }
}

/// Fill in what only shows between two polls: traffic rates and, on OpenWrt, CPU use.
fn compare(reading: &mut Reading, previous: &Reading, elapsed_ms: u64) {
    if elapsed_ms == 0 {
        return;
    }
    // A counter that went down was reset by a reboot or wrapped around.
    let per_second = |now: u64, then: u64| now.saturating_sub(then).saturating_mul(1_000) / elapsed_ms;
    for interface in &mut reading.interfaces {
        if let Some(before) = previous.interfaces.iter().find(|i| i.name == interface.name) {
            interface.rx_bps = per_second(interface.rx_bytes, before.rx_bytes);
            interface.tx_bps = per_second(interface.tx_bytes, before.tx_bytes);
        }
    }
    if let Some(((busy, total), (busy_before, total_before))) = reading.system.cpu_ticks.zip(previous.system.cpu_ticks)
        && total > total_before
    {
        let share = busy.saturating_sub(busy_before) as f64 / (total - total_before) as f64;
        reading.system.cpu_percent = Some((share * 100.0).min(100.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::routers::Interface;

    fn reading(rx_bytes: u64, cpu_ticks: (u64, u64)) -> Reading {
        let mut reading = Reading {
            interfaces: vec![Interface {
                name: "wan".into(),
                is_wan: true,
                rx_bytes,
                ..Interface::default()
            }],
            ..Reading::default()
        };
        reading.system.cpu_ticks = Some(cpu_ticks);
        reading
    }

    #[test]
    fn rates_come_from_two_polls_and_survive_a_reboot() {
        let mut state = RouterState::default();
        state.record(Ok(reading(1_000, (10, 100))), 10_000);
        assert!(state.history.is_empty());

        state.record(Ok(reading(11_000, (35, 200))), 15_000);
        let latest = state.reading.as_ref().unwrap();
        assert_eq!(latest.interfaces[0].rx_bps, 2_000);
        assert_eq!(latest.system.cpu_percent, Some(25.0));
        assert_eq!(state.history[0].rx_bps, 2_000);

        state.record(Ok(reading(50, (1, 10))), 20_000);
        let latest = state.reading.as_ref().unwrap();
        assert_eq!(latest.interfaces[0].rx_bps, 0);
        assert_eq!(latest.system.cpu_percent, None);
    }

    #[test]
    fn a_failure_keeps_the_last_reading_and_waits_before_retrying() {
        let mut state = RouterState::default();
        state.record(Ok(reading(1_000, (10, 100))), 10_000);
        state.record(Err(PollError::Auth), 15_000);

        assert!(state.reading.is_some());
        assert!(state.error.is_some());
        assert!(!state.is_due(20_000));
        assert!(state.is_due(45_000));
    }
}
