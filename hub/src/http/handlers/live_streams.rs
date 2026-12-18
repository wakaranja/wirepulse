use laravel::config::Section;
use laravel::http::sse::EventStream;
use laravel::prelude::*;
use laravel::task;

use crate::config::wirepulse::WirePulse;
use crate::models::Device;
use crate::services::live::LiveNetwork;
use crate::support::now_ms;

#[laravel::query]
pub struct Focus {
    device: Option<String>,
    app: Option<String>,
}

/// One snapshot of the whole network every second, with detail for the focused device.
pub async fn show(Query(focus): Query<Focus>, live: Inject<LiveNetwork>, settings: Section<WirePulse>) -> EventStream {
    let offline_after_ms = settings.offline_after * 1_000;

    EventStream::channel(async move |sender| {
        let mut known = Device::all().await?;
        let mut ticks = 0u64;
        loop {
            if ticks % 10 == 9 {
                known = Device::all().await?;
            }
            ticks += 1;

            let snapshot = live.snapshot(
                &known,
                focus.device.as_deref(),
                focus.app.as_deref(),
                now_ms(),
                offline_after_ms,
            );
            sender.send(Json(snapshot)).await?;

            task::sleep(1.seconds()).await;
        }
    })
}
