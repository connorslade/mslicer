use egui::{Context, Ui};

use crate::core::App;

mod exposure;
mod machine;
mod post_process;

pub fn ui(app: &mut App, ui: &mut Ui, _ctx: &Context) {
    // TODO
    //     ui.add_enabled_ui(
    //         app.project.slice != app.config.default_slice_config
    //             || app.project.printer != app.config.default_printer,
    //         |ui| {
    //             ui.horizontal_wrapped(|ui| {
    //                 if ui.button(concatcp!(NOTE_PENCIL, " Set Default")).clicked() {
    //                     app.config.default_slice_config = app.project.slice.clone();
    //                     app.config.default_printer = app.project.printer;
    //                 }
    //
    //                 if ui
    //                     .button(concatcp!(ARROW_COUNTER_CLOCKWISE, " Reset to Default"))
    //                     .clicked()
    //                 {
    //                     app.project.slice = app.config.default_slice_config.clone();
    //                     app.project.printer = app.config.default_printer;
    //                     // todo: update bounds, history
    //                 }
    //             });
    //         },
    //     );

    ui.add_space(8.0);
    machine::ui(ui, app);

    ui.add_space(8.0);
    exposure::ui(ui, app);

    ui.add_space(8.0);
    post_process::ui(ui, app);
}
