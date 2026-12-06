use std::mem;

use common::{
    container::{
        Clusters,
        rle::{self, bits::ClusterRun},
    },
    progress::Progress,
    slice::Layer,
};
use nalgebra::Vector2;

pub fn detect_islands(
    resolution: Vector2<u32>,
    layers: &[Layer],
    progress: Progress,
    cascade: bool,
) -> Vec<Vec<u64>> {
    let [width, rows] = *resolution.cast::<u64>().as_ref();
    progress.set_total(layers.len() as u64);

    if layers.is_empty() {
        progress.set_finished();
        return Vec::new();
    }
    if width == 0 || rows == 0 {
        progress.set_finished();
        return vec![Vec::new(); layers.len() - 1];
    }

    let mut prev = Vec::new();
    let mut curr = condensed_layer_rows(&layers[0], width);

    let mut annotations = Vec::new();
    for layer in layers.iter().skip(1) {
        // Convert the layer data to a mask of non-zero voxels, split by each row.
        progress.add_complete(1);
        mem::swap(&mut prev, &mut curr);
        curr = condensed_layer_rows(layer, width);

        // Group areas of adjacent pixels
        let mut clusters = Clusters::default();
        if let Some(first_row) = curr.first() {
            let mut position = 0;
            for (index, &size) in first_row.iter().enumerate() {
                if index % 2 != 0 && size > 0 {
                    clusters.insert(ClusterRun {
                        row: 0,
                        index,
                        position,
                        size,
                    });
                }
                position += size;
            }
        }
        for row in 1..rows as usize {
            rle::bits::cluster_row_adjacency(&mut clusters, &curr, row - 1, row);
        }

        // Filter for clusters that are not supported by the previous layer
        let mut island_runs = Vec::<ClusterRun>::new();
        for (_, runs) in clusters.clusters() {
            // If a run on the layer below is adjacent to any run in this
            // cluster, it is considered supported. We can now check the next.
            if runs.iter().any(|run| row_overlaps(&prev, run)) {
                continue;
            }

            island_runs.extend(runs.iter());
        }

        let mut layer = Vec::new();
        let mut pos = 0;

        island_runs.sort_by(|a, b| a.row.cmp(&b.row).then(a.index.cmp(&b.index)));
        for run in island_runs.into_iter() {
            if cascade {
                curr[run.row][run.index - 1] += mem::take(&mut curr[run.row][run.index]);
            }

            let start = run.row as u64 * width + run.position;
            layer.push(start - pos);
            layer.push(run.size);
            pos = start + run.size;
        }

        annotations.push(layer);
    }

    progress.set_finished();
    annotations
}

fn condensed_layer_rows(layer: &Layer, width: u64) -> Vec<Vec<u64>> {
    let layer = rle::bits::from_runs(&layer.data);
    rle::bits::chunks(&layer, width)
}

fn row_overlaps(rows: &[Vec<u64>], run: &ClusterRun) -> bool {
    let mut prev_pos = 0;
    for (i, &x) in rows[run.row].iter().enumerate() {
        if i % 2 != 0
            && x > 0
            && run.position <= (prev_pos + x)
            && (run.position + run.size) >= prev_pos
        {
            return true;
        }

        prev_pos += x;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{container::Run, slice::ExposureConfig, units::Milimeters};

    fn layer(rows: &[&[u8]]) -> Layer {
        let pixels = rows.iter().flat_map(|row| row.iter().copied());
        let mut runs: Vec<Run> = Vec::new();
        for value in pixels {
            if let Some(last) = runs.last_mut()
                && last.value == value
            {
                last.length += 1;
                continue;
            }
            runs.push(Run::new(1, value));
        }
        Layer::new(runs, Milimeters::new(0.05), ExposureConfig::default())
    }

    #[test]
    fn empty_slice_has_no_islands() {
        let islands = detect_islands(Vector2::new(8, 8), &[], Progress::new(), true);
        assert!(islands.is_empty());
    }

    #[test]
    fn marks_only_the_cluster_disconnected_from_the_previous_layer() {
        let layers = [
            layer(&[&[0, 0, 0, 0], &[1, 0, 0, 0], &[0, 0, 0, 0]]),
            layer(&[&[1, 0, 0, 0], &[1, 0, 0, 1], &[0, 0, 0, 0]]),
        ];

        let islands = detect_islands(Vector2::new(4, 3), &layers, Progress::new(), false);
        assert_eq!(islands, vec![vec![7, 1]]);
    }

    #[test]
    fn detects_an_island_in_the_first_raster_row() {
        let layers = [
            layer(&[&[0, 0, 0, 0], &[0, 0, 0, 0]]),
            layer(&[&[0, 0, 1, 0], &[0, 0, 0, 0]]),
        ];

        let islands = detect_islands(Vector2::new(4, 2), &layers, Progress::new(), false);
        assert_eq!(islands, vec![vec![2, 1]]);
    }

    #[test]
    fn detects_an_island_in_a_single_row_layer() {
        let layers = [layer(&[&[0, 0, 0, 0]]), layer(&[&[0, 0, 1, 0]])];

        let islands = detect_islands(Vector2::new(4, 1), &layers, Progress::new(), false);
        assert_eq!(islands, vec![vec![2, 1]]);
    }

    #[test]
    fn zero_width_produces_empty_annotations_without_stalling() {
        let layers = [layer(&[&[0, 0, 0, 0]]), layer(&[&[0, 0, 1, 0]])];
        let progress = Progress::new();

        let islands = detect_islands(Vector2::new(0, 1), &layers, progress.clone(), false);
        assert_eq!(islands, vec![Vec::<u64>::new()]);
        assert!(progress.complete());
    }

    #[test]
    fn cascade_repeats_an_unsupported_island_on_higher_layers() {
        let layers = [
            layer(&[&[0, 0, 0, 0], &[0, 0, 0, 0]]),
            layer(&[&[0, 0, 0, 0], &[0, 0, 1, 0]]),
            layer(&[&[0, 0, 0, 0], &[0, 0, 1, 0]]),
        ];

        assert_eq!(
            detect_islands(Vector2::new(4, 2), &layers, Progress::new(), true),
            vec![vec![6, 1], vec![6, 1]]
        );
        assert_eq!(
            detect_islands(Vector2::new(4, 2), &layers, Progress::new(), false),
            vec![vec![6, 1], vec![]]
        );
    }
}
