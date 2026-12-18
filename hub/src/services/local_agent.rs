use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::config::wirepulse::WirePulse;
use crate::services::live::LiveNetwork;

const ID_FILE: &str = "storage/app/local-agent-id";
const RESTART_BACKOFF: Duration = Duration::from_secs(30);

/// The agent the hub starts on its own machine, so the hub is always on the dashboard.
/// It runs as a child process with `--exit-with-parent`, so it never outlives the hub...
pub struct LocalAgent {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    child: Option<Child>,
    started_at: Option<Instant>,
    warned_missing: bool,
}

#[singleton]
async fn local_agent() -> laravel::Result<LocalAgent> {
    Ok(LocalAgent {
        state: Mutex::default(),
    })
}

/// Tick: start the local agent if it isn't running, and restart it if it stopped.
pub async fn supervise(
    agent: Inject<LocalAgent>,
    live: Inject<LiveNetwork>,
    settings: Section<WirePulse>,
) -> laravel::Result<()> {
    agent.supervise(&settings);

    if let Ok(id) = std::fs::read_to_string(base().join(ID_FILE)) {
        live.set_hub_device(id.trim());
    }

    Ok(())
}

impl LocalAgent {
    fn supervise(&self, settings: &WirePulse) {
        let mut state = self.state.lock().expect("local agent lock");

        if let Some(child) = state.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return,
                Ok(Some(status)) => tracing::warn!(%status, "local agent stopped"),
                Err(error) => tracing::warn!(%error, "cannot check the local agent"),
            }
            state.child = None;
        }

        if state.started_at.is_some_and(|at| at.elapsed() < RESTART_BACKOFF) {
            return;
        }

        let Some(binary) = find_binary(settings.local_agent.as_deref()) else {
            if !state.warned_missing && settings.local_agent.as_deref() != Some("off") {
                tracing::warn!("no wirepulse-agent binary next to the hub: this machine won't appear on the dashboard");
                state.warned_missing = true;
            }
            return;
        };

        let mut command = Command::new(&binary);
        command
            .args(["--server", &format!("http://127.0.0.1:{}", settings.server_port)])
            .env("WIREPULSE_KEY", &settings.agent_key)
            .arg("--id-file")
            .arg(base().join(ID_FILE))
            .args(["--exit-with-parent", &std::process::id().to_string()])
            .stdin(Stdio::null());
        if let Some(name) = &settings.local_agent_name {
            command.args(["--name", name]);
        }

        state.started_at = Some(Instant::now());
        match command.spawn() {
            Ok(child) => {
                tracing::info!(binary = %binary.display(), pid = child.id(), "started the local agent");
                state.child = Some(child);
            }
            Err(error) => tracing::warn!(binary = %binary.display(), %error, "cannot start the local agent"),
        }
    }
}

fn find_binary(setting: Option<&str>) -> Option<PathBuf> {
    match setting.map(str::trim) {
        Some("off" | "false" | "0") => return None,
        Some(path) if !path.is_empty() => return Some(PathBuf::from(path)).filter(|p| p.is_file()),
        _ => {}
    }

    let name = if cfg!(windows) {
        "wirepulse-agent.exe"
    } else {
        "wirepulse-agent"
    };
    let beside_binary = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let base = base();
    [
        beside_binary.map(|dir| dir.join(name)),
        Some(base.join(name)),
        Some(base.join("../agent/target/release").join(name)),
        Some(base.join("../agent/target/debug").join(name)),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_file())
}

fn base() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
