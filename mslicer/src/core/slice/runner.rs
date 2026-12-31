use std::thread;

use const_format::concatcp;
use egui_phosphor::regular::CARET_RIGHT;
use nalgebra::Vector3;
use tracing::info;

use crate::{
    core::{
        App,
        slice::{PreviewState, SliceOperation, result::SliceResultBuilder},
        state::PreviewModel,
    },
    interface::{
        panels::Tab,
        popup::{Popup, PopupIcon},
    },
    render::workspace::model::preview_camera,
    util::misc::invert_color,
};
use common::{progress::CombinedProgress, units::Milimeter};
use slicer::{
    geometry::{bounds::Bounds3D, mesh::LegacyMesh},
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
                let support_mesh = x.supports.mesh().as_ref().map(|x| x.0.clone());
                let support_preview = x.supports.preview(device, invert_color(x.color));
                (support_mesh.zip(support_preview), x.clone())
            })
            .collect::<Vec<_>>();

        if meshes.is_empty() {
            Popup::simple("Empty Workspace", PopupIcon::Error, NO_MODELS_ERROR)
                .open(&mut self.popup);
            return;
        }

        info!("Starting slicing operation");
        let slice_config = self.project.slice_config();
        let post_processing = self.project.slice.post_processing.clone();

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
            let (mut mesh, exposure) = (model.placed_mesh(), model.exposure);
            let offset = (platform / 2.0).push(-slice_height / 2.0);

            transform_mesh(&mut mesh, mm_to_px, offset);
            triangles += mesh.face_count() as u64;
            let bounds = Bounds3D::from_mesh(&mesh); // todo: no need to reaclc since only translation and scale are applied
            out.push(SlicerModel {
                mesh,
                bounds,
                exposure,
            });

            if let Some((mesh, preview)) = supports {
                let mut mesh = LegacyMesh::from_inner(mesh); // todo: broken
                mesh.set_position(model.transform().position);
                mesh.set_scale(model.transform().scale);
                mesh.set_rotation(Vector3::z() * model.transform().rotation.z);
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
        let camera = preview_camera(preview, bounds);
        let preview = Some(PreviewState::new(preview_models, camera));

        // todo: make slice op instantiate Progress, pass to slicer and post process
        let slicer = Slicer::new(slice_config, out);
        let post_process = CombinedProgress::new();
        let slice_operation = SliceOperation::new(slicer.progress(), post_process.clone(), preview);
        self.slice_operation.replace(slice_operation.clone());
        self.panels.focus_tab(Tab::Sliced);

        thread::spawn(move || {
            let mut layers = slicer.slice_raster(); // actually slice it :)
            let mut config = slicer.slice_config;

            post_processing.process(&mut config, &mut layers, post_process);
            SliceResultBuilder::new()
                .triangles(triangles)
                .finish(config, layers, &slice_operation);
        });
    }
}

fn transform_mesh(mesh: &mut LegacyMesh, mm_to_px: Vector3<f32>, offset: Vector3<f32>) {
    mesh.set_scale_unchecked(mesh.scale().component_mul(&mm_to_px));
    mesh.set_position_unchecked(mesh.position().component_mul(&mm_to_px) + offset);
    mesh.update_transformation_matrix();
}
