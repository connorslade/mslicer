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

const NO_PRINTER_ERROR: &str = "Select your printer before slicing.";
const NO_MODELS_ERROR: &str = concatcp!(
    "There are no models to slice. Add one by going to File ",
    CARET_RIGHT,
    " Import Model or drag and drop a model file into the workspace."
);

impl App {
    pub fn slice(&mut self) {
        if self.project.printer.is_unset() {
            Popup::simple("No Printer Selected", PopupIcon::Error, NO_PRINTER_ERROR)
                .open(&mut self.popup);
            return;
        }

        let device = &self.render_state.device;
        let meshes = (self.project.models.iter_mut())
            .filter(|x| !x.hidden)
            .map(|x| {
                (
                    (
                        x.supports.mesh().as_ref().map(|x| x.0.clone()),
                        x.supports.preview(device, invert_color(x.color)),
                    ),
                    x.clone(),
                )
            })
            .collect::<Vec<_>>();

        if meshes.is_empty() {
            Popup::simple("Empty Workspace", PopupIcon::Error, NO_MODELS_ERROR)
                .open(&mut self.popup);
            return;
        }

        info!("Starting slicing operation");

        let slice_config = self.project.slice_config.clone();
        let slice_height = slice_config.slice_height.get::<Milimeter>();
        let platform_size = (slice_config.platform_size.xy()).map(|x| x.get::<Milimeter>());

        let platform = slice_config.platform_resolution.cast::<f32>();
        let mm_to_px = platform.component_div(&platform_size).push(1.0);

        // Transform models from world-space to platform-space
        let mut out = Vec::new();
        let mut preview_models = Vec::new();

        let mut triangles = 0;
        let mut bounds = Bounds3D::empty();

        for (supports, mut model) in meshes.into_iter() {
            // preview
            bounds.extend(&model.bounds);
            preview_models.push(PreviewModel::for_model(device, &mut model));

            // slicing
            let (mut mesh, exposure) = (model.mesh, model.exposure);
            let offset = (platform / 2.0).push(-slice_height / 2.0);

            transform_mesh(&mut mesh, mm_to_px, offset);
            triangles += mesh.face_count() as u64;
            let bounds = Bounds3D::from_mesh(&mesh); // todo: no need to reaclc since only translation and scale are applied
            out.push(SlicerModel {
                mesh,
                bounds,
                exposure,
            });

            if let (Some(mut mesh), Some(preview)) = supports {
                preview_models.push(preview);

                transform_mesh(&mut mesh, mm_to_px, offset);
                triangles += mesh.face_count() as u64;
                let bounds = Bounds3D::from_mesh(&mesh);
                out.push(SlicerModel {
                    mesh,
                    bounds,
                    exposure,
                });
            }
        }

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
                        let mut config = slicer.slice_config;

                        post_processing.process(&mut config, &mut layers, post_process);
                        slice_operation.add_raster_result(config, layers, triangles);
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

fn transform_mesh(mesh: &mut Mesh, mm_to_px: Vector3<f32>, offset: Vector3<f32>) {
    mesh.set_scale_unchecked(mesh.scale().component_mul(&mm_to_px));
    mesh.set_position_unchecked(mesh.position().component_mul(&mm_to_px) + offset);
    mesh.update_transformation_matrix();
}
