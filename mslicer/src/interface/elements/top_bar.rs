use std::f32::consts::TAU;
use std::{collections::HashMap, path::PathBuf};

use chrono::Utc;
use common::{misc::human_duration, units::Seconds};
use const_format::concatcp;
use egui::{
    Align, Align2, Button, Context, FontId, Frame, Grid, Id, Layout, PopupAnchor, ProgressBar,
    Stroke, StrokeKind, TopBottomPanel, Ui, vec2,
};
use egui_phosphor::regular::{
    ARROW_SQUARE_IN, CARDS, FILE_TEXT, GIT_DIFF, HAMMER, HOURGLASS, LIFEBUOY, PUSH_PIN, STACK, X,
};

use crate::{
    core::{App, config::ui::RecentFile, project::Collection},
    interface::{
        components::{labeled_separator, link_button},
        panels::Tab,
        shortcuts::{self, Shortcut},
        tools,
    },
    system::arguments::OpenInto,
};
#[cfg(windows)]
use crate::{interface::popup::confirm_unsaved, system::windows::launch_install};

const LINK_WEBSITE: &str = "https://mslicer.com";
const LINK_ZULIP: &str = "https://mslicer.zulipchat.com";
const LINK_SOURCE_CODE: &str = "https://github.com/connorslade/mslicer";
const LINK_REPORT_BUG: &str = "https://github.com/connorslade/mslicer/issues/new";

macro_rules! tool {
    ($app:expr, $ui:expr, $module:ident) => {
        if $ui
            .button(tools::$module::NAME)
            .on_hover_text(tools::$module::DESCRIPTION)
            .clicked()
        {
            $app.popup.open(
                $crate::interface::popup::Popup::new_seeded(
                    tools::$module::NAME,
                    tools::$module::interface,
                )
                .close_button(true),
            );
        }
    };
}

pub fn ui(app: &mut App, ctx: &Context) {
    shortcuts::handle(app, ctx);

    TopBottomPanel::top("top_panel")
        .frame(Frame::side_top_panel(&ctx.style()).inner_margin(4))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.style_mut().spacing.item_spacing.x = 4.0;

                ui.add_space(4.0);
                ui.heading("mslicer");
                ui.separator();

                ui.style_mut().spacing.item_spacing.x = 6.0;
                ui.menu_button(concatcp!(FILE_TEXT, " File"), |ui| {
                    ui.set_width(150.0);

                    labeled_separator(ui, "Import");
                    menu_button(
                        (ui, app, ctx),
                        &shortcuts::IMPORT_MODEL_SHORTCUT,
                        "Load Mesh",
                    );
                    menu_button(
                        (ui, app, ctx),
                        &shortcuts::LOAD_TEAPOT_SHORTCUT,
                        "Utah Teapot",
                    );
                    menu_button(
                        (ui, app, ctx),
                        &shortcuts::IMPORT_SLICED_SHORTCUT,
                        "Load Sliced",
                    );

                    labeled_separator(ui, "Project");
                    menu_button((ui, app, ctx), &shortcuts::NEW_PROJECT_SHORTCUT, "New");
                    menu_button((ui, app, ctx), &shortcuts::LOAD_PROJECT_SHORTCUT, "Open");
                    ui.add_enabled_ui(!app.config.ui.recents.is_empty(), |ui| {
                        let mut action = None;
                        ui.menu_button("Recent", |ui| {
                            ui.set_width(250.0);
                            let recents = &app.config.ui.recents;

                            if !recents.pinned.is_empty() {
                                labeled_separator(ui, "Pinned");
                                (recents.pinned.iter())
                                    .for_each(|r| recent_button(ui, &mut action, r));
                            }

                            if !recents.projects.is_empty() {
                                labeled_separator(ui, "Projects");
                                (recents.projects.iter())
                                    .for_each(|r| recent_button(ui, &mut action, r));
                            }

                            if !recents.other.is_empty() {
                                labeled_separator(ui, "Other");
                                (recents.other.iter())
                                    .for_each(|r| recent_button(ui, &mut action, r));
                            }
                        });

                        if let Some((action, path)) = action {
                            match action {
                                RecentAction::Open => {
                                    let mut open = OpenInto::default();
                                    open.insert(path.to_path_buf());
                                    open.start(app);
                                }
                                RecentAction::Remove => app.config.ui.recents.remove(&path),
                                RecentAction::Pin => app.config.ui.recents.toggle_pin(path),
                            }
                        }
                    });
                    menu_button((ui, app, ctx), &shortcuts::SAVE_PROJECT_SHORTCUT, "Save");
                    ui.add_enabled_ui(app.project.path.is_some(), |ui| {
                        menu_button(
                            (ui, app, ctx),
                            &shortcuts::SAVE_AS_PROJECT_SHORTCUT,
                            "Save As",
                        )
                    });

                    labeled_separator(ui, "Misc");

                    #[cfg(windows)]
                    if app.config.portable && ui.button("Install").clicked() {
                        confirm_unsaved(app, |app| {
                            if launch_install().is_ok() {
                                app.config.portable = false;
                                let _ = app.config.save(&app.config_dir);
                                app.state.close_requested = true;
                            }
                            Vec::new()
                        });
                    }

                    menu_button((ui, app, ctx), &shortcuts::QUIT_SHORTCUT, "Quit");
                });

                ui.menu_button(concatcp!(GIT_DIFF, " Edit"), |ui| {
                    ui.set_width(150.0);

                    labeled_separator(ui, "History");
                    ui.add_enabled_ui(app.history.can_undo(), |ui| {
                        menu_button((ui, app, ctx), &shortcuts::UNDO_SHORTCUT, "Undo")
                    });
                    ui.add_enabled_ui(app.history.can_redo(), |ui| {
                        menu_button((ui, app, ctx), &shortcuts::REDO_SHORTCUT, "Redo");
                    });

                    ui.add_enabled_ui(app.history.can_undo() || app.history.can_redo(), |ui| {
                        ui.button("Clear").clicked().then(|| app.history.clear());
                        ui.menu_button("Actions", |ui| actions_menu(app, ui));
                    });

                    labeled_separator(ui, "Selections");
                    menu_button(
                        (ui, app, ctx),
                        &shortcuts::SELECT_ALL_SHORTCUT,
                        "Select Models",
                    );
                    ui.add_enabled_ui(app.state.selected.has_any(), |ui| {
                        menu_button((ui, app, ctx), &shortcuts::SELECT_NONE_SHORTCUT, "Deselect");
                    });
                });

                ui.menu_button(concatcp!(HAMMER, " Tools"), |ui| {
                    ui.set_width(150.0);
                    labeled_separator(ui, "Auto Layout");
                    menu_button((ui, app, ctx), &shortcuts::LAYOUT_SHORTCUT, "Quick Layout");
                    tool!(app, ui, auto_layout);

                    labeled_separator(ui, "Exposure");
                    tool!(app, ui, printed_circuit_board);
                    tool!(app, ui, image);

                    ui.menu_button("Calibration", |ui| {
                        tool!(app, ui, test_pattern);
                        tool!(app, ui, exposure_test);
                        tool!(app, ui, internal_exposure_test);
                    });

                    labeled_separator(ui, "Mesh");
                    tool!(app, ui, height_map);
                    ui.menu_button("Fun", |ui| {
                        tool!(app, ui, phonograph_record);
                        tool!(app, ui, graphics_3d);
                    });

                    labeled_separator(ui, "Miscellaneous");
                    ui.button("Collect Instances")
                        .clicked()
                        .then(|| collect_instances(app));
                    tool!(app, ui, sliced_diff);

                    ui.add_enabled_ui(cfg!(feature = "experimental"), |ui| {
                        #[allow(unused)]
                        ui.menu_button("Experimental", |ui| {
                            #[cfg(feature = "experimental")]
                            {
                                tool!(app, ui, sdf_slicer);
                                tool!(app, ui, brep_slicer);
                            }
                        })
                        .response
                        .on_disabled_hover_text("Experiential tools are disabled in this build.");
                    });
                });

                ui.menu_button(concatcp!(CARDS, " View"), |ui| {
                    ui.set_width(150.0);

                    labeled_separator(ui, "Actions");
                    app.state.queue_reset_ui |= ui.button("Reset Interface").clicked();

                    labeled_separator(ui, "Windows");
                    for tab in Tab::ALL {
                        app.panels.checkbox(tab, |open| {
                            ui.checkbox(open, tab.name());
                        });
                    }
                });

                ui.menu_button(concatcp!(LIFEBUOY, " Help"), |ui| {
                    link_button(ui, "Project Homepage", LINK_WEBSITE);
                    link_button(ui, "Zulip Chat", LINK_ZULIP);
                    link_button(ui, "Source Code", LINK_SOURCE_CODE);
                    link_button(ui, "Bug Report", LINK_REPORT_BUG);

                    ui.separator();
                    app.config.ui.about |= ui.button("About mslicer").clicked();
                });

                ui.add_enabled_ui(!app.is_slicing(), |ui| {
                    let shortcut = app.config.keybinds.get(shortcuts::SLICE_SHORTCUT.keybind);
                    let slice_button = ui.add(
                        Button::new(concatcp!(STACK, " Slice"))
                            .shortcut_text(ctx.format_shortcut(&shortcut)),
                    );
                    slice_button.clicked().then(|| app.slice());
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(2.0);
                    tasks_button(app, ctx, ui);
                    ui.take_available_width();
                });
            });
        });
}

fn actions_menu(app: &mut App, ui: &mut Ui) {
    ui.set_width(300.0);

    let mut redo_to = None;
    for (i, action) in app.history.future.iter().enumerate() {
        let desc = action.description();

        let mut button = ui.button(desc.name);
        if let Some(extra) = desc.extra {
            button = button.on_hover_text(extra);
        }

        button.clicked().then(|| redo_to = Some(i));
    }

    if let Some(index) = redo_to {
        ui.close();
        app.history().redo_to(index);
    }

    ui.separator();

    let mut undo_to = None;
    for (i, action) in app.history.history.iter().enumerate().rev() {
        let desc = action.description();

        let mut button = ui.button(desc.name);
        if let Some(extra) = desc.extra {
            button = button.on_hover_text(extra);
        }

        button.clicked().then(|| undo_to = Some(i));
    }

    if let Some(index) = undo_to {
        ui.close();
        app.history().undo_to(index);
    }
}

fn tasks_button(app: &mut App, ctx: &Context, ui: &mut Ui) {
    let y = ui.spacing().interact_size.y;
    let (rect, mut response) = ui.allocate_exact_size(vec2(y, y), egui::Sense::click());
    response = response.on_hover_text("Monitor the progress of async background tasks.");
    app.config.ui.tasks ^= response.clicked();

    let visuals = ui
        .style()
        .interact_selectable(&response, app.config.ui.tasks);
    ui.painter().rect(
        rect,
        visuals.corner_radius,
        visuals.bg_fill,
        visuals.bg_stroke,
        StrokeKind::Outside,
    );

    let f = app.tasks.progress();
    let f_ease = ctx.animate_value_with_time(ui.id().with("progress"), f, 0.2);
    if f == 0.0 {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            HOURGLASS,
            FontId::default(),
            visuals.text_color(),
        );
    } else {
        let stroke = Stroke::new(2.0_f32, visuals.text_color());
        let points = (0..=10).map(|i| {
            let t = i as f32 / 10.0 * TAU * f_ease;
            rect.center() + vec2(t.cos(), t.sin()) * ((y * 0.75 - stroke.width) / 2.0)
        });
        ui.painter().line(points.collect(), stroke);
    }

    let anchor = PopupAnchor::Position(response.rect.max + vec2(0.0, 4.0));
    let mut cancel_task = None;
    egui::Popup::new(Id::new("tasks"), ctx.clone(), anchor, ui.layer_id())
        .open(app.config.ui.tasks && app.tasks.any_with_status())
        .show(|ui| {
            ui.set_width(300.0);
            Grid::new("slice_config")
                .num_columns(3)
                .spacing([40.0, 4.0])
                .striped(true)
                .show(ui, |ui| {
                    for task in app.tasks.iter() {
                        let Some(status) = task.status() else {
                            continue;
                        };

                        let res1 = ui.label(status.name);
                        let res2 = ui.add(ProgressBar::new(status.progress).show_percentage());
                        if let Some(details) = status.details {
                            res1.on_hover_text(&details);
                            res2.on_hover_text(details);
                        }

                        if let Some(key) = task.cancellation_key() {
                            if ui.small_button("Cancel").clicked() {
                                cancel_task = Some(key);
                            }
                        } else {
                            ui.label("");
                        }

                        ui.end_row();
                    }
                });
        });
    if let Some(key) = cancel_task {
        app.tasks.cancel(key);
    }
}

enum RecentAction {
    Open,
    Remove,
    Pin,
}

fn recent_button(ui: &mut Ui, action: &mut Option<(RecentAction, PathBuf)>, file: &RecentFile) {
    let response = ui
        .menu_button(file.name(), |ui| {
            ui.horizontal(|ui| {
                ui.set_width(150.0);

                (ui.button(ARROW_SQUARE_IN).on_hover_text("Open").clicked())
                    .then(|| *action = Some((RecentAction::Open, file.path.clone())));
                (ui.button(X).on_hover_text("Remove recent").clicked())
                    .then(|| *action = Some((RecentAction::Remove, file.path.clone())));
                (ui.button(PUSH_PIN).on_hover_text("Toggle pin").clicked())
                    .then(|| *action = Some((RecentAction::Pin, file.path.clone())));
            });

            let duration = Utc::now() - file.date;
            let duration = human_duration(Seconds::new(duration.as_seconds_f32()).convert());

            ui.label(format!("Last used {duration} ago"));
        })
        .response;

    (response.clicked()).then(|| *action = Some((RecentAction::Open, file.path.clone())));
}

fn menu_button((ui, app, ctx): (&mut Ui, &mut App, &Context), shortcut: &Shortcut, text: &str) {
    let button = Button::new(text)
        .shortcut_text(ctx.format_shortcut(&app.config.keybinds.get(shortcut.keybind)));
    if ui.add(button).clicked() {
        (shortcut.callback)(app, ctx);
        ui.close();
    }
}

fn collect_instances(app: &mut App) {
    let mut instances = HashMap::<_, Vec<_>>::new();
    for model in app.project.models.iter().filter(|x| x.collection.is_none()) {
        instances
            .entry(model.mesh.mesh_id())
            .or_default()
            .push(model.id);
    }

    for (_, v) in instances.iter().filter(|(_, v)| v.len() > 1) {
        let collection = Collection::new_unnamed();
        for model in v {
            if let Some(model) = app.project.model(*model) {
                model.collection = Some(collection.id);
            }
        }
        app.project.collections.push(collection);
    }
}
