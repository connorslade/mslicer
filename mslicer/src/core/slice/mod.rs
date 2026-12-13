use std::{ops::Deref, sync::Arc, time::Instant};

use common::progress::{CombinedProgress, Progress};
use image::RgbaImage;
use parking_lot::{Mutex, MutexGuard};

use crate::{
    core::{slice::result::SliceResult, state::PreviewModel},
    render::camera::Camera,
    util::management::LazyTextureId,
};

pub mod annotations;
pub mod result;
pub mod runner;

#[derive(Clone)]
pub struct SliceOperation {
    inner: Arc<SliceOperationInner>,
}

pub struct SliceOperationInner {
    start_time: Instant,
    pub progress: Progress,
    pub post_progress: CombinedProgress<2>,
    result: Mutex<Option<SliceResult>>,

    pub preview: Option<PreviewState>,
}

pub struct PreviewState {
    pub models: Vec<PreviewModel>,
    pub camera: Camera,
    pub result: Mutex<Option<PreviewImage>>,
}

pub struct PreviewImage {
    pub image: Arc<RgbaImage>,
    pub texture: LazyTextureId,
}

impl SliceOperation {
    pub fn new(
        slice: Progress,
        post_process: CombinedProgress<2>,
        preview: Option<PreviewState>,
    ) -> Self {
        Self {
            inner: Arc::new(SliceOperationInner {
                start_time: Instant::now(),
                progress: slice,
                post_progress: post_process,
                result: Mutex::new(None),
                preview,
            }),
        }
    }
}

impl SliceOperationInner {
    pub fn is_slicing(&self) -> bool {
        !self.progress.complete() || !self.post_progress.complete() || self.result.lock().is_none()
    }

    pub fn needs_previews(&self) -> bool {
        match &self.preview {
            Some(preview) => preview.result.lock().is_none(),
            None => false,
        }
    }

    pub fn add_preview(&self, image: RgbaImage) {
        let mut result = self.preview.as_ref().unwrap().result.lock();
        *result = Some(PreviewImage {
            image: Arc::new(image),
            texture: LazyTextureId::empty(),
        });
    }

    pub fn preview(&self) -> Arc<RgbaImage> {
        let result = self.preview.as_ref().unwrap().result.lock();
        result.as_ref().unwrap().image.clone()
    }

    pub fn set_loaded(&self) {
        self.result().as_mut().unwrap().loaded = true;
    }

    pub fn result(&self) -> MutexGuard<'_, Option<SliceResult>> {
        self.result.lock()
    }
}

impl PreviewState {
    pub fn new(models: Vec<PreviewModel>, camera: Camera) -> Self {
        Self {
            models,
            camera,
            result: Mutex::new(None),
        }
    }
}

impl Deref for SliceOperation {
    type Target = SliceOperationInner;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}
