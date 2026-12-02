use std::{collections::HashMap, f32};

use const_format::concatcp;
use egui::{
    Color32, Context, DragAndDrop, Frame, Response, ScrollArea, Sense, Stroke, StrokeKind,
    TopBottomPanel, Ui, Vec2,
};
use egui_phosphor::regular::{COPY, FOLDER_DASHED, LINE_SEGMENT, TRASH};

use crate::{
    core::{
        App,
        history::{Action, ModelAction},
        project::Collection,
    },
    interface::{
        keybinds::{Keybind, Keybinds},
        panels::models::{
            collection::{collection, collection_entry, collection_properties},
            model::model_properties,
        },
    },
    task::{BuildAccelerationStructures, TaskCancellationKey},
};

mod collection;
mod model;

enum UiAction {
    None,
    Remove(usize),
    Duplicate(usize),
}

struct DraggedModel {
    index: usize,
    offset: Vec2,
}

pub fn ui(app: &mut App, ui: &mut Ui, ctx: &Context) {
    if app.project.models.is_empty() && app.project.collections.is_empty() {
        ui.vertical_centered(|ui| {
            ui.label("No models loaded yet.");
        });
        return;
    }

    let pannel = TopBottomPanel::bottom("model_props")
        .resizable(false)
        .frame(Frame::new().inner_margin(2.0))
        .default_height(f32::MAX);

    if let Some(id) = app.state.selected.single_model()
        && let Some(model) = app.project.models.iter_mut().position(|x| x.id == id)
    {
        let mut action = UiAction::None;
        pannel.show_inside(ui, |ui| {
            ui.add_space(4.0);
            model_properties(app, ui, ctx, &mut action, model)
        });

        match action {
            UiAction::Remove(i) => {
                let model = Box::new(app.project.models.remove(i));
                app.tasks
                    .cancel(TaskCancellationKey::SupportGeneration(model.id));
                app.state.forget_model(model.id);
                app.history.track(Action::ModelRemoved { index: i, model });
            }
            UiAction::Duplicate(i) => {
                let model = app.project.models[i].duplicate_with_supports();
                app.history.track(Action::ModelAdded { id: model.id });
                app.project.models.push(model);
            }
            UiAction::None => {}
        }
    } else if app.state.selected.has_models() {
        pannel.show_inside(ui, |ui| {
            ui.add_space(4.0);
            selection_properties(app, ui);
        });
    } else if let Some(id) = app.state.selected.single_collection() {
        pannel.show_inside(ui, |ui| {
            ui.add_space(4.0);
            collection_properties(app, ui, id);
        });
    }

    ScrollArea::vertical().show(ui, |ui| {
        let mut n = 0;

        let mut rects = Vec::new();
        let mut header_rects = Vec::new();

        for i in 0..app.project.collections.len() {
            let header_rect = collection_entry(app, ui, i, &mut n, false);

            let group = &app.project.collections[i];
            header_rects.push((group.id, header_rect));
            n += 1;

            if !group.collapsed {
                collection(app, ctx, ui, Some(group.id), &mut n, &mut rects);
            }
        }
        collection(app, ctx, ui, None, &mut n, &mut rects);

        if let Some(pointer) = ctx.pointer_interact_pos()
            && DragAndDrop::has_any_payload(ctx)
        {
            let header_target = (header_rects.iter())
                .find(|(_, rect)| rect.contains(pointer))
                .map(|&(id, rect)| (id, rect));

            let stroke = Stroke::new(1.0_f32, Color32::WHITE);
            if let Some((coll_id, header_rect)) = header_target {
                ui.painter()
                    .rect_stroke(header_rect, 2.0, stroke, StrokeKind::Outside);

                if ctx.input(|i| i.pointer.any_released())
                    && let Some(dragged) = DragAndDrop::payload::<DraggedModel>(ctx)
                {
                    let old_collection = app.project.models[dragged.index].collection;
                    let model = app.project.models.remove(dragged.index);
                    let insert_pos = (app.project.models.iter())
                        .rposition(|m| m.collection == Some(coll_id))
                        .map(|i| i + 1)
                        .unwrap_or(app.project.models.len());

                    app.history
                        .track_model(model.id, ModelAction::Move(dragged.index, old_collection));
                    app.project.models.insert(insert_pos, model);
                    app.project.models[insert_pos].collection = Some(coll_id);
                }
            } else {
                let insert_slot = (rects.iter())
                    .position(|(_, _, rect)| pointer.y < rect.center().y)
                    .unwrap_or(rects.len());

                let line_y = if insert_slot < rects.len() {
                    rects[insert_slot].2.min.y
                } else {
                    rects.last().map(|(_, _, r)| r.max.y).unwrap_or_default()
                };
                ui.painter().hline(ui.max_rect().x_range(), line_y, stroke);

                if ctx.input(|i| i.pointer.any_released())
                    && let Some(dragged) = DragAndDrop::payload::<DraggedModel>(ctx)
                {
                    let target_collection = if insert_slot < rects.len() {
                        rects[insert_slot].1
                    } else {
                        rects.last().and_then(|&(_, c, _)| c)
                    };

                    let to = if insert_slot < rects.len() {
                        rects[insert_slot].0
                    } else {
                        rects.last().map(|&(i, _, _)| i + 1).unwrap_or(0)
                    };

                    let to = to.saturating_sub((dragged.index < to) as usize);
                    let old_collection = app.project.models[dragged.index].collection;
                    let model = app.project.models.remove(dragged.index);

                    app.history
                        .track_model(model.id, ModelAction::Move(dragged.index, old_collection));
                    app.project.models.insert(to, model);
                    app.project.models[to].collection = target_collection;
                }
            }
        }

        let fill = ui.available_rect_before_wrap();
        let resp = ui.interact(fill, ui.id().with("deselect"), Sense::click());
        resp.clicked().then(|| app.state.selected.clear());
    });
}

fn shortcut(keybinds: &Keybinds, response: Response, keybind: Keybind) -> bool {
    let ctx = response.ctx.clone();

    let response = response.on_hover_ui(|ui| {
        let shortcut = &keybinds.get(keybind);
        ui.label(format!("Shortcut: {}", ctx.format_shortcut(shortcut)));
    });

    response.clicked() || keybinds.consume(&ctx, keybind)
}

fn selection_properties(app: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        let kb = &app.config.keybinds;
        if shortcut(kb, ui.button(concatcp!(TRASH, " Delete")), Keybind::Delete) {
            let selected = app.state.selected.selected_models().collect::<Vec<_>>();
            for id in selected {
                if let Some(index) = app.project.models.iter().position(|x| x.id == id) {
                    let model = Box::new(app.project.models.remove(index));
                    app.tasks
                        .cancel(TaskCancellationKey::SupportGeneration(model.id));
                    app.state.forget_model(model.id);
                    app.history.track(Action::ModelRemoved { index, model });
                }
            }
            app.state.selected.clear();
        }

        if shortcut(
            kb,
            ui.button(concatcp!(FOLDER_DASHED, " Collect")),
            Keybind::Collect,
        ) {
            let collection = Collection::new_unnamed();

            let selected = app.state.selected.selected_models().collect::<Vec<_>>();
            for model_id in selected {
                if let Some(model) = app.project.models.iter_mut().find(|x| x.id == model_id) {
                    app.history
                        .track_model(model_id, ModelAction::Collection(model.collection));
                    model.collection = Some(collection.id);
                }
            }

            app.history
                .track(Action::CollectionAdded { id: collection.id });
            app.project.collections.push(collection);
        }

        if shortcut(
            kb,
            ui.button(concatcp!(COPY, " Duplicate"))
                .on_hover_text("Copy selected models and their supports"),
            Keybind::Duplicate,
        ) {
            for id in app.state.selected.selected_models() {
                if let Some(model) = app.project.models.iter().find(|x| x.id == id) {
                    let new = model.duplicate_with_supports();
                    app.history.track(Action::ModelAdded { id: new.id });
                    app.project.models.push(new);
                }
            }
        }

        if ui.button(concatcp!(LINE_SEGMENT, " Prepare")).clicked() {
            let meshes = (app.state.selected.selected_models())
                .filter_map(|id| {
                    (app.project.model(id))
                        .filter(|model| !model.has_acceleration_structures())
                        .map(|model| (model.mesh.mesh_id(), model.mesh.inner().clone()))
                })
                .collect::<HashMap<_, _>>();

            for (id, mesh) in meshes.into_iter() {
                app.tasks
                    .add(BuildAccelerationStructures::new_mesh(id, mesh));
            }
        }
    });
}
