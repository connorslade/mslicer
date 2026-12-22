use std::{
    env,
    fs::{self, File},
    io::{BufReader, Write, stdout},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{Context, Ok, Result};
use msla_format::{
    LazyFormat, Progress, SlicedFile,
    rle::png::{self, ColorType},
    serde::DynamicSerializer,
};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let input = PathBuf::from(args.next().context("No input path.")?);
    let output = PathBuf::from(args.next().context("No output path.")?);
    fs::create_dir_all(&output)?;

    let format = LazyFormat::from_path(&input).context("Unknown format extension.")?;
    let reader = BufReader::new(File::open(input)?);

    let file = SlicedFile::deserialize_reader(format, reader)?;
    let layers = file.into_layers(&Progress::new());

    let size = file.slice_config().platform_resolution;
    let count = layers.len();

    let mut log = stdout();
    for (i, layer) in layers.into_iter().enumerate() {
        log.write_fmt(format_args!("\r{}/{count}", i + 1))?;
        log.flush()?;
        let runs = Arc::into_inner(layer.data).unwrap();

        let mut ser = DynamicSerializer::new();
        let mut out = png::PngEncoder::new(&mut ser, ColorType::Grayscale, size);
        out.write_image_data(runs);
        out.write_end();

        fs::write(output.join(format!("{i}.png")), ser.into_inner())?;
    }

    log.write_all(b"\n")?;
    Ok(())
}
