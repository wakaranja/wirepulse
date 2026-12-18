use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrustHosts;
use laravel::prelude::*;
use laravel::{Application, inertia, model};

use crate::config::wirepulse::WirePulse;
use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;
use crate::services::{history, local_agent, routers};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_ticks(|ticks, _| {
            ticks
                .every(5.seconds(), local_agent::supervise)
                .name("local-agent")
                .immediately()
                .when(|host| host.is_server());
            ticks
                .every(10.seconds(), history::flush)
                .name("history-flush")
                .when(|host| host.is_server())
                .run_on_shutdown();
            ticks
                .every(5.seconds(), routers::poll)
                .name("routers-poll")
                .immediately()
                .when(|host| host.is_server());
            ticks
                .every(10.minutes(), history::prune)
                .name("history-prune")
                .immediately()
                .when(|host| host.is_server());
        })
        .with_middleware(|middleware, config| {
            let hosts = config.section::<WirePulse>().trusted_hosts();
            if hosts.is_empty() {
                middleware.remove::<TrustHosts>();
            } else {
                middleware.trust_hosts(hosts);
            }

            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
