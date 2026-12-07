use std::sync::atomic::Ordering;

use serde::Serialize;

use crate::{manager::ProtocolVersion, v1, v3};

pub struct Client {
    pub mainboard: String,
    pub name: String,
    pub last_update: i64,
    pub protocol_version: ProtocolVersion,

    pub print: PrintState,
    pub transfer: TransferState,
}

#[derive(Serialize)]
pub struct PrintCommon {
    pub file: String,
    pub total_layers: u32,
    pub duration_estimate: u32,
    pub layer: u32,
    pub elapsed: u32,
}

#[derive(Serialize)]
#[serde(tag = "type")]
pub enum PrintState {
    None,
    Printing {
        #[serde(flatten)]
        base: PrintCommon,
    },
    Stopped {
        #[serde(flatten)]
        base: PrintCommon,
        settled: bool,
        pause: bool,
    },
    Complete {
        file: String,
        layers: u32,
        duration: u32,
    },
    Error {
        #[serde(flatten)]
        base: PrintCommon,
    },
}

#[derive(Clone, Serialize)]
#[serde(tag = "type")]
pub enum TransferState {
    None,
    Transferring {
        file: String,
        size: u32,
        downloaded: u32,
    },
    Checking {
        file: String,
        size: u32,
        checked: u32,
    },
    Complete {
        file: String,
    },
    Failed {
        file: String,
    },
}

impl PrintState {
    pub fn file_name(&self) -> Option<&str> {
        Some(match self {
            PrintState::None => return None,
            PrintState::Printing { base } => &base.file,
            PrintState::Stopped { base, .. } => &base.file,
            PrintState::Complete { file, .. } => file,
            PrintState::Error { base } => &base.file,
        })
    }
}

impl Client {
    pub fn can_transfer(&self) -> bool {
        match self.protocol_version {
            ProtocolVersion::V1 => matches!(self.print, PrintState::None),
            ProtocolVersion::V3 => true,
        }
    }
}

impl Client {
    pub fn from_v1(client: &v1::mqtt_server::MqttClient) -> Self {
        let status = client.status.lock();
        Client {
            mainboard: client.attributes.mainboard_id.clone(),
            name: client.attributes.name.clone(),
            last_update: client.last_update.load(Ordering::Relaxed),
            protocol_version: ProtocolVersion::V1,
            print: {
                use v1::status::{PrintStatus::*, Status};

                let print = &status.print_info;
                let base = PrintCommon {
                    file: print.filename.clone(),
                    total_layers: print.total_layer,
                    duration_estimate: print.total_ticks,
                    layer: print.current_layer,
                    elapsed: print.current_ticks,
                };
                match &print.status {
                    Starting | Lowering | Exposing | Retracting | Finishing => {
                        PrintState::Printing { base }
                    }
                    s @ (ManualPausing | RemotePausing | ManualPaused | RemotePaused
                    | ManualStopping | RemoteStopping | ManualStopped | RemoteStopped) => {
                        PrintState::Stopped {
                            base,
                            settled: matches!(
                                s,
                                ManualPaused | RemotePaused | ManualStopped | RemoteStopped
                            ),
                            pause: matches!(
                                s,
                                ManualPaused | RemotePaused | ManualPausing | RemotePausing
                            ),
                        }
                    }
                    Error => PrintState::Error { base },
                    Complete if status.current_status != Status::Ready => PrintState::Complete {
                        file: print.filename.clone(),
                        layers: print.current_layer,
                        duration: print.current_ticks,
                    },
                    _ => PrintState::None,
                }
            },
            transfer: {
                use v1::status::TransferStatus::*;

                let transfer = &status.file_transfer_info;
                let file = transfer.filename.clone();

                match transfer.status {
                    Downloading => {
                        if transfer.file_total_size == 0 {
                            TransferState::None
                        } else {
                            TransferState::Transferring {
                                file,
                                size: transfer.file_total_size,
                                downloaded: transfer.download_offset,
                            }
                        }
                    }
                    Checking => TransferState::Checking {
                        file,
                        size: transfer.file_total_size,
                        checked: transfer.check_offset,
                    },
                    Complete => TransferState::Complete { file },
                    Error | IncorrectHash | Cancelled => TransferState::Failed { file },
                }
            },
        }
    }

    pub fn from_v3(client: &v3::Client) -> Option<Self> {
        use v3::status::PrintStatus;

        let (attributes, status) = (client.attributes.as_ref()?, client.status.as_ref()?);
        Some(Client {
            mainboard: attributes.mainboard_id.clone(),
            name: attributes.name.clone(),
            last_update: client.last_update,
            protocol_version: ProtocolVersion::V3,
            print: {
                let print = &status.print_info;
                let base = PrintCommon {
                    file: print.filename.clone(),
                    total_layers: print.total_layer,
                    duration_estimate: print.total_ticks,
                    layer: print.current_layer,
                    elapsed: print.total_layer,
                };

                match &print.status {
                    PrintStatus::Idle => PrintState::None,
                    PrintStatus::Starting
                    | PrintStatus::Lowering
                    | PrintStatus::Exposing
                    | PrintStatus::Retracting
                    | PrintStatus::FileChecking => PrintState::Printing { base },
                    s @ (PrintStatus::Pausing
                    | PrintStatus::Paused
                    | PrintStatus::Stopping
                    | PrintStatus::Stopped) => PrintState::Stopped {
                        base,
                        settled: matches!(s, PrintStatus::Paused | PrintStatus::Stopped),
                        pause: matches!(s, PrintStatus::Paused | PrintStatus::Pausing),
                    },
                    PrintStatus::Complete => PrintState::Complete {
                        file: base.file,
                        layers: print.current_layer,
                        duration: print.current_ticks,
                    },
                }
            },
            transfer: client.transfer.clone(),
        })
    }
}
