use std::{env, fs::File, io::BufReader, path::PathBuf};

use anyhow::{Context, Ok, Result};
use msla_format::{LazyFormat, Progress, SlicedFile};

fn main() -> Result<()> {
    let path = PathBuf::from(env::args().skip(1).next().context("No input path.")?);
    let format = LazyFormat::from_path(&path).context("Unknown format extension.")?;
    let reader = BufReader::new(File::open(path)?);

    let file = SlicedFile::deserialize_reader(format, reader)?;
    let layers = file.into_layers(&Progress::new());

    let mut count = 0;
    for layer in layers.into_iter() {
        count += (layer.data.iter())
            .filter(|r| r.value != 0)
            .map(|r| r.length)
            .sum::<u64>();
    }

    println!("File contains {count} voxels.");
    Ok(())
}
