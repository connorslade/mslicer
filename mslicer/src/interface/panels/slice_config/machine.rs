use std::borrow::Cow;

use const_format::concatcp;
use egui::{Align, ComboBox, DragValue, Layout, Ui, Widget};
use egui_extras::{Column, TableBuilder};
use egui_phosphor::regular::{CHECK_CIRCLE, PENCIL, PLUS, TRASH};
use nalgebra::{Vector2, Vector3};

use crate::{
    core::{
        App,
        config::printers::{CustomPrinter, PresetGuid, PresetPrinter, Printer, PrinterPreset},
        history::SliceConfigChange,
    },
    interface::{
        components::{BeingEditedExt, dragger, grid, history_tracked_value},
        popup::{Popup, PopupApp},
    },
};
use asset_data::DEFAULT_PRINTERS;
use common::units::{Micrometer, Milimeter, Milimeters};
use raster_format::ctb;

const VALIDATED_TIP: &str = "This printer has been tested and verified to work with with mslicer.";

pub fn ui(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.heading("Machine");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ComboBox::from_id_salt("printer")
                .selected_text(match &app.project.printer {
                    Printer::Unset => "Unset",
                    Printer::Custom(..) => "Custom",
                    Printer::Preset(preset) => &preset.printer().name,
                })
                .show_ui(ui, |ui| printer_presets(ui, app));
            ui.take_available_width();
        });
    });

    ui.add_space(8.0);
    ui.collapsing("Specifications", |ui| {
        grid("custom_printer").show(ui, |ui| {
            specifications(ui, app);
        });
    });

    ui.collapsing("Export", |ui| {
        ui.visuals_mut().collapsing_header_frame = false;

        ui.collapsing("Chitu", |ui| {
            let options = &mut app.project.export.ctb;
            grid("export_ctb").show(ui, |ui| {
                ui.label("Version");
                ComboBox::from_id_salt("ctb_version")
                    .selected_text(options.format.name())
                    .show_ui(ui, |ui| {
                        for version in ctb::Format::ALL {
                            ui.selectable_value(&mut options.format, version, version.name());
                        }
                    });
                ui.end_row();

                ui.label("Exposure Definition");
                ui.horizontal(|ui| {
                    per_layer_settings_dropdown(ui, &mut options.per_layer_settings);
                    ui.take_available_width();
                });
                ui.end_row();
            });
        });

        ui.collapsing("Elegoo", |ui| {
            let options = &mut app.project.export.goo;
            grid("export_goo").show(ui, |ui| {
                ui.label("Exposure Definition");
                ui.horizontal(|ui| {
                    per_layer_settings_dropdown(ui, &mut options.per_layer_settings);
                    ui.take_available_width();
                });
                ui.end_row();
            });
        });

        ui.collapsing("NanoDLP", |ui| {
            ui.label("Please reach out if there are NanoDLP settings you want exposed.");
        });
    });
}

fn specifications(ui: &mut Ui, app: &mut App) {
    match &mut app.project.printer {
        Printer::Custom(printer) => {
            ui.label("Resolution");
            let old_resolution = printer.resolution;
            let editing = dragger::vec2(ui, printer.resolution.as_mut(), |x| x);
            history_tracked_value(
                (editing, ui, &mut app.history),
                ("platform_resolution", || {
                    SliceConfigChange::PlatformResolution(old_resolution).into()
                }),
            );
            ui.end_row();

            ui.label("Volume");
            let mut editing = false;
            let old_volume = printer.volume;
            ui.horizontal(|ui| {
                (DragValue::new(printer.volume.x.raw_mut()).ui(ui)).being_edited(&mut editing);
                ui.label("×");
                (DragValue::new(printer.volume.y.raw_mut()).ui(ui)).being_edited(&mut editing);
                ui.label("×");
                (DragValue::new(printer.volume.z.raw_mut()).ui(ui)).being_edited(&mut editing);
                ui.take_available_width();
            });
            history_tracked_value(
                (editing, ui, &mut app.history),
                ("platform_size", || {
                    SliceConfigChange::PlatformSize(old_volume).into()
                }),
            );
            ui.end_row();

            if printer.volume != old_volume {
                app.project.refresh_bounds();
            }
        }
        printer => {
            ui.label("Resolution");
            let resolution = printer.resolution();
            ui.horizontal(|ui| {
                ui.label(format!("{}×{}", resolution.x, resolution.y));
                ui.take_available_width();
            });
            ui.end_row();

            ui.label("Volume");
            let volume = printer.volume().map(|x| x.get::<Milimeter>());
            ui.label(format!("{}×{}×{}", volume.x, volume.y, volume.z));
            ui.end_row();
        }
    }
}

fn per_layer_settings_dropdown(ui: &mut Ui, value: &mut bool) {
    const VALUES: [&str; 2] = ["Per File", "Per Layer"];
    ComboBox::from_id_salt("layer_settings")
        .selected_text(VALUES[*value as usize])
        .show_ui(ui, |ui| {
            ui.selectable_value(value, false, VALUES[0]);
            ui.selectable_value(value, true, VALUES[1]);
        });
}

fn printer_presets(ui: &mut Ui, app: &mut App) {
    let printer = &mut app.project.printer;
    let config = &app.config;

    if ui.selectable_label(printer.is_custom(), "Custom").clicked() {
        *printer = CustomPrinter::from_printer(printer).into();
    }

    ui.menu_button("Your Presets", |ui| {
        ui.set_min_width(100.0);
        if ui
            .selectable_label(false, concatcp!(PENCIL, " Edit"))
            .clicked()
        {
            Popup::new_seeded("Your Printer Presets", edit_presets)
                .close_button(true)
                .open(&mut app.popup);
        }

        if !config.printers.is_empty() {
            ui.separator();
        }

        for preset in &config.printers {
            if ui
                .selectable_label(printer.is_preset(&preset.guid), &*preset.name)
                .on_hover_ui(|ui| preset_hover(ui, preset))
                .clicked()
            {
                preset.export.overwrite(&mut app.project.export);
                *printer = PresetPrinter::new(preset.clone(), None).into();
            }
        }
    });

    ui.separator();
    for (brand, printers) in DEFAULT_PRINTERS {
        ui.menu_button(*brand, |ui| {
            for preset in printers.iter().map(PrinterPreset::from) {
                let icon = ["     ", concatcp!(CHECK_CIRCLE, " ")][preset.validated as usize];
                let name = format!("{icon}{}", preset.name);
                if ui
                    .selectable_label(printer.is_preset(&preset.guid), name)
                    .on_hover_ui(|ui| preset_hover(ui, &preset))
                    .clicked()
                {
                    preset.export.overwrite(&mut app.project.export);
                    *printer = PresetPrinter::new(preset, Some(brand)).into();
                }
            }
        });
    }
}

fn preset_hover(ui: &mut Ui, preset: &PrinterPreset) {
    let res = preset.resolution;
    let size = preset.volume.map(|x| x.get::<Milimeter>());

    grid("preset_hover").show(ui, |ui| {
        ui.label("Build Volume (mm)");
        ui.label(format!("{}×{}×{}", size.x, size.y, size.z));
        ui.end_row();

        ui.label("Resolution");
        ui.label(format!("{}×{}", res.x, res.y));
        ui.end_row();

        ui.label("Pixel Size (μm)");
        let px = (preset.volume.xy())
            .map(|x| x.get::<Micrometer>())
            .component_div(&res.cast::<f32>());
        ui.label(format!("{}×{}", px.x, px.y));
        ui.end_row();
    });

    if preset.validated {
        ui.shrink_width_to_current();
        ui.add_space(8.0);
        ui.label(VALIDATED_TIP);
    }
}

fn edit_presets(app: &mut PopupApp, ui: &mut Ui) -> bool {
    if app.config.printers.is_empty() {
        ui.vertical_centered(|ui| ui.label("No custom printers added yet."));
    } else {
        TableBuilder::new(ui)
            .striped(true)
            .column(Column::auto())
            .column(Column::exact(150.0))
            .column(Column::auto())
            .column(Column::auto())
            .header(16.0, |mut row| {
                row.col(|_ui| {});
                for label in ["Name", "Resolution", "Size"] {
                    row.col(|ui| {
                        ui.label(label);
                    });
                }
            })
            .body(|mut body| {
                let mut delete = None;
                for (i, preset) in app.config.printers.iter_mut().enumerate() {
                    body.row(16.0, |mut row| {
                        row.col(|ui| {
                            ui.visuals_mut().button_frame = false;
                            if ui.button(TRASH).clicked() {
                                delete = Some(i);
                            }
                        });

                        row.col(|ui| {
                            ui.text_edit_singleline(&mut preset.name);
                        });

                        row.col(|ui| {
                            dragger::vec2(ui, preset.resolution.as_mut(), |x| x);
                        });

                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                ui.add(DragValue::new(preset.volume.x.raw_mut()).fixed_decimals(2));
                                ui.label("×");
                                ui.add(DragValue::new(preset.volume.y.raw_mut()).fixed_decimals(2));
                                ui.label("×");
                                ui.add(DragValue::new(preset.volume.z.raw_mut()).fixed_decimals(2));
                            });
                        });
                    });
                }

                if let Some(delete) = delete {
                    app.config.printers.remove(delete);
                }
            });

        // todo: can be optimized
        app.project.printer.update_cache(&app.config.printers);
    }

    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        if ui.button(concatcp!(PLUS, " New")).clicked() {
            app.config.printers.push(PrinterPreset {
                name: Cow::Owned("New Printer".into()),
                guid: PresetGuid::new_user(),
                validated: false,
                export: Default::default(),

                // why these values?
                resolution: Vector2::new(10_000, 5_000),
                volume: Vector3::repeat(100.0).map(Milimeters::new),
            });
        }
    });

    false
}
