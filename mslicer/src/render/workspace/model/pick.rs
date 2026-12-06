use std::{
    collections::HashMap,
    iter,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use clone_macro::clone;
use itertools::Itertools;
use nalgebra::Vector2;
use slicer::geometry::bounds::Bounds2D;
use slicer::geometry::mesh::Mesh;
use wgpu::{
    Buffer, BufferDescriptor, BufferUsages, COPY_BYTES_PER_ROW_ALIGNMENT, CommandEncoder, Device,
    Extent3d, MapMode, Origin3d, PollType, TexelCopyBufferInfo, TexelCopyBufferLayout,
    TexelCopyTextureInfo, TextureAspect,
};

use crate::{
    core::{
        App,
        project::model::{Model, ModelId},
        state::{GeometryHit, Tool},
    },
    render::{
        Gcx,
        workspace::{WorkspaceRenderResources, model::MultiStage},
    },
    util::ext::FloatExt,
};

const MODEL_ID_MASK: u32 = !(1 << 31);

pub struct ModelPicker {
    // cursor
    staging: Buffer,
    state: StateMachine,

    // area selection
    areas: Vec<AreaPick>,
    rendered: PickSnapshot,
}

struct AreaPick {
    buffer: Buffer,
    extent: Extent3d,
    ready: Arc<AtomicBool>,
    snapshot: PickSnapshot,
    tool: Tool,
    tool_revision: u64,
}

enum StateMachine {
    None,
    Copied(PickSnapshot),
    Mapping(Arc<AtomicBool>, PickSnapshot),
}

#[derive(Default, Clone)]
struct PickSnapshot(HashMap<ModelId, PickVersion>);

#[derive(Clone)]
struct PickVersion {
    // Keep the old mesh allocation alive so its pointer identity cannot be reused.
    mesh: Mesh,
    support_revision: u64,
}

impl PickSnapshot {
    fn capture(app: &App) -> Self {
        Self(
            app.project
                .models
                .iter()
                .filter(|model| !model.hidden)
                .map(|model| {
                    (
                        model.id,
                        PickVersion {
                            mesh: model.mesh.clone(),
                            support_revision: model.supports.revision(),
                        },
                    )
                })
                .collect(),
        )
    }

    fn accepts(&self, model: &Model, support: bool) -> bool {
        self.0.get(&model.id).is_some_and(|version| {
            !model.hidden
                && version.mesh.mesh_id() == model.mesh.mesh_id()
                && version.mesh.transformation_matrix() == model.mesh.transformation_matrix()
                && (!support || version.support_revision == model.supports.revision())
        })
    }
}

impl ModelPicker {
    pub fn new(device: &Device) -> Self {
        let staging = device.create_buffer(&BufferDescriptor {
            label: Some("Pick Staging"),
            size: size_of::<[u32; 2]>() as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            staging,
            state: StateMachine::None,

            areas: Vec::new(),
            rendered: PickSnapshot::default(),
        }
    }

    pub fn capture_rendered(&mut self, app: &App) {
        self.rendered = PickSnapshot::capture(app);
    }

    pub fn update(
        &mut self,
        app: &mut App,
        gcx: &Gcx,
        encoder: &mut CommandEncoder,
        multi: &MultiStage,
    ) {
        if matches!(self.state, StateMachine::Mapping(..)) || !self.areas.is_empty() {
            let _ = gcx.device.poll(PollType::Poll);
        }

        self.areas.retain(|area| {
            let ready = area.ready.load(Ordering::Relaxed);
            if ready
                && app.state.tool == area.tool
                && app.state.tool_revision() == area.tool_revision
            {
                download_area(app, &area.buffer, &area.extent, &area.snapshot, area.tool);
            }

            !ready
        });

        match &self.state {
            StateMachine::None => self.copy(encoder, multi, app),
            StateMachine::Copied(snapshot) => {
                let complete = Arc::new(AtomicBool::new(false));
                (self.staging.slice(..)).map_async(
                    MapMode::Read,
                    clone!([complete], move |_| complete.store(true, Ordering::Relaxed)),
                );
                self.state = StateMachine::Mapping(complete, snapshot.clone());
            }
            StateMachine::Mapping(complete, snapshot) => {
                if complete.load(Ordering::Relaxed) {
                    let snapshot = snapshot.clone();
                    self.download(app, &snapshot);
                }
            }
        }
    }

    fn copy(&mut self, encoder: &mut CommandEncoder, multi: &MultiStage, app: &mut App) {
        let texture = multi.model_target.texture();
        let size = texture.size();

        let uv = app.state.workspace.uv;
        let Some(pos) = uv_to_origin(size, uv) else {
            app.state.hovered_geometry = None;
            return;
        };

        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: pos,
                aspect: TextureAspect::All,
            },
            TexelCopyBufferInfo {
                buffer: &self.staging,
                layout: Default::default(),
            },
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );

        self.state = StateMachine::Copied(self.rendered.clone());
    }

    fn download(&mut self, app: &mut App, snapshot: &PickSnapshot) {
        let view = self.staging.slice(..).get_mapped_range();
        let [model, face] = bytemuck::pod_read_unaligned::<[u32; 2]>(&view);
        drop(view);
        self.staging.unmap();

        let support = model >> 31 != 0;
        let model = ModelId::from_raw(model & MODEL_ID_MASK);
        app.state.hovered_geometry = app
            .project
            .model(model)
            .filter(|model| snapshot.accepts(model, support))
            .map(|model| GeometryHit::new(model, support, face));
        self.state = StateMachine::None;
    }
}

pub fn pick_selection(app: &mut App, area: Bounds2D) {
    if !matches!(app.state.tool, Tool::Select | Tool::Support) {
        return;
    }

    let mut renderer = app.render_state.renderer.write();
    let mut resources = renderer
        .callback_resources
        .get_mut::<WorkspaceRenderResources>();
    let resources = resources.as_mut().unwrap();
    let Some(viewport) = &mut resources.model.viewport else {
        return;
    };

    let texture = viewport.model_target.texture();
    let Some((start, extent)) = area_to_pixels(texture.size(), area) else {
        return;
    };
    let padded_width = (extent.width * 8).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);

    let device = &app.render_state.device;
    let staging = device.create_buffer(&BufferDescriptor {
        label: Some("Area Selection Staging"),
        size: (padded_width * extent.height) as u64,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: start,
            aspect: TextureAspect::All,
        },
        TexelCopyBufferInfo {
            buffer: &staging,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_width),
                rows_per_image: None,
            },
        },
        extent,
    );

    app.render_state.queue.submit(iter::once(encoder.finish()));

    let ready = Arc::new(AtomicBool::new(false));
    staging.slice(..).map_async(
        MapMode::Read,
        clone!([ready], move |_| ready.store(true, Ordering::Relaxed)),
    );

    let snapshot = resources.model.picker.rendered.clone();
    resources.model.picker.areas.push(AreaPick {
        buffer: staging,
        extent,
        ready,
        snapshot,
        tool: app.state.tool,
        tool_revision: app.state.tool_revision(),
    });
}

fn area_to_pixels(size: Extent3d, area: Bounds2D) -> Option<(Origin3d, Extent3d)> {
    if size.width == 0
        || size.height == 0
        || !area
            .min
            .iter()
            .chain(area.max.iter())
            .all(|x| x.is_finite())
    {
        return None;
    }

    let min = area.min.map(|x| x.saturate());
    let max = area.max.map(|x| x.saturate());
    if min.x >= max.x || min.y >= max.y {
        return None;
    }

    let start = Origin3d {
        x: (min.x * size.width as f32).floor() as u32,
        y: (min.y * size.height as f32).floor() as u32,
        z: 0,
    };
    let end = Origin3d {
        x: (max.x * size.width as f32).ceil() as u32,
        y: (max.y * size.height as f32).ceil() as u32,
        z: 0,
    };
    Some((
        start,
        Extent3d {
            width: end.x - start.x,
            height: end.y - start.y,
            depth_or_array_layers: 1,
        },
    ))
}

fn uv_to_origin(size: Extent3d, uv: Vector2<f32>) -> Option<Origin3d> {
    if !(0.0..1.0).contains(&uv.x) || !(0.0..1.0).contains(&uv.y) {
        return None;
    }

    let pos = Origin3d {
        x: (uv.x * size.width as f32).floor() as u32,
        y: (uv.y * size.height as f32).floor() as u32,
        z: 0,
    };

    let in_bounds = (0..size.width).contains(&pos.x) && (0..size.height).contains(&pos.y);
    in_bounds.then_some(pos)
}

fn download_area(
    app: &mut App,
    buffer: &Buffer,
    extent: &Extent3d,
    snapshot: &PickSnapshot,
    tool: Tool,
) {
    let view = buffer.slice(..).get_mapped_range();
    let data = bytemuck::cast_slice::<_, [u32; 2]>(&view);

    let padded_width = (extent.width * 8).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    for (x, y) in (0..extent.width).cartesian_product(0..extent.height) {
        let idx = (y * padded_width / 8) + x;
        let [model_raw, face] = data[idx as usize];
        if model_raw != u32::MAX {
            let support = model_raw >> 31 != 0;
            let model_id = ModelId::from_raw(model_raw & MODEL_ID_MASK);

            let Some(model) = app.project.model(model_id) else {
                continue;
            };
            if !snapshot.accepts(model, support) {
                continue;
            }

            match tool {
                Tool::Select if !support => app.state.selected.select_model(model_id),
                Tool::Support if support => {
                    if let Some(support_id) = model.supports.support_for_face(face) {
                        (app.state.selected_supports).select_support(model_id, support_id);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nalgebra::{Vector2, Vector3};
    use slicer::geometry::bounds::Bounds2D;
    use slicer::geometry::mesh::Mesh;
    use tools::supports::mesh::SupportPreset;
    use wgpu::Extent3d;

    use super::{PickSnapshot, PickVersion, area_to_pixels, uv_to_origin};
    use crate::core::{
        project::model::Model,
        state::{Tool, UiState},
    };

    #[test]
    fn stale_pick_rejects_changed_supports_mesh_transform_and_visibility() {
        let mesh = || {
            Mesh::new(
                vec![Vector3::zeros(), Vector3::x(), Vector3::y()],
                vec![[0, 1, 2]],
            )
        };
        let mut model = Model::from_mesh(mesh());
        let snapshot = PickSnapshot(
            [(
                model.id,
                PickVersion {
                    mesh: model.mesh.clone(),
                    support_revision: model.supports.revision(),
                },
            )]
            .into(),
        );
        assert!(snapshot.accepts(&model, false));
        assert!(snapshot.accepts(&model, true));

        model
            .supports
            .add_manual(&SupportPreset::LIGHT, [Vector3::new(0.0, 0.0, 2.0); 3]);
        assert!(snapshot.accepts(&model, false));
        assert!(!snapshot.accepts(&model, true));

        model.mesh.set_position(Vector3::new(1.0, 0.0, 0.0));
        assert!(!snapshot.accepts(&model, false));

        model.mesh = mesh();
        assert!(!snapshot.accepts(&model, false));

        model.hidden = true;
        assert!(!snapshot.accepts(&model, false));
    }

    #[test]
    fn area_pick_uses_nonzero_pixels_and_accepts_viewport_edges() {
        let size = Extent3d {
            width: 100,
            height: 80,
            depth_or_array_layers: 1,
        };
        let area = |min, max| Bounds2D { min, max };

        let (start, extent) = area_to_pixels(
            size,
            area(Vector2::new(0.201, 0.301), Vector2::new(0.202, 0.302)),
        )
        .unwrap();
        assert_eq!(
            (start.x, start.y, extent.width, extent.height),
            (20, 24, 1, 1)
        );

        let (start, extent) =
            area_to_pixels(size, area(Vector2::new(0.9, 0.9), Vector2::new(1.0, 1.0))).unwrap();
        assert_eq!(
            (start.x, start.y, extent.width, extent.height),
            (90, 72, 10, 8)
        );

        assert!(area_to_pixels(size, area(Vector2::zeros(), Vector2::zeros())).is_none());
        assert!(area_to_pixels(size, area(Vector2::new(-1.0, -1.0), Vector2::zeros())).is_none());
        assert!(
            area_to_pixels(
                size,
                area(Vector2::new(f32::NAN, 0.0), Vector2::new(1.0, 1.0))
            )
            .is_none()
        );
    }

    #[test]
    fn area_pick_tool_generation_changes_even_if_original_tool_returns() {
        let mut state = UiState::default();
        let original = state.tool_revision();
        state.set_tool(Tool::Support);
        state.set_tool(Tool::Select);
        assert!(state.tool == Tool::Select);
        assert_ne!(state.tool_revision(), original);
    }

    #[test]
    fn cursor_pick_rejects_offscreen_uv_and_reaches_last_pixel() {
        let size = Extent3d {
            width: 100,
            height: 80,
            depth_or_array_layers: 1,
        };
        let last = uv_to_origin(size, Vector2::new(0.999, 0.999)).unwrap();
        assert_eq!((last.x, last.y), (99, 79));
        for uv in [
            Vector2::new(-0.001, 0.5),
            Vector2::new(0.5, -0.001),
            Vector2::new(1.0, 0.5),
            Vector2::new(0.5, 1.0),
            Vector2::new(1.001, 0.5),
            Vector2::new(f32::NAN, 0.5),
        ] {
            assert!(uv_to_origin(size, uv).is_none());
        }
    }
}
