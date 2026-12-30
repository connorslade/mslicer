use std::sync::Arc;

use clone_macro::clone;
use common::progress::Progress;
use slicer::geometry::mesh::MeshInner;

use crate::{
    core::project::model::{Model, ModelId},
    task::{PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct FlipWinding {
    progress: Progress,
    handle: TaskThread<MeshInner>,

    model: ModelId,
}

impl FlipWinding {
    pub fn new(model: &Model) -> Self {
        let progress = Progress::new();
        let mesh = model.mesh.clone();
        let model = model.id;

        let handle = TaskThread::spawn(clone!([progress], move || {
            progress.set_total(mesh.faces.len() as u64);
            let mut flipped = Vec::with_capacity(mesh.faces.len());
            for [a, b, c] in mesh.faces.iter() {
                flipped.push([*a, *c, *b]);
                progress.add_complete(1);
            }

            progress.set_finished();
            MeshInner {
                vertices: mesh.vertices.clone(),
                faces: flipped.into_boxed_slice(),
            }
        }));

        Self {
            progress,
            handle,
            model,
        }
    }
}

impl Task for FlipWinding {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Failed to Flip Winding Order")
            .into_poll_result(|mesh| {
                let Some(model) = app.project.model(self.model) else {
                    return PollResult::complete();
                };

                model.replace_mesh(Arc::new(mesh), None);
                PollResult::complete()
            })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Flipping Winding Order".into(),
            details: None,
            progress: self.progress.progress(),
        })
    }
}
