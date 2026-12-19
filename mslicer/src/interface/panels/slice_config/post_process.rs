use common::slice::ExposureRemap;
use egui::{Color32, DragValue, Ui, Widget, emath::OrderedFloat};
use egui_phosphor::regular::{INFO, WARNING};
use egui_plot::{Line, MarkerShape, Plot, Points};
use itertools::Itertools;
use nalgebra::Vector2;
use slicer::post_process::{
    elephant_foot_fixer::ElephantFootFixer, variable_layer_height::VariableLayerHeight,
};

use crate::{
    core::{App, history::SliceConfigChange},
    interface::components::{BeingEditedExt, collapsing_toggle, grid, history_tracked_value},
    util::ext::FloatExt,
};

const EXPOSURE_REMAPPING_DESCRIPTION: &str = "Fractional exposure values don't necessarily correspond linearly to voxel growth, so you may need to adjust the mapping with the curve below to get ideal results with antialiasing.";

pub(super) fn ui(ui: &mut Ui, app: &mut App) {
    let slice_config = &mut app.project.slice_config;

    ui.heading("Post Processors");
    ui.collapsing("Exposure Remapping", |ui| {
        exposure_remapping(
            ui,
            &mut slice_config.exposure_remap,
            &mut app.state.selected_remap_point,
        );
        let editing = app.state.selected_remap_point.is_some();
        history_tracked_value(
            (editing, ui, &mut app.history),
            ("exposure_remap", || {
                SliceConfigChange::ExposureRemap(slice_config.exposure_remap.clone()).into()
            }),
        );
        ui.add_space(8.0);
    });

    let post_processing = &mut app.project.post_processing;

    let old_variable_layer_height = post_processing.variable_layer_height.clone();
    let mut editing = false;
    post_processing.variable_layer_height.enabled = collapsing_toggle(
        "Variable Layer Height",
        old_variable_layer_height.enabled,
        |ui| editing = variable_layer_height(&mut post_processing.variable_layer_height, ui),
        false,
        ui,
    );
    if post_processing.variable_layer_height.enabled != old_variable_layer_height.enabled {
        app.history
            .track(SliceConfigChange::VariableLayerHeight(old_variable_layer_height).into());
    }
    history_tracked_value(
        (editing, ui, &mut app.history),
        ("variable_layer_height", || {
            SliceConfigChange::VariableLayerHeight(post_processing.variable_layer_height.clone())
                .into()
        }),
    );

    let old_elephant_foot_fixer = post_processing.elephant_foot_fixer.clone();
    let mut editing = false;
    post_processing.elephant_foot_fixer.enabled = collapsing_toggle(
        "Elephant Foot Fixer (Deprecated)",
        old_elephant_foot_fixer.enabled,
        |ui| editing = elephant_foot_fixer(&mut post_processing.elephant_foot_fixer, ui),
        false,
        ui,
    );
    if post_processing.elephant_foot_fixer.enabled != old_elephant_foot_fixer.enabled {
        app.history
            .track(SliceConfigChange::ElephantFootFixer(old_elephant_foot_fixer).into());
    }
    history_tracked_value(
        (editing, ui, &mut app.history),
        ("elephant_foot_fixer", || {
            SliceConfigChange::ElephantFootFixer(post_processing.elephant_foot_fixer.clone()).into()
        }),
    );
}

fn exposure_remapping(
    ui: &mut Ui,
    remap: &mut ExposureRemap,
    selected_remap_point: &mut Option<u8>,
) {
    ui.label(EXPOSURE_REMAPPING_DESCRIPTION);
    ui.add_space(8.0);

    let [p1, p2, p3, p4] = remap.points();

    let mut pointer = None;
    let plot = Plot::new("exposure_remap")
        .width(ui.available_width() / 2.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .view_aspect(1.0)
        .show_axes([false; 2])
        .default_x_bounds(-0.1, 1.1)
        .default_y_bounds(-0.1, 1.1)
        .auto_bounds([false; 2])
        .show(ui, |plot| {
            let mut points = Vec::new();
            for i in 0..100 {
                let p = remap.bezier(i as f32 / 99.0).map(|x| x as f64);
                points.push([p.x, p.y]);
            }

            pointer =
                (plot.pointer_coordinate()).map(|x| Vector2::new(x.x, x.y).map(|x| x.saturate()));
            if let Some(selected_remap_point) = selected_remap_point
                && let Some(pointer) = pointer
            {
                let pointer = Vector2::new(pointer.x, pointer.y).map(|x| x as f32);
                match *selected_remap_point {
                    0 => remap.start = pointer.y,
                    1 => remap.control[0] = pointer - Vector2::new(0.0, remap.start),
                    2 => remap.control[1] = pointer - Vector2::new(1.0, remap.end),
                    3 => remap.end = pointer.y,
                    _ => unreachable!(),
                }
            }

            let [p1, p2, p3, p4] = [p1, p2, p3, p4].map(|x| [x.x, x.y].map(|x| x as f64));
            plot.line(Line::new("", points));
            plot.line(Line::new("", vec![p1, p2]).color(Color32::GRAY));
            plot.line(Line::new("", vec![p3, p4]).color(Color32::GRAY));
            plot.points(
                Points::new("", vec![p1, p2, p3, p4])
                    .shape(MarkerShape::Circle)
                    .radius(5.0_f32)
                    .color(Color32::GRAY),
            );
        });

    if let Some(pointer) = pointer
        && ui.input(|x| x.pointer.button_pressed(egui::PointerButton::Primary))
        && plot.response.contains_pointer()
    {
        let pointer = Vector2::new(pointer.x, pointer.y).cast::<f32>();
        *selected_remap_point = ([p1, p2, p3, p4].iter())
            .position_min_by_key(|x| OrderedFloat((*x - pointer).magnitude()))
            .map(|x| x as u8);
    }

    if ui.input(|x| x.pointer.button_released(egui::PointerButton::Primary)) {
        *selected_remap_point = None;
    }
}

fn variable_layer_height(this: &mut VariableLayerHeight, ui: &mut Ui) -> bool {
    const VARIABLE_LAYER_HEIGHT_THRESHOLD_TOOLTIP: &str =
        "Maximum allowed average value deviation between layers (in value/mm²).";

    ui.label("Merges identical layers into thicker layers to reduce printing time while retaining resolution where needed.");
    ui.label("Note that with this post processor enabled you won't be able to save as NanoDLP.");
    ui.add_space(8.0);

    let mut editing = false;
    grid("variable_layer_height").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Threshold");
            ui.label(INFO)
                .on_hover_text(VARIABLE_LAYER_HEIGHT_THRESHOLD_TOOLTIP);
        });
        DragValue::new(&mut this.threshold)
            .ui(ui)
            .being_edited(&mut editing);
        ui.end_row();

        ui.label("Max Layers");
        DragValue::new(&mut this.max_layers)
            .ui(ui)
            .being_edited(&mut editing);
        ui.end_row();

        ui.label("Exposure");
        DragValue::new(this.exposure.raw_mut())
            .suffix(" s")
            .ui(ui)
            .being_edited(&mut editing);
        ui.end_row();
    });

    editing
}

fn elephant_foot_fixer(this: &mut ElephantFootFixer, ui: &mut Ui) -> bool {
    ui.label("Fixes the 'Elephant Foot' effect by exposing the edges of the bottom layers at a lower intensity. You may have to make a few test prints to find the right settings for your printer and resin.");
    ui.add_space(8.0);

    const INSET_TIP: &str = "The distance in from the edges that will have a reduced intensity.";
    const INSET_WARNING: &str = "Larger values will drastically increase post-processing time.";
    const INTENSITY_TIP: &str =
        "This percent will be multiplied by the pixel values of the edge pixels.";

    let mut editing = false;
    grid("elephant_foot_fixer").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Inset Distance");
            ui.label(INFO).on_hover_text(INSET_TIP);
            ui.label(WARNING).on_hover_text(INSET_WARNING);
        });
        ui.horizontal(|ui| {
            DragValue::new(&mut this.inset_distance)
                .speed(0.1)
                .range(0.1..=f32::MAX)
                .ui(ui)
                .being_edited(&mut editing);
            ui.take_available_width();
        });
        ui.end_row();

        ui.horizontal(|ui| {
            ui.label("Intensity");
            ui.label(INFO).on_hover_text(INTENSITY_TIP);
        });
        ui.horizontal(|ui| {
            DragValue::new(&mut this.intensity_multiplier)
                .range(0.0..=100.0)
                .speed(1)
                .suffix("%")
                .ui(ui)
                .being_edited(&mut editing);
        });
    });

    editing
}
