use std::{collections::HashMap, sync::Arc};

use anyhow::Result;
use anyhow::ensure;
use common::serde::SerdeExt;
use common::{
    progress::Progress,
    serde::{Deserializer, Serializer},
};
use const_format::concatcp;
use nalgebra::Vector3;
use slicer::geometry::mesh::Mesh;

use crate::core::config::printers::PrinterPreset;
use crate::core::{
    config::printers::Printer,
    project::{Collection, CollectionId, Project, config::SliceParameters, export::ExportConfig},
    storage::{Serde, VERSION, model::ModelInfo},
};

const DESCRIPTION: &str = concatcp!(
    "Saved by mslicer v",
    crate::VERSION,
    " (https://mslicer.com)"
);

impl Project {
    pub fn serialize<T: Serializer>(&self, ser: &mut T, progress: Progress) {
        ser.write_u16_be(VERSION);

        ser.write_u32_be(DESCRIPTION.len() as u32);
        ser.write_bytes(DESCRIPTION.as_bytes());

        ser.write_u32_be(self.notes.len() as u32);
        ser.write_bytes(self.notes.as_bytes());

        self.slice.serialize(ser);
        self.printer.serialize(ser);
        self.export.serialize(ser);

        let mut total = 0;
        let mut map = HashMap::new();
        let mut meshes = Vec::new();

        ser.write_u32_be(self.models.len() as u32);
        for model in self.models.iter() {
            let id = model.mesh.id();
            let mesh = match map.get(&id) {
                Some(mesh) => *mesh,
                None => {
                    let mesh = map.len() as u32;
                    meshes.push(model.mesh.clone());
                    total += model.mesh.vertices.len() + model.mesh.faces.len();
                    map.insert(id, mesh);
                    mesh
                }
            };

            let info = ModelInfo::new(mesh, model);
            info.serialize(ser);
        }

        progress.set_total(total as u64);
        ser.write_u32_be(meshes.len() as u32);
        (meshes.iter()).for_each(|mesh| serialize_mesh_inner(ser, mesh, &progress));

        ser.write_u32_be(self.collections.len() as u32);
        self.collections.iter().for_each(|c| c.serialize(ser));
        progress.set_finished();
    }

    pub fn deserialize<T: Deserializer>(
        printer_presets: Vec<PrinterPreset>,
        des: &mut T,
        progress: Progress,
    ) -> Result<Project> {
        let version = des.read_u16_be();
        ensure!(
            (2..=VERSION).contains(&version),
            "Save version not supported."
        );

        let notes = if version >= 16 {
            let description_len = des.read_u32_be() as usize;
            des.advance_by(description_len);

            let notes_len = des.read_u32_be() as usize;
            String::from_utf8_lossy(&des.read_bytes(notes_len)).into_owned()
        } else {
            String::new()
        };

        // my bad... how important is it to support a format version that was
        // never even released? idk, but its like fine ig...
        let marker = des.pos();
        (version == 17).then(|| des.advance_by(1));

        let (slice, printer) = SliceParameters::deserialize(des, version)?;
        let printer = Printer::deserialize(des, version, marker, printer, &printer_presets)?;
        let export = ExportConfig::deserialize(des, version);

        let models = (0..des.read_u32_be())
            .map(|_| ModelInfo::deserialize(des, version))
            .collect::<Result<Vec<_>>>()?;

        progress.set_total((des.size() - des.pos()) as u64);
        let meshes = (0..des.read_u32_be())
            .map(|_| Arc::new(deserialize_mesh_inner(des, &progress)))
            .collect::<Vec<_>>();
        let models = models.into_iter().map(|x| x.into_model(&meshes)).collect();

        let collection_count = if version >= 9 { des.read_u32_be() } else { 0 };
        let collections = (0..collection_count)
            .map(|_| Collection::deserialize(des, version))
            .collect::<Result<Vec<_>>>()?;

        // kinda jank but it's whatever
        // todo: this
        if let Some(max_id) = collections.iter().map(|x| x.id.raw()).max() {
            CollectionId::bump_past(max_id);
        }

        progress.set_finished();
        Ok(Project {
            path: None,
            notes,

            printer,
            slice,
            support: Default::default(),
            export,

            models,
            collections,
        })
    }
}

fn serialize_mesh_inner<T: Serializer>(ser: &mut T, mesh: &Arc<Mesh>, progress: &Progress) {
    ser.write_u32_be(mesh.vertices.len() as u32);
    for vert in mesh.vertices.iter() {
        vert.serialize(ser);
        progress.add_complete(1);
    }

    ser.write_u32_be(mesh.faces.len() as u32);
    for face in mesh.faces.iter() {
        ser.write_u32_be(face[0]);
        ser.write_u32_be(face[1]);
        ser.write_u32_be(face[2]);
        progress.add_complete(3);
    }
}

fn deserialize_mesh_inner<T: Deserializer>(des: &mut T, progress: &Progress) -> Mesh {
    let verts = des.read_u32_be();
    let verts = (0..verts)
        .map(|_| Vector3::<f32>::deserialize(des))
        .inspect(|_| progress.add_complete(4 * 3))
        .collect::<Vec<_>>();

    let faces = des.read_u32_be();
    let faces = (0..faces)
        .map(|_| [des.read_u32_be(), des.read_u32_be(), des.read_u32_be()])
        .inspect(|_| progress.add_complete(4 * 3))
        .collect::<Vec<_>>();

    Mesh {
        vertices: verts.into_boxed_slice(),
        faces: faces.into_boxed_slice(),
    }
}
