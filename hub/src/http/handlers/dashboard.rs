use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::config::wirepulse::WirePulse;
use crate::http::handlers::installers;

#[laravel::auth::page(home)]
pub async fn show(settings: Section<WirePulse>, request: Request) -> laravel::Result<Page> {
    let install = installers::commands(&request.origin())?;

    Ok(inertia::render(
        "Dashboard",
        props! {
            agentKey => settings.agent_key.clone(),
            install => install,
            downloads => props! {
                windows => is_published("wirepulse-agent.exe"),
                linux => is_published("wirepulse-agent-linux-x86_64"),
            },
        },
    ))
}

/// Agent builds the release folder serves from `public/downloads/`.
fn is_published(file: &str) -> bool {
    std::path::Path::new("public/downloads").join(file).is_file()
}
