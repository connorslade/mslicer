use std::path::PathBuf;

use crate::{
    core::{
        config::{
            Config,
            printers::{Printer, ResolvedPrinterRef},
        },
        project::{
            config::{SliceParameters, SupportParameters},
            export::ExportConfig,
            model::{Model, ModelId},
        },
    },
    task::{FileDialog, ProjectLoad, ProjectSave, Task, TaskApp},
};
use common::{id_type, slice::SliceConfig};

pub mod config;
pub mod export;
pub mod model;
pub mod supports;

#[derive(Default, Clone)]
pub struct Project {
    pub path: Option<PathBuf>,
    pub notes: String,

    pub printer: Printer,
    pub export: ExportConfig,
    pub slice: SliceParameters,
    pub support: SupportParameters,

    pub models: Vec<Model>,
    pub collections: Vec<Collection>,
}

id_type!(CollectionId, u32);

#[derive(Default, Clone)]
pub struct Collection {
    pub id: CollectionId,
    pub name: String,
    pub collapsed: bool,

    pub rename: RenameState, // not persistent
}

#[derive(Default, Clone)]
pub enum RenameState {
    #[default]
    None,
    Starting,
    Editing,
}

impl Project {
    pub fn with_path(self, path: PathBuf) -> Self {
        Self {
            path: Some(path),
            ..self
        }
    }

    pub fn reset(&mut self, config: &Config) {
        self.path = None;
        self.notes.clear();
        // self.slice = config.default_slice_config.clone(); // TODO
        self.slice = SliceParameters::default();
        // self.printer = config.default_printer;
        self.printer = Printer::default();
        self.models.clear();
        self.collections.clear();
    }

    pub fn model(&mut self, id: ModelId) -> Option<&mut Model> {
        self.models.iter_mut().find(|x| x.id == id)
    }

    pub fn collection(&mut self, id: CollectionId) -> Option<&mut Collection> {
        self.collections.iter_mut().find(|x| x.id == id)
    }

    pub fn update(&mut self) {
        let res = self.support.mesh_resolution;
        (self.models.iter_mut()).for_each(|x| x.supports.set_resolution(res));
    }

    pub fn set_printer(&mut self, printer: ResolvedPrinterRef) {
        // TODO
        // self.printer = printer.as_ref();
        // if let ResolvedPrinterRef::Preset(_, printer) = printer {
        //     printer.export.overwrite(&mut self.export);
        // }
        // self.refresh_bounds();
    }

    pub fn slice_config(&self) -> SliceConfig {
        let printer = &self.printer;
        let slice = &self.slice;
        SliceConfig {
            platform_resolution: printer.resolution,
            platform_size: printer.volume,

            slice_height: slice.layer_height,
            supersample: slice.supersample,
            exposure_remap: slice.exposure_remap.clone(),
            exposure_config: slice.exposure.clone(),
            first_exposure_config: slice.bottom_exposure.clone(),
            first_layers: slice.bottom_height,
            transition_layers: slice.transition_height,
        }
    }

    pub fn refresh_bounds(&mut self) {
        for model in self.models.iter_mut() {
            // TODO
            // model.update_oob(&self.printer.volume);
        }
    }
}

impl Project {
    pub fn load() -> FileDialog {
        FileDialog::pick_file(("mslicer project", &["mslicer"]), |_app, path, tasks| {
            tasks.push(Box::new(ProjectLoad::new(path.to_path_buf())))
        })
    }

    pub fn save(
        &self,
        callback: impl FnOnce(&mut TaskApp) -> Vec<Box<dyn Task>> + 'static,
    ) -> Box<dyn Task> {
        if let Some(path) = self.path.clone() {
            Box::new(ProjectSave::new(self.clone(), path.to_path_buf()).with_callback(callback))
        } else {
            Box::new(self.save_as(callback))
        }
    }

    pub fn save_as(
        &self,
        callback: impl FnOnce(&mut TaskApp) -> Vec<Box<dyn Task>> + 'static,
    ) -> FileDialog {
        FileDialog::save_file(("mslicer project", &["mslicer"]), |app, path, tasks| {
            let path = path.with_extension("mslicer");
            tasks.push(Box::new(
                ProjectSave::new(app.project.clone(), path.to_path_buf()).with_callback(callback),
            ));
            app.project.path = Some(path);
        })
    }
}

impl Collection {
    pub fn new(name: String) -> Self {
        Self {
            id: CollectionId::new(),
            name,
            collapsed: false,
            rename: RenameState::None,
        }
    }

    pub fn new_unnamed() -> Self {
        Self::new("Collection".into())
    }
}

impl PartialEq for Collection {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
