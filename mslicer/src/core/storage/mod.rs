use anyhow::Result;
use common::serde::{Deserializer, Serializer};

mod config;
mod export;
mod model;
mod post_process;
mod project;

/// Project format version. Value should be incremented whenever the save format
/// changes, even in development so anyone using the dev/prerelease versions
/// don't ruin their projects.
///
/// - v20 (???????) — Added model origin property
/// - v19 (???????) — Separated slice and printer parameters
/// - v18 (???????) — Removed slice mode, re-ordered printer ref, made printer
///   GUIDs 64 bit, and added format specific export options.
/// - v17 (???????) — Added selected printer.
/// - v16 (v0.10.0) — Added project notes and an ignored section with info about
///   the format in ASCII.
/// - v15 (v0.10.0) — Store first layers and transition layers as either a layer
///   count or a united distance.
/// - v14 (v0.10.0) — Separate XY and Z supersample antialiasing parameters. You
///   might not always want 3DAA or the (honestly slight) performance impact.
/// - v13 (v0.10.0) — Merge exposure config lift and retract distances. Since
///   these values really should always be the same.
/// - v12 (v0.9.0) — Store mesh units.
/// - v11 (v0.9.0) — Customizable variable layer height similarity threshold.
/// - v10 (v0.9.0) — Added variable layer height post processor.
/// - v9 (v0.8.0) — Added collections.
/// - v8 (v0.8.0) — Added exposure remapping curve to slice config.
/// - v7 (v0.7.0) — Added exposure delay option to exposure config.
/// - v6 (v0.7.0) — Store SliceMode (raster / vector) instead of the specific
///   Format to save to. Since slicing and encoding are now separated.
/// - v5 (v0.7.0) — Replaced the (inaccurate and incredibly slow) blur based anti aliasing with a super sampling approach.
/// - v4 (v0.6.0) — Added relative exposure value to models.
/// - v3 (v0.6.0) — Added the PWM value to SliceConfig -> ExposureConfig.
/// - v2 (v0.5.0) — A complete rewrite using a custom serilizer/deserilizer
///   because of the bincode drama...
const VERSION: u16 = 20;

// ↑ turns out that there was a point in time where the bincode serializer was
// using version `2`. its probably fine... note that the bincode versions wrote
// the version as a *little endian* *u32*.

// not to be confused with `SerdeExt` :)
trait Serde
where
    Self: Sized,
{
    fn serialize<T: Serializer>(&self, ser: &mut T);
    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self>;
}

#[cfg(test)]
mod test {
    use std::{env, fs::File, io::BufReader};

    use common::{progress::Progress, serde::ReaderDeserializer};

    use crate::core::project::Project;

    #[test]
    pub fn project_load() {
        let Ok(path) = env::var("PROJECT_PATH") else {
            return;
        };

        let file = File::open(path).unwrap();
        let mut des = ReaderDeserializer::new(BufReader::new(file));
        Project::deserialize(Vec::new(), &mut des, Progress::new()).unwrap();
    }
}
