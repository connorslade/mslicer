use anyhow::{Ok, Result, bail};
use nalgebra::{Vector2, Vector3};

use crate::core::{
    config::printers::{CustomPrinter, PresetGuid, Printer, PrinterPreset, find_global_preset},
    project::config::{PostProcessing, SliceParameters},
    storage::Serde,
};
use common::{
    serde::{Deserializer, SerdeExt, Serializer},
    slice::{ExposureConfig, ExposureRemap, Height, Supersample},
    units::{CentimetersPerSecond, Milimeter, Milimeters, Seconds},
};

impl Printer {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            Printer::Unset => ser.write_u8(0),
            Printer::Custom(custom) => {
                ser.write_u8(1);
                custom.serialize(ser);
            }
            Printer::Preset(preset) => {
                ser.write_u8(2);
                ser.write_u64_be(preset.guid().into_inner());
                CustomPrinter::from_printer(self).serialize(ser);
            }
        }
    }

    pub fn deserialize<T: Deserializer>(
        des: &mut T,
        version: u16,
        marker: usize,
        printer: Option<CustomPrinter>,
        user: &[PrinterPreset],
    ) -> Result<Self> {
        if version >= 19 {
            return Ok(match des.read_u8() {
                0 => Printer::Unset,
                1 => CustomPrinter::deserialize(des).into(),
                2 => {
                    let guid = PresetGuid::from_raw(des.read_u64_be());
                    let fallback = CustomPrinter::deserialize(des);
                    Printer::lookup_preset(guid, Some(fallback), user)
                }
                x => bail!("Unknown selected printer type ({x})"),
            });
        }

        let printer = printer.unwrap();
        if version == 18 {
            printer_ref(des, 18, printer, user)
        } else if version == 17 {
            des.execute_at(marker, |des| printer_ref(des, 17, printer, user))
        } else {
            Ok(match find_global_preset(&printer) {
                Some(guid) => Printer::lookup_preset(guid, Some(printer), user),
                None => Self::Custom(printer),
            })
        }
    }
}

fn printer_ref<T: Deserializer>(
    des: &mut T,
    version: u16,
    printer: CustomPrinter,
    user: &[PrinterPreset],
) -> Result<Printer> {
    Ok(match des.read_u8() {
        0 => Printer::Unset,
        1 => Printer::Custom(printer),
        2 => {
            let guid = if version == 17 {
                // Keep the MSB's value the same
                let guid = des.read_u32_be() as u64;
                guid & 0x7FFFFFFF | (guid >> 31) << 63
            } else {
                des.read_u64_be()
            };

            Printer::lookup_preset(PresetGuid::from_raw(guid), Some(printer), user)
        }
        x => bail!("Unknown selected printer type ({x})"),
    })
}

impl CustomPrinter {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.resolution.serialize(ser);
        self.volume.map(|x| x.raw()).serialize(ser);
    }

    fn deserialize<T: Deserializer>(des: &mut T) -> Self {
        Self {
            resolution: Vector2::deserialize(des),
            volume: Vector3::deserialize(des).map(Milimeters::new),
        }
    }
}

impl SliceParameters {
    // todo : use trait again
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.supersample.serialize(ser);
        self.exposure_remap.serialize(ser);
        ser.write_f32_be(self.layer_height.raw());
        self.exposure.serialize(ser);
        self.bottom_exposure.serialize(ser);
        self.bottom_height.serialize(ser);
        self.transition_height.serialize(ser);
        self.post_processing.serialize(ser);
    }

    pub fn deserialize<T: Deserializer>(
        des: &mut T,
        version: u16,
    ) -> Result<(Self, Option<CustomPrinter>)> {
        // old slice mode setting: raster or vector (removed).
        // version <  6: {2 -> Vector, 0, 1, 3 -> Raster}
        // version >= 6: {1 -> Vector, 0 -> Raster}
        (version < 18).then(|| des.advance_by(1));

        let supersample = match version {
            ..5 => Default::default(),
            5..14 => Supersample::splat(des.read_u8()),
            _ => Supersample::deserialize(des, version)?,
        };

        let exposure_remap = if version < 8 {
            Default::default()
        } else {
            ExposureRemap::deserialize(des, version)?
        };

        let printer = (version < 19).then(|| CustomPrinter::deserialize(des));
        let this = Self {
            supersample,
            anisotropic_supersample: supersample.xy != supersample.z,
            exposure_remap,
            layer_height: Milimeters::new(des.read_f32_be()),
            exposure: ExposureConfig::deserialize(des, version)?,
            bottom_exposure: ExposureConfig::deserialize(des, version)?,
            bottom_height: Height::deserialize(des, version)?,
            transition_height: Height::deserialize(des, version)?,
            post_processing: PostProcessing::deserialize(des, version)?,
        };

        Ok((this, printer))
    }
}

impl Serde for ExposureConfig {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_f32_be(self.exposure_time.raw());
        ser.write_f32_be(self.exposure_delay.raw());
        ser.write_u8(self.pwm);
        ser.write_f32_be(self.lift_distance.raw());
        ser.write_f32_be(self.lift_speed.raw());
        ser.write_f32_be(self.retract_speed.raw());
    }

    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self> {
        Ok(Self {
            exposure_time: Seconds::new(des.read_f32_be()),
            exposure_delay: Seconds::new(if version < 7 { 0.0 } else { des.read_f32_be() }),
            pwm: if version < 3 { 255 } else { des.read_u8() },

            lift_distance: Milimeters::new(des.read_f32_be()),
            lift_speed: CentimetersPerSecond::new(des.read_f32_be()),
            retract_speed: {
                (version < 13).then(|| des.advance_by(4));
                CentimetersPerSecond::new(des.read_f32_be())
            },
        })
    }
}

impl Serde for ExposureRemap {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_f32_be(self.start);
        ser.write_f32_be(self.end);
        self.control[0].serialize(ser);
        self.control[1].serialize(ser);
    }

    fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Result<Self> {
        Ok(Self {
            start: des.read_f32_be(),
            end: des.read_f32_be(),
            control: [Vector2::deserialize(des), Vector2::deserialize(des)],
        })
    }
}

impl Serde for Height {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            Height::Layers(layers) => {
                ser.write_u8(0);
                ser.write_u32_be(*layers);
            }
            Height::Distance(length) => {
                ser.write_u8(1);
                ser.write_f32_be(length.get::<Milimeter>());
            }
        }
    }

    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self> {
        if version < 15 {
            return Ok(Self::Layers(des.read_u32_be()));
        }

        let tag = des.read_u8();
        Ok(match tag {
            0 => Self::Layers(des.read_u32_be()),
            1 => Self::Distance(Milimeters::new(des.read_f32_be())),
            x => bail!("Unknown type of height ({x})"),
        })
    }
}

impl Serde for Supersample {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u8(self.xy);
        ser.write_u8(self.z);
    }

    fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Result<Self> {
        Ok(Self {
            xy: des.read_u8(),
            z: des.read_u8(),
        })
    }
}
