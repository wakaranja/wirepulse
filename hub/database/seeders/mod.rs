use laravel::db::seeder;

/// WirePulse creates its single account through the first-run setup page, so there is nothing to seed.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    Ok(())
}
