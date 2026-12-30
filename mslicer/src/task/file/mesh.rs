use std::{
    fs::File,
    io::{BufReader, BufWriter},
    mem,
    path::PathBuf,
    sync::Arc,
};

use anyhow::Result;
use clone_macro::clone;
use common::{
    progress::Progress,
    serde::{ReaderDeserializer, WriterSerializer},
};
use mesh_format::{Format, load_mesh, save_mesh};

use slicer::geometry::mesh::Mesh;
use tracing::info;

use crate::{
    core::{
        history::Change,
        project::model::{Model, transform::Transform},
    },
    task::{MeshAnalysis, PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct MeshLoad {
    progress: Progress,
    handle: TaskThread<Mesh>,

    name: String,
    file: Option<PathBuf>,
}

impl MeshLoad {
    pub fn file(path: PathBuf, name: String, format: String) -> Result<Self> {
        let file = File::open(&path)?;
        let format = Format::from_extension(&format).unwrap();
        let des = ReaderDeserializer::new(BufReader::new(file));
        let progress = Progress::new();

        Ok(Self {
            handle: TaskThread::spawn(clone!([progress], move || {
                load_mesh(des, format, &progress).unwrap().into()
            })),
            progress,

            name,
            file: Some(path),
        })
    }

    pub fn complete(name: String, mesh: Mesh) -> Self {
        Self {
            progress: Progress::already_complete(),
            handle: TaskThread::complete(mesh),

            name,
            file: None,
        }
    }
}

impl Task for MeshLoad {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        (self.handle.poll(app, "Failed to Load Model")).into_poll_result(|mesh| {
            let (name, faces) = (&self.name, mesh.faces.len());
            info!("Loaded model `{name}` with {faces} faces",);

            if let Some(path) = self.file.as_ref() {
                app.config.ui.recents.add_recent(path.to_path_buf());
            }

            let model = Model::new(Arc::new(mesh), Transform::identity())
                .with_name(mem::take(&mut self.name))
                .width_file(self.file.take())
                .with_random_color();
            let result = PollResult::complete().with_task(MeshAnalysis::new(&model));
            app.history.track(Change::ModelAdded { id: model.id });
            app.project.models.push(model);
            result
        })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Loading Model".into(),
            details: Some(format!("Loading `{}`", self.name)),
            progress: self.progress.progress(),
        })
    }
}

pub struct MeshSave {
    progress: Progress,
    handle: TaskThread<()>,
}

impl MeshSave {
    pub fn new(path: PathBuf, format: Format, mesh: Arc<Mesh>) -> Self {
        // SAFETY: Both MeshInner and mesh_format::Mesh have the same layout.
        let mesh = unsafe { mem::transmute::<Arc<Mesh>, Arc<mesh_format::Mesh>>(mesh) };
        let progress = Progress::new();

        let handle = TaskThread::spawn(clone!([progress], move || {
            let file = File::create(path).unwrap();
            let mut ser = WriterSerializer::new(BufWriter::new(file));
            save_mesh(&mut ser, format, &progress, &mesh);
        }));

        Self { progress, handle }
    }
}

impl Task for MeshSave {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Failed to Save Mesh")
            .into_poll_result(|_| PollResult::complete())
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Saving Mesh".into(),
            details: None, // todo: use file name?
            progress: self.progress.progress(),
        })
    }
}
