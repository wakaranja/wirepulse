use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Routers the hub reads over the network. The secret is encrypted with the app key.
    tx.schema()
        .create("network_routers", |table| {
            table.id();
            table.string("name");
            table.string("kind");
            table.string("address");
            table.string("username").nullable();
            table.text("secret");
            table.boolean("accept_invalid_certs");
            table.timestamps();
        })
        .await
}
