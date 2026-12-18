//! Reverse DNS lookups for addresses that no DNS answer, SNI or Host header named.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::flows::SharedTable;

const WORKERS: usize = 2;

pub struct Resolver {
    queue: SyncSender<IpAddr>,
    asked: HashSet<IpAddr>,
}

impl Resolver {
    pub fn start(table: SharedTable) -> Self {
        let (queue, jobs) = mpsc::sync_channel(512);
        let jobs = Arc::new(Mutex::new(jobs));
        for n in 0..WORKERS {
            let jobs = jobs.clone();
            let table = table.clone();
            thread::Builder::new()
                .name(format!("resolver-{n}"))
                .spawn(move || work(jobs, table))
                .expect("spawn resolver");
        }
        Self {
            queue,
            asked: HashSet::new(),
        }
    }

    /// Queue a lookup once per address; drops the request when the queue is full.
    pub fn request(&mut self, ip: IpAddr) {
        if self.asked.len() > 50_000 {
            self.asked.clear();
        }
        if !self.asked.insert(ip) {
            return;
        }
        if let Err(TrySendError::Full(ip)) = self.queue.try_send(ip) {
            self.asked.remove(&ip);
        }
    }
}

fn work(jobs: Arc<Mutex<Receiver<IpAddr>>>, table: SharedTable) {
    loop {
        let next = match jobs.lock() {
            Ok(rx) => rx.recv(),
            Err(_) => return,
        };
        let Ok(ip) = next else { return };
        if let Ok(name) = dns_lookup::lookup_addr(&ip) {
            if name != ip.to_string() {
                table
                    .lock()
                    .expect("table lock")
                    .names
                    .entry(ip)
                    .or_insert(name);
            }
        }
    }
}
