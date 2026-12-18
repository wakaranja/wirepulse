use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{
    connection_samples, dashboard, devices, history, installers, live_streams, reports, sessions, setup,
};

pub fn routes(route: &mut Router) {
    route.get("/install/windows", installers::windows);
    route.get("/install/linux", installers::linux);
    route.get("/uninstall/windows", installers::windows_uninstall);
    route.get("/uninstall/linux", installers::linux_uninstall);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/setup", setup::create);
        route.post("/setup", setup::store);
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", dashboard::show);
        route.get("/live", live_streams::show);
        route.get("/history", history::index);
        route.get("/history/logs", history::search);
        route.get("/reports", reports::index);
        route.get("/reports/data", reports::show);
        route.delete("/devices/{agent_id}", devices::destroy);
        route.get(
            "/devices/{agent_id}/connections/{connection_id}/sample",
            connection_samples::show,
        );
        route.post("/logout", sessions::destroy);
    });

    route.fallback(async || laravel::abort(404));
}
