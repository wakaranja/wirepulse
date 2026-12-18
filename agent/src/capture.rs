//! Packet capture threads, one per interface.

use std::thread;
use std::time::Duration;

use pcap::{Capture, Device};

use crate::flows::{LocalAddrs, SharedTable};
use crate::{now_ms, packet};

const SNAPLEN: i32 = 2048;

/// Interface name prefixes skipped by default: loopback, containers, VMs and VPN tunnels,
/// whose traffic is already counted on the physical interface.
const SKIPPED_PREFIXES: [&str; 16] = [
    "lo",
    "docker",
    "veth",
    "br-",
    "virbr",
    "vmnet",
    "vboxnet",
    "cni",
    "flannel",
    "tailscale",
    "utun",
    "wg",
    "tun",
    "awdl",
    "llw",
    "anpi",
];

pub fn start(table: SharedTable, locals: LocalAddrs, wanted: &[String]) -> usize {
    if !pcap_available() {
        log::warn!("Npcap is not installed: install it from https://npcap.com to count bytes");
        return 0;
    }
    let devices = match Device::list() {
        Ok(devices) => devices,
        Err(err) => {
            log::warn!("cannot list capture devices ({err}); install libpcap / Npcap and run with admin rights");
            return 0;
        }
    };

    let chosen: Vec<Device> = devices
        .into_iter()
        .filter(|d| {
            if !wanted.is_empty() {
                return wanted
                    .iter()
                    .any(|w| w == &d.name || d.desc.as_deref() == Some(w.as_str()));
            }
            is_default_candidate(d)
        })
        .collect();

    let mut opened = 0;
    for device in chosen {
        let name = device.name.clone();
        let label = device.desc.clone().unwrap_or_else(|| name.clone());
        let capture = Capture::from_device(device).and_then(|c| {
            c.promisc(false)
                .snaplen(SNAPLEN)
                .timeout(500)
                .immediate_mode(true)
                .open()
        });
        let mut capture = match capture {
            Ok(capture) => capture,
            Err(err) => {
                log::warn!("cannot capture on {label}: {err}");
                continue;
            }
        };
        if let Err(err) = capture.filter("ip or ip6", true) {
            log::debug!("no BPF filter on {label}: {err}");
        }

        let linktype = capture.get_datalink().0;
        let table = table.clone();
        let locals = locals.clone();
        log::info!("capturing on {label} (linktype {linktype})");
        opened += 1;

        thread::Builder::new()
            .name(format!("capture-{name}"))
            .spawn(move || loop {
                match capture.next_packet() {
                    Ok(pkt) => {
                        let Some(ip) = packet::ip_payload(linktype, pkt.data) else {
                            continue;
                        };
                        let Some(parsed) = packet::parse(ip) else {
                            continue;
                        };
                        if parsed.src.is_loopback() && parsed.dst.is_loopback() {
                            continue;
                        }
                        let locals = locals.read().expect("locals lock");
                        let mut table = table.lock().expect("table lock");
                        table.record(&parsed, pkt.header.len as u64, &locals, now_ms());
                    }
                    Err(pcap::Error::TimeoutExpired) => {}
                    Err(err) => {
                        log::warn!("capture on {label} stopped: {err}");
                        thread::sleep(Duration::from_secs(5));
                        break;
                    }
                }
            })
            .expect("spawn capture thread");
    }
    opened
}

fn is_default_candidate(device: &Device) -> bool {
    if device.flags.is_loopback() || device.addresses.is_empty() {
        return false;
    }
    if device.name == "any" {
        return false;
    }
    let name = device.name.to_ascii_lowercase();
    if SKIPPED_PREFIXES.iter().any(|p| name.starts_with(p)) {
        return false;
    }
    let desc = device.desc.clone().unwrap_or_default().to_ascii_lowercase();
    !(desc.contains("loopback")
        || desc.contains("virtual")
        || desc.contains("hyper-v")
        || desc.contains("vpn"))
}

/// Npcap puts wpcap.dll in System32\Npcap and the agent loads it lazily, so point the DLL search
/// there and check it loads before the first pcap call. Without Npcap the agent still runs...
#[cfg(windows)]
pub fn pcap_available() -> bool {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetDllDirectoryW(path: *const u16) -> i32;
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
    }

    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let dir: Vec<u16> = std::ffi::OsStr::new(&format!(r"{root}\System32\Npcap"))
        .encode_wide()
        .chain([0])
        .collect();
    let dll: Vec<u16> = "wpcap.dll".encode_utf16().chain([0]).collect();
    unsafe {
        SetDllDirectoryW(dir.as_ptr());
        !LoadLibraryW(dll.as_ptr()).is_null()
    }
}

#[cfg(not(windows))]
pub fn pcap_available() -> bool {
    true
}
