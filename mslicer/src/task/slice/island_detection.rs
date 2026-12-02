use std::sync::Arc;

use clone_macro::clone;
use common::{progress::Progress, slice::Layer};
use nalgebra::Vector2;
use slicer::post_process::island_detection::detect_islands;

use crate::{
    core::slice::annotations::{Annotation, Annotations},
    task::{PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct IslandDetection {
    progress: Progress,
    handle: TaskThread<()>,
}

impl IslandDetection {
    pub fn new(
        resolution: Vector2<u32>,
        layers: Vec<Layer>,
        annotations: Arc<Annotations>,
    ) -> Self {
        let progress = Progress::new();
        Self {
            handle: TaskThread::spawn(clone!([layers, progress], move || {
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
        }
    }
}

impl Task for IslandDetection {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Unexpected Error Detecting Islands")
            .into_poll_result(|_| PollResult::complete())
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
    use crate::task::thread::TaskResult;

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
}
