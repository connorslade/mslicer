use std::sync::Arc;

use clone_macro::clone;
use common::{progress::Progress, slice::Layer};
use nalgebra::Vector2;
use slicer::post_process::island_detection::detect_islands;

use crate::{
    core::slice::annotations::{Annotation, Annotations},
    task::{
        PollResult, Task, TaskApp, TaskStatus,
        thread::{TaskResult, TaskThread},
    },
};

pub struct IslandDetection {
    progress: Progress,
    handle: TaskThread<()>,
    annotations: Arc<Annotations>,
}

impl IslandDetection {
    pub fn new(
        resolution: Vector2<u32>,
        layers: Vec<Layer>,
        annotations: Arc<Annotations>,
    ) -> Self {
        let progress = Progress::new();
        annotations.start_island_scan();
        Self {
            handle: TaskThread::spawn(clone!([layers, progress, annotations], move || {
                let islands = detect_islands(resolution, &layers, progress, true);

                {
                    let mut locked = annotations.lock();
                    for (layer, runs) in islands
                        .into_iter()
                        .enumerate()
                        .filter(|(_, runs)| runs.len() > 1)
                    {
                        locked.insert_layer(Annotation::Island, layer + 1, &runs);
                    }
                }
                annotations.finish_island_scan();
            })),
            progress,
            annotations,
        }
    }
}

impl Task for IslandDetection {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        let result = self.handle.poll(app, "Unexpected Error Detecting Islands");
        if matches!(&result, TaskResult::Failed | TaskResult::Empty) {
            self.annotations.fail_island_scan();
        }
        result.into_poll_result(|_| PollResult::complete())
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Detecting Islands".into(),
            details: None,
            progress: self.progress.progress(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use common::{
        container::Run,
        slice::{ExposureConfig, Layer},
        units::Milimeters,
    };
    use nalgebra::Vector2;

    use super::{Annotations, IslandDetection};
    use crate::{
        core::{config::Config, history::History, project::Project, state::UiState},
        interface::{panels::Panels, popup::PopupManager},
        task::{
            Task, TaskApp,
            thread::{TaskResult, TaskThread},
        },
    };

    #[test]
    fn island_scan_marks_the_matching_raster_layer_and_updates_count() {
        let exposure = ExposureConfig::default();
        let layers = vec![
            Layer::new(
                vec![Run::new(16, 0)],
                Milimeters::new(0.05),
                exposure.clone(),
            ),
            Layer::new(
                vec![Run::new(5, 0), Run::new(1, 255), Run::new(10, 0)],
                Milimeters::new(0.1),
                exposure,
            ),
        ];
        let annotations = Arc::new(Annotations::default());
        assert_eq!(annotations.island_layers(), None);

        let mut task = IslandDetection::new(Vector2::new(4, 4), layers, annotations.clone());
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match task.handle.poll_ignore_err() {
                TaskResult::Completed(()) => break,
                TaskResult::Pending => {
                    assert!(Instant::now() < deadline, "island scan did not finish");
                    thread::yield_now();
                }
                _ => panic!("island scan failed"),
            }
        }

        assert_eq!(annotations.island_layers(), Some(1));
        let locked = annotations.lock();
        assert!(!locked.contains(0));
        assert!(locked.contains(1));
        assert_eq!(locked.get_layer(1), vec![Run::new(5, 0), Run::new(1, 1)]);
    }

    #[test]
    fn failed_island_worker_updates_sidebar_state() {
        let annotations = Arc::new(Annotations::default());
        annotations.start_island_scan();
        let mut task = IslandDetection {
            progress: common::progress::Progress::new(),
            handle: TaskThread::spawn(|| panic!("scan failed")),
            annotations: annotations.clone(),
        };
        let mut config_dir = PathBuf::new();
        let mut config = Config::default();
        let mut panels = Panels::new(&mut config);
        let mut popup = PopupManager::default();
        let mut slice_operation = None;
        let mut state = UiState::default();
        let mut project = Project::default();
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
        let deadline = Instant::now() + Duration::from_secs(2);
        while !annotations.island_scan_failed() {
            task.poll(&mut app);
            assert!(Instant::now() < deadline, "failed worker was not reported");
            thread::yield_now();
        }
        assert_eq!(annotations.island_layers(), None);
    }
}
