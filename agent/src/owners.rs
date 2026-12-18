//! Maps sockets to the processes that own them.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use wirepulse_protocol::Transport;

pub struct Owner {
    pub pid: Option<u32>,
    pub name: String,
    pub exe: Option<String>,
}

/// One TCP socket from the OS table, used to find connections when packets can't be captured.
pub struct TcpSocket {
    pub local_ip: IpAddr,
    pub local_port: u16,
    pub remote_ip: IpAddr,
    pub remote_port: u16,
    pub state: TcpState,
}

pub struct Owners {
    system: Option<System>,
    tcp_exact: HashMap<(u16, IpAddr, u16), (Vec<u32>, TcpState)>,
    tcp_listen: HashMap<u16, Vec<u32>>,
    udp: HashMap<u16, Vec<u32>>,
    pub listening_tcp: HashSet<u16>,
    pub tcp_sockets: Vec<TcpSocket>,
    ticks: u64,
}

impl Owners {
    pub fn new() -> Self {
        Self {
            system: System::new().ok(),
            tcp_exact: HashMap::new(),
            tcp_listen: HashMap::new(),
            udp: HashMap::new(),
            listening_tcp: HashSet::new(),
            tcp_sockets: Vec::new(),
            ticks: 0,
        }
    }

    /// Processes running on the device, as of the last process-list read.
    pub fn process_count(&self) -> u32 {
        self.system
            .as_ref()
            .map_or(0, |s| s.processes().len() as u32)
    }

    /// Re-read the socket table, and the process list every other call.
    pub fn refresh(&mut self) {
        if self.ticks.is_multiple_of(2) {
            if let Some(system) = self.system.as_mut() {
                system.refresh_processes_specifics(
                    ProcessesToUpdate::All,
                    true,
                    ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
                );
            }
        }
        self.ticks += 1;

        self.tcp_exact.clear();
        self.tcp_listen.clear();
        self.udp.clear();
        self.listening_tcp.clear();
        self.tcp_sockets.clear();

        let af = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
        let proto = ProtocolFlags::TCP | ProtocolFlags::UDP;
        let sockets = match netstat2::get_sockets_info(af, proto) {
            Ok(sockets) => sockets,
            Err(err) => {
                log::debug!("socket table unavailable: {err}");
                return;
            }
        };

        for socket in sockets {
            match socket.protocol_socket_info {
                ProtocolSocketInfo::Tcp(tcp) => {
                    if tcp.state == TcpState::Listen {
                        self.listening_tcp.insert(tcp.local_port);
                        self.tcp_listen
                            .entry(tcp.local_port)
                            .or_default()
                            .extend(&socket.associated_pids);
                        continue;
                    }
                    self.tcp_exact.insert(
                        (tcp.local_port, unmap(tcp.remote_addr), tcp.remote_port),
                        (socket.associated_pids.clone(), tcp.state),
                    );
                    self.tcp_sockets.push(TcpSocket {
                        local_ip: unmap(tcp.local_addr),
                        local_port: tcp.local_port,
                        remote_ip: unmap(tcp.remote_addr),
                        remote_port: tcp.remote_port,
                        state: tcp.state,
                    });
                }
                ProtocolSocketInfo::Udp(udp) => {
                    self.udp
                        .entry(udp.local_port)
                        .or_default()
                        .extend(&socket.associated_pids);
                }
            }
        }
    }

    pub fn tcp_state(
        &self,
        local_port: u16,
        remote_ip: IpAddr,
        remote_port: u16,
    ) -> Option<TcpState> {
        self.tcp_exact
            .get(&(local_port, remote_ip, remote_port))
            .map(|(_, state)| *state)
    }

    pub fn lookup(
        &mut self,
        transport: Transport,
        local_port: u16,
        remote_ip: IpAddr,
        remote_port: u16,
    ) -> Owner {
        let pids = match transport {
            Transport::Tcp => self
                .tcp_exact
                .get(&(local_port, remote_ip, remote_port))
                .map(|(pids, _)| pids)
                .filter(|pids| !pids.is_empty())
                .or_else(|| self.tcp_listen.get(&local_port)),
            Transport::Udp => self.udp.get(&local_port),
        };

        let Some(pid) = pids.and_then(|pids| pids.first().copied()) else {
            return Owner {
                pid: None,
                name: "unknown".into(),
                exe: None,
            };
        };
        self.describe(pid)
    }

    fn describe(&mut self, pid: u32) -> Owner {
        let pid_ = Pid::from_u32(pid);
        if let Some(system) = self.system.as_mut() {
            if system.process(pid_).is_none() {
                system.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid_]),
                    false,
                    ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
                );
            }
        }
        let process = self.system.as_ref().and_then(|s| s.process(pid_));
        match process {
            Some(process) => Owner {
                pid: Some(pid),
                name: clean_name(&process.name().to_string_lossy()),
                exe: process.exe().map(|p| p.display().to_string()),
            },
            None => Owner {
                pid: Some(pid),
                name: format!("pid {pid}"),
                exe: None,
            },
        }
    }
}

fn unmap(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        _ => ip,
    }
}

fn clean_name(name: &str) -> String {
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name)
        .to_string()
}
