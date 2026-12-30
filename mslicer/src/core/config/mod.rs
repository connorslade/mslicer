use std::{fs, path::Path};

use anyhow::Result;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::{
    core::{
        config::{
            peripherals::{RemotePrintConfig, SpacenavConfig},
            printers::{PresetGuid, Printer, PrinterPreset},
            render::RenderConfig,
            sliced::SlicedConfig,
            ui::UiConfig,
        },
        project::config::SliceParameters,
    },
    interface::keybinds::Keybinds,
};

pub mod peripherals;
pub mod printers;
pub mod render;
pub mod sliced;
pub mod ui;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub ui: UiConfig,
    pub render: RenderConfig,
    pub sliced: SlicedConfig,
    pub spacenav: SpacenavConfig,
    pub remote_print: RemotePrintConfig,
    pub keybinds: Keybinds,

    pub default_printer: Option<PresetGuid>,
    pub default_slice: SliceParameters,

    pub printers: Vec<PrinterPreset>,
    #[cfg(windows)]
    pub portable: bool,
}

impl Config {
    pub fn load_or_default(config_dir: &Path) -> Self {
        match Self::load(config_dir) {
            Ok(config) => config,
            Err(err) => {
                // todo: copy old config so its not lost
                warn!("Failed to load config, using defaults: {}", err);
                Config::default()
            }
        }
    }

    pub fn load(config_dir: &Path) -> Result<Self> {
        let config_file = config_dir.join("config.toml");
        Ok(if config_file.exists() {
            let file = fs::read(&config_file)?;
            let string = String::from_utf8_lossy(&file);
            let config = toml::from_str(&string)?;
            info!("Successfully loaded config file");
            config
        } else {
            info!("No config file found, using defaults");
            Self::default()
        })
    }

    pub fn save(&self, config_dir: &Path) -> Result<()> {
        fs::create_dir_all(config_dir)?;

        let config_file = config_dir.join("config.toml");
        let string = toml::to_string(self)?;
        fs::write(config_file, string)?;
        Ok(())
    }
}

impl Config {
    pub fn default_slice(&self) -> SliceParameters {
        self.default_slice.clone()
    }

    pub fn default_printer(&self) -> Printer {
        self.default_printer
            .map(|guid| Printer::lookup_preset(guid, None, &self.printers))
            .unwrap_or_default()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ui: Default::default(),
            render: Default::default(),
            sliced: Default::default(),
            spacenav: Default::default(),
            remote_print: Default::default(),
            keybinds: Default::default(),

            default_printer: Default::default(),
            default_slice: Default::default(),

            printers: Vec::new(),
            #[cfg(windows)]
            portable: false,
        }
    }
}
