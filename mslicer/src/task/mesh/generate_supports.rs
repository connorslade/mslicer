use clone_macro::clone;
use common::{progress::Progress, units::Milimeters};
use nalgebra::{Matrix4, Vector3};
use slicer::geometry::mesh::MeshId;
use tools::supports::{
    auto::{AutoPlacement, MeshObstacle, PlacementConfig},
    mesh::SupportPreset,
};

use crate::{
    core::project::model::{Model, ModelId},
    task::{PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

type RoutedSupports = Vec<[Vector3<f32>; 3]>;

pub struct GenerateSupports {
    model: ModelId,
    mesh_id: MeshId,
    transform: Matrix4<f32>,
    preset: SupportPreset,
    placement: PlacementConfig,
    platform: Vector3<Milimeters>,
    foot_height: f32,
    obstacle_sources: Vec<(ModelId, MeshId, Matrix4<f32>)>,

    progress: Progress,
    handle: TaskThread<RoutedSupports>,
}

impl GenerateSupports {
    pub fn new(
        platform: Vector3<Milimeters>,
        placement: PlacementConfig,
        support: SupportPreset,
        foot_height: f32,
        model: &Model,
        obstacles: Vec<(ModelId, MeshObstacle)>,
    ) -> Option<Self> {
        let progress = Progress::new();
        let generator =
            AutoPlacement::new(placement.clone(), support.clone(), platform, foot_height);
        let obstacle_sources = obstacles
            .iter()
            .map(|(id, obstacle)| {
                (
                    *id,
                    obstacle.mesh.mesh_id(),
                    *obstacle.mesh.transformation_matrix(),
                )
            })
            .collect();
        let obstacles = obstacles
            .into_iter()
            .map(|(_, obstacle)| obstacle)
            .collect::<Vec<_>>();

        if let Some(half_ege) = model.half_edge.clone()
            && let Some(bvh) = model.bvh.clone()
        {
            let mesh = model.mesh.clone();
            return Some(Self {
                model: model.id,
                mesh_id: model.mesh.mesh_id(),
                transform: *model.mesh.transformation_matrix(),
                preset: support,
                placement,
                platform,
                foot_height,
                obstacle_sources,

                handle: TaskThread::spawn(clone!([progress], move || {
                    generator.generate_supports(&mesh, &half_ege, &bvh, &obstacles, &progress)
                })),
                progress,
            });
        }

        None
    }
}

impl Task for GenerateSupports {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Failed to Generate Supports")
            .into_poll_result(|supports| {
                let settings_match = app.project.support_config.preset == self.preset
                    && app.project.support_config.auto_placement == self.placement
                    && app.project.support_config.raft_height.raw() == self.foot_height
                    && app.project.slice_config.platform_size.map(|x| x.convert()) == self.platform;
                let obstacles_match = app
                    .project
                    .models
                    .iter()
                    .filter(|model| model.id != self.model && !model.hidden)
                    .map(|model| {
                        (
                            model.id,
                            model.mesh.mesh_id(),
                            *model.mesh.transformation_matrix(),
                        )
                    })
                    .eq(self.obstacle_sources.iter().copied());
                if settings_match
                    && obstacles_match
                    && let Some(model) = app.project.model(self.model)
                {
                    if model.mesh.mesh_id() == self.mesh_id
                        && *model.mesh.transformation_matrix() == self.transform
                    {
                        model.supports.replace_auto(&self.preset, supports);
                        app.state.selected_supports.clear_model(self.model);
                    }
                }

                PollResult::complete()
            })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Generating Supports".into(),
            details: None,
            progress: self.progress.progress(),
        })
    }
}
