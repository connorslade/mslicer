use std::fs;

use common::{misc::human_duration, units::Seconds};
use egui::{Button, ComboBox, ProgressBar, Ui, Widget, vec2};
use slicer::slicer::SlicerModel;
use tools::vector::{ExportFormat, State};

use crate::{
    interface::{components::grid, popup::PopupApp},
    task::FileDialog,
};

pub const NAME: &str = "Vector Slicer";
pub const DESCRIPTION: &str = "Slices to a series of vector layers. Cut them out of paper or cardboard (by hand or with a craft cutter) and assemble into a model.";

fn full_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let button = Button::new(text).min_size(vec2(ui.available_width(), 0.0));
    ui.vertical_centered(|ui| ui.add_enabled(enabled, button))
        .inner
}

pub fn interface(app: &mut PopupApp, ui: &mut Ui) -> bool {
    ui.label(DESCRIPTION);
    ui.add_space(8.0);

    let tool = &mut app.state.tools.vector;
    grid("vector_slicer").show(ui, |ui| {
        ui.label("Export Format");
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("export_format")
                .selected_text(tool.format.name())
                .show_ui(ui, |ui| {
                    for format in ExportFormat::ALL {
                        ui.selectable_value(&mut tool.format, format, format.name());
                    }
                });
            ui.take_available_width();
        });
        ui.end_row();
    });
    ui.add_space(8.0);

    let state = tool.state();
    match &state {
        State::Idle | State::Finished(..) => {
            let no_models = !app.project.models.iter().any(|m| !m.hidden);
            no_models.then(|| ui.label("No models to slice."));
            if full_button(ui, "Slice", !no_models).clicked() {
                let config = app.project.slice_config();
                let models = (app.project.models.iter())
                    .filter(|m| !m.hidden)
                    .map(|m| SlicerModel {
                        mesh: m.placed_mesh(),
                        bounds: m.bounds.clone(),
                        exposure: 255,
                    })
                    .collect();
                tool.slice(config, models);
            }
        }
        State::Slicing(progress) => {
            ProgressBar::new(progress.progress()).ui(ui);
        }
    }

    if let State::Finished(result) = state {
        ui.separator();

        let duration = Seconds::new(result.duration.as_secs_f32());
        ui.label(format!("Sliced in {}!", human_duration(duration.convert())));

        if full_button(ui, "Save", true).clicked() {
            let task = FileDialog::save_file(("SVG", &["svg"]), move |_app, path, _task| {
                let format = ExportFormat::Grid;
                fs::write(path, result.export(format).as_bytes()).unwrap();
            });
            app.tasks.add(task);
        }
    }

    false
}
