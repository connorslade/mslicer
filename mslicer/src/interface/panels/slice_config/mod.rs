use const_format::concatcp;
use egui::{Context, Ui};
use egui_phosphor::regular::{ARROW_COUNTER_CLOCKWISE, NOTE_PENCIL};

use crate::core::{App, config::printers::Printer};

mod exposure;
mod machine;
mod post_process;

pub fn ui(app: &mut App, ui: &mut Ui, _ctx: &Context) {
    // todo: history tracking...
    ui.add_enabled_ui(
        app.project.slice != app.config.default_slice
            || match app.config.default_printer {
                Some(guid) => !app.project.printer.is_preset(&guid),
                None => !app.project.printer.is_unset(),
            },
        |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button(concatcp!(NOTE_PENCIL, " Set Default")).clicked() {
                    app.config.default_slice = app.project.slice.clone();
                    if let Printer::Preset(preset) = &app.project.printer {
                        app.config.default_printer = Some(preset.guid());
                    }
                }

                if ui
                    .button(concatcp!(ARROW_COUNTER_CLOCKWISE, " Reset to Default"))
                    .clicked()
                {
                    app.project.slice = app.config.default_slice();
                    app.project.printer = app.config.default_printer();
                    app.project.refresh_bounds();
                }
            });
        },
    );

    ui.add_space(8.0);
    machine::ui(ui, app);

    ui.add_space(8.0);
    exposure::ui(ui, app);

    ui.add_space(8.0);
    post_process::ui(ui, app);
}
