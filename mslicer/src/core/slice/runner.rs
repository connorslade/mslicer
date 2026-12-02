use std::{sync::Arc, thread};

use clone_macro::clone;
use const_format::concatcp;
use egui_phosphor::regular::CARET_RIGHT;
use nalgebra::Vector3;
use parking_lot::Mutex;
use tracing::info;

use crate::{
    core::{
        App,
        project::model::Model,
        slice::{InteractivePreviews, SliceOperation},
        state::PreviewModel,
    },
    interface::{
        panels::Tab,
        popup::{Popup, PopupIcon},
    },
    render::camera::Camera,
    util::misc::invert_color,
};
use common::{progress::CombinedProgress, slice::SliceMode, units::Milimeter};
use slicer::{
    geometry::{bounds::Bounds3D, mesh::Mesh},
    slicer::{Slicer, SlicerModel},
};

impl App {
    pub fn slice(&mut self) {
        let device = &self.render_state.device;
        if !self.project.models.iter().any(|model| !model.hidden) {
            const NO_MODELS_ERROR: &str = concatcp!(
                "There are no models to slice. Add one by going to File ",
                CARET_RIGHT,
                " Import Model or drag and drop a model file into the workspace."
            );
            self.popup.open(Popup::simple(
                "Empty Workspace",
                PopupIcon::Error,
                NO_MODELS_ERROR,
            ));
            return;
        }

        info!("Starting slicing operation");

        let slice_config = self.project.slice_config.clone();
        let slice_height = slice_config.slice_height.get::<Milimeter>();
        let platform_size = (slice_config.platform_size.xy()).map(|x| x.get::<Milimeter>());

        let platform = slice_config.platform_resolution.cast::<f32>();
        let mm_to_px = platform.component_div(&platform_size).push(1.0);

        let mut preview_models = Vec::new();
        let mut bounds = Bounds3D::empty();
        for model in self.project.models.iter_mut().filter(|model| !model.hidden) {
            bounds.extend(&model.bounds);
            preview_models.push(PreviewModel::for_model(device, model));
            if let Some(preview) = model.supports.preview(device, invert_color(model.color)) {
                preview_models.push(preview);
            }
        }

        let offset = (platform / 2.0).push(-slice_height / 2.0);
        let (out, triangles) = prepare_slicer_models(&mut self.project.models, mm_to_px, offset);

        let preview = &self.config.render.preview;

        let aspect = preview.size.x as f32 / preview.size.y as f32;
        let (target, radius) = bounds.bounding_sphere();
        let mut camera = Camera {
            fov: preview.fov,
            target,
            ..Default::default()
        };
        camera.visible_sphere(aspect, radius);

        let previews = InteractivePreviews {
            camera: Mutex::new(camera),
            models: preview_models,
        };

        let slicer = Slicer::new(slice_config, out);
        let post_process = CombinedProgress::new();
        let slice_operation =
            SliceOperation::new(slicer.progress(), post_process.clone(), Some(previews));
        self.slice_operation.replace(slice_operation);
        self.panels.focus_tab(Tab::Sliced);

        let triangles = Some(triangles);
        thread::spawn(clone!(
            [
                { self.slice_operation } as slice_operation,
                { self.project.post_processing } as post_processing
            ],
            move || {
                let slice_operation = slice_operation.as_ref().unwrap();

                match slicer.slice_config.mode {
                    SliceMode::Raster => {
                        let mut layers = slicer.slice_raster();
                        post_processing.process(&slicer.slice_config, &mut layers, post_process);
                        slice_operation.add_raster_result(slicer.slice_config, layers, triangles);
                    }
                    SliceMode::Vector => {
                        let layers = slicer.slice_vector();
                        slice_operation.add_vector_result(
                            slicer.slice_config,
                            Arc::new(layers),
                            triangles,
                        );
                    }
                }
            }
        ));
    }
}

fn prepare_slicer_models(
    models: &mut [Model],
    mm_to_px: Vector3<f32>,
    offset: Vector3<f32>,
) -> (Vec<SlicerModel>, u64) {
    let mut out = Vec::new();
    let mut triangles = 0;
    for model in models.iter_mut().filter(|model| !model.hidden) {
        let mut mesh = model.mesh.clone();
        transform_mesh(&mut mesh, mm_to_px, offset);
        triangles += mesh.face_count() as u64;
        out.push(SlicerModel {
            bounds: Bounds3D::from_mesh(&mesh),
            mesh,
            exposure: model.exposure,
        });

        if let Some((support_mesh, _)) = model.supports.mesh() {
            let mut mesh = support_mesh.clone();
            transform_mesh(&mut mesh, mm_to_px, offset);
            triangles += mesh.face_count() as u64;
            out.push(SlicerModel {
                bounds: Bounds3D::from_mesh(&mesh),
                mesh,
                exposure: model.exposure,
            });
        }
    }
    (out, triangles)
}

fn transform_mesh(mesh: &mut Mesh, mm_to_px: Vector3<f32>, offset: Vector3<f32>) {
    mesh.set_scale_unchecked(mesh.scale().component_mul(&mm_to_px));
    mesh.set_position_unchecked(mesh.position().component_mul(&mm_to_px) + offset);
    mesh.update_transformation_matrix();
}

#[cfg(test)]
mod tests {
    use common::{container::rle, slice::SliceConfig, units::Milimeters};
    use nalgebra::{Vector2, Vector3};
    use slicer::{geometry::mesh::Mesh, slicer::Slicer};
    use tools::supports::mesh::SupportPreset;

    use super::prepare_slicer_models;
    use crate::core::project::model::Model;

    #[test]
    fn slice_inputs_exclude_hidden_supports_and_inherit_model_exposure() {
        let mesh = Mesh::new(
            vec![
                Vector3::new(-2.0, -2.0, 4.0),
                Vector3::new(-2.0, 2.0, 4.0),
                Vector3::new(2.0, -2.0, 4.0),
                Vector3::new(2.0, 2.0, 4.0),
                Vector3::new(-2.0, -2.0, 6.0),
                Vector3::new(-2.0, 2.0, 6.0),
                Vector3::new(2.0, -2.0, 6.0),
                Vector3::new(2.0, 2.0, 6.0),
            ],
            vec![
                [0, 1, 2],
                [2, 1, 3],
                [4, 6, 5],
                [6, 7, 5],
                [0, 2, 4],
                [2, 6, 4],
                [1, 5, 3],
                [5, 7, 3],
                [0, 4, 1],
                [4, 5, 1],
                [2, 3, 6],
                [3, 7, 6],
            ],
        );
        let make_model = |hidden, exposure| {
            let mut model = Model::from_mesh(mesh.clone())
                .with_hidden(hidden)
                .with_exposure(exposure);
            model.supports.set_resolution(12);
            model.supports.set_raft(1.0, 0.5);
            model.supports.add_manual(
                &SupportPreset::LIGHT,
                [
                    Vector3::new(0.0, 0.0, 4.0),
                    Vector3::new(0.0, 0.0, 2.0),
                    Vector3::new(0.0, 0.0, 1.5),
                ],
            );
            model
        };
        let mut models = [make_model(false, 96), make_model(true, 200)];
        let (out, triangles) = prepare_slicer_models(
            &mut models,
            Vector3::new(10.0, 10.0, 1.0),
            Vector3::new(160.0, 160.0, -0.05),
        );
        assert_eq!(out.len(), 2, "one visible model and its support mesh");
        assert!(out.iter().all(|model| model.exposure == 96));
        assert_eq!(
            triangles,
            out.iter().map(|model| model.mesh.face_count() as u64).sum::<u64>()
        );

        let mut config = SliceConfig::default();
        config.platform_resolution = Vector2::new(320, 320);
        config.platform_size = Vector3::new(32.0, 32.0, 10.0).map(Milimeters::new);
        config.slice_height = Milimeters::new(0.1);
        let expected = config.exposure_remap.table()[96];
        let layers = Slicer::new(config, out).slice_raster();
        let support_only_pixels = rle::decode_vec(&*layers[25].data);
        assert!(support_only_pixels.iter().any(|&pixel| pixel == expected));
        assert!(
            support_only_pixels
                .iter()
                .all(|&pixel| pixel == 0 || pixel == expected)
        );
    }
}
