mod capture;
mod flows;
mod names;
mod netinfo;
mod owners;
mod packet;
mod report;
mod vitals;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use clap::Parser;
use sysinfo::System;
use wirepulse_protocol::{CaptureMode, DeviceInfo, Report, ReportAck, REPORT_PATH};

use crate::flows::Table;
use crate::report::Reporter;

/// Reports this device's network traffic, per application and per connection, to a WirePulse hub.
#[derive(Parser, Debug)]
#[command(name = "wirepulse-agent", version)]
struct Cli {
    /// Hub address, e.g. http://192.168.1.10:8000
    #[arg(short, long, env = "WIREPULSE_SERVER")]
    server: Option<String>,

    /// Agent key shown on the hub's "Add device" panel.
    #[arg(short, long, env = "WIREPULSE_KEY", hide_env_values = true)]
    key: Option<String>,

    /// Friendly name for this device on the dashboard (defaults to the hostname).
    #[arg(short, long, env = "WIREPULSE_NAME")]
    name: Option<String>,

    /// Capture only on these interfaces (repeatable). Defaults to every physical interface.
    #[arg(
        short,
        long = "interface",
        env = "WIREPULSE_INTERFACES",
        value_delimiter = ','
    )]
    interfaces: Vec<String>,

    /// Milliseconds between reports.
    #[arg(long, default_value_t = 1000)]
    interval_ms: u64,

    /// Where the device id is stored.
    #[arg(long, env = "WIREPULSE_ID_FILE")]
    id_file: Option<PathBuf>,

    /// Print reports as JSON instead of sending them.
    #[arg(long)]
    dry_run: bool,

    /// List capture interfaces and exit.
    #[arg(long)]
    list_interfaces: bool,

    /// Exit when the process with this id ends (the hub sets this for the agent it starts).
    #[arg(long, value_name = "PID")]
    exit_with_parent: Option<u32>,
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    #[cfg(feature = "tls")]
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    if cli.list_interfaces {
        return list_interfaces();
    }

    let target = if cli.dry_run {
        None
    } else {
        let server = cli
            .server
            .clone()
            .context("--server is required (or set WIREPULSE_SERVER)")?;
        let key = cli
            .key
            .clone()
            .context("--key is required (or set WIREPULSE_KEY)")?;
        Some((
            format!("{}{}", server.trim_end_matches('/'), REPORT_PATH),
            key,
        ))
    };

    let addresses = netinfo::local_addresses();
    let device = device_info(&cli, &addresses)?;
    log::info!(
        "wirepulse-agent {} on {} ({})",
        device.agent_version,
        device.hostname,
        device.id
    );

    let table = Arc::new(Mutex::new(Table::default()));
    let locals = Arc::new(RwLock::new(addresses));
    let opened = capture::start(table.clone(), locals.clone(), &cli.interfaces);
    let mode = if opened > 0 {
        CaptureMode::Full
    } else {
        log::warn!("no packet capture: reporting connections from the socket table only, without byte counts");
        CaptureMode::Sockets
    };

    let mut reporter = Reporter::new(table, locals, mode, device);
    let http: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into();

    let mut interval = Duration::from_millis(cli.interval_ms.clamp(250, 60_000));
    let mut failures = 0u32;
    let mut parent = cli
        .exit_with_parent
        .map(|pid| (sysinfo::Pid::from_u32(pid), System::new().ok()));
    loop {
        let started = Instant::now();
        if let Some((pid, Some(system))) = parent.as_mut() {
            system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[*pid]), true);
            if system.process(*pid).is_none() {
                log::info!("parent process {pid} ended, exiting");
                return Ok(());
            }
        }

        let report = reporter.tick();

        match &target {
            None => println!("{}", serde_json::to_string(&report)?),
            Some((url, key)) => match send(&http, url, key, &report) {
                Ok(ack) => {
                    if failures > 0 {
                        log::info!("hub reachable again");
                    }
                    failures = 0;
                    interval = Duration::from_millis(ack.interval_ms.clamp(250, 60_000));
                    reporter.want(ack.samples_wanted);
                }
                Err(err) => {
                    failures += 1;
                    if failures == 1 || failures.is_multiple_of(30) {
                        log::warn!("cannot reach hub: {err:#}");
                    }
                }
            },
        }

        thread::sleep(interval.saturating_sub(started.elapsed()));
    }
}

fn send(http: &ureq::Agent, url: &str, key: &str, report: &Report) -> Result<ReportAck> {
    let mut response = http
        .post(url)
        .header("Authorization", format!("Bearer {key}"))
        .header("Accept", "application/json")
        .send_json(report)?;
    let status = response.status();
    if !status.is_success() {
        let body = response.body_mut().read_to_string().unwrap_or_default();
        anyhow::bail!(
            "hub answered {status}: {}",
            body.chars().take(200).collect::<String>()
        );
    }
    Ok(response.body_mut().read_json::<ReportAck>()?)
}

fn device_info(
    cli: &Cli,
    addresses: &std::collections::HashSet<std::net::IpAddr>,
) -> Result<DeviceInfo> {
    Ok(DeviceInfo {
        id: device_id(cli.id_file.clone())?,
        hostname: System::host_name().unwrap_or_else(|_| "unknown".into()),
        name: cli.name.clone(),
        os: System::name().unwrap_or_else(|_| std::env::consts::OS.into()),
        os_version: System::long_os_version()
            .or_else(|_| System::os_version())
            .unwrap_or_default(),
        arch: std::env::consts::ARCH.into(),
        agent_version: env!("CARGO_PKG_VERSION").into(),
        addresses: report::public_addresses(addresses),
    })
}

/// A random id created on first run and kept, so the hub recognises the device across restarts.
fn device_id(path: Option<PathBuf>) -> Result<String> {
    let path = path.unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("wirepulse")
            .join("device-id")
    });
    if let Ok(id) = std::fs::read_to_string(&path) {
        let id = id.trim().to_string();
        if !id.is_empty() {
            return Ok(id);
        }
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("random id: {e}"))?;
    let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    if let Err(err) = std::fs::write(&path, &id) {
        log::warn!("cannot save device id to {}: {err}", path.display());
    }
    Ok(id)
}

fn list_interfaces() -> Result<()> {
    if !capture::pcap_available() {
        anyhow::bail!("Npcap is not installed: get it from https://npcap.com");
    }
    for device in
        pcap::Device::list().context("listing interfaces (is libpcap / Npcap installed?)")?
    {
        let addrs: Vec<String> = device
            .addresses
            .iter()
            .map(|a| a.addr.to_string())
            .collect();
        println!(
            "{:<40} {:<45} {}",
            device.name,
            device.desc.unwrap_or_default(),
            addrs.join(", ")
        );
    }
    Ok(())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
