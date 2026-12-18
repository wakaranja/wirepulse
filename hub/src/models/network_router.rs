use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// The interface the hub reads a router through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RouterKind {
    /// OpenWrt's ubus JSON-RPC, as LuCI uses it.
    Openwrt,
    /// MikroTik RouterOS 7 REST API.
    Routeros,
    /// SNMP v2c, for everything else.
    Snmp,
}

#[model]
pub struct NetworkRouter {
    pub id: u64,
    pub name: String,
    pub kind: RouterKind,
    pub address: String,
    pub username: Option<String>,
    /// Password, or the SNMP community.
    #[serde(skip)]
    pub secret: Encrypted<String>,
    pub accept_invalid_certs: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
