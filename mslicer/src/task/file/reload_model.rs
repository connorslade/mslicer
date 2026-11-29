use std::{fs::File, io::BufReader, mem, path::PathBuf};

use anyhow::Context;
use clone_macro::clone;
use common::{progress::Progress, serde::ReaderDeserializer};
use mesh_format::{Format, load_mesh};

use slicer::geometry::mesh::Mesh;
use tracing::info;

use crate::{
    core::project::model::ModelId,
    task::{MeshAnalysis, PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct ReloadModel {
    progress: Progress,
    handle: TaskThread<Mesh>,

    model: ModelId,
    path: PathBuf,
    name: String,
}

impl ReloadModel {
    pub fn new(model: ModelId, name: String, path: PathBuf) -> Self {
        let ext = (path.extension().context("Unspecified file type").unwrap()).to_string_lossy();
        let format = Format::from_extension(&ext).unwrap();

        let file = File::open(&path).unwrap();
        let des = ReaderDeserializer::new(BufReader::new(file));

        let progress = Progress::new();
        Self {
            handle: TaskThread::spawn(clone!([progress], move || {
                let mesh = load_mesh(des, format, &progress).unwrap();
                Mesh::new_boxed_centered(mesh.verts, mesh.faces)
            })),
            progress,

            model,
            path,
            name,
        }
    }
}

impl Task for ReloadModel {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        (self.handle.poll(app, "Failed to Load Model")).into_poll_result(|mesh| {
            info!(
                "Reloaded model `{}` with {} faces",
                self.name,
                mesh.face_count()
            );

            let platform_size = app.project.slice_config.platform_size;
            if let Some(model) = app.project.model(self.model) {
                app.config.ui.recents.add_recent(self.path.to_path_buf());
                model.replace_mesh(mesh, Some(mem::take(&mut self.path)), &platform_size);
                app.state.selected_supports.clear_model(self.model);
                PollResult::complete().with_task(MeshAnalysis::new(model))
            } else {
                PollResult::complete()
            }
        })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Reloading Model".into(),
            details: Some(format!("Loading `{}`", self.name)),
            progress: self.progress.progress(),
        })
    }
}
