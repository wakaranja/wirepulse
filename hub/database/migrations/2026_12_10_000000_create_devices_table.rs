use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("devices", |table| {
            table.id();
            table.string("agent_id").unique();
            table.string("hostname");
            table.string("name").nullable();
            table.string("os");
            table.string("os_version");
            table.string("arch");
            table.string("agent_version");
            table.text("addresses");
            table.timestamp("last_seen_at");
            table.timestamps();
        })
        .await
}
