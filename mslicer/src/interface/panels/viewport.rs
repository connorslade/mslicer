use egui::{
    Align2, Area, Button, Color32, Context, Frame, Id, Order, Painter, PointerButton, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Theme, Ui, Vec2, Widget, pos2, vec2,
};
use egui_phosphor::regular::{INFO, MAGNIFYING_GLASS};
use egui_wgpu::Callback;
use nalgebra::{Matrix4, Rotation3, Vector2, Vector3};
use slicer::geometry::bounds::Bounds2D;
use tools::supports::SupportId;

use crate::{
    core::{
        App,
        project::model::Model,
        state::{GeometryHit, Tool, WorkspaceHover},
    },
    interface::{components::grid, panels::supports::manual_support_placement},
    render::{
        interface::basis::BasisRenderCallback,
        workspace::{WorkspaceRenderCallback, model::pick::pick_selection},
    },
    task::BuildAccelerationStructures,
};

const CANT_SUPPORT: &str =
    "Supports can't yet be placed. Click to initialize acceleration structures.";
const TOGGLE_HOVER_TIP: &str = "Toggle hover overlay.\nShift click to toggle detailed view.";

pub fn ui(app: &mut App, ui: &mut Ui, ctx: &Context) {
    if app.state.hovered_geometry.is_some_and(|hover| {
        !app.project
            .models
            .iter()
            .any(|model| hover.valid_for(model))
    }) {
        app.state.hovered_geometry = None;
    }

    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());

    let aspect = rect.width() / rect.height();
    let px = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
    let uv = (px - rect.min) / rect.size();

    let shift_down = ui.input(|i| i.modifiers.shift);
    if shift_down
        && response.drag_started_by(PointerButton::Primary)
        && app.state.select_start.is_none()
    {
        app.state.select_start = Some(uv);
    }

    if !response.dragged_by(PointerButton::Primary)
        && let Some(start) = app.state.select_start.take()
    {
        let bounds = Bounds2D::<f32>::new_containing(&[
            Vector2::new(start.x, start.y),
            Vector2::new(uv.x, uv.y),
        ]);
        pick_selection(app, bounds);
    }

    let dragging_area = app.state.select_start.is_some();
    (!dragging_area).then(|| app.camera.handle_movement(&response, ui));

    let focused = ui.input(|i| i.focused);
    let mut is_moving = app.spacenav().handle_movement(focused);
    if is_moving {
        app.state.move_timeout = ((0.025 / app.fps.avg_frame_time(None)).round() as u32).min(60);
    } else if app.state.move_timeout > 0 {
        app.state.move_timeout -= 1;
        is_moving = true;
    }
    is_moving |= response.dragged() && !dragging_area;
    app.state.workspace = WorkspaceHover::new(is_moving, aspect, uv);

    if app.state.tool == Tool::Support {
        manual_support_placement(app, false)
    } else {
        app.state.support_preview = None;
    }

    if response.clicked() && !is_moving {
        match app.state.tool {
            Tool::Select => {
                if let Some(hover) = app.state.hovered_geometry {
                    let shift = ui.input(|x| x.modifiers.shift);
                    if !hover.support {
                        app.state.selected.model_clicked(hover.model, shift);
                    }
                }
            }
            Tool::Support => {
                manual_support_placement(app, true);

                if let Some(hover) = app.state.hovered_geometry
                    && let Some(model) = app.project.model(hover.model)
                    && let Some(support) = hovered_support_id(model, hover)
                {
                    (app.state.selected_supports).support_clicked(model.id, support);
                }

                if let Some(hover) = app.state.hovered_geometry
                    && let Some(model) = app.project.model(hover.model)
                    && !model.has_acceleration_structures()
                {
                    app.tasks.add(BuildAccelerationStructures::new(model));
                }
            }
            Tool::Orient => {
                let platform = app.project.slice_config.platform_size;
                if let Some(hover) = app.state.hovered_geometry
                    && let Some(model) = app.project.model(hover.model)
                    && let Some(face) = hovered_model_face(model, hover)
                {
                    let rotation = hover_rotation(model, face);

                    let center = model.bounds.center();
                    model.set_rotation(&platform, rotation);
                    model.set_bounds_center(&platform, center);
                    model.align_to_bed(&platform);
                }
            }
        }
    }

    let painter = ui.painter();
    let color = match app.config.ui.theme {
        Theme::Dark => Color32::from_rgb(9, 9, 9),
        Theme::Light => Color32::from_rgb(255, 255, 255),
    };
    painter.rect_filled(rect, 0.0, color);

    let scale_factor = ui.ctx().pixels_per_point();
    let size = (Vector2::new(rect.width(), rect.height()) * scale_factor).map(|x| x.round() as u32);
    let callback = app.get_workspace_render_callback(size);
    painter.add(Callback::new_paint_callback(rect, callback));

    paint_area_selection(painter, app, &rect, px);
    paint_basis_vectors(painter, app, &rect);
    paint_toolbar(app, ctx, &rect);

    // Can't just use `response.contains_pointer()` since the hover overlay can
    // take focus away from the viewport.
    if app.state.select_start.is_none()
        && let Some(hover) = app.state.hovered_geometry
        && response.rect.contains(px)
        && ctx.layer_id_at(px) == Some(ui.layer_id())
    {
        paint_hover_overlay(ui, app, hover, px);
    }
}

fn paint_area_selection(painter: &Painter, app: &mut App, rect: &Rect, px: Pos2) {
    if let Some(start) = app.state.select_start {
        let start = start * rect.size() + rect.min.to_vec2();
        let rect = Rect::from_two_pos(start.to_pos2(), px);

        let stroke = Stroke::new(2_f32, Color32::LIGHT_BLUE);
        let fill = Color32::LIGHT_BLUE.lerp_to_gamma(Color32::TRANSPARENT, 0.9);

        painter.rect_filled(rect, 4.0, fill);
        painter.rect_stroke(rect, 4.0, stroke, StrokeKind::Middle);
    }
}

fn paint_toolbar(app: &mut App, ctx: &Context, rect: &Rect) {
    Area::new(Id::new("toolbar"))
        .anchor(Align2::LEFT_TOP, Vec2::splat(10.0))
        .constrain_to(*rect)
        .show(ctx, |ui| {
            Frame::new()
                .inner_margin(Vec2::splat(8.0))
                .corner_radius(ui.visuals().menu_corner_radius)
                .fill(Color32::BLACK.lerp_to_gamma(Color32::TRANSPARENT, 0.25))
                .show(ui, |ui| {
                    let button = |icon: &str| {
                        Button::new(RichText::new(icon).size(20.0)).min_size(Vec2::splat(30.0))
                    };

                    for (i, tool) in Tool::ALL.into_iter().enumerate() {
                        let button = (button(tool.icon()).selected(tool == app.state.tool).ui(ui))
                            .on_hover_text(format!("{}\nShortcut: {}", tool.name(), i + 1));

                        let shortcut = app.config.keybinds.consume(ui.ctx(), tool.keybind());
                        (button.clicked() || shortcut).then(|| app.state.set_tool(tool));
                    }

                    ui.separator();
                    let hover_overlay = &mut app.config.ui.hover_overlay;
                    let hover_detail = &mut app.config.ui.hover_overlay_detail;

                    let icon = [INFO, MAGNIFYING_GLASS][*hover_detail as usize];
                    *[hover_overlay, hover_detail][ui.input(|i| i.modifiers.shift) as usize] ^=
                        (button(icon).selected(*hover_overlay).ui(ui))
                            .on_hover_text(TOGGLE_HOVER_TIP)
                            .clicked();
                })
        });
}

fn paint_basis_vectors(painter: &Painter, app: &mut App, rect: &Rect) {
    let size = app.config.render.basis_size;
    if size == 0.0 {
        return;
    }

    let pad = 4.0;
    let color = |r, g, b, a| Color32::from_rgba_unmultiplied(r, g, b, a);
    let (color_bg, color_edge) = match app.config.ui.theme {
        Theme::Dark => (color(255, 255, 255, 40), color(255, 255, 255, 180)),
        Theme::Light => (color(0, 0, 0, 40), color(0, 0, 0, 180)),
    };
    let stroke = Stroke::new(1.5_f32, color_edge);

    let rect = Rect::from_min_size(
        pos2(rect.max.x - size - pad, rect.min.y + pad),
        vec2(size, size),
    );
    painter.rect_filled(rect, size / 2.0, color_bg);
    painter.rect_stroke(rect, size / 2.0, stroke, StrokeKind::Outside);

    painter.add(Callback::new_paint_callback(
        rect.expand(-pad),
        BasisRenderCallback {
            camera: app.camera.clone(),
        },
    ));
}

fn paint_hover_overlay(ui: &mut Ui, app: &mut App, hover: GeometryHit, px: Pos2) {
    let p = Vec2::splat(8.0);
    let enabled = app.config.ui.hover_overlay;
    let detail = app.config.ui.hover_overlay_detail;

    let Some(model) = app.project.model(hover.model) else {
        return;
    };

    if !enabled && !(app.state.tool == Tool::Support && !model.has_acceleration_structures()) {
        return;
    }

    Area::new(Id::new("hover_overlay"))
        .order(Order::Tooltip)
        .fixed_pos(px + vec2(p.x, -p.y))
        .pivot(Align2::LEFT_BOTTOM)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            let id = Id::new("toolbar");
            let last_size = ui.data(|d| d.get_temp::<Vec2>(id));

            // kinda jank but better than nothing
            if let Some(last_size) = last_size {
                let rect = Align2::LEFT_BOTTOM.anchor_size(px + vec2(p.x, -p.y), last_size);
                ui.shrink_clip_rect(rect);
            }

            let response = Frame::new()
                .inner_margin(p)
                .corner_radius(ui.visuals().menu_corner_radius)
                .fill(Color32::BLACK.lerp_to_gamma(Color32::TRANSPARENT, 0.25))
                .show(ui, |ui| {
                    ui.style_mut().visuals.override_text_color = Some(Color32::WHITE);
                    ui.set_max_width(300.0);

                    if enabled {
                        grid("overlay").spacing([8.0, 4.0]).show(ui, |ui| {
                            ui.label("Model");
                            ui.label(&model.name);
                            ui.end_row();

                            if detail && let Some(face) = hovered_model_face(model, hover) {
                                ui.label("Face");
                                let [a, b, c] = model.mesh.face(face);
                                ui.label(format!("{} ({a}, {b}, {c})", hover.face));
                                ui.end_row();

                                ui.label("Normal");
                                let normal = model.mesh.normal(face);
                                let transformed_normal = model.mesh.transform_normal(&normal);
                                ui.vertical(|ui| {
                                    ui.label(format_vector(&normal));

                                    if transformed_normal != normal {
                                        ui.horizontal(|ui| {
                                            ui.label(format_vector(&transformed_normal));
                                            ui.label("(Transformed)");
                                        });
                                    }
                                });
                                ui.end_row();
                            }

                            if let Some(id) = hovered_support_id(model, hover)
                                && let Some(support) = model.supports.get(id)
                            {
                                ui.label("Support");
                                ui.label(format!("#{}", id.raw()));
                                ui.end_row();

                                ui.label("Radius");
                                ui.label(format!(
                                    "{:.2}mm ({:.2}mm tip)",
                                    support.radius, support.tip_radius
                                ));
                                ui.end_row();

                                ui.label("Touch Point");
                                ui.vertical(|ui| {
                                    ui.label(format_vector(&support.points[0]));

                                    if detail {
                                        ui.label(format_vector(&support.points[1]));
                                        ui.label(format_vector(&support.points[2]));
                                    }
                                });
                                ui.end_row();
                            }

                            if app.state.tool == Tool::Orient
                                && let Some(face) = hovered_model_face(model, hover)
                            {
                                ui.label("Rotation");
                                let rotation = hover_rotation(model, face).map(|x| x.to_degrees());
                                ui.label(format!(
                                    "{:.2}° × {:.2}° × {:.2}°",
                                    rotation.x, rotation.y, rotation.z
                                ));
                                ui.end_row();
                            }
                        });
                    }

                    if app.state.tool == Tool::Support && !model.has_acceleration_structures() {
                        enabled.then(|| ui.add_space(8.0));
                        ui.label(CANT_SUPPORT);
                    }
                })
                .response;

            ui.memory_mut(|m| m.data.insert_temp(id, response.rect.size()));
        });
}

fn format_vector(normal: &Vector3<f32>) -> String {
    const SIGN: [&str; 2] = ["", "+"];
    format!(
        "‹{}{:.2}, {}{:.2}, {}{:.2}›",
        SIGN[(normal.x > 0.0) as usize],
        normal.x,
        SIGN[(normal.y > 0.0) as usize],
        normal.y,
        SIGN[(normal.z > 0.0) as usize],
        normal.z,
    )
}

impl App {
    pub fn get_workspace_render_callback(
        &mut self,
        viewport: Vector2<u32>,
    ) -> WorkspaceRenderCallback {
        WorkspaceRenderCallback {
            app: self as *mut _,
            viewport,
        }
    }

    pub fn view_projection(&self) -> Matrix4<f32> {
        let aspect = self.state.workspace.aspect;
        self.camera
            .view_projection_matrix(self.config.render.projection, aspect)
    }
}

fn hover_rotation(model: &Model, face: usize) -> Vector3<f32> {
    let normal = model.mesh.normal(face);
    let down = Vector3::new(0.0, 0.0, -1.0);
    let matrix = Rotation3::rotation_between(&normal, &down);

    if let Some(matrix) = matrix {
        let (roll, pitch, yaw) = matrix.euler_angles();
        Vector3::new(roll, pitch, yaw)
    } else {
        Vector3::zeros()
    }
}

fn hovered_model_face(model: &Model, hover: GeometryHit) -> Option<usize> {
    (hover.valid_for(model) && !hover.support)
        .then_some(hover.face as usize)
        .filter(|&face| face < model.mesh.face_count())
}

fn hovered_support_id(model: &mut Model, hover: GeometryHit) -> Option<SupportId> {
    if !hover.support || !hover.valid_for(model) {
        return None;
    }
    model.supports.support_for_face(hover.face)
}

#[cfg(test)]
mod tests {
    use common::units::Milimeters;
    use nalgebra::Vector3;
    use slicer::geometry::mesh::Mesh;

    use super::{hovered_model_face, hovered_support_id};
    use crate::core::{project::model::Model, state::GeometryHit};
    use tools::supports::mesh::SupportPreset;

    #[test]
    fn support_and_stale_hover_faces_are_not_model_faces() {
        let mesh = Mesh::new(
            vec![Vector3::zeros(), Vector3::x(), Vector3::y()],
            vec![[0, 1, 2]],
        );
        let model = Model::from_mesh(mesh);
        let hover = GeometryHit::new(&model, false, 0);
        assert_eq!(hovered_model_face(&model, hover), Some(0));
        assert_eq!(
            hovered_model_face(&model, GeometryHit::new(&model, false, 1)),
            None
        );
        assert_eq!(
            hovered_model_face(&model, GeometryHit::new(&model, true, 0)),
            None
        );
    }

    #[test]
    fn model_face_number_cannot_select_a_support() {
        let mesh = Mesh::new(
            vec![Vector3::zeros(), Vector3::x(), Vector3::y()],
            vec![[0, 1, 2]],
        );
        let mut model = Model::from_mesh(mesh);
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
        let support = model.supports.manual().next().unwrap().id;
        let face = 0;
        let hover = GeometryHit::new(&model, false, face);
        assert_eq!(hovered_support_id(&mut model, hover), None);
        let support_hover = GeometryHit::new(&model, true, 0);
        assert_eq!(hovered_support_id(&mut model, support_hover), Some(support));
        let mut wrong_model = GeometryHit::new(&model, true, 0);
        wrong_model.model = Model::from_mesh(Mesh::new(Vec::new(), Vec::new())).id;
        assert_eq!(hovered_support_id(&mut model, wrong_model), None);
    }

    #[test]
    fn hover_cannot_select_a_rebuilt_support_or_changed_model_face() {
        let mesh = Mesh::new(
            vec![Vector3::zeros(), Vector3::x(), Vector3::y()],
            vec![[0, 1, 2]],
        );
        let mut model = Model::from_mesh(mesh);
        model.supports.set_resolution(12);
        for x in [0.0, 2.0] {
            model.supports.add_manual(
                &SupportPreset::LIGHT,
                [
                    Vector3::new(x, 0.0, 4.0),
                    Vector3::new(x, 0.0, 2.0),
                    Vector3::new(x, 0.0, 1.5),
                ],
            );
        }

        let first_id = model.supports.manual().next().unwrap().id;
        let support_hover = GeometryHit::new(&model, true, 0);
        assert_eq!(
            hovered_support_id(&mut model, support_hover),
            Some(first_id)
        );
        model.supports.remove(first_id);
        assert_eq!(hovered_support_id(&mut model, support_hover), None);

        let face_hover = GeometryHit::new(&model, false, 0);
        assert_eq!(hovered_model_face(&model, face_hover), Some(0));
        let platform = Vector3::repeat(Milimeters::new(20.0));
        model.set_position(&platform, Vector3::new(1.0, 0.0, 0.0));
        assert_eq!(hovered_model_face(&model, face_hover), None);

        let replacement_hover = GeometryHit::new(&model, false, 0);
        model.replace_mesh(
            Mesh::new(
                vec![Vector3::zeros(), Vector3::y(), Vector3::z()],
                vec![[0, 1, 2]],
            ),
            None,
            &platform,
        );
        assert_eq!(hovered_model_face(&model, replacement_hover), None);
    }
}
