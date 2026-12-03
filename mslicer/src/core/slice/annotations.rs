use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, AtomicU8, Ordering},
};

use common::container::Run;
use egui::Color32;
use parking_lot::{Mutex, MutexGuard};

pub const ISLAND_COLOR: Color32 = Color32::from_rgb(159, 44, 54);
const SCAN_RUNNING: u8 = 0;
const SCAN_FINISHED: u8 = 1;
const SCAN_FAILED: u8 = 2;

#[derive(Default)]
pub struct Annotations {
    layers: Mutex<HashMap<usize, Vec<Run<Annotation>>>>,
    updated: AtomicBool,
    island_scan_state: AtomicU8,
}

pub struct LockedAnnotations<'a> {
    layers: MutexGuard<'a, HashMap<usize, Vec<Run<Annotation>>>>,
    updated: &'a AtomicBool,
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Annotation {
    None = 0b00,
    Island = 0b01,
}

impl Annotations {
    pub fn lock(&self) -> LockedAnnotations<'_> {
        LockedAnnotations {
            layers: self.layers.lock(),
            updated: &self.updated,
        }
    }

    pub fn take_updated(&self) -> bool {
        self.updated.swap(false, Ordering::Relaxed)
    }

    pub fn island_layers(&self) -> Option<usize> {
        (self.island_scan_state.load(Ordering::Acquire) == SCAN_FINISHED).then(|| {
            self.layers
                .lock()
                .values()
                .filter(|runs| {
                    runs.iter()
                        .any(|run| matches!(run.value, Annotation::Island))
                })
                .count()
        })
    }

    pub fn island_scan_failed(&self) -> bool {
        self.island_scan_state.load(Ordering::Acquire) == SCAN_FAILED
    }

    pub fn start_island_scan(&self) {
        self.layers.lock().clear();
        self.updated.store(true, Ordering::Release);
        self.island_scan_state
            .store(SCAN_RUNNING, Ordering::Release);
    }

    pub fn finish_island_scan(&self) {
        self.island_scan_state
            .store(SCAN_FINISHED, Ordering::Release);
    }

    pub fn fail_island_scan(&self) {
        self.layers.lock().clear();
        self.updated.store(true, Ordering::Release);
        self.island_scan_state.store(SCAN_FAILED, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::{Annotation, Annotations};
    use common::container::Run;

    #[test]
    fn failed_island_scan_clears_partial_annotations_and_can_restart() {
        let annotations = Annotations::default();
        annotations.start_island_scan();
        annotations
            .lock()
            .insert_layer(Annotation::Island, 1, &[1, 1]);
        annotations.fail_island_scan();

        assert!(annotations.island_scan_failed());
        assert_eq!(annotations.island_layers(), None);
        assert!(!annotations.lock().contains(1));
        assert!(annotations.take_updated());

        annotations.start_island_scan();
        assert!(!annotations.island_scan_failed());
        annotations
            .lock()
            .insert_layer(Annotation::Island, 2, &[1, 1]);
        annotations.finish_island_scan();
        assert_eq!(annotations.island_layers(), Some(1));
    }

    #[test]
    fn island_annotations_preserve_run_lengths_and_values() {
        let annotations = Annotations::default();
        annotations
            .lock()
            .insert_layer(Annotation::Island, 3, &[2, 4, 1, 5]);

        assert_eq!(
            annotations.lock().get_layer(3),
            vec![
                Run::new(2, Annotation::None as u8),
                Run::new(4, Annotation::Island as u8),
                Run::new(1, Annotation::None as u8),
                Run::new(5, Annotation::Island as u8),
            ]
        );
        assert!(annotations.lock().get_layer(4).is_empty());
    }
}

impl<'a> LockedAnnotations<'a> {
    pub fn contains(&self, layer: usize) -> bool {
        if let Some(layer) = self.layers.get(&layer) {
            layer.iter().any(|x| !matches!(x.value, Annotation::None))
        } else {
            false
        }
    }

    pub fn get_layer(&self, layer: usize) -> Vec<Run> {
        let Some(layer) = self.layers.get(&layer) else {
            return Vec::new();
        };

        layer
            .iter()
            .map(|run| Run::new(run.length, run.value as u8))
            .collect()
    }

    pub fn insert_layer(&mut self, annotation: Annotation, layer: usize, runs: &[u64]) {
        assert!(!self.layers.contains_key(&layer)); // not yet implemented!

        let runs = runs
            .iter()
            .enumerate()
            .map(|(i, &l)| Run {
                length: l,
                value: [Annotation::None, annotation][(i % 2 != 0) as usize],
            })
            .collect::<Vec<_>>();
        self.layers.insert(layer, runs);
        self.updated.store(true, Ordering::Relaxed);
    }
}
