use std::borrow::Cow;

use asset_data::DEFAULT_PRINTERS;
use common::units::{Micrometer, Milimeter, Milimeters};
use const_format::concatcp;
use egui::{Align, ComboBox, DragValue, Layout, Ui, Widget};
use egui_extras::{Column, TableBuilder};
use egui_phosphor::regular::{CHECK_CIRCLE, PENCIL, PLUS, TRASH};
use nalgebra::{Vector2, Vector3};
use raster_format::ctb;

use crate::{
    core::{
        App,
        config::{
            Config,
            printers::{PresetGuid, PrinterPreset, PrinterRef, ResolvedPrinterRef},
        },
        history::{Change, SliceConfigChange},
    },
    interface::{
        components::{BeingEditedExt, dragger, grid, history_tracked_value},
        popup::{Popup, PopupApp},
    },
};

const VALIDATED_TIP: &str = "This printer has been tested and verified to work with with mslicer.";

pub fn ui(ui: &mut Ui, app: &mut App) {
    let user_presets = &app.config.printers;
    let preset = app.project.printer.resolve(user_presets);
    ui.horizontal(|ui| {
        ui.heading("Machine");

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ComboBox::from_id_salt("printer")
                .selected_text(match preset.clone() {
                    ResolvedPrinterRef::Unset => Cow::Borrowed("Unset"),
                    ResolvedPrinterRef::Custom => Cow::Borrowed("Custom"),
                    ResolvedPrinterRef::Preset(None, printer) => printer.name,
                    ResolvedPrinterRef::Preset(Some(brand), printer) => {
                        Cow::Owned(format!("{brand} {}", printer.name))
                    }
                })
                .show_ui(ui, |ui| {
                    match printer_presets(ui, &app.config, &app.project.printer) {
                        PresetMenuResponse::None => {}
                        PresetMenuResponse::Selected(preset) => {
                            app.history.track(Change::Printer(app.project.printer));
                            app.project.set_printer(preset.resolve(user_presets));
                        }
                        PresetMenuResponse::OpenPresetEdit => {
                            Popup::new_seeded("Your Printer Presets", edit_presets)
                                .close_button(true)
                                .open(&mut app.popup);
                        }
                    }
                });
            ui.take_available_width();
        });
    });

    ui.add_space(8.0);
    ui.collapsing("Specifications", |ui| {
        grid("custom_printer").show(ui, |ui| {
            if app.project.printer.is_custom() {
                specifications_edit(ui, app);
            } else {
                specifications_view(ui, app);
            }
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

fn specifications_edit(ui: &mut Ui, app: &mut App) {
    let slice_config = &mut app.project.slice_config;
    let platform = &mut slice_config.platform_size;
    let old_platform = *platform;

    ui.label("Resolution");
    let old_resolution = slice_config.platform_resolution;
    let editing = dragger::vec2(ui, slice_config.platform_resolution.as_mut(), |x| x);
    history_tracked_value(
        (editing, ui, &mut app.history),
        ("platform_resolution", || {
            SliceConfigChange::PlatformResolution(old_resolution).into()
        }),
    );
    ui.end_row();

    ui.label("Volume");
    let mut editing = false;
    ui.horizontal(|ui| {
        (DragValue::new(platform.x.raw_mut()).ui(ui)).being_edited(&mut editing);
        ui.label("×");
        (DragValue::new(platform.y.raw_mut()).ui(ui)).being_edited(&mut editing);
        ui.label("×");
        (DragValue::new(platform.z.raw_mut()).ui(ui)).being_edited(&mut editing);
        ui.take_available_width();
    });
    history_tracked_value(
        (editing, ui, &mut app.history),
        ("platform_size", || {
            SliceConfigChange::PlatformSize(old_platform).into()
        }),
    );
    ui.end_row();

    if *platform != old_platform {
        (app.project.models.iter_mut())
            .for_each(|model| model.update_oob(&slice_config.platform_size));
    }
}

fn specifications_view(ui: &mut Ui, app: &mut App) {
    let slice_config = &mut app.project.slice_config;
    ui.label("Resolution");
    let resolution = slice_config.platform_resolution;
    ui.horizontal(|ui| {
        ui.label(format!("{}×{}", resolution.x, resolution.y));
        ui.take_available_width();
    });
    ui.end_row();

    ui.label("Volume");
    let volume = slice_config.platform_size.map(|x| x.get::<Milimeter>());
    ui.label(format!("{}×{}×{}", volume.x, volume.y, volume.z));
    ui.end_row();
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

enum PresetMenuResponse {
    None,
    Selected(PrinterRef),
    OpenPresetEdit,
}

fn printer_presets(ui: &mut Ui, config: &Config, printer: &PrinterRef) -> PresetMenuResponse {
    let mut response = PresetMenuResponse::None;

    if ui.selectable_label(printer.is_custom(), "Custom").clicked() {
        response = PresetMenuResponse::Selected(PrinterRef::Custom);
    }

    ui.menu_button("Your Presets", |ui| {
        ui.set_min_width(100.0);
        if ui
            .selectable_label(false, concatcp!(PENCIL, " Edit"))
            .clicked()
        {
            response = PresetMenuResponse::OpenPresetEdit;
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
                response = PresetMenuResponse::Selected(PrinterRef::Preset(preset.guid));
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
                    response = PresetMenuResponse::Selected(PrinterRef::Preset(preset.guid));
                }
            }
        });
    }

    response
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
