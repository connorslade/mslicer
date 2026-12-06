use std::net::{Ipv4Addr, SocketAddrV4};

use serde::{Deserialize, Serialize};

pub mod client;
mod http;
pub mod manager;
pub mod mqtt;
pub mod v1;
pub mod v3;

pub const TIMEOUT_S: i64 = 15;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Response<Data> {
    pub id: String,
    pub data: Data,
}

fn addr(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)
}

fn epoch() -> i64 {
    chrono::Utc::now().timestamp()
}
