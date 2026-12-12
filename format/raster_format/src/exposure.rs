use std::{
    borrow::Borrow,
    io::{Read, Seek},
};

use anyhow::{Result, bail};
use common::{
    progress::Progress,
    serde::{Serializer, SliceDeserializer},
    slice::SliceConfig,
};
use ctb_format::{v4 as ctb4, v5 as ctb5};
use goo_format as goo;
use image::RgbaImage;
use nanodlp_format as nanodlp;
use rayon::iter::{IntoParallelIterator, ParallelIterator};

use crate::format::{LazyCtbFormat, LazyRasterFormat, export::RasterExportFormat};

pub enum RasterExposure {
    Goo(goo::File),
    CtbEncrypted(ctb5::File),
    CtbLegacy(ctb4::File),
    NanoDLP(nanodlp::File),
}

impl RasterExposure {
    pub fn from_layers<Layers, Layer>(
        progress: &Progress,
        config: &SliceConfig,
        layers: Layers,
        format: RasterExportFormat,
    ) -> Self
    where
        Layers: IntoParallelIterator<Item = Layer>,
        Layer: Borrow<common::slice::Layer>,
    {
        match format {
            RasterExportFormat::Goo(options) => Self::Goo(goo::File::encode(
                progress,
                config,
                layers,
                options.per_layer_settings,
            )),
            RasterExportFormat::CtbEncrypted(options) => Self::CtbEncrypted(ctb5::File::encode(
                progress,
                config,
                layers,
                options.per_layer_settings,
            )),
            RasterExportFormat::CtbLegacy(options) => Self::CtbLegacy(ctb4::File::encode(
                progress,
                config,
                layers,
                options.per_layer_settings,
            )),
            RasterExportFormat::NanoDlp(options) => Self::NanoDLP(nanodlp::File::encode(
                progress,
                config,
                layers,
                options.voxels,
            )),
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T, progress: &Progress) -> Result<()> {
        match self {
            RasterExposure::Goo(file) => dummy(progress, || file.serialize(ser)),
            RasterExposure::CtbEncrypted(file) => dummy(progress, || file.serialize(ser)),
            RasterExposure::CtbLegacy(file) => dummy(progress, || file.serialize(ser)),
            RasterExposure::NanoDLP(file) => file.serialize(ser, progress),
        }
    }

    pub fn deserialize_reader(format: LazyRasterFormat, reader: impl Read + Seek) -> Result<Self> {
        fn data(mut reader: impl Read + Seek) -> Result<Vec<u8>> {
            let mut out = Vec::new();
            reader.read_to_end(&mut out)?;
            Ok(out)
        }

        Ok(match format {
            LazyRasterFormat::Goo => {
                let data = data(reader)?;
                let mut des = SliceDeserializer::new(&data);
                Self::Goo(goo::File::deserialize(&mut des)?)
            }
            LazyRasterFormat::Ctb(ctb) => {
                let data = data(reader)?;
                let mut des = SliceDeserializer::new(&data);

                use LazyCtbFormat as CtbFormat;
                match ctb.resolve_with_magic(&mut des) {
                    CtbFormat::Encrypted => Self::CtbEncrypted(ctb5::File::deserialize(&mut des)?),
                    CtbFormat::Legacy => Self::CtbLegacy(ctb4::File::deserialize(&mut des)?),
                    CtbFormat::Unknown => bail!("Unsupported CTB format version."),
                }
            }
            LazyRasterFormat::NanoDlp => Self::NanoDLP(nanodlp::File::deserialize(reader)?),
        })
    }

    pub fn set_preview(&mut self, preview: &RgbaImage) {
        match self {
            RasterExposure::Goo(file) => file.set_preview(preview),
            RasterExposure::CtbEncrypted(file) => file.set_preview(preview),
            RasterExposure::CtbLegacy(file) => file.set_preview(preview),
            RasterExposure::NanoDLP(file) => file.set_preview(preview),
        }
    }

    pub fn slice_config(&self) -> SliceConfig {
        match self {
            RasterExposure::Goo(file) => file.slice_config(),
            RasterExposure::CtbEncrypted(file) => file.slice_config(),
            RasterExposure::CtbLegacy(file) => file.slice_config(),
            RasterExposure::NanoDLP(file) => file.slice_config(),
        }
    }

    pub fn layer_count(&self) -> usize {
        match self {
            RasterExposure::Goo(file) => file.layers.len(),
            RasterExposure::CtbEncrypted(file) => file.layers.len(),
            RasterExposure::CtbLegacy(file) => file.layers.len(),
            RasterExposure::NanoDLP(file) => file.layers.len(),
        }
    }

    pub fn into_layers(&self, progress: &Progress) -> Vec<common::slice::Layer> {
        progress.set_total(self.layer_count() as u64);
        match self {
            RasterExposure::Goo(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            RasterExposure::CtbEncrypted(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            RasterExposure::CtbLegacy(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            RasterExposure::NanoDLP(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
        }
    }

    pub fn previews(&self) -> Vec<RgbaImage> {
        match self {
            RasterExposure::Goo(file) => vec![
                file.header.big_preview.into_image(),
                file.header.small_preview.into_image(),
            ],
            RasterExposure::CtbEncrypted(file) => vec![
                file.large_preview.into_image(),
                file.small_preview.into_image(),
            ],
            RasterExposure::CtbLegacy(file) => vec![
                file.large_preview.into_image(),
                file.small_preview.into_image(),
            ],
            RasterExposure::NanoDLP(file) => vec![file.preview.to_rgba8()],
        }
    }
}

fn dummy(progress: &Progress, func: impl FnOnce()) -> Result<()> {
    progress.set_total(1);
    func();
    progress.set_finished();
    Ok(())
}
