use egui::{Button, DragValue, Ui, Widget};

use crate::interface::{components::grid, popup::PopupApp};

pub const NAME: &str = "Mandelbrot";
pub const DESCRIPTION: &str = "todo.";

pub fn interface(app: &mut PopupApp, ui: &mut Ui) -> bool {
    ui.label(DESCRIPTION);
    ui.add_space(8.0);

    let slicing = app.is_slicing();
    let tool = &mut app.state.tools.mandelbrot;

    grid("mandelbrot").show(ui, |ui| {
        ui.label("Size");
        ui.horizontal(|ui| {
            DragValue::new(tool.size.x.raw_mut()).ui(ui);
            ui.label("×");
            DragValue::new(tool.size.y.raw_mut()).ui(ui);
            ui.take_available_width();
        });
        ui.end_row();

        ui.label("Height");
        DragValue::new(tool.size.z.raw_mut()).ui(ui);
        ui.end_row();

        ui.label("Iterations");
        DragValue::new(&mut tool.iterations).ui(ui);
        ui.end_row();

        ui.label("Center");
        ui.horizontal(|ui| {
            DragValue::new(&mut tool.center.re).ui(ui);
            ui.label("+ j");
            DragValue::new(&mut tool.center.im).ui(ui);
        });
        ui.end_row();

        ui.label("Scale");
        DragValue::new(&mut tool.scale).ui(ui);
        ui.end_row();

        ui.label("Power");
        DragValue::new(&mut tool.power).ui(ui);
        ui.end_row();
    });

    ui.centered_and_justified(|ui| {
        if ui.add_enabled(!slicing, Button::new("Generate")).clicked() {
            crate::generator_tool!(app, tool);
        }
    });

    false
}
