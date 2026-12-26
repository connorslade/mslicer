use clone_macro::clone;
use common::{
    progress::Progress,
    units::{Milimeter, Milimeters},
};
use nalgebra::Vector3;
use tools::auto_layout::{self, Placement};

use crate::{
    core::project::model::Model,
    interface::tools::auto_layout::{apply_placement, layout_cache},
    task::{PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct AutoLayout {
    handle: TaskThread<Vec<Placement>>,
    progress: Progress,
}

impl AutoLayout {
    pub fn new(
        volume: Vector3<Milimeters>,
        models: &[Model],
        padding: Milimeters,
        segment_steps: f32,
    ) -> Self {
        let platform = volume.xy().map(|x| x.get::<Milimeter>());
        let padding = padding.get::<Milimeter>();

        let (mut cache, models) = layout_cache(padding, models);

        let progress = Progress::new();
        let handle = TaskThread::spawn(clone!([progress], move || {
            auto_layout::AutoLayoutNfp::new(platform, models, &mut cache)
                .segment_steps(segment_steps)
                .layout(progress)
                .1
        }));

        Self { handle, progress }
    }
}

impl Task for AutoLayout {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Failed to Layout Models")
            .into_poll_result(|placements| {
                for placement in placements.into_iter() {
                    apply_placement(&mut app.project.models, &placement)
                }

                PollResult::complete()
            })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Auto Layout".into(),
            details: None,
            progress: self.progress.progress(),
        })
    }
}
