use serde::{Deserialize, Deserializer, Serialize};
use serde_repr::Deserialize_repr;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct FirstMessage {
    pub attributes: Attributes,
    pub status: State,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Message {
    pub status: State,
    #[serde(rename = "MainboardID")]
    pub mainboard_id: String,
    pub time_stamp: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Attributes {
    pub name: String,
    pub machine_name: String,
    pub protocol_version: String,
    pub firmware_version: String,
    #[serde(deserialize_with = "parse_resolution")]
    pub resolution: Resolution,
    #[serde(rename = "MainboardIP")]
    pub mainboard_ip: String,
    #[serde(rename = "MainboardID")]
    pub mainboard_id: String,
    #[serde(rename = "SDCPStatus")]
    pub sdcp_status: u8,
    #[serde(rename = "LocalSDCPAddress")]
    pub local_sdcp_address: String,
    #[serde(rename = "SDCPAddress")]
    pub sdcp_address: String,
    pub capabilities: Vec<Capability>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolution {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Capability {
    FileTransfer,
    PrintControl,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct State {
    pub current_status: Status,
    pub previous_status: Status,
    pub print_info: PrintState,
    pub file_transfer_info: TransferState,
}

#[repr(u8)]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize_repr, Serialize)]
pub enum Status {
    Ready = 0,
    Printing = 1,
    FileTransfer = 2,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct PrintState {
    pub status: PrintStatus,
    pub current_layer: u32,
    pub total_layer: u32,
    pub current_ticks: u32,
    pub total_ticks: u32,
    pub error_number: PrintError,
    pub filename: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct TransferState {
    pub status: TransferStatus,
    pub download_offset: u32,
    pub check_offset: u32,
    pub file_total_size: u32,
    pub filename: String,
}

#[repr(u8)]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize_repr, Serialize)]
pub enum PrintStatus {
    Idle = 0,
    Starting = 1,
    Lowering = 2,
    Exposing = 3,
    Retracting = 4,
    ManualPausing = 5,
    RemotePausing = 6,
    ManualPaused = 7,
    RemotePaused = 8,
    ManualStopping = 9,
    RemoteStopping = 10,
    Finishing = 12,
    ManualStopped = 13,
    RemoteStopped = 14,
    Error = 15,
    Complete = 16,
}

#[repr(u8)]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize_repr, Serialize)]
pub enum PrintError {
    None = 0,
    InvalidFile = 1,
    PrintFailure = 2,
    ResolutionMismatch = 3,
    UnsupportedFile = 4,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize_repr, Serialize)]
pub enum TransferStatus {
    Downloading = 0,
    Checking = 1,
    Complete = 2,
    Error = 3,
    IncorrectHash = 4,
    Cancelled = 5,
}

impl PrintStatus {
    pub fn is_printing(&self) -> bool {
        matches!(
            self,
            Self::Starting
                | Self::Lowering
                | Self::Exposing
                | Self::Retracting
                | Self::ManualPausing
                | Self::RemotePausing
                | Self::ManualPaused
                | Self::RemotePaused
        )
    }
}

pub fn parse_resolution<'de, D>(from: D) -> Result<Resolution, D::Error>
where
    D: Deserializer<'de>,
{
    let str = String::deserialize(from)?;
    let (x, y) = str
        .split_once('x')
        .ok_or_else(|| serde::de::Error::custom("Invalid resolution"))?;
    Ok(Resolution {
        x: x.parse().map_err(serde::de::Error::custom)?,
        y: y.parse().map_err(serde::de::Error::custom)?,
    })
}
