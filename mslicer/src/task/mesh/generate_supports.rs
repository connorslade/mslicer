use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use clone_macro::clone;
use common::{progress::Progress, units::Milimeters};
use nalgebra::{Matrix4, Vector3};
use slicer::geometry::mesh::MeshId;
use tools::supports::{
    Support,
    auto::{AutoPlacement, MeshObstacle, PlacementConfig, PlacementResult, SupportPath},
    mesh::SupportPreset,
};

use crate::{
    core::{
        history::{Action, SupportChange},
        project::model::{Model, ModelId},
    },
    interface::popup::{Popup, PopupIcon},
    task::{PollResult, Task, TaskApp, TaskCancellationKey, TaskStatus, thread::TaskThread},
};

pub struct GenerateSupports {
    model: ModelId,
    mesh_id: MeshId,
    transform: Matrix4<f32>,
    preset: SupportPreset,
    placement: PlacementConfig,
    platform: Vector3<Milimeters>,
    foot_height: f32,
    raft_offset: f32,
    obstacle_sources: Vec<(ModelId, MeshId, Matrix4<f32>)>,
    support_sources: Vec<(ModelId, Support)>,

    progress: Progress,
    canceled: Arc<AtomicBool>,
    handle: TaskThread<PlacementResult>,
}

impl GenerateSupports {
    pub fn new(
        platform: Vector3<Milimeters>,
        placement: PlacementConfig,
        support: SupportPreset,
        foot_height: f32,
        raft_offset: f32,
        models: &[Model],
        model_id: ModelId,
    ) -> Option<Self> {
        let model = models.iter().find(|model| model.id == model_id)?;
        let progress = Progress::new();
        let canceled = Arc::new(AtomicBool::new(false));
        let generator = AutoPlacement::new(
            placement.clone(),
            support.clone(),
            platform,
            foot_height,
            raft_offset,
        );
        let obstacles = models
            .iter()
            .filter(|other| other.id != model_id && !other.hidden)
            .map(|other| {
                Some((
                    other.id,
                    MeshObstacle {
                        mesh: other.mesh.clone(),
                        bvh: other.bvh.as_ref()?.clone(),
                    },
                ))
            })
            .collect::<Option<Vec<_>>>()?;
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
        let support_sources = support_sources(models, model_id);
        let existing_supports = support_sources
            .iter()
            .map(|(_, support)| SupportPath::from(support))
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
                raft_offset,
                obstacle_sources,
                support_sources,

                handle: TaskThread::spawn(clone!([progress, canceled], move || {
                    generator.generate_supports(
                        &mesh,
                        &half_ege,
                        &bvh,
                        &obstacles,
                        &existing_supports,
                        &progress,
                        &canceled,
                    )
                })),
                progress,
                canceled,
            });
        }

        None
    }
}

impl Task for GenerateSupports {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        if self.canceled.load(Ordering::Relaxed) {
            return PollResult::complete();
        }
        self.handle
            .poll(app, "Failed to Generate Supports")
            .into_poll_result(|result| {
                let settings_match = app.project.support_config.preset == self.preset
                    && app.project.support_config.auto_placement == self.placement
                    && app.project.support_config.raft_height.raw() == self.foot_height
                    && app.project.support_config.raft_offset.raw() == self.raft_offset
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
                let supports_match =
                    support_sources(&app.project.models, self.model) == self.support_sources;
                if settings_match
                    && obstacles_match
                    && supports_match
                    && let Some(model) = app.project.model(self.model)
                {
                    if model.mesh.mesh_id() == self.mesh_id
                        && *model.mesh.transformation_matrix() == self.transform
                    {
                        let previous = model.supports.snapshot_paths();
                        let routed = result.supports.len();
                        model.supports.replace_auto(&self.preset, result.supports);
                        app.state.selected_supports.clear_model(self.model);
                        app.history.track(Action::Supports {
                            kind: SupportChange::Generated,
                            models: vec![(self.model, previous.0, previous.1)],
                        });
                        if routed == 0 {
                            let body = if result.candidates == 0 {
                                "No support contacts were found within the build volume. Try changing the model orientation or placement settings.".to_owned()
                            } else {
                                format!(
                                    "{} potential support contacts were found, but none could be routed clear of the models and existing supports within the build volume. Try changing the model orientation or placement settings, or place supports manually.",
                                    result.candidates
                                )
                            };
                            app.popup.open(Popup::simple(
                                "No Supports Generated",
                                PopupIcon::Info,
                                body,
                            ));
                        }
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

    fn cancellation_key(&self) -> Option<TaskCancellationKey> {
        Some(TaskCancellationKey::SupportGeneration(self.model))
    }

    fn cancel(&mut self) {
        self.canceled.store(true, Ordering::Relaxed);
    }
}

fn support_sources(models: &[Model], target: ModelId) -> Vec<(ModelId, Support)> {
    let mut sources = Vec::new();
    for model in models {
        if model.id == target {
            sources.extend(
                model
                    .supports
                    .manual()
                    .cloned()
                    .map(|support| (model.id, support)),
            );
        } else if !model.hidden {
            sources.extend(
                model
                    .supports
                    .all()
                    .cloned()
                    .map(|support| (model.id, support)),
            );
        }
    }
    sources
}
