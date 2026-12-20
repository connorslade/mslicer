use common::{
    slice::ExposureConfig,
    units::{Milimeter, Minute},
};
use egui::{DragValue, Ui, Widget};
use egui_extras::{Column, TableBuilder};
use egui_phosphor::regular::{ARROW_LINE_DOWN, ARROW_LINE_UP, TIMER};

use crate::interface::components::BeingEditedExt;

// todo: visually merge lift/retract settings (ARROW_LINE_UP / DOWN)
pub fn exposure_config(ui: &mut Ui, config: &mut ExposureConfig) -> bool {
    let mut editing = false;
    TableBuilder::new(ui)
        .striped(true)
        .column(Column::exact(80.0))
        .column(Column::auto())
        .column(Column::auto())
        .column(Column::remainder())
        .header(16.0, |mut row| {
            row.col(|ui| {
                ui.label("Exposure");
            });

            row.col(|ui| {
                DragValue::new(config.exposure_time.raw_mut())
                    .suffix(" s")
                    .speed(0.1)
                    .range(0.0..=f32::MAX)
                    .max_decimals(2)
                    .ui(ui)
                    .being_edited(&mut editing);
            });

            row.col(|ui| {
                ui.label("@");
            });

            row.col(|ui| {
                ui.horizontal(|ui| {
                    let mut pwm = config.pwm as f32 / 2.55;
                    DragValue::new(&mut pwm)
                        .suffix('%')
                        .max_decimals(0)
                        .ui(ui)
                        .being_edited(&mut editing);
                    config.pwm = (pwm * 2.55).round() as u8;

                    ui.label(TIMER).on_hover_text("Exposure delay");
                    DragValue::new(config.exposure_delay.raw_mut())
                        .suffix(" s")
                        .speed(0.1)
                        .range(0.0..=f32::MAX)
                        .ui(ui)
                        .being_edited(&mut editing);
                });
            });
        })
        .body(|mut body| {
            body.row(16.0, |mut row| {
                row.col(|ui| {
                    ui.label("Lift");
                });

                row.col(|ui| {
                    DragValue::new(config.lift_distance.raw_mut())
                        .suffix(" mm")
                        .speed(0.1)
                        .range(0.0..=f32::MAX)
                        .max_decimals(2)
                        .ui(ui)
                        .being_edited(&mut editing);
                });

                row.col(|ui| {
                    ui.label("@");
                });

                // todo: needs refinement
                row.col(|ui| {
                    ui.horizontal(|ui| {
                        config.lift_speed.with::<Milimeter, Minute>(|val| {
                            DragValue::new(val)
                                .suffix(" mm/min")
                                .speed(0.1)
                                .range(0.0..=f32::MAX)
                                .max_decimals(2)
                                .ui(ui)
                                .being_edited(&mut editing);
                        });
                        ui.label(ARROW_LINE_UP).on_hover_text("Lift speed");
                        ui.add_space(4.0);
                    });

                    ui.horizontal(|ui| {
                        config.retract_speed.with::<Milimeter, Minute>(|val| {
                            DragValue::new(val)
                                .suffix(" mm/min")
                                .speed(0.1)
                                .range(0.0..=f32::MAX)
                                .max_decimals(2)
                                .ui(ui)
                                .being_edited(&mut editing);
                        });
                        ui.label(ARROW_LINE_DOWN).on_hover_text("Retract speed");
                    });
                });
            });
        });

    editing
}
