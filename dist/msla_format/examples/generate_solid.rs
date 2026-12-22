use std::{env, fs::File, io::BufWriter, path::PathBuf, sync::Arc};

use anyhow::{Context, Ok, Result};
use msla_format::{
    Layer, LazyFormat, Progress, Run, SlicedFile, export::FileExport, external::nalgebra::Vector2,
    serde::WriterSerializer, slice::SliceConfig,
};

const PLATFORM: Vector2<u32> = Vector2::new(11_520, 5_120);
const LAYERS: u32 = 10;

fn main() -> Result<()> {
    let path = PathBuf::from(env::args().skip(1).next().context("No output path.")?);
    let format = LazyFormat::from_path(&path).context("Unknown format.")?;

    let config = SliceConfig {
        platform_resolution: PLATFORM,
        ..Default::default()
    };

    let pixels = PLATFORM.x as u64 * PLATFORM.y as u64;
    let runs = Arc::new(vec![Run::new(pixels, 255)]);

    let layers = (0..LAYERS)
        .map(|i| {
            let height = config.default_height(i);
            let exposure = config.exposure_config(i).into_owned();
            Layer::new_arc(runs.clone(), height, exposure)
        })
        .collect::<Vec<_>>();

    let export = match format {
        LazyFormat::Ctb(_) => FileExport::Ctb(Default::default()), // default to v5
        LazyFormat::Goo => FileExport::Goo(Default::default()),
        LazyFormat::NanoDlp => FileExport::NanoDlp(Default::default()),
    };

    let mut ser = WriterSerializer::new(BufWriter::new(File::create(path)?));
    SlicedFile::from_layers(&Progress::new(), &config, layers, export)
        .serialize(&mut ser, &Progress::new());

    Ok(())
}
