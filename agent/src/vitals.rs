//! CPU, memory, temperatures, disks and battery: how the device itself is doing.
//!
//! CPU and memory are read every report. Sensors are read every 5 reports and disks every 30,
//! since they change slowly and reading them costs more.

use sysinfo::{Components, CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};
use wirepulse_protocol::{BatteryStat, DiskStat, SystemStats, TemperatureReading};

const SENSORS_EVERY: u64 = 5;
const DISKS_EVERY: u64 = 30;
const MAX_SENSORS: usize = 16;
const MAX_DISKS: usize = 16;

/// File systems that are not storage a person would care about: snap images, container layers,
/// memory-backed and kernel file systems.
const SKIP_FILE_SYSTEMS: &[&str] = &[
    "squashfs",
    "overlay",
    "tmpfs",
    "devtmpfs",
    "ramfs",
    "proc",
    "sysfs",
    "cgroup",
    "cgroup2",
    "autofs",
    "fuse.portal",
    "nsfs",
    "tracefs",
    "efivarfs",
];

pub struct Vitals {
    system: Option<System>,
    components: Option<Components>,
    disks: Option<Disks>,
    cpu_brand: String,
    cpu_physical_cores: Option<u32>,
    kernel_version: String,
    ticks: u64,
    last_disks: Vec<DiskStat>,
    last_temperatures: Vec<TemperatureReading>,
}

impl Vitals {
    pub fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything());
        let system = System::new_with_specifics(refresh).ok();
        let cpu_brand = system
            .as_ref()
            .and_then(|s| s.cpus().first())
            .map(|cpu| cpu.brand().trim().to_string())
            .unwrap_or_default();
        Self {
            system,
            components: Components::new_with_refreshed_list().ok(),
            disks: Disks::new_with_refreshed_list().ok(),
            cpu_brand,
            cpu_physical_cores: System::physical_core_count().ok().map(|n| n as u32),
            kernel_version: System::kernel_long_version()
                .or_else(|_| System::kernel_version())
                .unwrap_or_default(),
            ticks: 0,
            last_disks: Vec::new(),
            last_temperatures: Vec::new(),
        }
    }

    pub fn read(&mut self, process_count: u32) -> Option<SystemStats> {
        let first = self.ticks == 0;
        self.ticks += 1;

        let system = self.system.as_mut()?;
        system.refresh_cpu_specifics(CpuRefreshKind::everything());
        system.refresh_memory();

        if first || self.ticks.is_multiple_of(SENSORS_EVERY) {
            self.last_temperatures = self.read_temperatures();
        }
        if first || self.ticks.is_multiple_of(DISKS_EVERY) {
            self.last_disks = self.read_disks();
        }

        let system = self.system.as_ref()?;
        let cpus = system.cpus();
        Some(SystemStats {
            cpu_brand: self.cpu_brand.clone(),
            cpu_physical_cores: self.cpu_physical_cores,
            cpu_logical_cores: cpus.len() as u32,
            cpu_frequency_mhz: cpus.first().map(|c| c.frequency()).unwrap_or(0),
            cpu_usage: finite(system.global_cpu_usage()),
            cpu_per_core: cpus.iter().map(|c| finite(c.usage())).collect(),
            load_average: load_average(),
            memory_total: system.total_memory(),
            memory_used: system.used_memory(),
            swap_total: system.total_swap(),
            swap_used: system.used_swap(),
            uptime_secs: System::uptime().unwrap_or(0),
            boot_time_secs: System::boot_time().unwrap_or(0),
            kernel_version: self.kernel_version.clone(),
            process_count,
            disks: self.last_disks.clone(),
            cpu_celsius: cpu_temperature(&self.last_temperatures),
            temperatures: self.last_temperatures.clone(),
            battery: battery(),
        })
    }

    fn read_temperatures(&mut self) -> Vec<TemperatureReading> {
        let Some(components) = self.components.as_mut() else {
            return Vec::new();
        };
        components.refresh(true);
        let mut readings: Vec<TemperatureReading> = components
            .iter()
            .filter_map(|c| {
                let celsius = c
                    .temperature()
                    .filter(|t| t.is_finite() && *t > 0.0 && *t < 150.0)?;
                Some(TemperatureReading {
                    label: c.label().to_string(),
                    celsius,
                    critical_celsius: c.critical().filter(|t| t.is_finite() && *t > 0.0),
                })
            })
            .collect();
        readings.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        readings.truncate(MAX_SENSORS);
        readings
    }

    fn read_disks(&mut self) -> Vec<DiskStat> {
        let Some(disks) = self.disks.as_mut() else {
            return Vec::new();
        };
        disks.refresh(true);
        let mut seen = std::collections::HashSet::new();
        let mut list: Vec<DiskStat> = disks
            .iter()
            .filter(|d| d.total_space() > 0)
            .filter(|d| {
                let fs = d.file_system().to_string_lossy();
                !SKIP_FILE_SYSTEMS.contains(&fs.as_ref())
            })
            .map(|d| DiskStat {
                name: d.name().to_string_lossy().into_owned(),
                mount_point: d.mount_point().display().to_string(),
                file_system: d.file_system().to_string_lossy().into_owned(),
                kind: d.kind().to_string().to_lowercase(),
                total_bytes: d.total_space(),
                available_bytes: d.available_space(),
                removable: d.is_removable(),
            })
            .collect();
        // One partition mounted in several places (bind mounts) shows once, at its shortest path.
        list.sort_by_key(|d| d.mount_point.len());
        list.retain(|d| seen.insert((d.name.clone(), d.total_bytes)));
        list.sort_by_key(|d| std::cmp::Reverse(d.total_bytes));
        list.truncate(MAX_DISKS);
        list
    }
}

/// Sensor labels that name the CPU as a whole, best first: Intel package, AMD die and control
/// temperatures, Apple and Windows CPU sensors.
const CPU_SENSORS: &[&str] = &[
    "package id",
    "tdie",
    "tctl",
    "cpu die",
    "cpu package",
    "cpu",
];

fn cpu_temperature(readings: &[TemperatureReading]) -> Option<f32> {
    for wanted in CPU_SENSORS {
        if let Some(r) = readings
            .iter()
            .find(|r| r.label.to_lowercase().contains(wanted))
        {
            return Some(r.celsius);
        }
    }
    // Then the hottest sensor that reports a critical point: those are real chips, not spare inputs.
    readings
        .iter()
        .find(|r| r.critical_celsius.is_some())
        .or_else(|| readings.first())
        .map(|r| r.celsius)
}

fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

#[cfg(not(windows))]
fn load_average() -> Option<[f64; 3]> {
    System::load_average()
        .ok()
        .map(|l| [l.one, l.five, l.fifteen])
}

#[cfg(windows)]
fn load_average() -> Option<[f64; 3]> {
    None
}

/// The first battery the kernel lists, read from sysfs.
#[cfg(target_os = "linux")]
fn battery() -> Option<BatteryStat> {
    let entries = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let read = |name: &str| {
            std::fs::read_to_string(path.join(name))
                .ok()
                .map(|s| s.trim().to_string())
        };
        if read("type").as_deref() != Some("Battery") {
            continue;
        }
        if read("scope").as_deref() == Some("Device") {
            continue; // A wireless mouse or keyboard, not this computer's battery.
        }
        let percent = read("capacity").and_then(|c| c.parse::<f32>().ok())?;
        let state = match read("status").unwrap_or_default().to_lowercase().as_str() {
            "charging" => "charging",
            "discharging" => "discharging",
            "full" => "full",
            "not charging" => "full",
            _ => "unknown",
        };
        return Some(BatteryStat {
            percent: percent.clamp(0.0, 100.0),
            state: state.to_string(),
        });
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn battery() -> Option<BatteryStat> {
    None
}
