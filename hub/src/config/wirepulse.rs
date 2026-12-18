use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct WirePulse {
    /// Shared secret every agent sends as a bearer token.
    #[env("WIREPULSE_AGENT_KEY", required)]
    pub agent_key: String,

    /// Seconds without a report before a device counts as offline.
    #[env("WIREPULSE_OFFLINE_AFTER", default = 10)]
    pub offline_after: u64,

    /// Hostnames and addresses the dashboard answers on, comma separated. Unset answers on any
    /// host, which suits a hub reached by LAN IP, hostname and Tailscale name alike.
    #[env("WIREPULSE_HOSTS")]
    pub hosts: Option<String>,

    /// The agent the hub runs on its own machine: unset finds `wirepulse-agent` next to the hub,
    /// a path points at a specific binary, and `off` turns it off.
    #[env("WIREPULSE_LOCAL_AGENT")]
    pub local_agent: Option<String>,

    /// Name for the hub's own machine on the dashboard (defaults to its hostname).
    #[env("WIREPULSE_LOCAL_AGENT_NAME")]
    pub local_agent_name: Option<String>,

    /// Hours of connection logs and traffic history to keep; older rows are deleted.
    #[env("WIREPULSE_HISTORY_HOURS", default = 24)]
    pub history_hours: u64,

    /// The port the hub listens on, which the local agent reports to.
    #[env("SERVER_PORT", default = 8000)]
    pub server_port: u16,
}

impl WirePulse {
    pub fn trusted_hosts(&self) -> Vec<String> {
        self.hosts
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_string)
            .collect()
    }
}
