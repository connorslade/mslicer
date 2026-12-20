use egui::{DragValue, Ui, Widget};
use egui_phosphor::regular::{INFO, LINK_BREAK, LINK_SIMPLE};
use num_integer::Roots;

use crate::{
    core::{App, history::SliceConfigChange},
    interface::components::{
        BeingEditedExt, being_edited, dragger, exposure::exposure_config, grid,
        history_tracked_value,
    },
};
use common::{slice::Supersample, units::Micrometer};

const ANTI_ALIAS_TIP: &str = "Uses supersample anti-aliasing (SSAA) to pick grayscale values that more accurately represent the actual model geometry. The value of this setting is the number of effective samples per voxel.";
const TRANSITION_LAYER_TIP: &str = "Transition layers interpolate between the bottom exposure settings and the normal exposure settings.";

pub fn ui(ui: &mut Ui, app: &mut App) {
    ui.heading("Exposure");
    grid("slice_config").show(ui, |ui| {
        let slice_config = &mut app.project.slice_config;
        ui.label("Layer Height");
        ui.horizontal(|ui| {
            let old_slice_height = slice_config.slice_height;
            let mut editing = false;
            slice_config.slice_height.with::<Micrometer, _>(|value| {
                let response = DragValue::new(value)
                    .suffix(" μm")
                    .range(1.0..=f32::MAX)
                    .ui(ui);
                editing = being_edited(&response);
            });
            history_tracked_value(
                (editing, ui, &mut app.history),
                ("slice_height", || {
                    SliceConfigChange::SliceHeight(old_slice_height).into()
                }),
            );
            ui.take_available_width();
        });
        ui.end_row();

        ui.horizontal(|ui| {
            ui.label("Anti Aliasing");
            ui.label(INFO).on_hover_text(ANTI_ALIAS_TIP);
        });
        ui.horizontal(|ui| {
            let old_supersample = slice_config.supersample;
            let mut edit = false;

            if app.state.anisotropic_aa {
                // todo: make it more clear what each slider does
                DragValue::new(&mut slice_config.supersample.xy)
                    .custom_formatter(|val, _| (val as u32).pow(2).to_string())
                    .custom_parser(|val| val.parse::<u32>().ok().map(|x| x.sqrt() as f64))
                    .suffix("×")
                    .speed(0.1)
                    .range(1..=16)
                    .ui(ui)
                    .being_edited(&mut edit);

                DragValue::new(&mut slice_config.supersample.z)
                    .suffix("×")
                    .speed(0.1)
                    .range(1..=16)
                    .ui(ui)
                    .being_edited(&mut edit);
            } else {
                let mut value = slice_config.supersample.xy;
                DragValue::new(&mut value)
                    .custom_formatter(|val, _| (val as u32).pow(3).to_string())
                    .custom_parser(|val| val.parse::<u32>().ok().map(|x| x.cbrt() as f64))
                    .suffix("×")
                    .speed(0.1)
                    .range(1..=16)
                    .ui(ui)
                    .being_edited(&mut edit);
                slice_config.supersample = Supersample::splat(value);
            }

            history_tracked_value(
                (edit, ui, &mut app.history),
                ("supersample", || {
                    SliceConfigChange::Supersample(old_supersample).into()
                }),
            );

            app.state.anisotropic_aa ^= ui
                .button([LINK_SIMPLE, LINK_BREAK][app.state.anisotropic_aa as usize])
                .clicked();
        });
        ui.end_row();
    });

    let slice_config = &mut app.project.slice_config;
    ui.add_space(8.0);

    ui.collapsing("Bottom Exposure", |ui| {
        grid("bottom_exposure_layers").show(ui, |ui| {
            ui.label("Bottom Layers");
            let old_first_layers = slice_config.first_layers;
            ui.horizontal(|ui| {
                let changed = dragger::height(
                    ui,
                    slice_config.slice_height,
                    &mut slice_config.first_layers,
                );
                history_tracked_value(
                    (changed, ui, &mut app.history),
                    ("first_layers", || {
                        SliceConfigChange::FirstLayers(old_first_layers).into()
                    }),
                );
                ui.take_available_width();
            });
            ui.end_row();

            ui.horizontal(|ui| {
                ui.label("Transition Layers");
                ui.label(INFO).on_hover_text(TRANSITION_LAYER_TIP);
            });
            let old_transition_layers = slice_config.transition_layers;
            let changed = dragger::height(
                ui,
                slice_config.slice_height,
                &mut slice_config.transition_layers,
            );
            history_tracked_value(
                (changed, ui, &mut app.history),
                ("transition_layers", || {
                    SliceConfigChange::TransitionLayers(old_transition_layers).into()
                }),
            );
            ui.end_row();
        });
        ui.separator();

        let editing = exposure_config(ui, &mut slice_config.first_exposure_config);
        history_tracked_value(
            (editing, ui, &mut app.history),
            ("first_exposure", || {
                SliceConfigChange::FirstExposure(slice_config.first_exposure_config.clone()).into()
            }),
        );
    });

    ui.collapsing("Normal Exposure", |ui| {
        let editing = exposure_config(ui, &mut slice_config.exposure_config);
        history_tracked_value(
            (editing, ui, &mut app.history),
            ("normal_exposure", || {
                SliceConfigChange::NormalExposure(slice_config.exposure_config.clone()).into()
            }),
        );
    });
}
