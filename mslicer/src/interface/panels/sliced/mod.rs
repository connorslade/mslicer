// todo: split this into multiple files

use std::{fs::File, io::Write, mem, sync::Arc};

use const_format::concatcp;
use egui::{
    Align, Button, Context, CursorIcon, DragValue, FontSelection, Grid, Id, Layout, ProgressBar,
    RichText, ScrollArea, SidePanel, Style, Ui, Vec2, Widget, panel::Side, text::LayoutJob,
};
use egui_phosphor::regular::{
    CARET_DOWN, CARET_UP, CLOCK, CORNERS_IN, CROSSHAIR, CUBE_TRANSPARENT, DROP, FLOPPY_DISK_BACK,
    PAPER_PLANE_TILT, TRASH,
};
use image::RgbaImage;
use nalgebra::Vector2;
use raster_format::{FileExport, Format, SlicedFile};
use rayon::iter::IntoParallelRefIterator;

use crate::{
    core::App,
    interface::{
        components::grid,
        keybinds::Keybind,
        panels::sliced::{
            preview::slice_preview,
            sidebar::{SidebarApp, sidebar, sidebar_button},
        },
        popup::{Popup, PopupIcon},
    },
    reminder,
    task::{FileDialog, IslandDetection, ReconstructMesh, ReconstructionMode, SaveSliced},
};
use common::{
    misc::{human_duration, random_string},
    progress::Progress,
    serde::DynamicSerializer,
    slice::{Layer, SliceConfig},
    units::Centimeter,
};

mod preview;
mod sidebar;

const FILENAME_POPUP_TEXT: &str =
    "To ensure the file name is unique, some extra random characters will be added on the end.";
const DETECT_ISLANDS_DESC: &str =
    "Will color disconnected chunks of voxels red in the slice preview.";
const SLICING_DEFECTS: &str = "There were (potential) slicing defects detected on {layers} layer{s}. Try using the mesh repair tool and slicing again.";

pub fn ui(app: &mut App, ui: &mut Ui, _ctx: &Context) {
    // idk man
    let ptr = app as *mut _;

    let Some(slice_operation) = &mut app.slice_operation else {
        ui.horizontal_wrapped(|ui| {
            ui.label("You can start a slice operation by pressing the");
            ui.code("Slice");
            ui.label("button on the top bar, or with the");
            ui.code(app.config.keybinds.format(Keybind::Slice));
            ui.label("keyboard shortcut.");
        });
        return;
    };

    let mut result_guard = slice_operation.result();
    let Some(result) = result_guard.as_mut() else {
        grid("slice_operation").show(ui, |ui| {
            ui.label("Slicing");
            let progress = slice_operation.progress.progress();
            ui.add(ProgressBar::new(progress).show_percentage());
            ui.end_row();

            let post_process = &slice_operation.post_progress;
            for i in 0..post_process.count() {
                let progress = post_process[i].progress();
                let name = ["Variable Layer Heights", "Elephant Foot Fixer"][i];
                if progress > 0.0 {
                    ui.label(name);
                    ui.add(ProgressBar::new(progress).show_percentage());
                    ui.end_row();
                }
            }
        });
        return;
    };

    let mut discard = false;

    if mem::take(&mut result.fresh)
        && let Some((layers, _defects)) = error_stats(&result.layers)
    {
        let body = SLICING_DEFECTS
            .replace("{layers}", &layers.to_string())
            .replace("{s}", if layers == 1 { "" } else { "s" });
        app.popup
            .open(Popup::simple("Slicing Defects", PopupIcon::Warning, body));
    }

    ui.horizontal(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(format!(
                "{} completed in ",
                ["Loading", "Slicing"][result.loaded as usize],
            ));
            ui.label(RichText::new(result.completion()).underline())
                .on_hover_cursor(CursorIcon::Default)
                .on_hover_ui(|ui| {
                    ui.vertical(|ui| {
                        let secs = result.elapsed.as_secs_f32();
                        ui.label(format!("{:.1} layer/s", result.layers.len() as f32 / secs));

                        if let Some(triangles) = result.triangles {
                            ui.label(format!("{:.1} triangle/s", triangles as f32 / secs));
                        }
                    });
                });
            ui.label("!");
        });

        ui.with_layout(Layout::default().with_cross_align(Align::Max), |ui| {
            ui.horizontal(|ui| {
                sidebar_button(&mut app.config.sliced, ui);
                ui.separator();

                let enabled = app.remote_print.is_initialized();
                ui.add_enabled_ui(enabled, |ui| {
                    ui.menu_button(concatcp!(PAPER_PLANE_TILT, " Send to Printer"), |ui| {
                        ui.set_width(150.0);

                        let clients = app.remote_print.clients();
                        (clients.is_empty()).then(|| ui.label("No printers connected."));

                        for client in clients.iter() {
                            let mut layout_job = LayoutJob::default();
                            RichText::new(format!("{} ", client.name)).append_to(
                                &mut layout_job,
                                &Style::default(),
                                FontSelection::Default,
                                Align::LEFT,
                            );
                            RichText::new(&client.mainboard).monospace().append_to(
                                &mut layout_job,
                                &Style::default(),
                                FontSelection::Default,
                                Align::LEFT,
                            );

                            if ui
                                .add_enabled(client.can_transfer(), Button::new(layout_job))
                                .clicked()
                            {
                                reminder!("Hook this up!");
                                let mut file = SlicedFile::from_layers(
                                    &Progress::new(),
                                    &result.config,
                                    result.layers.par_iter(),
                                    FileExport::Ctb(Default::default()), // app.project.export.for_format(Format::CtbEncrypted),
                                );
                                file.set_preview(&slice_operation.preview());

                                let mut serializer = DynamicSerializer::new();
                                file.serialize(&mut serializer, &Progress::new());
                                let data = Arc::new(serializer.into_inner());

                                name_popup(client.mainboard.clone(), data).open(&mut app.popup);
                            }
                        }
                    });
                });

                ui.menu_button(concatcp!(FLOPPY_DISK_BACK, " Save"), |ui| {
                    ui.set_width(150.0);
                    for format in Format::ALL {
                        reminder!("Hook this up!");
                        let export = FileExport::Ctb(Default::default());
                        // let export = app.project.export.for_format(format);
                        let disabled = result.variable_layer_thickness.is_some()
                            && !export.supports_variable_layer_height();

                        let response = ui.add_enabled(!disabled, Button::new(format.name()));
                        if response.clicked() {
                            app.tasks.add(save_file(
                                result.config.clone(),
                                slice_operation.preview(),
                                export,
                                result.layers.clone(),
                            ));
                        }
                    }
                });

                discard = ui.button(concatcp!(TRASH, " Unload")).clicked();

                ui.separator();

                ui.add_enabled_ui(!result.detected_islands, |ui| {
                    if ui
                        .button(concatcp!(CROSSHAIR, " Detect Islands"))
                        .on_hover_text(DETECT_ISLANDS_DESC)
                        .clicked()
                    {
                        result.detected_islands = true;
                        app.tasks.add(IslandDetection::new(
                            result.config.platform_resolution,
                            result.layers.clone(),
                            result.annotations.clone(),
                        ));
                    }
                });

                let widgets = ui.visuals().widgets.clone();
                ui.menu_button(concatcp!(CUBE_TRANSPARENT, " Reconstruct Mesh"), |ui| {
                    ui.visuals_mut().widgets = widgets;
                    ui.horizontal(|ui| {
                        ui.label("Subsample");
                        DragValue::new(&mut *app.state.reconstruct_subsample)
                            .suffix("×")
                            .ui(ui);
                    });
                    ui.separator();

                    for mode in ReconstructionMode::ALL {
                        if ui.button(mode.name()).clicked() {
                            app.tasks.add(ReconstructMesh::new(
                                result.config.clone(),
                                result.layers.clone(),
                                mode,
                                *app.state.reconstruct_subsample,
                            ));
                        }
                    }
                });
            })
        });
    });

    SidePanel::new(Side::Right, "sidebar")
        .resizable(false)
        .show_animated_inside(ui, app.config.sliced.sidebar, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                let app = SidebarApp {
                    ptr,
                    config: &mut app.config,
                    tasks: &mut app.tasks,
                    popup: &mut app.popup,
                };
                sidebar(slice_operation, result, app, ui);
            })
        });

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        let state = &mut result.layer_preview;
        ui.horizontal(|ui| {
            let layers = result.layers.len();
            let layer_digits = layers.checked_ilog10().map(|x| x + 1).unwrap_or_default() as usize;

            DragValue::new(&mut state.layer)
                .range(1..=layers)
                .custom_formatter(|n, _| format!("{n:0>layer_digits$}/{layers}"))
                .ui(ui);
            state.layer += ui.button(CARET_UP).clicked() as usize;
            state.layer -= ui.button(CARET_DOWN).clicked() as usize;

            ui.separator();
            if ui.button(concatcp!(CORNERS_IN, " Reset View")).clicked() {
                state.offset = Vector2::zeros();
                state.scale = 1.0;
            }
            // ↓ move into slice result state
            if !app.config.sliced.sidebar {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let duration = human_duration(result.print_time.convert());
                    ui.add_space(2.0);
                    ui.label(format!("{CLOCK} {duration}"));

                    ui.separator();
                    let volume = result.volume.get::<Centimeter>();
                    ui.label(format!("{DROP} {volume:.2} ml"));

                    ui.take_available_width();
                });
            }
        });

        slice_preview(ui, result, &app.config.sliced);
    });

    drop(result_guard);
    discard.then(|| app.slice_operation = None);
}

fn name_popup(mainboard_id: String, data: Arc<Vec<u8>>) -> Popup {
    Popup::new("Remote Send", move |app, ui| {
        ui.horizontal(|ui| {
            ui.label("File Name:");
            ui.text_edit_singleline(&mut app.state.working_filename);
        });

        ui.add_space(5.0);
        ui.label(FILENAME_POPUP_TEXT);
        ui.add_space(5.0);

        let spacing = ui.style().spacing.item_spacing.x;
        let width = (ui.available_size().x - spacing) / 2.0;
        let min_size = Vec2::new(width, 0.0);

        let mut close = false;
        let id = Id::new(&mainboard_id).with("remote_print");
        ui.centered_and_justified(|ui| {
            Grid::new(id)
                .min_col_width(width)
                .num_columns(2)
                .show(ui, |ui| {
                    close = ui.add(Button::new("Close").min_size(min_size)).clicked();
                    if ui.add(Button::new("Send").min_size(min_size)).clicked() {
                        close = true;
                        let mut name = mem::take(&mut app.state.working_filename)
                            .replace([' ', '/'], "_")
                            .replace("..", "");

                        (!name.is_empty()).then(|| name.push('_'));
                        name.push_str(&random_string(8));
                        name.push_str(".ctb");

                        app.remote_print
                            .upload(&mainboard_id, data.clone(), name)
                            .unwrap();
                    }
                });
        });

        close
    })
}

fn save_file(
    config: SliceConfig,
    preview: Arc<RgbaImage>,
    export: FileExport,
    layers: Vec<Layer>,
) -> FileDialog {
    let format = export.as_format();
    FileDialog::save_file(
        (format.name(), &[format.extension()]),
        move |_app, path, tasks| {
            let path = path.with_extension(format.extension());
            let file_name = path.file_name().unwrap().to_string_lossy();
            let mut out = File::create(&path).unwrap();

            tasks.push(Box::new(SaveSliced::new(
                (export, layers, config, preview),
                file_name.into_owned(),
                move |bytes| out.write_all(&bytes).unwrap(),
            )));
        },
    )
}

fn error_stats(layers: &[Layer]) -> Option<(u64, u64)> {
    let (mut count, mut scan_lines) = (0, 0);
    for layer in layers.iter() {
        count += (layer.defects > 0) as u64;
        scan_lines += layer.defects;
    }

    (count > 0).then_some((count, scan_lines))
}
