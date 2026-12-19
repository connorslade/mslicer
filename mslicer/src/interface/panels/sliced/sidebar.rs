use std::{
    fs::File,
    io::BufReader,
    mem,
    sync::Arc,
    time::{Duration, Instant},
};

use const_format::concatcp;
use egui::{
    Align2, CollapsingHeader, Color32, ComboBox, CursorIcon, DragValue, FontId, Image, ImageSource,
    Sense, StrokeKind, Ui, Widget, load::SizedTexture, vec2,
};
use egui_phosphor::regular::{
    ARROW_CLOCKWISE, ARROW_COUNTER_CLOCKWISE, SIDEBAR, SWAP, TEXT_AA, VECTOR_THREE, VECTOR_TWO,
};
use egui_plot::{Line, LineStyle, Plot, VLine};
use egui_wgpu::Callback;
use epaint_default_fonts::UBUNTU_LIGHT;
use image::{ImageFormat, Rgba, imageops::FilterType};
use nalgebra::Vector2;

use crate::{
    core::{
        App,
        config::{
            Config,
            sliced::{Currency, SlicePreviewCoordinateSpace, SlicePreviewView, SlicedConfig},
        },
        slice::{
            PreviewImage, SliceOperation,
            result::{PreviewMode, SliceResult},
        },
    },
    interface::{
        components::{collapsing_toggle, dragger, grid},
        panels::slice_config::exposure::exposure_config,
        popup::{Popup, PopupManager},
    },
    render::workspace::PreviewRenderCallback,
    task::{FileDialog, TaskManager},
    util::management::{LazyText, LazyTextureId},
};
use common::{
    container::Run,
    misc::{IMAGE_FORMATS, human_duration, separate_thousands},
    slice::print_time,
    units::{Centimeter, Micrometer, Milimeter},
};

pub struct SidebarApp<'a> {
    // :|
    // ill fix it eventually!
    pub ptr: *mut App,

    pub config: &'a mut Config,
    pub tasks: &'a mut TaskManager,
    pub popup: &'a mut PopupManager,
}

const SURFACE_AREA_DESC: &str = "Surface area in cm² of each layer. Layers with higher areas will adhere more to the FEP potentially causing print failures.";
const DEFECT_DESC: &str = "Defective meshes can cause incorrect slicing. See how many defects were detected in each layer.";

pub fn sidebar(operation: &SliceOperation, result: &mut SliceResult, app: SidebarApp, ui: &mut Ui) {
    CollapsingHeader::new("Preview Image")
        .default_open(true)
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(concatcp!(SWAP, " Replace")).clicked() {
                    let preview_size = app.config.render.preview.size;
                    let task = FileDialog::pick_file(
                        ("Image", &IMAGE_FORMATS),
                        move |app, path, _tasks| {
                            let format = ImageFormat::from_path(path).unwrap();
                            let file = BufReader::new(File::open(path).unwrap());

                            let image = image::load(file, format).unwrap().resize(
                                preview_size.x,
                                preview_size.y,
                                FilterType::Triangle,
                            );

                            if let Some(operation) = app.slice_operation.as_mut() {
                                operation.add_preview(image.to_rgba8());
                            }
                        },
                    );
                    app.tasks.add(task);
                }

                if ui.button(concatcp!(TEXT_AA, " Add Text")).clicked() {
                    let mut text = String::default();
                    let mut size = 10.0;
                    Popup::new_seeded("Add Text", move |app, ui| {
                        grid("text").show(ui, |ui| {
                            ui.label("Text");
                            ui.text_edit_singleline(&mut text);
                            ui.end_row();

                            ui.label("Size");
                            ui.horizontal(|ui| {
                                DragValue::new(&mut size).suffix("%").ui(ui);
                                ui.take_available_width();
                            });
                            ui.end_row();
                        });

                        let mut close = false;
                        ui.centered_and_justified(|ui| {
                            if ui.button("Composite").clicked() {
                                if let Some(operation) = app.slice_operation
                                    && let Some(interactive) = &operation.preview
                                    && let Some(result) = &mut *interactive.result.lock()
                                {
                                    // todo: dont keep re-parsing
                                    let font =
                                        ab_glyph::FontRef::try_from_slice(UBUNTU_LIGHT).unwrap();
                                    let size = result.image.height() as f32 * size / 100.0;
                                    let color = Rgba([255, 255, 255, 255]);
                                    let new = imageproc::drawing::draw_text(
                                        &*result.image,
                                        color,
                                        0,
                                        0,
                                        size,
                                        &font,
                                        &text,
                                    );

                                    *result = PreviewImage {
                                        image: Arc::new(new),
                                        texture: LazyTextureId::empty(),
                                    };
                                }

                                close = true;
                            }
                        });

                        close
                    })
                    .open(app.popup);
                }

                if let Some(state) = result.preview_image.as_mut() {
                    ui.separator();
                    let icon = [VECTOR_TWO, VECTOR_THREE]
                        [(state.mode == PreviewMode::Interactive) as usize];
                    if ui.button(icon).clicked() {
                        state.mode = state.mode.toggle();
                        state.last_preview_interact = None;
                    }
                }
            });

            ui.add_space(4.0);
            let available = ui.available_width();
            let cursor = if operation.preview.is_some() {
                [CursorIcon::Grab, CursorIcon::Grabbing]
                    [ui.input(|i| i.pointer.primary_down()) as usize]
            } else {
                CursorIcon::Default
            };

            if let Some(interactive) = &operation.preview
                && let Some(state) = &mut result.preview_image
            {
                if state.mode == PreviewMode::Interactive {
                    let scale_factor = ui.ctx().pixels_per_point();
                    let size = (app.config.render.preview.size.cast::<f32>() * scale_factor)
                        .map(|x| x.round() as u32);
                    let large_aspect = size.x as f32 / size.y as f32;
                    let (response, painter) = ui
                        .allocate_painter(vec2(available, available / large_aspect), Sense::all());

                    if state.camera.handle_movement(&response, ui) {
                        state.last_preview_interact = Some(Instant::now());
                    }

                    if let Some(last) = state.last_preview_interact
                        && last.elapsed() > Duration::from_secs(1)
                    {
                        state.mode = PreviewMode::Static;
                        interactive.result.lock().take();
                    }

                    if response.hovered() {
                        ui.input_mut(|i| {
                            // todo: surely there is a better way...
                            i.raw_scroll_delta.y = 0.0;
                            i.smooth_scroll_delta.y = 0.0;
                        });
                    }

                    let callback = PreviewRenderCallback {
                        app: app.ptr,
                        viewport: Vector2::new(size.x, size.y),
                    };

                    let rect = response.on_hover_cursor(cursor).rect;
                    painter.add(Callback::new_paint_callback(rect, callback));
                } else if let Some(preview) = &mut *interactive.result.lock() {
                    let (width, height) = (preview.image.width(), preview.image.height());

                    let size = vec2(available, available / width as f32 * height as f32);
                    let texture =
                        SizedTexture::new(preview.texture.get(ui.ctx(), &preview.image), size);

                    let response = Image::new(ImageSource::Texture(texture))
                        .sense(Sense::all())
                        .ui(ui)
                        .on_hover_cursor(cursor)
                        .on_hover_text(LazyText::new(move || format!("{width}×{height}")));

                    if response.clicked()
                        || response.drag_started()
                        || (response.hovered() && ui.input(|i| i.smooth_scroll_delta.y != 0.0))
                    {
                        state.mode = PreviewMode::Interactive;
                    }
                }
            }
        });

    CollapsingHeader::new("Slice Preview")
        .default_open(true)
        .show(ui, |ui| {
            let sliced = &mut app.config.sliced;
            grid("slice_preview").show(ui, |ui| {
                ui.label("Coordinate Space");
                ComboBox::from_id_salt("coordinate_space")
                    .selected_text(sliced.coordinate_space.name())
                    .show_ui(ui, |ui| {
                        for mode in SlicePreviewCoordinateSpace::ALL {
                            ui.selectable_value(&mut sliced.coordinate_space, *mode, mode.name());
                        }
                    });
                ui.end_row();

                ui.label("View Direction");
                ComboBox::from_id_salt("view")
                    .selected_text(sliced.view.name())
                    .show_ui(ui, |ui| {
                        for view in SlicePreviewView::ALL {
                            ui.selectable_value(&mut sliced.view, *view, view.name());
                        }
                    });
                ui.end_row();

                ui.label("Rotation");
                ui.horizontal(|ui| {
                    DragValue::new(&mut sliced.rotation)
                        .range(-180.0..=180.0)
                        .suffix("°")
                        .ui(ui);

                    let mut rotate_by =
                        |angle: f32| sliced.rotation = (sliced.rotation + angle) % 360.0 - 180.0;

                    (ui.button(ARROW_CLOCKWISE).clicked()).then(|| rotate_by(270.0));
                    (ui.button(ARROW_COUNTER_CLOCKWISE).clicked()).then(|| rotate_by(450.0));
                });
                ui.end_row();

                ui.label("Anti-Aliasing");
                ui.horizontal(|ui| {
                    DragValue::new(&mut sliced.multisample)
                        .range(1..=64)
                        .suffix("×")
                        .ui(ui);
                    ui.take_available_width();
                });
                ui.end_row();
            });
        });

    ui.add_space(8.0);
    ui.heading("Exposure");

    let mut exposure_changed = false;
    ui.collapsing("Config", |ui| {
        grid("exposure").show(ui, |ui| {
            ui.label("First Layers");
            exposure_changed |= dragger::height(
                ui,
                result.config.slice_height,
                &mut result.config.first_layers,
            );
            ui.end_row();

            ui.label("Transition Layers");
            ui.horizontal(|ui| {
                exposure_changed |= dragger::height(
                    ui,
                    result.config.slice_height,
                    &mut result.config.transition_layers,
                );
                ui.take_available_width();
            });
            ui.end_row();
        });
    });

    ui.collapsing("Normal Layers", |ui| {
        exposure_changed |= exposure_config(ui, &mut result.config.exposure_config);
    });

    ui.collapsing("First Layers", |ui| {
        exposure_changed |= exposure_config(ui, &mut result.config.first_exposure_config);
    });

    if exposure_changed {
        for (i, layer) in (result.layers.iter_mut())
            .enumerate()
            .filter(|(_, l)| !l.unique_exposure)
        {
            layer.exposure = result.config.exposure_config(i as u32).into_owned();
        }
    }

    // todo: disabling exposure override leaves exposure config as is.
    let layer = &mut result.layers[result.layer_preview.layer - 1];
    layer.unique_exposure = collapsing_toggle(
        "Current Layer Override",
        layer.unique_exposure,
        |ui| {
            ui.add_enabled_ui(layer.unique_exposure, |ui| {
                exposure_changed |= exposure_config(ui, &mut layer.exposure);
            });
        },
        true,
        ui,
    );

    // If any exposure setting was changed, recalculate the print time.
    exposure_changed.then(|| result.print_time = print_time(result.layers.iter()));
    let layer = &mut result.layers[result.layer_preview.layer - 1];

    ui.add_space(8.0);
    ui.heading("Analysis");

    CollapsingHeader::new("Resin Usage")
        .default_open(true)
        .show(ui, |ui| {
            let volume = result.volume.get::<Centimeter>(); // cm³ = ml

            grid("resin_usage")
                .num_columns(3)
                .spacing([30.0, 4.0])
                .show(ui, |ui| {
                    ui.label("Volume");
                    ui.label(format!("{volume:.2} mL",));
                    ui.end_row();

                    ui.label("Mass");
                    ui.label(format!("{:.2} g", volume * app.config.sliced.resin_density));
                    DragValue::new(&mut app.config.sliced.resin_density)
                        .range(0.0..=f32::MAX)
                        .speed(0.1)
                        .suffix(" g/mL")
                        .ui(ui);
                    ui.end_row();

                    ui.label("Cost");
                    let symbol = app.config.sliced.currency.symbol();
                    ui.label(format!(
                        "{}{:.2}",
                        symbol,
                        volume * app.config.sliced.resin_cost / 1000.0
                    ));
                    ui.horizontal(|ui| {
                        DragValue::new(&mut app.config.sliced.resin_cost)
                            .speed(0.1)
                            .range(0.0..=f32::MAX)
                            .suffix(format!(" {symbol}/L"))
                            .ui(ui);

                        ComboBox::from_id_salt("currency")
                            .width(16.0)
                            .selected_text(app.config.sliced.currency.symbol().to_string())
                            .show_ui(ui, |ui| {
                                for currency in Currency::ALL {
                                    ui.selectable_value(
                                        &mut app.config.sliced.currency,
                                        currency,
                                        currency.name(),
                                    );
                                }
                            });

                        ui.take_available_width();
                    });
                    ui.end_row();
                });
        });

    CollapsingHeader::new("File Properties")
        .default_open(true)
        .show(ui, |ui| {
            grid("file").show(ui, |ui| {
                let duration = human_duration(result.print_time.convert());
                ui.label("Print Time");
                ui.horizontal(|ui| {
                    ui.label(duration);
                    ui.take_available_width();
                });
                ui.end_row();

                ui.label("Layer Height");
                if let Some(range) = result.variable_layer_thickness {
                    let [min, max] = range.map(|x| x.get::<Micrometer>());
                    ui.label(format!("Variable ({min:.0} μm to {max:.0} μm)"));
                } else {
                    let slice_height = result.config.slice_height.get::<Micrometer>();
                    ui.label(format!("{slice_height:.0} μm"));
                }
                ui.end_row();
            });

            ui.visuals_mut().collapsing_header_frame = false;
            ui.collapsing("Printer", |ui| {
                grid("file_printer").show(ui, |ui| {
                    let size = result.config.platform_size.map(|x| x.get::<Milimeter>());
                    ui.label("Size (mm)");
                    ui.horizontal(|ui| {
                        ui.label(format!("{} × {} × {}", size.x, size.y, size.z));
                        ui.take_available_width();
                    });
                    ui.end_row();

                    let resolution = result.config.platform_resolution;
                    ui.label("Resolution");
                    ui.label(format!("{} × {}", resolution.x, resolution.y));
                    ui.end_row();
                });
            })
        });

    ui.collapsing("Layer Properties", |ui| {
        grid("layer").show(ui, |ui| {
            let layer_height = layer.height.get::<Milimeter>();
            ui.label("Layer Height");
            ui.label(format!("{layer_height:.2} mm"))
                .on_hover_text(format!("{layer_height} mm"));
            ui.end_row();

            ui.label("Runs");
            ui.label(separate_thousands(layer.data.len()));
            ui.end_row();

            let memory = (layer.data.len() * mem::size_of::<Run>()) as f32 / 1024.0; // in KiB
            ui.label("Memory Usage");
            ui.horizontal(|ui| {
                if memory > 1024.0 {
                    ui.label(format!("{:.1} MiB", memory / 1024.0));
                } else {
                    ui.label(format!("{memory:.1} KiB"));
                }
                ui.take_available_width();
            });
        });
    });

    ui.collapsing("Surface Area", |ui| {
        ui.label(SURFACE_AREA_DESC);
        ui.add_space(8.0);

        Plot::new("surface_area")
            .width(ui.available_width())
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .view_aspect(3.0)
            .show(ui, |plot| {
                let px_area = result.config.pixel_area();
                let series = (result.layers.iter().enumerate())
                    .map(|(x, layer)| {
                        let area = layer.area as f32 * px_area;
                        [(x + 1) as f64, area.get::<Centimeter>() as f64]
                    })
                    .collect::<Vec<_>>();
                plot.add(Line::new("", series).color(Color32::WHITE));
                plot.add(
                    VLine::new("", (result.layer_preview.layer - 1) as f32)
                        .color(Color32::RED)
                        .style(LineStyle::Dashed { length: 4.0 }),
                );
            });
    });

    ui.collapsing("Defects", |ui| {
        let mut has_defects = false;

        let defects = (result.layers.iter())
            .inspect(|x| has_defects |= x.defects > 0)
            .enumerate()
            .map(|(i, x)| [(i + 1) as f64, x.defects as f64])
            .collect::<Vec<_>>();

        if has_defects {
            ui.label(DEFECT_DESC);
            ui.add_space(8.0);

            Plot::new("defects")
                .width(ui.available_width())
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .allow_boxed_zoom(false)
                .view_aspect(3.0)
                .show(ui, |plot| {
                    plot.add(Line::new("", defects).color(Color32::WHITE));
                    plot.add(
                        VLine::new("", (result.layer_preview.layer - 1) as f32)
                            .color(Color32::RED)
                            .style(LineStyle::Dashed { length: 4.0 }),
                    );
                });
        } else {
            ui.label("No defects detected while slicing.");
        }
    });
}

pub fn sidebar_button(sliced: &mut SlicedConfig, ui: &mut Ui) {
    let y = ui.spacing().interact_size.y;
    let (rect, mut response) = ui.allocate_exact_size(vec2(y, y), egui::Sense::click());
    response = response.on_hover_text("Toggle sidebar visibility.");
    sliced.sidebar ^= response.clicked();

    let visuals = ui.style().interact_selectable(&response, sliced.sidebar);
    ui.painter().rect(
        rect,
        visuals.corner_radius,
        visuals.bg_fill,
        visuals.bg_stroke,
        StrokeKind::Outside,
    );

    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        SIDEBAR,
        FontId::default(),
        visuals.text_color(),
    );
}
