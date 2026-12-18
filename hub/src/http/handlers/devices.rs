use laravel::prelude::*;

use crate::models::Device;
use crate::services::live::LiveNetwork;

/// Forget a device: its row and its live state. It comes back if its agent reports again.
pub async fn destroy(Params(agent_id): Params<String>, live: Inject<LiveNetwork>) -> laravel::Result<Redirect> {
    if let Some(device) = Device::first_where(Device::agent_id.eq(&agent_id)).await? {
        device.delete().await?;
    }
    live.forget(&agent_id);

    Ok(Redirect::back())
}
