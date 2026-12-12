use std::{fs::File, mem, path::PathBuf, sync::Arc};

use clone_macro::clone;
use common::{
    progress::{CombinedProgress, Progress},
    serde::DynamicSerializer,
    slice::{Layer, SliceConfig},
};
use image::RgbaImage;
use raster_format::{
    RasterExposure,
    format::{LazyRasterFormat, export::RasterExportFormat},
};

use crate::{
    core::slice::SliceOperation,
    interface::panels::Tab,
    task::{PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

pub struct SaveSliced {
    progress: CombinedProgress<2>,
    file_name: String,
    handle: TaskThread<()>,
}

impl SaveSliced {
    // todo: clean up ↓
    pub fn new(
        (format, layers, config, preview): (
            RasterExportFormat,
            Arc<Vec<Layer>>,
            SliceConfig,
            Arc<RgbaImage>,
        ),
        file_name: String,
        callback: impl FnOnce(Vec<u8>) + Send + 'static,
    ) -> Self {
        let progress = CombinedProgress::new();
        let handle = TaskThread::spawn(clone!([progress], move || {
            let mut file = RasterExposure::from_layers(&progress[0], &config, &*layers, format);
            file.set_preview(&preview);

            let mut serializer = DynamicSerializer::new();
            file.serialize(&mut serializer, &progress[1]);
            callback(serializer.into_inner());
        }));
        SaveSliced {
            progress,
            file_name,
            handle,
        }
    }
}

impl Task for SaveSliced {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Failed to Write Slice Result")
            .into_poll_result(|_| PollResult::complete())
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Writing Slice Result".into(),
            details: Some(format!("Saving to {}", self.file_name)),
            progress: self.progress.progress(),
        })
    }
}

pub struct LoadSliced {
    progress: Progress,
    operation: Option<SliceOperation>,
    path: PathBuf,

    handle: TaskThread<(SliceConfig, Vec<Layer>, Vec<RgbaImage>)>,
}

impl LoadSliced {
    pub fn new(path: PathBuf) -> Self {
        let progress = Progress::new();
        let operation = SliceOperation::new(
            Progress::already_complete(),
            CombinedProgress::already_complete(),
            None,
        );

        let handle = TaskThread::spawn(clone!([path, progress], move || {
            let ext = path.extension().unwrap().to_string_lossy();
            let format = LazyRasterFormat::from_extension(&ext).unwrap();

            let file = File::open(path).unwrap();
            let file = RasterExposure::deserialize_reader(format, file).unwrap();

            (
                file.slice_config(),
                file.into_layers(&progress),
                file.previews(),
            )
        }));

        Self {
            progress,
            operation: Some(operation),
            path,

            handle,
        }
    }
}

impl Task for LoadSliced {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        self.handle
            .poll(app, "Failed to Load Sliced File")
            .into_poll_result(|(config, layers, image)| {
                app.config.ui.recents.add_recent(mem::take(&mut self.path));

                let operation = self.operation.take().unwrap();
                operation.add_raster_result(config, layers, None);
                (image.into_iter()).for_each(|x| operation.add_preview(x));
                operation.set_loaded();

                app.slice_operation.replace(operation);
                app.panels.focus_tab(Tab::Sliced);

                PollResult::complete()
            })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Load Sliced".into(),
            details: (self.path.file_name())
                .map(|name| format!("Loading {}", name.to_string_lossy())),
            progress: self.progress.progress(),
        })
    }
}
