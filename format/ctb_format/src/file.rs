use std::borrow::Borrow;

use anyhow::{Result, bail};
use common::{
    progress::Progress,
    serde::{Serializer, SliceDeserializer},
    slice::SliceConfig,
};
use image::RgbaImage;
use rayon::iter::{IntoParallelIterator, ParallelIterator};

use crate::{Format, LazyFormat, v4, v5};

pub enum File {
    V4(v4::File),
    V5(v5::File),
}

#[derive(Default, Clone)]
pub struct ExportOptions {
    pub version: Format,
    pub per_layer_settings: bool,
}

impl File {
    pub fn encode<Layers, Layer>(
        progress: &Progress,
        config: &SliceConfig,
        layers: Layers,
        options: ExportOptions,
    ) -> Self
    where
        Layers: IntoParallelIterator<Item = Layer>,
        Layer: Borrow<common::slice::Layer>,
    {
        let ExportOptions {
            version,
            per_layer_settings,
        } = options;

        match version {
            Format::V4 => Self::V4(v4::File::encode(
                progress,
                config,
                layers,
                per_layer_settings,
            )),
            Format::V5 => Self::V5(v5::File::encode(
                progress,
                config,
                layers,
                per_layer_settings,
            )),
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            File::V4(file) => file.serialize(ser),
            File::V5(file) => file.serialize(ser),
        }
    }

    pub fn deserialize(format: LazyFormat, des: &mut SliceDeserializer) -> Result<Self> {
        Ok(match format.resolve_with_magic(des) {
            LazyFormat::V4 => Self::V4(v4::File::deserialize(des)?),
            LazyFormat::V5 => Self::V5(v5::File::deserialize(des)?),
            LazyFormat::Unknown => bail!("Unsupported CTB format version."),
        })
    }

    pub fn set_preview(&mut self, preview: &RgbaImage) {
        match self {
            File::V4(file) => file.set_preview(preview),
            File::V5(file) => file.set_preview(preview),
        }
    }

    pub fn slice_config(&self) -> SliceConfig {
        match self {
            File::V4(file) => file.slice_config(),
            File::V5(file) => file.slice_config(),
        }
    }

    pub fn layer_count(&self) -> usize {
        match self {
            File::V4(file) => file.layers.len(),
            File::V5(file) => file.layers.len(),
        }
    }

    pub fn into_layers(&self, progress: &Progress) -> Vec<common::slice::Layer> {
        progress.set_total(self.layer_count() as u64);
        match self {
            File::V4(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            File::V5(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
        }
    }

    pub fn previews(&self) -> Vec<RgbaImage> {
        match self {
            Self::V4(file) => vec![
                file.large_preview.into_image(),
                file.small_preview.into_image(),
            ],
            Self::V5(file) => vec![
                file.large_preview.into_image(),
                file.small_preview.into_image(),
            ],
        }
    }
}
