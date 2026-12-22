use std::{
    borrow::Borrow,
    io::{Read, Seek},
};

use anyhow::Result;
use common::{
    progress::{Progress, dummy_progress},
    serde::{Serializer, SliceDeserializer},
    slice::SliceConfig,
};
use ctb_format as ctb;
use goo_format as goo;
use image::RgbaImage;
use nanodlp_format as nanodlp;
use rayon::iter::{IntoParallelIterator, ParallelIterator};

use crate::format::{FileExport, LazyFormat};

pub enum SlicedFile {
    Ctb(ctb::File),
    Goo(goo::File),
    NanoDLP(Box<nanodlp::File>),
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
            FileExport::Ctb(options) => {
                Self::Ctb(ctb::File::encode(progress, config, layers, options))
            }
            FileExport::Goo(options) => {
                Self::Goo(goo::File::encode(progress, config, layers, options))
            }
            FileExport::NanoDlp(options) => Self::NanoDLP(Box::new(nanodlp::File::encode(
                progress, config, layers, options,
            ))),
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T, progress: &Progress) {
        match self {
            SlicedFile::Ctb(file) => dummy_progress(progress, || file.serialize(ser)),
            SlicedFile::Goo(file) => dummy_progress(progress, || file.serialize(ser)),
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
            LazyFormat::Ctb(ctb) => {
                let data = data(reader)?;
                let mut des = SliceDeserializer::new(&data);
                Self::Ctb(ctb::File::deserialize(ctb, &mut des)?)
            }
            LazyFormat::Goo => {
                let data = data(reader)?;
                let mut des = SliceDeserializer::new(&data);
                Self::Goo(goo::File::deserialize(&mut des)?)
            }
            LazyFormat::NanoDlp => Self::NanoDLP(Box::new(nanodlp::File::deserialize(reader)?)),
        })
    }

    pub fn set_preview(&mut self, preview: &RgbaImage) {
        match self {
            SlicedFile::Ctb(file) => file.set_preview(preview),
            SlicedFile::Goo(file) => file.set_preview(preview),
            SlicedFile::NanoDLP(file) => file.set_preview(preview),
        }
    }

    pub fn slice_config(&self) -> SliceConfig {
        match self {
            SlicedFile::Ctb(file) => file.slice_config(),
            SlicedFile::Goo(file) => file.slice_config(),
            SlicedFile::NanoDLP(file) => file.slice_config(),
        }
    }

    pub fn layer_count(&self) -> usize {
        match self {
            SlicedFile::Ctb(file) => file.layer_count(),
            SlicedFile::Goo(file) => file.layers.len(),
            SlicedFile::NanoDLP(file) => file.layers.len(),
        }
    }

    pub fn into_layers(&self, progress: &Progress) -> Vec<common::slice::Layer> {
        progress.set_total(self.layer_count() as u64);
        match self {
            SlicedFile::Ctb(file) => file.into_layers(progress),
            SlicedFile::Goo(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
            SlicedFile::NanoDLP(file) => (file.into_layers())
                .inspect(|_| progress.add_complete(1))
                .collect(),
        }
    }

    pub fn previews(&self) -> Vec<RgbaImage> {
        match self {
            SlicedFile::Ctb(file) => file.previews(),
            SlicedFile::Goo(file) => vec![
                file.header.big_preview.into_image(),
                file.header.small_preview.into_image(),
            ],
            SlicedFile::NanoDLP(file) => vec![file.preview.to_rgba8()],
        }
    }
}
