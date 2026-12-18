use std::collections::HashMap;

use laravel::inertia::{self, Page, props};
use laravel::model::{create, update as save};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::models::{Device, NetworkRouter, RouterKind};
use crate::services::routers::RouterMonitor;
use crate::services::routers::gateway;
use crate::services::routers::monitor::normal_address;
use crate::support::now_ms;

#[laravel::input]
#[validate(authenticated)]
pub struct RouterForm {
    #[validate(required, max_length(100))]
    name: String,
    kind: RouterKind,
    #[validate(required, max_length(255))]
    address: String,
    #[validate(max_length(100))]
    username: Option<String>,
    /// Password, or the SNMP community. Blank keeps the saved one when editing.
    #[validate(max_length(255))]
    password: Option<String>,
    #[serde(default)]
    accept_invalid_certs: bool,
}

impl RouterForm {
    fn username(&self) -> laravel::Result<Option<String>> {
        if self.kind == RouterKind::Snmp {
            return Ok(None);
        }
        if self.username.is_none() {
            invalid!(username => "Enter the username for the router.");
        }
        Ok(self.username.clone())
    }

    fn address(&self) -> laravel::Result<String> {
        let Some(address) = normal_address(self.kind, &self.address) else {
            invalid!(address => "Enter an address like 192.168.1.1, without a path.");
        };
        Ok(address)
    }
}

pub async fn index() -> laravel::Result<Page> {
    Ok(inertia::render("Routers", props! {}))
}

/// Every router with its latest reading, and the agent running on each client if it has one.
pub async fn data(monitor: Inject<RouterMonitor>) -> laravel::Result<Json<serde_json::Value>> {
    let mut agents = HashMap::new();
    for device in Device::all().await? {
        for ip in device.addresses.split(',').filter(|ip| !ip.is_empty()) {
            agents.insert(ip.to_string(), device.label().to_string());
        }
    }

    let routers: Vec<_> = NetworkRouter::all()
        .await?
        .into_iter()
        .map(|router| {
            let state = monitor.state(router.id);
            let agents: HashMap<&str, &str> = state
                .reading
                .iter()
                .flat_map(|reading| &reading.clients)
                .filter_map(|client| {
                    let name = agents.get(client.ip.as_deref()?)?;
                    Some((client.mac.as_str(), name.as_str()))
                })
                .collect();
            json!({ "router": router, "state": state, "agents": agents })
        })
        .collect();

    Ok(Json(json!({ "now_ms": now_ms(), "routers": routers })))
}

pub async fn store(monitor: Inject<RouterMonitor>, Valid(form): Valid<RouterForm>) -> laravel::Result<Redirect> {
    let (address, username) = (form.address()?, form.username()?);
    let Some(secret) = form.password else {
        invalid!(password => "Enter the password or community for the router.");
    };

    let router = create!(NetworkRouter {
        name: form.name,
        kind: form.kind,
        address: address,
        username: username,
        secret: secret,
        accept_invalid_certs: form.accept_invalid_certs,
    })
    .await?;
    monitor.read(&router).await;

    Ok(Redirect::to("/routers"))
}

pub async fn update(
    mut network_router: NetworkRouter,
    monitor: Inject<RouterMonitor>,
    Valid(form): Valid<RouterForm>,
) -> laravel::Result<Redirect> {
    let (address, username) = (form.address()?, form.username()?);
    let moved = address != network_router.address || form.kind != network_router.kind;
    if moved && form.password.is_none() {
        // The saved password must not be sent to a different machine.
        invalid!(password => "Enter the password again, because the address or type changed.");
    }
    let secret = form.password.unwrap_or_else(|| network_router.secret.to_string());

    save!(network_router {
        name: form.name,
        kind: form.kind,
        address: address,
        username: username,
        secret: secret,
        accept_invalid_certs: form.accept_invalid_certs,
    })
    .await?;
    monitor.forget(network_router.id);
    monitor.read(&network_router).await;

    Ok(Redirect::to("/routers"))
}

pub async fn destroy(network_router: NetworkRouter, monitor: Inject<RouterMonitor>) -> laravel::Result<Redirect> {
    let id = network_router.id;
    network_router.delete().await?;
    monitor.forget(id);

    Ok(Redirect::to("/routers"))
}

/// What the hub's own default gateway is, to help fill in the form.
pub async fn gateway() -> Json<serde_json::Value> {
    Json(json!({ "gateway": gateway::detect().await }))
}
