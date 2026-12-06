use std::{
    borrow::Cow,
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender},
};

use crate::{
    app_ref_type,
    core::{
        config::Config,
        history::History,
        project::{Project, model::ModelId},
        slice::SliceOperation,
        state::UiState,
    },
    interface::{panels::Panels, popup::PopupManager},
};

mod file;
mod mesh;
mod network;
mod slice;
mod thread;
pub use self::{file::*, mesh::*, network::*, slice::*};

type TaskQueue = (
    SyncSender<Box<dyn Task + Send + Sync>>,
    Receiver<Box<dyn Task + Send + Sync>>,
);

// Async operation that can be polled every frame.
pub trait Task {
    /// Returns true if the task has completed.
    fn poll(&mut self, app: &mut TaskApp) -> PollResult;

    fn status(&self) -> Option<TaskStatus<'_>> {
        None
    }

    fn cancellation_key(&self) -> Option<TaskCancellationKey> {
        None
    }

    fn cancel(&mut self) {}
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskCancellationKey {
    SupportGeneration(ModelId),
}

pub struct PollResult {
    complete: bool,
    new_tasks: Vec<Box<dyn Task>>,
}

pub struct TaskStatus<'a> {
    pub name: Cow<'a, str>,
    pub details: Option<String>,
    pub progress: f32,
}

pub struct TaskManager {
    /// List of current tasks that get polled every frame.
    tasks: Vec<Box<dyn Task>>,
    /// MPSC channel to add tasks to be polled from the UI from async threads.
    task_queue: TaskQueue,
}

/// A subset of App fields, excluding `tasks`. This allows mutable access to
/// these fields in task callbacks without two mutable references to the
/// TaskManager.
pub struct TaskApp<'a> {
    pub config_dir: &'a mut PathBuf,
    pub panels: &'a mut Panels,
    pub popup: &'a mut PopupManager,
    pub slice_operation: &'a mut Option<SliceOperation>,
    pub state: &'a mut UiState,
    pub config: &'a mut Config,
    pub project: &'a mut Project,
    pub history: &'a mut History,
}

app_ref_type!(TaskManager, tasks);

impl TaskManager {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::sync_channel(16);
        Self {
            tasks: Vec::new(),
            task_queue: (tx, rx),
        }
    }

    pub fn sender(&self) -> SyncSender<Box<dyn Task + Send + Sync>> {
        self.task_queue.0.clone()
    }

    pub fn add(&mut self, task: impl Task + 'static) {
        self.add_boxed(Box::new(task));
    }

    pub fn add_boxed(&mut self, task: Box<dyn Task>) {
        self.tasks.push(task);
    }

    pub fn extend_boxed(&mut self, task: impl IntoIterator<Item = Box<dyn Task>>) {
        self.tasks.extend(task);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Box<dyn Task>> {
        self.tasks.iter()
    }

    pub fn is_running(&self, key: TaskCancellationKey) -> bool {
        self.tasks
            .iter()
            .any(|task| task.cancellation_key() == Some(key))
    }

    pub fn cancel(&mut self, key: TaskCancellationKey) {
        self.tasks.retain_mut(|task| {
            if task.cancellation_key() == Some(key) {
                task.cancel();
                false
            } else {
                true
            }
        });
    }

    fn cancel_support_generation_for_missing_models(&mut self, model_ids: &[ModelId]) {
        self.tasks.retain_mut(|task| match task.cancellation_key() {
            Some(TaskCancellationKey::SupportGeneration(id)) if !model_ids.contains(&id) => {
                task.cancel();
                false
            }
            _ => true,
        });
    }

    pub fn any_with_status(&self) -> bool {
        self.iter().any(|x| x.status().is_some())
    }

    pub fn progress(&self) -> f32 {
        let (mut t, mut n) = (0.0, 0);
        for task in self.tasks.iter() {
            if let Some(status) = task.status() {
                t += status.progress;
                n += 1;
            }
        }

        if n == 0 { 0.0 } else { t / n as f32 }
    }
}

impl<'a> TaskManagerRef<'a> {
    pub(super) fn poll(&mut self) {
        let this = &mut self.app.tasks;
        while let Ok(pending) = this.task_queue.1.try_recv() {
            this.add_boxed(pending);
        }

        let mut app = TaskApp {
            config_dir: &mut self.app.config_dir,
            panels: &mut self.app.panels,
            popup: &mut self.app.popup,
            slice_operation: &mut self.app.slice_operation,
            state: &mut self.app.state,
            config: &mut self.app.config,
            project: &mut self.app.project,
            history: &mut self.app.history,
        };

        let mut i = 0;
        while i < this.tasks.len() {
            let task = &mut this.tasks[i];
            let result = task.poll(&mut app);
            if result.complete {
                this.tasks.remove(i);
            } else {
                i += 1;
            }

            this.tasks.extend(result.new_tasks);
        }

        let model_ids = app
            .project
            .models
            .iter()
            .map(|model| model.id)
            .collect::<Vec<_>>();
        this.cancel_support_generation_for_missing_models(&model_ids);
    }
}

impl PollResult {
    pub fn from_bool(complete: bool) -> Self {
        Self {
            complete,
            new_tasks: Vec::new(),
        }
    }

    pub fn pending() -> Self {
        Self::from_bool(false)
    }

    pub fn complete() -> Self {
        Self::from_bool(true)
    }

    pub fn and(mut self, other: Self) -> Self {
        self.complete &= other.complete;
        self.new_tasks.extend(other.new_tasks);
        self
    }

    pub fn with_task(mut self, task: impl Task + 'static) -> Self {
        self.new_tasks.push(Box::new(task));
        self
    }

    pub fn with_tasks(mut self, task: Vec<Box<dyn Task>>) -> Self {
        self.new_tasks.extend(task);
        self
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    use crate::core::project::model::ModelId;

    use super::{PollResult, Task, TaskApp, TaskCancellationKey, TaskManager};

    struct CancellableTask {
        key: TaskCancellationKey,
        canceled: Arc<AtomicBool>,
    }

    impl Task for CancellableTask {
        fn poll(&mut self, _: &mut TaskApp) -> PollResult {
            PollResult::pending()
        }

        fn cancellation_key(&self) -> Option<TaskCancellationKey> {
            Some(self.key)
        }

        fn cancel(&mut self) {
            self.canceled.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn cancellation_signals_and_removes_matching_task() {
        let key = TaskCancellationKey::SupportGeneration(ModelId::new());
        let other = TaskCancellationKey::SupportGeneration(ModelId::new());
        let canceled = Arc::new(AtomicBool::new(false));
        let other_canceled = Arc::new(AtomicBool::new(false));
        let mut manager = TaskManager::new();
        manager.add(CancellableTask {
            key,
            canceled: canceled.clone(),
        });
        manager.add(CancellableTask {
            key: other,
            canceled: other_canceled.clone(),
        });

        manager.cancel(key);

        assert!(canceled.load(Ordering::Relaxed));
        assert!(!manager.is_running(key));
        assert!(manager.is_running(other));
        assert!(!other_canceled.load(Ordering::Relaxed));
    }

    #[test]
    fn project_replacement_cancels_only_orphaned_support_generation() {
        let retained = ModelId::new();
        let removed = ModelId::new();
        let retained_canceled = Arc::new(AtomicBool::new(false));
        let removed_canceled = Arc::new(AtomicBool::new(false));
        let mut manager = TaskManager::new();
        manager.add(CancellableTask {
            key: TaskCancellationKey::SupportGeneration(retained),
            canceled: retained_canceled.clone(),
        });
        manager.add(CancellableTask {
            key: TaskCancellationKey::SupportGeneration(removed),
            canceled: removed_canceled.clone(),
        });

        manager.cancel_support_generation_for_missing_models(&[retained]);

        assert!(manager.is_running(TaskCancellationKey::SupportGeneration(retained)));
        assert!(!retained_canceled.load(Ordering::Relaxed));
        assert!(!manager.is_running(TaskCancellationKey::SupportGeneration(removed)));
        assert!(removed_canceled.load(Ordering::Relaxed));
    }
}
