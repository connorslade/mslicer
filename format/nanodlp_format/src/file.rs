use std::{
    borrow::Borrow,
    io::{Cursor, Read, Seek, Write},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use common::{
    container::rle::downsample::RunFlattenExt,
    progress::Progress,
    serde::Serializer,
    slice::{ExposureConfig, Height, SliceConfig, SliceMode},
};
use image::{DynamicImage, RgbaImage};
use nalgebra::{Vector2, Vector3};
use rayon::iter::{
    IndexedParallelIterator, IntoParallelIterator, IntoParallelRefIterator, ParallelIterator,
};
use serde::Serialize;
use zip::{ZipArchive, ZipWriter, write::FileOptions};

use crate::{
    LayerDecoder, LayerEncoder, decode_png, encode_png,
    layer::layers_bounds,
    read_to_bytes,
    types::{
        Color, LayerInfo, Meta, Options, Plate, Profile, SHIELD_AFTER_LAYER, SHIELD_BEFORE_LAYER,
    },
};

/// NanoDLP file.
pub struct File {
    pub meta: Meta,
    pub plate: Plate,
    pub options: Options,
    pub profile: Profile,
    pub preview: DynamicImage,

    pub layer_info: Vec<LayerInfo>,
    pub layers: Vec<Vec<u8>>, // layers encoded as png
}

#[derive(Default, Clone)]
pub struct ExportOptions {
    pub voxels: u64,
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
        let layers = (layers.into_par_iter())
            .map(|layer| {
                let layer = layer.borrow();
                let mut encoder = LayerEncoder::new(config.platform_resolution);
                (layer.data.iter().copied())
                    .run_flatten()
                    .for_each(|run| encoder.add_run(run.length, run.value));
                encoder.finish(config)
            })
            .inspect(|_| progress.add_complete(1))
            .collect::<Vec<_>>();

        let (layers, layer_info): (Vec<_>, Vec<_>) =
            layers.into_iter().map(|x| (x.inner, x.info)).unzip();

        let (first_layers, transition_layers) = config.layer_counts();
        let pixel_size = Vector2::new(
            config.platform_size.x / config.platform_resolution.x as f32,
            config.platform_size.y / config.platform_resolution.y as f32,
        );
        let voxel_volume = pixel_size.x * pixel_size.y * config.slice_height;

        let timestamp = (SystemTime::now().duration_since(UNIX_EPOCH).unwrap()).as_secs();
        let (min, max) = layers_bounds(config, &layer_info);

        let ExportOptions { voxels } = options;
        Self {
            meta: Default::default(),
            plate: Plate {
                processed: true,
                total_solid_area: voxel_volume.convert() * voxels as f32,
                layers_count: layers.len() as u32,
                x_min: min.x,
                x_max: max.x,
                y_min: min.y,
                y_max: max.y,
                z_min: min.z,
                z_max: max.z,
                ..Default::default()
            },
            options: Options {
                p_width: config.platform_resolution.x,
                p_height: config.platform_resolution.y,
                thickness: config.slice_height.convert(),
                x_offset: config.platform_resolution.x / 2,
                y_offset: config.platform_resolution.y / 2,
                x_pixel_size: pixel_size.x,
                y_pixel_size: pixel_size.y,
                x_res: pixel_size.x.convert(),
                y_res: pixel_size.y.convert(),
                ignore_mask: 1,
                image_mirror: 1,
                display_controller: 1,
                support_layer_number: first_layers,
                fill_color: "#ffffff".into(),
                blank_color: "#000000".into(),
                fill_color_rgb: Color::repeat(255),
                blank_color_rgb: Color::repeat(0),
                ..Default::default()
            },
            profile: Profile {
                title: "mslicer Config".into(),
                depth: config.slice_height.convert(),
                support_depth: config.slice_height.convert(),
                transitional_layer: transition_layers,
                updated: timestamp as u32,
                cure_time: config.exposure_config.exposure_time,
                support_cure_time: config.first_exposure_config.exposure_time,
                fill_color: "#ffffff".into(),
                blank_color: "#000000".into(),
                ignore_mask: 1,
                shield_before_layer: SHIELD_BEFORE_LAYER.into(),
                shield_after_layer: SHIELD_AFTER_LAYER.into(),
                ..Default::default()
            },
            preview: Default::default(), // overwritten later

            layer_info,
            layers,
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T, progress: &Progress) {
        let mut bytes = Vec::new();
        let mut zip = ZipWriter::new(Cursor::new(&mut bytes));

        fn serialize_file<W, T>(zip: &mut ZipWriter<W>, name: &str, value: &T)
        where
            W: Write + Seek,
            T: Serialize,
        {
            zip.start_file(name, FileOptions::DEFAULT).unwrap();
            serde_json::to_writer_pretty(zip, &value).unwrap();
        }

        serialize_file(&mut zip, "meta.json", &self.meta);
        serialize_file(&mut zip, "info.json", &self.layer_info);
        serialize_file(&mut zip, "plate.json", &self.plate);
        serialize_file(&mut zip, "profile.json", &self.profile);

        // The actual NanoDLP software seems to work with options.json, but this
        // is not currently recognized by UVTools like slicer.json is. Not sure
        // whats going on here, but to maximize compatibility Ill just output
        // both
        serialize_file(&mut zip, "options.json", &self.options);
        serialize_file(&mut zip, "slicer.json", &self.options);

        zip.start_file("3d.png", FileOptions::DEFAULT).unwrap();
        zip.write_all(&encode_png(&self.preview)).unwrap();

        progress.set_total(self.layers.len() as u64);
        for (i, layer) in self.layers.iter().enumerate() {
            progress.set_complete(i as u64);
            zip.start_file(format!("{}.png", i + 1), FileOptions::DEFAULT)
                .unwrap();
            zip.write_all(layer).unwrap();
        }

        drop(zip);
        ser.write_bytes(&bytes);
        progress.set_finished();
    }

    pub fn deserialize<T: Read + Seek>(reader: T) -> Result<Self> {
        let mut zip = ZipArchive::new(reader)?;

        let meta = (zip.by_name("meta.json").ok())
            .map(serde_json::from_reader::<_, Meta>)
            .transpose()?
            .unwrap_or_default();
        let layer_info = serde_json::from_reader::<_, Vec<LayerInfo>>(zip.by_name("info.json")?)?;
        let plate = serde_json::from_reader::<_, Plate>(zip.by_name("plate.json")?)?;
        let profile = serde_json::from_reader::<_, Profile>(zip.by_name("profile.json")?)?;

        let mut options = zip.by_name("options.json");
        if options.is_err() {
            drop(options);
            options = zip.by_name("slicer.json");
        }

        let options = serde_json::from_reader::<_, Options>(options?)?;

        let preview = decode_png(&read_to_bytes(zip.by_name("3d.png")?)?)?;
        let layers = (0..layer_info.len())
            .map(|i| read_to_bytes(zip.by_name(&format!("{}.png", i + 1))?))
            .collect::<Result<Vec<_>>>()?;

        Ok(File {
            meta,
            plate,
            options,
            profile,
            preview,

            layer_info,
            layers,
        })
    }

    pub fn into_layers(&self) -> impl ParallelIterator<Item = common::slice::Layer> {
        self.layers.par_iter().enumerate().map(|(i, layer)| {
            let data = LayerDecoder::new(layer).runs().collect();

            common::slice::Layer::new(
                data,
                self.profile.depth.convert() * (i + 1) as f32,
                ExposureConfig::default(),
            )
        })
    }

    pub fn set_preview(&mut self, preview: &RgbaImage) {
        self.preview = preview.to_owned().into();
    }

    pub fn slice_config(&self) -> SliceConfig {
        let platform_size = Vector3::new(
            self.options.x_pixel_size * self.options.p_width as f32,
            self.options.y_pixel_size * self.options.p_height as f32,
            (self.profile.depth * self.layers.len() as f32).convert(),
        );

        SliceConfig {
            mode: SliceMode::Raster,
            supersample: Default::default(),
            exposure_remap: Default::default(),
            platform_resolution: Vector2::new(self.options.p_width, self.options.p_height),
            platform_size,
            slice_height: self.profile.depth.convert(),
            exposure_config: ExposureConfig::default(),
            first_exposure_config: ExposureConfig::default(),
            first_layers: Height::Layers(0),
            transition_layers: Height::Layers(0),
        }
    }
}
