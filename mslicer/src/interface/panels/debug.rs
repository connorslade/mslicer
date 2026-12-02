use egui::{Color32, Context, DragValue, Ui, Widget};
use egui_phosphor::regular::INFO;
use egui_plot::{Line, Plot};

use crate::{
    core::{App, config::ui::B_PER_MIB},
    interface::components::{chart::PieChart, grid},
    system::memory::MemoryBreakdown,
};

const AVG_TIME_TIP: &str = "The duration which the frame time and FPS is averaged over.";

pub fn ui(app: &mut App, ui: &mut Ui, _ctx: &Context) {
    ui.heading("Rendering");

    let avg_time = app.config.render.stats_average_time;
    let frame_time = app.fps.avg_frame_time(Some(avg_time));
    grid("stats_rendering").show(ui, |ui| {
        ui.label("Frame Time");
        ui.horizontal(|ui| {
            ui.label(format!("{:.2}ms", frame_time * 1000.0));
            ui.take_available_width();
        });
        ui.end_row();

        ui.label("Frames/sec");
        ui.label(format!("{:.2}", frame_time.recip()));
        ui.end_row();

        ui.horizontal(|ui| {
            ui.label("Average");
            ui.label(INFO).on_hover_text(AVG_TIME_TIP);
        });
        DragValue::new(app.config.render.stats_average_time.raw_mut())
            .suffix(" s")
            .speed(0.1)
            .ui(ui);
        ui.end_row();
    });

    ui.add_space(16.0);
    Plot::new("fps")
        .width(ui.available_width().min(600.0))
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .show_axes([false, true])
        .view_aspect(3.0)
        .default_y_bounds(0.0, 2.0 / frame_time as f64)
        .show(ui, |plot| {
            let series = app
                .fps
                .fps_history()
                .enumerate()
                .map(|(x, y)| [x as f64, y as f64])
                .collect::<Vec<_>>();
            plot.add(Line::new("", series).color(Color32::WHITE));
        });

    ui.add_space(8.0);
    ui.heading("Memory");
    let report = MemoryBreakdown::create(app);
    let mib = |bytes| bytes as f32 / B_PER_MIB as f32;

    ui.horizontal(|ui| {
        grid("memory").show(ui, |ui| {
            ui.label("Models");
            ui.horizontal(|ui| {
                ui.label(format!("{:.2} MiB", mib(report.models)));
                ui.add_space(8.0);
            });
            ui.end_row();

            ui.label("History");
            ui.label(format!("{:.2} MiB", mib(report.history)));
            ui.end_row();

            ui.label("Sliced");
            ui.label(format!("{:.2} MiB", mib(report.sliced)));
            ui.end_row();

            ui.label("Other");
            ui.label(format!("{:.2} MiB", mib(report.remaining())));
            ui.end_row();

            ui.strong("Total");
            ui.label(format!("{:.2} MiB", mib(report.total)));
            ui.end_row();
        });

        ui.add_space(8.0);
        PieChart::new(ui.available_width().min(ui.available_height() * 1.5))
            .slice("Models", report.models as f32)
            .slice("Sliced", report.sliced as f32)
            .slice("History", report.history as f32)
            .slice("Other", report.remaining() as f32)
            .show(ui);
    });
}
