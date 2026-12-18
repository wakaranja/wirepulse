use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Device {
    pub id: u64,
    pub agent_id: String,
    pub hostname: String,
    pub name: Option<String>,
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub agent_version: String,
    pub addresses: String,
    pub last_seen_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Device {
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.hostname)
    }
}
