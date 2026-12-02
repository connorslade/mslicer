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

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use common::progress::Progress;
    use nalgebra::Vector3;
    use slicer::geometry::{
        mesh::{HalfEdgeMesh, Mesh},
        partitioning::Bvh,
    };

    use super::GenerateSupports;
    use crate::{
        core::{
            config::Config,
            history::History,
            project::{Project, model::Model},
            state::UiState,
        },
        interface::{panels::Panels, popup::PopupManager},
        task::{
            Task, TaskApp,
            thread::{TaskResult, TaskThread},
        },
    };

    fn applied_support_count_after(change: impl FnOnce(&mut Project)) -> (usize, usize) {
        applied_support_count_after_with_cancel(change, false)
    }

    fn applied_support_count_after_with_cancel(
        change: impl FnOnce(&mut Project),
        cancel_before_poll: bool,
    ) -> (usize, usize) {
        let mesh = Mesh::new(
            vec![
                Vector3::new(-5.0, -5.0, 10.0),
                Vector3::new(-5.0, 5.0, 10.0),
                Vector3::new(5.0, -5.0, 10.0),
            ],
            vec![[0, 1, 2]],
        );
        let mut model = Model::from_mesh(mesh);
        model.bvh = Some(Arc::new(Bvh::build(model.mesh.inner(), Progress::new())));
        model.half_edge = Some(Arc::new(HalfEdgeMesh::build_from_mesh(model.mesh.inner())));
        let id = model.id;
        let mut project = Project::default();
        project.models.push(model);

        let settings = &project.support_config;
        let mut task = GenerateSupports::new(
            project.slice_config.platform_size,
            settings.auto_placement.clone(),
            settings.preset.clone(),
            settings.raft_height.raw(),
            settings.raft_offset.raw(),
            &project.models,
            id,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let generated = loop {
            match task.handle.poll_ignore_err() {
                TaskResult::Completed(result) => break result,
                TaskResult::Pending => {
                    assert!(
                        Instant::now() < deadline,
                        "support generation did not finish"
                    );
                    thread::yield_now();
                }
                _ => panic!("support generation failed"),
            }
        };
        assert!(!generated.supports.is_empty());

        change(&mut project);
        task.handle = TaskThread::complete(generated);
        if cancel_before_poll {
            task.cancel();
        }
        let mut config = Config::default();
        let mut panels = Panels::new(&mut config);
        let mut config_dir = PathBuf::new();
        let mut popup = PopupManager::default();
        let mut slice_operation = None;
        let mut state = UiState::default();
        let mut history = History::default();
        let mut app = TaskApp {
            config_dir: &mut config_dir,
            panels: &mut panels,
            popup: &mut popup,
            slice_operation: &mut slice_operation,
            state: &mut state,
            config: &mut config,
            project: &mut project,
            history: &mut history,
        };
        let poll = task.poll(&mut app);
        assert!(poll.complete);
        (
            project.models[0].supports.automatic().count(),
            history.history.len(),
        )
    }

    #[test]
    fn stale_auto_generation_is_discarded_after_project_changes() {
        let (supports, history) = applied_support_count_after(|_| {});
        assert!(supports > 0);
        assert_eq!(history, 1);

        let settings_changed = applied_support_count_after(|project| {
            project.support_config.auto_placement.min_spacing += 1.0;
        });
        assert_eq!(settings_changed, (0, 0));

        let transform_changed = applied_support_count_after(|project| {
            project.models[0]
                .mesh
                .set_position(Vector3::new(1.0, 0.0, 0.0));
        });
        assert_eq!(transform_changed, (0, 0));

        let obstacles_changed = applied_support_count_after(|project| {
            let mesh = project.models[0].mesh.clone();
            project.models.push(Model::from_mesh(mesh));
        });
        assert_eq!(obstacles_changed, (0, 0));

        let hidden_model_added = applied_support_count_after(|project| {
            let mesh = project.models[0].mesh.clone();
            project
                .models
                .push(Model::from_mesh(mesh).with_hidden(true));
        });
        assert!(hidden_model_added.0 > 0);
        assert_eq!(hidden_model_added.1, 1);

        let supports_changed = applied_support_count_after(|project| {
            project.models[0].supports.add_manual(
                &project.support_config.preset,
                [
                    Vector3::new(0.0, 0.0, 10.0),
                    Vector3::new(0.0, 0.0, 8.0),
                    Vector3::new(0.0, 0.0, 3.0),
                ],
            );
        });
        assert_eq!(supports_changed, (0, 0));
    }

    #[test]
    fn canceled_completed_generation_does_not_apply_paths() {
        assert_eq!(
            applied_support_count_after_with_cancel(|_| {}, true),
            (0, 0)
        );
    }
}
