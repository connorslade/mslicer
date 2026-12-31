use std::{collections::HashMap, mem, sync::Arc};

use clone_macro::clone;
use common::{container::ArrayCluster, progress::Progress};
use slicer::geometry::mesh::Mesh;

use crate::{
    core::project::{
        Collection,
        model::{Model, ModelId, transform::Transform},
    },
    task::{MeshAnalysis, PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct SplitBodies {
    parent: ModelId,
    collection: Collection,

    progress: Progress,
    handle: TaskThread<Vec<Mesh>>,
}

impl SplitBodies {
    pub fn new(model: &mut Model) -> Self {
        let collection = Collection::new(model.name.to_owned());
        let mesh = model.mesh.clone();

        let progress = Progress::new();
        Self {
            parent: model.id,
            handle: TaskThread::spawn(clone!([progress], move || {
                let mut clusters = ArrayCluster::new(mesh.vertices.len());
                progress.set_total(mesh.faces.len() as u64 * 3);
                for [a, b, c] in mesh.faces.iter() {
                    for (&a, &b) in [(a, b), (b, c), (c, a)] {
                        clusters.union(a, b);
                        progress.add_complete(1);
                    }
                }

                let mut out = Vec::new();
                for body in clusters.clusters() {
                    let mut verts = Vec::new();
                    let mut vert_cache = HashMap::<u32, u32>::new();
                    let mut faces = Vec::new();

                    let mut vert = |old: u32| {
                        if let Some(new) = vert_cache.get(&old) {
                            *new
                        } else {
                            let new = verts.len() as u32;
                            verts.push(mesh.vertices[old as usize]);
                            vert_cache.insert(old, new);
                            new
                        }
                    };

                    // if {a, b, c} ∈ body
                    for f @ [a, ..] in mesh.faces.iter() {
                        body.contains(a).then(|| faces.push(f.map(&mut vert)));
                    }

                    out.push(Mesh {
                        vertices: verts.into_boxed_slice(),
                        faces: faces.into_boxed_slice(),
                    });
                }

                progress.set_finished();
                out
            })),
            collection,
            progress,
        }
    }
}

impl Task for SplitBodies {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Unexpected Error Splitting Bodies")
            .into_poll_result(|meshes| {
                let mut result = PollResult::complete();

                let collection = mem::take(&mut self.collection);
                for (i, mesh) in meshes.into_iter().enumerate() {
                    let model = Model::new(Arc::new(mesh), Transform::identity())
                        .with_name(format!("Body {i}"))
                        .with_collection(Some(collection.id))
                        .with_random_color();
                    result = result.with_task(MeshAnalysis::new(&model));
                    app.project.models.push(model);
                }

                if let Some(model) = app.project.model(self.parent) {
                    model.collection = Some(collection.id);
                    model.hidden = true;
                }

                app.project.collections.push(collection);
                result
            })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Splitting Bodies".into(),
            details: None,
            progress: self.progress.progress(),
        })
    }
}
