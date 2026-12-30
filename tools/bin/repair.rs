use std::{
    env,
    fs::File,
    io::{BufReader, BufWriter},
    mem,
};

use anyhow::{Context, Result};

use common::{
    progress::Progress,
    serde::{ReaderDeserializer, WriterSerializer},
};
use mesh_format::Format;
use slicer::geometry::mesh::Mesh;
use tools::repair::MeshRepair;

const REPAIR: MeshRepair = MeshRepair {
    vertex_epsilon: 1e-4,
};

fn main() -> Result<()> {
    let path = (env::args().skip(1).next()).context("No input path supplied")?;

    let file = File::open(&path)?;
    let des = ReaderDeserializer::new(BufReader::new(file));
    let mesh = mesh_format::load_mesh(des, Format::Stl, &Progress::new())?;

    let result = REPAIR.repair(&mesh.into(), &Progress::new());
    println!("{result:?}");

    let repair = unsafe { mem::transmute::<Mesh, mesh_format::Mesh>(result.mesh) };

    let file = File::create("repair.stl")?;
    let mut ser = WriterSerializer::new(BufWriter::new(file));
    mesh_format::save_mesh(&mut ser, Format::Stl, &Progress::new(), &repair);

    Ok(())
}
