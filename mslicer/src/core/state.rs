use std::{sync::Arc, time::Instant};

use common::color::SRgb;
use egui::Vec2;
use egui_phosphor::regular::{CURSOR_CLICK, LINE_SEGMENT, TRIANGLE};
use egui_tracing::EventCollector;
use nalgebra::{Matrix4, Vector2, Vector3};
use slicer::geometry::mesh::Mesh;
use wgpu::Device;

use crate::{
    core::{
        config::peripherals::Webhook,
        project::model::{Model, ModelId},
        selected::{SelectedModel, SelectedPrinter, SelectedSupports},
    },
    interface::{keybinds::Keybind, tools::Tools},
    render::util::MeshBuffers,
    util::misc::DefaultNum,
};

// todo: organize this...
#[derive(Default)]
pub struct UiState {
    pub event_collector: EventCollector,
    pub close_requested: bool,
    pub queue_reset_ui: bool,
    pub line_support_debug: Vec<[Vector3<f32>; 2]>,
    pub tool: Tool,
    pub(crate) tool_revision: u64,

    // support stuff
    pub workspace: WorkspaceHover,
    pub hovered_geometry: Option<GeometryHit>,

    // selections
    pub select_start: Option<Vec2>,
    pub selected: SelectedModel,
    pub selected_printer: SelectedPrinter,
    pub selected_supports: SelectedSupports,
    pub support_preview: Option<Mesh>,
    pub selected_remap_point: Option<u8>,

    // remote send ui
    pub working_address: String,
    pub working_filename: String,
    pub remote_print_connecting: RemotePrintConnectStatus,
    pub shared_webhook: Arc<SharedPrintCompletion>,

    // slice preview
    pub preview_layer: usize,
    pub last_preview_layer: usize,
    pub preview_offset: Vector2<f32>,
    pub preview_scale: f32,
    pub layer_count: (usize, u8),

    pub preview_mode: PreviewMode,
    pub last_preview_interact: Option<Instant>,

    pub reconstruct_subsample: DefaultNum<20, u8>,

    pub anisotropic_aa: bool,

    pub tools: Tools,
    pub move_timeout: u32, // todo: having this in frames is fragile!
}

pub struct PreviewModel {
    pub mesh: MeshBuffers,
    pub faces: usize,

    pub transform: Matrix4<f32>,
    pub color: SRgb<f32>,
}

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub enum PreviewMode {
    Interactive,
    #[default]
    Static,
}

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Support,
    Orient,
}

#[derive(Default)]
pub struct SharedPrintCompletion {
    pub webhook: Webhook,
    pub alert: bool,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct GeometryHit {
    pub model: ModelId,
    pub support: bool,

    pub face: u32,
    geometry_revision: u64,
    support_revision: u64,
}

impl UiState {
    pub fn forget_model(&mut self, id: ModelId) {
        self.selected.remove_model(id);
        self.selected_supports.clear_model(id);
        if self.hovered_geometry.is_some_and(|hover| hover.model == id) {
            self.hovered_geometry = None;
        }
        self.support_preview = None;
    }

    pub fn clear_project_geometry_state(&mut self) {
        self.selected.clear();
        self.selected_supports.clear();
        self.hovered_geometry = None;
        self.support_preview = None;
        self.select_start = None;
        self.selected_remap_point = None;
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.tool != tool {
            self.tool = tool;
            self.tool_revision = self.tool_revision.wrapping_add(1);
        }
    }

    pub fn tool_revision(&self) -> u64 {
        self.tool_revision
    }
}

impl GeometryHit {
    pub fn new(model: &Model, support: bool, face: u32) -> Self {
        Self {
            model: model.id,
            support,
            face,
            geometry_revision: model.geometry_revision(),
            support_revision: model.supports.revision(),
        }
    }

    pub fn valid_for(self, model: &Model) -> bool {
        self.model == model.id
            && !model.hidden
            && self.geometry_revision == model.geometry_revision()
            && (!self.support || self.support_revision == model.supports.revision())
    }
}

#[derive(Default)]
pub struct WorkspaceHover {
    pub is_moving: bool,
    pub aspect: f32,
    pub uv: Vector2<f32>,
}

#[derive(Default, PartialEq, Eq)]
pub enum RemotePrintConnectStatus {
    #[default]
    None,
    Connecting,
    Scanning,
}

impl PreviewModel {
    pub fn for_model(device: &Device, model: &mut Model) -> Self {
        Self {
            mesh: model.get_buffers(device).clone(),
            faces: model.mesh.face_count(),

            transform: *model.mesh.transformation_matrix(),
            color: model.color.to_srgb(),
        }
    }
}

impl WorkspaceHover {
    pub fn new(is_moving: bool, aspect: f32, uv: Vec2) -> Self {
        Self {
            is_moving,
            aspect,
            uv: Vector2::new(uv.x, uv.y),
        }
    }

    pub fn hovered(&self) -> bool {
        (0.0..1.0).contains(&self.uv.x) && (0.0..1.0).contains(&self.uv.y)
    }
}

impl PreviewMode {
    pub fn other(&self) -> Self {
        match self {
            PreviewMode::Interactive => PreviewMode::Static,
            PreviewMode::Static => PreviewMode::Interactive,
        }
    }
}

impl Tool {
    pub const ALL: [Self; 3] = [Self::Select, Self::Support, Self::Orient];

    pub fn keybind(&self) -> Keybind {
        match self {
            Tool::Select => Keybind::Pointer,
            Tool::Support => Keybind::Support,
            Tool::Orient => Keybind::Orient,
        }
    }

    pub fn icon(&self) -> &str {
        match self {
            Tool::Select => CURSOR_CLICK,
            Tool::Support => LINE_SEGMENT,
            Tool::Orient => TRIANGLE,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Tool::Select => "Select (Default)",
            Tool::Support => "Support Placement",
            Tool::Orient => "Orient to Face",
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::vec2;
    use slicer::geometry::mesh::Mesh;
    use tools::supports::SupportId;

    use super::{GeometryHit, UiState, WorkspaceHover};
    use crate::core::project::model::Model;

    #[test]
    fn workspace_ray_is_available_only_inside_viewport() {
        let hovered = |x, y| WorkspaceHover::new(false, 1.0, vec2(x, y)).hovered();
        assert!(hovered(0.0, 0.0));
        assert!(hovered(0.999, 0.999));
        for (x, y) in [
            (-0.001, 0.5),
            (0.5, -0.001),
            (1.0, 0.5),
            (0.5, 1.0),
            (1.001, 0.5),
            (0.5, 1.001),
            (f32::NAN, 0.5),
        ] {
            assert!(!hovered(x, y), "off-viewport pointer ({x}, {y})");
        }
    }

    #[test]
    fn removing_model_and_replacing_project_clear_only_obsolete_support_state() {
        let first = Model::from_mesh(Mesh::new(Vec::new(), Vec::new()));
        let second = Model::from_mesh(Mesh::new(Vec::new(), Vec::new()));
        let mut state = UiState::default();
        state
            .selected_supports
            .select_support(first.id, SupportId::new());
        state
            .selected_supports
            .select_support(second.id, SupportId::new());
        state.hovered_geometry = Some(GeometryHit::new(&first, false, 0));
        state.support_preview = Some(Mesh::new(Vec::new(), Vec::new()));
        state.selected.select_model(first.id);
        state.selected.select_model(second.id);

        state.forget_model(first.id);
        assert_eq!(state.selected_supports.count(), 1);
        assert_eq!(state.selected_supports.for_model(second.id).count(), 1);
        assert!(!state.selected.contains_model(first.id));
        assert!(state.selected.contains_model(second.id));
        assert!(state.hovered_geometry.is_none());
        assert!(state.support_preview.is_none());

        state.clear_project_geometry_state();
        assert_eq!(state.selected_supports.count(), 0);
        assert!(!state.selected.has_any());
    }
}
