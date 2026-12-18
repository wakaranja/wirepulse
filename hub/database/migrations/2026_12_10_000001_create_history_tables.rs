use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Every connection opened and closed, as the live log showed it. Times are Unix milliseconds.
    tx.schema()
        .create("connection_logs", |table| {
            table.id();
            table.big_integer("ts_ms").index();
            table.string("device_id").index();
            table.string("device_name");
            table.string("kind");
            table.big_integer("connection_id");
            table.string("app");
            table.big_integer("pid").nullable();
            table.string("transport");
            table.string("direction");
            table.string("local_ip");
            table.integer("local_port");
            table.string("remote_ip");
            table.integer("remote_port");
            table.string("remote_host").nullable();
            table.boolean("remote_is_local");
            table.string("app_protocol").nullable();
            table.string("http_method").nullable();
            table.text("http_path").nullable();
            table.string("state").nullable();
            table.big_integer("rx_bytes");
            table.big_integer("tx_bytes");
            table.big_integer("first_seen_ms");
            table.big_integer("last_seen_ms");
        })
        .await?;

    // Bytes each app on each device moved, per minute, for the reports.
    tx.schema()
        .create("traffic_minutes", |table| {
            table.id();
            table.big_integer("minute_ms").index();
            table.string("device_id");
            table.string("app");
            table.big_integer("rx_bytes");
            table.big_integer("tx_bytes");
            table.big_integer("exposed_rx_bytes");
            table.big_integer("exposed_tx_bytes");
            table.unique(["minute_ms", "device_id", "app"]);
        })
        .await
}
