use std::collections::HashMap;

use common::units::Milimeter;
use const_format::concatcp;
use egui::{Button, ComboBox, Context, DragValue, Ui, Widget};
use egui_phosphor::regular::{LINE_SEGMENT, SELECTION_INVERSE, SPARKLE, TRASH};
use nalgebra::Vector3;
use slicer::geometry::{Hit, bounds::Bounds3D};
use tools::supports::{
    auto::{MeshObstacle, SupportPath, route_support},
    mesh::{SupportPreset, build_support_preview},
};

use crate::{
    core::{
        App,
        history::{Action, ModelAction, SupportChange},
        project::{SupportConfig, model::Model},
    },
    interface::{
        components::{BeingEditedExt, grid},
        popup::{Popup, PopupIcon},
    },
    task::{BuildAccelerationStructures, GenerateSupports, TaskCancellationKey},
};

const IN_DEV_WARNING: &str = "Support generation and placement is still in development. For the time being consider using RuneBrace for support placement.";

pub fn ui(app: &mut App, ui: &mut Ui, _ctx: &Context) {
    ui.horizontal_wrapped(|ui| {
        prepare(app, ui);

        ui.menu_button(concatcp!(SPARKLE, " Auto"), |ui| {
            ui.set_width(200.0);

            let mut any = false;
            let all_visible_prepared = app
                .project
                .models
                .iter()
                .all(|model| model.hidden || model.bvh.is_some());
            for idx in 0..app.project.models.len() {
                let model = &app.project.models[idx];
                let key = TaskCancellationKey::SupportGeneration(model.id);
                if app.tasks.is_running(key) {
                    any = true;
                    if ui.button(format!("Cancel {}", model.name)).clicked() {
                        app.tasks.cancel(key);
                    }
                } else if !model.hidden && model.has_acceleration_structures() {
                    any = true;
                    if ui
                        .add_enabled(all_visible_prepared, Button::new(&model.name))
                        .clicked()
                    {
                        generate_support(app, idx);
                    }
                }
            }

            if !any {
                ui.label("No models have been prepared for supports.");
            } else if !all_visible_prepared {
                ui.label("Prepare all visible models for collision checks.");
            }
        });

        ui.menu_button(concatcp!(TRASH, " Clear"), |ui| {
            ui.set_width(200.0);
            let mut any = false;
            for idx in 0..app.project.models.len() {
                let model = &app.project.models[idx];
                if model.supports.all().next().is_some() {
                    any = true;
                    if ui.button(&model.name).clicked() {
                        clear_supports(app, idx);
                    }
                }
            }
            if !any {
                ui.label("No supports to clear.");
            }
        });
    });

    let selected = &mut app.state.selected_supports;
    let selected_count = selected.count();
    if selected_count > 0 {
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        let models = selected.model_count();
        ui.label(format!(
            "{selected_count} support{} selected across {models} model{}.",
            ["", "s"][(selected_count != 1) as usize],
            ["", "s"][(models != 1) as usize],
        ));

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(concatcp!(TRASH, " Delete")).clicked() {
                let mut before = Vec::new();
                for support in selected.iter() {
                    let Some(model) = app.project.model(support.model) else {
                        continue;
                    };
                    if !before.iter().any(|(id, _, _)| *id == model.id) {
                        let paths = model.supports.snapshot_paths();
                        before.push((model.id, paths.0, paths.1));
                    }
                    model.supports.remove(support.support);
                }
                selected.clear();
                if !before.is_empty() {
                    app.history.track(Action::Supports {
                        kind: SupportChange::Deleted,
                        models: before,
                    });
                }
            }

            ui.button(concatcp!(SELECTION_INVERSE, " Deselect"))
                .clicked()
                .then(|| selected.clear());
        });

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
    } else {
        ui.add_space(8.0);
    }

    let before_settings = app.project.support_config.clone();
    let mut editing_settings = false;
    ui.collapsing("Support", |ui| {
        ui.label("Preset");
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("preset")
                .selected_text(
                    if app.project.support_config.preset == SupportPreset::LIGHT {
                        "Light"
                    } else if app.project.support_config.preset == SupportPreset::HEAVY {
                        "Heavy"
                    } else if app.project.support_config.preset == SupportPreset::MDEIUM {
                        "Medium"
                    } else {
                        "Custom"
                    },
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut app.project.support_config.preset,
                        SupportPreset::LIGHT,
                        "Light",
                    )
                    .being_edited(&mut editing_settings);
                    ui.selectable_value(
                        &mut app.project.support_config.preset,
                        SupportPreset::MDEIUM,
                        "Medium",
                    )
                    .being_edited(&mut editing_settings);
                    ui.selectable_value(
                        &mut app.project.support_config.preset,
                        SupportPreset::HEAVY,
                        "Heavy",
                    )
                    .being_edited(&mut editing_settings);
                });
            ui.take_available_width();
        });
        ui.horizontal(|ui| {
            ui.label("Tip Radius");
            (app.project.support_config.preset.tip_radius)
                .with::<Milimeter, _>(|x| DragValue::new(x).range(0.05..=1.0).suffix(" mm").ui(ui))
                .on_hover_text("Used for new supports. Regenerate automatic supports to apply.")
                .being_edited(&mut editing_settings);
        });
        ui.end_row();
    });

    let config = &mut app.project.support_config.auto_placement;
    ui.collapsing("Auto Placement", |ui| {
        grid("auto_placement").show(ui, |ui| {
            ui.label("Default Lift");
            (app.project.support_config.default_lift)
                .with::<Milimeter, _>(|x| {
                    DragValue::new(x).range(0.0..=f32::MAX).suffix(" mm").ui(ui)
                })
                .being_edited(&mut editing_settings);
            ui.end_row();

            ui.label("Max Angle");
            DragValue::new(&mut config.max_angle)
                .range(0.0..=90.0)
                .speed(0.1)
                .ui(ui)
                .on_hover_text("Maximum angle from straight down for face supports.")
                .being_edited(&mut editing_settings);
            ui.end_row();

            ui.label("Face Support Spacing");
            DragValue::new(&mut config.face_support_spacing)
                .range(0.1..=f32::MAX)
                .suffix(" mm")
                .speed(0.01)
                .ui(ui)
                .being_edited(&mut editing_settings);
            ui.end_row();

            ui.label("Edge Angle Delta");
            DragValue::new(&mut config.edge_angle_delta)
                .range(0.0..=std::f32::consts::PI)
                .ui(ui)
                .being_edited(&mut editing_settings);
            ui.end_row();

            ui.label("Edge Support Spacing");
            DragValue::new(&mut config.edge_support_spacing)
                .range(0.1..=f32::MAX)
                .ui(ui)
                .being_edited(&mut editing_settings);
            ui.end_row();

            ui.label("Minimum Support Spacing");
            ui.horizontal(|ui| {
                DragValue::new(&mut config.min_spacing)
                    .range(0.0..=f32::MAX)
                    .ui(ui)
                    .being_edited(&mut editing_settings);
                ui.take_available_width();
            });
            ui.end_row();
        });
    });

    ui.collapsing("Mesh", |ui| {
        grid("mesh").show(ui, |ui| {
            ui.label("Resolution");
            DragValue::new(&mut app.project.support_config.mesh_resolution)
                .range(4..=128)
                .ui(ui)
                .being_edited(&mut editing_settings);
            ui.end_row();
        });
    });

    ui.collapsing("Raft", |ui| {
        grid("raft").show(ui, |ui| {
            let config = &mut app.project.support_config;

            ui.label("Height");
            config.raft_height.with::<Milimeter, _>(|x| {
                DragValue::new(x)
                    .range(0.0..=f32::MAX)
                    .suffix(" mm")
                    .speed(0.1)
                    .ui(ui)
                    .being_edited(&mut editing_settings);
            });
            ui.end_row();

            ui.label("Offset");
            ui.horizontal(|ui| {
                config.raft_offset.with::<Milimeter, _>(|x| {
                    DragValue::new(x)
                        .range(0.0..=f32::MAX)
                        .suffix(" mm")
                        .speed(0.1)
                        .ui(ui)
                        .being_edited(&mut editing_settings);
                });
                ui.take_available_width();
            });
            ui.end_row();
        });
    });

    track_settings_edit(ui, app, before_settings, editing_settings);

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(IN_DEV_WARNING);
}

fn track_settings_edit(ui: &mut Ui, app: &mut App, before: SupportConfig, editing: bool) {
    let id = ui.make_persistent_id("support_settings_edit");
    let was_editing = ui.data_mut(|data| data.get_temp::<bool>(id).unwrap_or(false));
    let snapshot_id = id.with("before");
    if editing && !was_editing {
        ui.data_mut(|data| data.insert_temp(snapshot_id, before));
    } else if !editing && was_editing {
        if let Some(previous) = ui.data_mut(|data| data.get_temp::<SupportConfig>(snapshot_id))
            && previous != app.project.support_config
        {
            app.history.track(Action::SupportConfig(previous));
        }
        ui.data_mut(|data| data.remove::<SupportConfig>(snapshot_id));
    }
    ui.data_mut(|data| data.insert_temp(id, editing));
}

fn generate_support(app: &mut App, model: usize) {
    if app.tasks.is_running(TaskCancellationKey::SupportGeneration(
        app.project.models[model].id,
    )) {
        return;
    }
    if app
        .project
        .models
        .iter()
        .any(|model| !model.hidden && model.bvh.is_none())
    {
        return;
    }
    let default_lift = app.project.support_config.default_lift.get::<Milimeter>();

    let target_id = app.project.models[model].id;
    let model = &mut app.project.models[model];
    let pos = model.mesh.position();
    let lifted = support_lift_position(model, default_lift);
    if lifted != pos {
        model.set_position(&app.project.slice_config.platform_size, lifted);
        app.history
            .track_model(target_id, ModelAction::Position(pos));
    }

    let placement = app.project.support_config.auto_placement.clone();
    let support = app.project.support_config.preset.clone();
    let platform = app.project.slice_config.platform_size.map(|x| x.convert());

    let foot_height = app.project.support_config.raft_height.get::<Milimeter>();
    if let Some(task) = GenerateSupports::new(
        platform,
        placement,
        support,
        foot_height,
        app.project.support_config.raft_offset.get::<Milimeter>(),
        &app.project.models,
        target_id,
    ) {
        app.tasks.add(task);
    }
}

fn support_lift_position(model: &Model, default_lift: f32) -> Vector3<f32> {
    let bottom = Bounds3D::from_mesh(&model.mesh).min.z;
    let lift = (default_lift - bottom).max(0.0);
    model.mesh.position() + Vector3::z() * lift
}

fn clear_supports(app: &mut App, index: usize) {
    let model = &app.project.models[index];
    let id = model.id;
    let (auto, manual) = model.supports.snapshot_paths();
    if auto.is_empty() && manual.is_empty() {
        return;
    }

    app.tasks.cancel(TaskCancellationKey::SupportGeneration(id));
    app.project.models[index].supports.clear();
    app.state.selected_supports.clear_model(id);
    app.history.track(Action::Supports {
        kind: SupportChange::Deleted,
        models: vec![(id, auto, manual)],
    });
}

pub fn manual_support_placement(app: &mut App, clicked: bool) {
    let workspace = &app.state.workspace;
    if workspace.is_moving {
        app.state.support_preview = None;
        return;
    }
    if app.state.hovered_geometry.is_some_and(|hit| {
        hit.support && app.project.models.iter().any(|model| hit.valid_for(model))
    }) {
        app.state.support_preview = None;
        return;
    }

    let Some((pos, dir)) = app.hovered_ray() else {
        app.state.support_preview = None;
        return;
    };

    if app
        .project
        .models
        .iter()
        .any(|model| !model.hidden && model.bvh.is_none())
    {
        app.state.support_preview = None;
        return;
    }
    let Some((index, intersection)) = nearest_visible_model(&app.project.models, pos, dir) else {
        app.state.support_preview = None;
        return;
    };
    let obstacles: Vec<_> = app
        .project
        .models
        .iter()
        .filter(|model| !model.hidden)
        .map(|model| {
            (
                model.id,
                MeshObstacle {
                    mesh: model.mesh.clone(),
                    bvh: model.bvh.as_ref().unwrap().clone(),
                },
            )
        })
        .collect();
    let support_paths: Vec<_> = app
        .project
        .models
        .iter()
        .filter(|model| !model.hidden)
        .flat_map(|model| model.supports.all().map(SupportPath::from))
        .collect();

    let mut preview = None;
    let mut before = None;
    let mut attempted = false;
    let model = &mut app.project.models[index];
    if let Some(bvh) = model.bvh.as_ref() {
        if intersection.face >= model.mesh.face_count() {
            app.state.support_preview = None;
            return;
        }
        let config = &app.project.support_config.preset;
        let tip_r = config.tip_radius.get::<Milimeter>();

        let Some(normal) = (model.mesh)
            .transform_normal(&model.mesh.normal(intersection.face))
            .try_normalize(1e-6)
            .filter(|normal| normal.iter().all(|component| component.is_finite()))
        else {
            app.state.support_preview = None;
            return;
        };
        if normal.z <= 0.0 {
            attempted = true;
            let intersection = model.mesh.transform(&intersection.position);
            let start = intersection + normal * config.tip_length.get::<Milimeter>();

            let radius = (config.radius + config.margin).get::<Milimeter>();
            let bed_size = app
                .project
                .slice_config
                .platform_size
                .map(|v| v.get::<Milimeter>());
            let foot_height = app.project.support_config.raft_height.get::<Milimeter>();
            let other_models = obstacles
                .iter()
                .filter(|(id, _)| *id != model.id)
                .map(|(_, obstacle)| MeshObstacle {
                    mesh: obstacle.mesh.clone(),
                    bvh: obstacle.bvh.clone(),
                })
                .collect::<Vec<_>>();
            if let Some(middle) = route_support(
                &model.mesh,
                bvh,
                &other_models,
                &support_paths,
                radius,
                intersection,
                start,
                bed_size,
                foot_height,
                app.project.support_config.raft_offset.get::<Milimeter>(),
            ) {
                let r = config.radius.get::<Milimeter>();
                let path = [intersection, start, middle];
                preview = build_support_preview(
                    path,
                    r,
                    tip_r,
                    model.supports.all(),
                    app.project.support_config.mesh_resolution,
                    app.project.support_config.raft_offset.get::<Milimeter>(),
                    foot_height,
                );

                if clicked {
                    let paths = model.supports.snapshot_paths();
                    before = Some((model.id, paths.0, paths.1));
                    model.supports.add_manual(config, path);
                }
            }
        }
    }

    app.state.support_preview = preview;
    if let Some(before) = before {
        app.history.track(Action::Supports {
            kind: SupportChange::Placed,
            models: vec![before],
        });
    } else if clicked && attempted {
        app.popup.open(Popup::simple(
            "Support Could Not Be Placed",
            PopupIcon::Info,
            "No clear route from this contact to the build plate was found. Try another contact or change the model orientation.",
        ));
    }
}

fn nearest_visible_model(
    models: &[Model],
    origin: Vector3<f32>,
    direction: Vector3<f32>,
) -> Option<(usize, Hit)> {
    models
        .iter()
        .enumerate()
        .filter(|(_, model)| !model.hidden)
        .filter_map(|(index, model)| {
            model
                .bvh
                .as_ref()?
                .intersect_ray(&model.mesh, origin, direction)
                .map(|hit| (index, hit))
        })
        .min_by(|a, b| a.1.t.total_cmp(&b.1.t))
}

fn prepare(app: &mut App, ui: &mut Ui) {
    let active = (app.project.models.iter()).any(|model| !model.has_acceleration_structures());
    let button = Button::new(concatcp!(LINE_SEGMENT, " Prepare All"));
    if ui.add_enabled(active, button).clicked() {
        let mut meshes = HashMap::new();
        for model in app.project.models.iter() {
            if !model.has_acceleration_structures() {
                meshes.entry(model.mesh.mesh_id()).or_insert(&model.mesh);
            }
        }

        for mesh in meshes.into_values() {
            app.tasks.add(BuildAccelerationStructures::new_mesh(
                mesh.mesh_id(),
                mesh.inner().clone(),
            ));
        }
    }
}

// NO DRUGS
// remember that.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use common::progress::Progress;
    use nalgebra::Vector3;
    use slicer::geometry::{mesh::Mesh, partitioning::Bvh};

    use super::{nearest_visible_model, support_lift_position};
    use crate::core::project::model::Model;

    #[test]
    fn manual_target_is_nearest_visible_model_regardless_of_project_order() {
        let model_at = |z| {
            let mesh = Mesh::new(
                vec![
                    Vector3::new(-1.0, -1.0, z),
                    Vector3::new(1.0, -1.0, z),
                    Vector3::new(0.0, 1.0, z),
                ],
                vec![[0, 1, 2]],
            );
            let mut model = Model::from_mesh(mesh);
            model.bvh = Some(Arc::new(Bvh::build(model.mesh.inner(), Progress::new())));
            model
        };
        let origin = Vector3::new(0.0, 0.0, 10.0);
        let direction = -Vector3::z();
        let mut models = vec![model_at(3.0), model_at(6.0)];
        assert_eq!(
            nearest_visible_model(&models, origin, direction).unwrap().0,
            1
        );
        models.swap(0, 1);
        assert_eq!(
            nearest_visible_model(&models, origin, direction).unwrap().0,
            0
        );
        models[0].hidden = true;
        assert_eq!(
            nearest_visible_model(&models, origin, direction).unwrap().0,
            1
        );
    }

    #[test]
    fn support_lift_uses_rotated_model_bottom() {
        let platform = Vector3::new(100.0, 100.0, 100.0).map(common::units::Milimeters::new);
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, -10.0, 0.0),
                Vector3::new(1.0, 0.0, 0.0),
                Vector3::new(0.0, 0.0, 10.0),
            ],
            vec![[0, 1, 2]],
        );
        let mut model = Model::from_mesh(mesh);
        model.set_rotation(
            &platform,
            Vector3::new(std::f32::consts::FRAC_PI_4, 0.0, 0.0),
        );
        model.align_to_bed(&platform);
        assert!(model.mesh.position().z > 5.0);
        assert!(
            slicer::geometry::bounds::Bounds3D::from_mesh(&model.mesh)
                .min
                .z
                .abs()
                < 1e-5
        );

        let lifted = support_lift_position(&model, 5.0);
        model.set_position(&platform, lifted);
        assert!((model.bounds.min.z - 5.0).abs() < 1e-5);
        assert_eq!(support_lift_position(&model, 5.0), lifted);
    }
}
