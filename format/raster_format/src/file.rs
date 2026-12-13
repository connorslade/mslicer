use std::{
    borrow::Borrow,
    io::{Read, Seek},
};

use anyhow::{Result, bail};
use common::{
    progress::{Progress, dummy_progress},
    serde::{Serializer, SliceDeserializer},
    slice::SliceConfig,
};
use ctb_format::{v4 as ctb4, v5 as ctb5};
use goo_format as goo;
use image::RgbaImage;
use nanodlp_format as nanodlp;
use rayon::iter::{IntoParallelIterator, ParallelIterator};

use crate::format::{LazyCtbFormat, LazyFormat, export::FileExport};

pub enum SlicedFile {
    Goo(goo::File),
    CtbEncrypted(ctb5::File),
    CtbLegacy(ctb4::File),
    NanoDLP(nanodlp::File),
}

impl SlicedFile {
    pub fn from_layers<Layers, Layer>(
        progress: &Progress,
        config: &SliceConfig,
        layers: Layers,
        format: FileExport,
    ) -> Self
    where
        Layers: IntoParallelIterator<Item = Layer>,
        Layer: Borrow<common::slice::Layer>,
    {
        match format {
            FileExport::Goo(options) => Self::Goo(goo::File::encode(
                progress,
                config,
                layers,
                options.per_layer_settings,
            )),
            FileExport::CtbEncrypted(options) => Self::CtbEncrypted(ctb5::File::encode(
                progress,
                config,
                layers,
                options.per_layer_settings,
            )),
            FileExport::CtbLegacy(options) => Self::CtbLegacy(ctb4::File::encode(
                progress,
                config,
                layers,
                options.per_layer_settings,
            )),
            FileExport::NanoDlp(options) => Self::NanoDLP(nanodlp::File::encode(
                progress,
                config,
                layers,
                options.voxels,
            )),
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T, progress: &Progress) {
        match self {
            SlicedFile::Goo(file) => dummy_progress(progress, || file.serialize(ser)),
            SlicedFile::CtbEncrypted(file) => dummy_progress(progress, || file.serialize(ser)),
            SlicedFile::CtbLegacy(file) => dummy_progress(progress, || file.serialize(ser)),
            SlicedFile::NanoDLP(file) => file.serialize(ser, progress),
        }
    }

    pub fn deserialize_reader(format: LazyFormat, reader: impl Read + Seek) -> Result<Self> {
        fn data(mut reader: impl Read + Seek) -> Result<Vec<u8>> {
            let mut out = Vec::new();
            reader.read_to_end(&mut out)?;
            Ok(out)
        }

        Ok(match format {
            LazyFormat::Goo => {
                let data = data(reader)?;
                let mut des = SliceDeserializer::new(&data);
                Self::Goo(goo::File::deserialize(&mut des)?)
            }
            LazyFormat::Ctb(ctb) => {
                let data = data(reader)?;
                let mut des = SliceDeserializer::new(&data);

                use LazyCtbFormat as CtbFormat;
                match ctb.resolve_with_magic(&mut des) {
                    CtbFormat::Encrypted => Self::CtbEncrypted(ctb5::File::deserialize(&mut des)?),
                    CtbFormat::Legacy => Self::CtbLegacy(ctb4::File::deserialize(&mut des)?),
                    CtbFormat::Unknown => bail!("Unsupported CTB format version."),
                }
            }
            LazyFormat::NanoDlp => Self::NanoDLP(nanodlp::File::deserialize(reader)?),
        })
    }

    pub fn set_preview(&mut self, preview: &RgbaImage) {
        match self {
            SlicedFile::Goo(file) => file.set_preview(preview),
            SlicedFile::CtbEncrypted(file) => file.set_preview(preview),
            SlicedFile::CtbLegacy(file) => file.set_preview(preview),
            SlicedFile::NanoDLP(file) => file.set_preview(preview),
        }
    }

    pub fn slice_config(&self) -> SliceConfig {
        match self {
            SlicedFile::Goo(file) => file.slice_config(),
            SlicedFile::CtbEncrypted(file) => file.slice_config(),
            SlicedFile::CtbLegacy(file) => file.slice_config(),
            SlicedFile::NanoDLP(file) => file.slice_config(),
        }
    }

    pub fn layer_count(&self) -> usize {
        match self {
            SlicedFile::Goo(file) => file.layers.len(),
            SlicedFile::CtbEncrypted(file) => file.layers.len(),
            SlicedFile::CtbLegacy(file) => file.layers.len(),
            SlicedFile::NanoDLP(file) => file.layers.len(),
        }
    }

    pub fn into_layers(&self, progress: &Progress) -> Vec<common::slice::Layer> {
        progress.set_total(self.layer_count() as u64);
        match self {
            SlicedFile::Goo(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            SlicedFile::CtbEncrypted(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            SlicedFile::CtbLegacy(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            SlicedFile::NanoDLP(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
        }
    }

    pub fn previews(&self) -> Vec<RgbaImage> {
        match self {
            SlicedFile::Goo(file) => vec![
                file.header.big_preview.into_image(),
                file.header.small_preview.into_image(),
            ],
            SlicedFile::CtbEncrypted(file) => vec![
                file.large_preview.into_image(),
                file.small_preview.into_image(),
            ],
            SlicedFile::CtbLegacy(file) => vec![
                file.large_preview.into_image(),
                file.small_preview.into_image(),
            ],
            SlicedFile::NanoDLP(file) => vec![file.preview.to_rgba8()],
        }
    }
}
