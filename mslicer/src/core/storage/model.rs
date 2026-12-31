use std::sync::Arc;

use anyhow::{Result, bail};
use common::serde::{Deserializer, SerdeExt, Serializer};
use nalgebra::Vector3;
use slicer::geometry::mesh::Mesh;

use crate::core::{
    project::{
        Collection, CollectionId, RenameState,
        model::{
            Model,
            transform::{ModelOrigin, ModelUnit, Transform},
        },
    },
    storage::Serde,
};

#[derive(Debug)]
pub struct ModelInfo {
    mesh: u32,
    collection: Option<CollectionId>,

    name: String,
    color: Vector3<f32>,
    exposure: u8,
    hidden: bool,

    // todo: replace with Transform?
    position: Vector3<f32>,
    scale: Vector3<f32>,
    rotation: Vector3<f32>,
    unit: ModelUnit,
    origin: ModelOrigin,
}

impl ModelInfo {
    pub fn new(mesh: u32, model: &Model) -> Self {
        Self {
            mesh,
            collection: model.collection,
            name: model.name.to_owned(),
            color: model.color.into(),
            exposure: model.exposure,
            hidden: model.hidden,

            position: model.transform().position,
            scale: model.transform().scale,
            rotation: model.transform().rotation,
            unit: model.transform().unit,
            origin: model.transform().origin,
        }
    }

    pub fn into_model(self, meshes: &[Arc<Mesh>]) -> Model {
        let mesh = meshes[self.mesh as usize].clone();
        let transform = Transform {
            position: self.position,
            scale: self.scale,
            rotation: self.rotation,
            unit: self.unit,
            origin: self.origin,
        };

        Model::new(mesh, transform)
            .with_name(self.name)
            .with_color(self.color.into())
            .with_exposure(self.exposure)
            .with_hidden(self.hidden)
            .with_collection(self.collection)
    }
}

impl Serde for ModelInfo {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        // Mesh reference
        ser.write_u32_be(self.mesh);

        // Model properties
        if let Some(collection) = self.collection {
            ser.write_bool(true);
            ser.write_u32_be(collection.raw());
        } else {
            ser.write_bool(false);
        }

        ser.write_u32_be(self.name.len() as u32);
        ser.write_bytes(self.name.as_bytes());
        self.unit.serialize(ser);
        Vector3::from(self.color).serialize(ser);
        ser.write_u8(self.exposure);
        ser.write_bool(self.hidden);

        // Mesh properties
        self.position.serialize(ser);
        self.scale.serialize(ser);
        self.rotation.serialize(ser);
        self.origin.serialize(ser);
    }

    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self> {
        Ok(Self {
            mesh: des.read_u32_be(),
            collection: if version < 9 {
                None
            } else {
                des.read_bool()
                    .then(|| CollectionId::from_raw(des.read_u32_be()))
            },
            name: {
                let name_len = des.read_u32_be();
                let data = des.read_bytes(name_len as usize);
                String::from_utf8_lossy(&data).into_owned()
            },
            unit: if version < 12 {
                ModelUnit::Millimeters
            } else {
                ModelUnit::deserialize(des, version)?
            },
            color: Vector3::<f32>::deserialize(des),
            exposure: if version < 4 { 255 } else { des.read_u8() },
            hidden: des.read_bool(),
            position: Vector3::<f32>::deserialize(des),
            scale: Vector3::<f32>::deserialize(des),
            rotation: Vector3::<f32>::deserialize(des),
            origin: ModelOrigin::deserialize(des, version)?,
        })
    }
}

impl Serde for ModelUnit {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            Self::Custom(factor) => {
                ser.write_u8(0);
                ser.write_f32_be(*factor);
            }
            Self::Millimeters => ser.write_u8(1),
            Self::Centimeters => ser.write_u8(2),
            Self::Meters => ser.write_u8(3),
            Self::Inches => ser.write_u8(4),
        };
    }

    fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Result<Self> {
        Ok(match des.read_u8() {
            0 => Self::Custom(des.read_f32_be()),
            1 => Self::Millimeters,
            2 => Self::Centimeters,
            3 => Self::Meters,
            4 => Self::Inches,
            x => bail!("Unknown mesh unit id: {x}"),
        })
    }
}

impl Serde for ModelOrigin {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            ModelOrigin::Inherent => ser.write_u8(0),
            ModelOrigin::Center2D => ser.write_u8(1),
            ModelOrigin::Center3D => ser.write_u8(2),
        }
    }

    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self> {
        if version < 20 {
            return Ok(Self::Inherent);
        }

        Ok(match des.read_u8() {
            0 => Self::Inherent,
            1 => Self::Center2D,
            2 => Self::Center3D,
            x => bail!("Unknown model origin id: {x}"),
        })
    }
}

impl Serde for Collection {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u32_be(self.id.raw());
        ser.write_u32_be(self.name.len() as u32);
        ser.write_bytes(self.name.as_bytes());
        ser.write_bool(self.collapsed);
    }

    fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Result<Self> {
        Ok(Self {
            id: CollectionId::from_raw(des.read_u32_be()),
            name: {
                let len = des.read_u32_be();
                let data = des.read_bytes(len as usize);
                String::from_utf8_lossy(&data).into_owned()
            },
            collapsed: des.read_bool(),
            rename: RenameState::None,
        })
    }
}
