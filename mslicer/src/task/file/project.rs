use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, BufReader, BufWriter},
    path::{Path, PathBuf},
};

use clone_macro::clone;
use common::{
    progress::Progress,
    serde::{ReaderDeserializer, WriterSerializer},
};
use tracing::info;

use crate::{
    core::project::Project,
    task::{MeshAnalysis, PollResult, Task, TaskApp, TaskStatus, thread::TaskThread},
};

type Callback = Box<dyn FnOnce(&mut TaskApp) -> Vec<Box<dyn Task>>>;

pub struct ProjectLoad {
    progress: Progress,
    path: PathBuf,
    handle: TaskThread<Project>,
}

pub struct ProjectSave {
    progress: Progress,
    path: PathBuf,

    handle: TaskThread<()>,
    callback: Option<Callback>,
}

impl ProjectLoad {
    pub fn new(path: PathBuf) -> Self {
        let progress = Progress::new();

        info!("Loading project from `{}`", path.display());
        let handle = TaskThread::spawn(clone!([progress, path], move || {
            load_project(&path, progress).expect("Failed to load project file")
        }));

        Self {
            progress,
            path,
            handle,
        }
    }
}

impl ProjectSave {
    pub fn new(project: Project, path: PathBuf) -> Self {
        let progress = Progress::new();

        info!("Saving project to `{}`", path.display());
        let handle = TaskThread::spawn(clone!([progress, path], move || {
            save_project(&project, &path, progress).expect("Failed to save project file");
        }));

        Self {
            progress,
            path,

            handle,
            callback: None,
        }
    }

    pub fn with_callback(
        self,
        callback: impl FnOnce(&mut TaskApp) -> Vec<Box<dyn Task>> + 'static,
    ) -> Self {
        Self {
            callback: Some(Box::new(callback)),
            ..self
        }
    }
}

impl Task for ProjectLoad {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        (self.handle.poll(app, "Failed to Load Project")).into_poll_result(|project| {
            app.config.ui.recents.add_recent(self.path.to_path_buf());
            *app.project = project;
            app.state.clear_project_geometry_state();
            app.history.clear();
            app.state.anisotropic_aa = app.project.slice_config.supersample.is_anisotropic();

            let mut result = PollResult::complete();
            let count = app.project.models.len();
            let mut seen_meshes = HashSet::new();
            for (i, model) in app.project.models.iter_mut().enumerate() {
                model.update_oob(&app.project.slice_config.platform_size);

                // Only spawn these tasks one per mesh, not per instance
                if seen_meshes.insert(model.mesh.mesh_id()) {
                    result = result.with_task(MeshAnalysis::new(model));
                }

                info!(
                    " {} Loaded model `{}` with {} faces",
                    if i + 1 < count { "│" } else { "└" },
                    model.name,
                    model.mesh.face_count()
                );
            }

            result
        })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Loading Project".into(),
            details: Some(format!("Loading `{}`", file_name(&self.path))),
            progress: self.progress.progress(),
        })
    }
}

impl Task for ProjectSave {
    fn poll(&mut self, app: &mut TaskApp) -> PollResult {
        (self.handle.poll(app, "Failed to Save Project")).into_poll_result(|_| {
            app.config.ui.recents.add_recent(self.path.to_path_buf());
            if let Some(callback) = self.callback.take() {
                PollResult::complete().with_tasks(callback(app))
            } else {
                PollResult::complete()
            }
        })
    }

    fn status(&self) -> Option<TaskStatus<'_>> {
        Some(TaskStatus {
            name: "Saving Project".into(),
            details: Some(format!("Saving `{}`", file_name(&self.path))),
            progress: self.progress.progress(),
        })
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn load_project(path: &Path, progress: Progress) -> anyhow::Result<Project> {
    let file = File::open(path)?;
    let mut des = ReaderDeserializer::new(BufReader::new(file));
    Ok(Project::deserialize(&mut des, progress)?.with_path(path.to_path_buf()))
}

fn save_project(project: &Project, path: &Path, progress: Progress) -> io::Result<()> {
    save_atomically(path, |file| {
        let mut ser = WriterSerializer::new(BufWriter::new(file));
        project.serialize(&mut ser, progress);
        ser.finish()
    })
}

fn save_atomically(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    let (temporary, mut file) = create_temporary_file(directory)?;
    write(&mut file)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary.path, path)?;
    Ok(())
}

struct TemporaryFile {
    path: PathBuf,
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn create_temporary_file(directory: &Path) -> io::Result<(TemporaryFile, File)> {
    for _ in 0..16 {
        let path = directory.join(format!(
            ".mslicer-{}-{:016x}.tmp",
            std::process::id(),
            rand::random::<u64>()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((TemporaryFile { path }, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create a unique temporary project file",
    ))
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        fs, io,
        path::PathBuf,
        rc::Rc,
        thread,
        time::{Duration, Instant},
    };

    use nalgebra::Vector3;
    use slicer::geometry::mesh::Mesh;

    use crate::{
        core::{
            config::Config,
            history::History,
            project::{Project, model::Model},
            state::UiState,
        },
        interface::{panels::Panels, popup::PopupManager},
        task::TaskApp,
    };
    use common::progress::Progress;

    use super::{load_project, save_atomically, save_project};

    #[test]
    fn save_finishing_after_project_reset_does_not_run_callback() {
        let directory =
            std::env::temp_dir().join(format!("mslicer-save-test-{}", rand::random::<u64>()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("previous.mslicer");
        let mut project = Project::default().with_path(path.clone());
        let callback_ran = Rc::new(Cell::new(false));
        let called = callback_ran.clone();
        let mut task = project.save(move |_| {
            called.set(true);
            Vec::new()
        });
        project.reset(&Default::default());

        let mut config = Config::default();
        let mut panels = Panels::new(&mut config);
        let mut config_dir = PathBuf::new();
        let mut popup = PopupManager::default();
        let mut slice_operation = None;
        let mut state = UiState::default();
        let mut history = History::default();
        let mut app = TaskApp {
            config_dir: &mut config_dir,
            panels: &mut panels,
            popup: &mut popup,
            slice_operation: &mut slice_operation,
            state: &mut state,
            config: &mut config,
            project: &mut project,
            history: &mut history,
        };

        let deadline = Instant::now() + Duration::from_secs(5);
        while !task.poll(&mut app).complete {
            assert!(Instant::now() < deadline, "project save did not finish");
            thread::yield_now();
        }

        assert!(path.exists());
        assert!(!callback_ran.get());
        assert!(project.path.is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn supported_project_survives_disk_save_and_load() {
        let directory =
            std::env::temp_dir().join(format!("mslicer-save-test-{}", rand::random::<u64>()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("supported.mslicer");

        let mut project = Project::default();
        let mut mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(1.0, 0.0, 0.0),
                Vector3::new(0.0, 1.0, 0.0),
            ],
            vec![[0, 1, 2]],
        );
        mesh.set_position(Vector3::new(0.0, 0.0, 5.0));
        let mut model = Model::from_mesh(mesh);
        let points = [
            Vector3::new(0.0, 0.0, 5.0),
            Vector3::new(0.0, 0.0, 4.0),
            Vector3::new(0.0, 0.0, 3.0),
        ];
        model
            .supports
            .add_manual(&project.support_config.preset, points);
        project.models.push(model);

        save_project(&project, &path, Progress::new()).unwrap();
        let mut loaded = load_project(&path, Progress::new()).unwrap();

        assert_eq!(loaded.path.as_deref(), Some(path.as_path()));
        assert_eq!(loaded.models.len(), 1);
        let support = loaded.models[0].supports.manual().next().unwrap();
        assert_eq!(support.points, points);
        assert!(loaded.models[0].supports.mesh().is_some());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_save_preserves_previous_project_file() {
        let directory =
            std::env::temp_dir().join(format!("mslicer-save-test-{}", rand::random::<u64>()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("project.mslicer");
        fs::write(&path, b"previous project").unwrap();

        let error = save_atomically(&path, |file| {
            use io::Write;
            file.write_all(b"partial replacement")?;
            Err(io::Error::other("save failed"))
        })
        .unwrap_err();

        assert_eq!(error.to_string(), "save failed");
        assert_eq!(fs::read(&path).unwrap(), b"previous project");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn completed_save_replaces_previous_project_file() {
        let directory =
            std::env::temp_dir().join(format!("mslicer-save-test-{}", rand::random::<u64>()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("project.mslicer");
        fs::write(&path, b"previous project").unwrap();

        save_atomically(&path, |file| {
            use io::Write;
            file.write_all(b"new project")
        })
        .unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new project");
        fs::remove_dir_all(directory).unwrap();
    }
}
