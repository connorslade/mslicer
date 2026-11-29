use std::{f32::consts::TAU, sync::Arc};

use common::{
    progress::Progress,
    units::{Milimeter, Milimeters},
};
use nalgebra::Vector3;
use slicer::geometry::{
    mesh::{HalfEdgeMesh, Mesh, orthogonal_basis},
    partitioning::Bvh,
};
use tracing::info;

use crate::supports::mesh::SupportPreset;

pub mod detect;
pub mod quazirandom;

pub struct MeshObstacle {
    pub mesh: Mesh,
    pub bvh: Arc<Bvh>,
}

pub struct AutoPlacement {
    pub placement: PlacementConfig,
    pub support: SupportPreset,

    pub bed_size: Vector3<Milimeters>,
    pub foot_height: f32,
}

#[derive(Clone, PartialEq)]
pub struct PlacementConfig {
    pub min_spacing: f32,
    pub max_angle: f32,
    pub face_support_spacing: f32,
    pub edge_support_spacing: f32,
    pub edge_angle_delta: f32,
}

impl AutoPlacement {
    pub fn new(
        placement: PlacementConfig,
        support: SupportPreset,
        bed_size: Vector3<Milimeters>,
        foot_height: f32,
    ) -> Self {
        Self {
            placement,
            support,

            bed_size,
            foot_height,
        }
    }

    pub fn generate_supports(
        &self,
        mesh: &Mesh,
        half_edge: &HalfEdgeMesh,
        bvh: &Bvh,
        obstacles: &[MeshObstacle],
        progress: &Progress,
    ) -> Vec<[Vector3<f32>; 3]> {
        let overhanging_faces = self.overhanging_faces(mesh);
        let faces = self.place_face_supports(mesh, &overhanging_faces);
        let edges = self.place_edge_supports(mesh, half_edge, &overhanging_faces);
        let points = self.place_point_supports(mesh, half_edge);
        let mut overhangs = Vec::new();
        let radius = (self.support.radius + self.support.margin).get::<Milimeter>();
        let bed_size = self.bed_size.map(|v| v.raw());
        let min_dist_sq = self.placement.min_spacing.max(0.0).powi(2);
        for mut candidates in [points, edges, faces] {
            candidates.sort_by(|a, b| {
                a.point
                    .x
                    .total_cmp(&b.point.x)
                    .then(a.point.y.total_cmp(&b.point.y))
                    .then(a.point.z.total_cmp(&b.point.z))
            });
            for candidate in candidates {
                if !inside_build_volume(candidate.point, radius, bed_size, self.foot_height)
                    || !candidate.normal.iter().all(|v| v.is_finite())
                    || overhangs.iter().any(|kept: &detect::SupportPlacement| {
                        (kept.point - candidate.point).norm_squared() < min_dist_sq
                    })
                {
                    continue;
                }
                overhangs.push(candidate);
            }
        }
        info!("Placed {} candidate supports", overhangs.len());

        progress.set_total(overhangs.len() as u64);
        overhangs
            .into_iter()
            .filter_map(|x| {
                let tip_start = x.point + x.normal * self.support.tip_length.get::<Milimeter>();
                let mid = route_support(
                    mesh,
                    bvh,
                    obstacles,
                    radius,
                    tip_start,
                    bed_size,
                    self.foot_height,
                );
                progress.add_complete(1);
                mid.map(|mid| [x.point, tip_start, mid])
            })
            .collect()
    }
}

/// Returns the middle of the three points defining a support. The final point
/// (that touches the build plate or raft) is this point projected to `foot_height`.
pub fn route_support(
    mesh: &Mesh,
    bvh: &Bvh,
    obstacles: &[MeshObstacle],
    radius: f32,
    position: Vector3<f32>,
    bed_size: Vector3<f32>,
    foot_height: f32,
) -> Option<Vector3<f32>> {
    if !inside_build_volume(position, radius, bed_size, foot_height) {
        return None;
    }
    let mut point = position;
    let mut momentum = Vector3::zeros();
    let beta = 0.9;

    // todo: try searching through angles instead of the gradient decent
    for _ in 0..100 {
        let closest = bvh.closest(mesh, point)?;
        let grad = point - mesh.transform(&closest.position);

        momentum = beta * momentum + (1.0 - beta) * grad;
        let direction = momentum.xy().push(momentum.z.min(0.0));
        let direction = direction.try_normalize(1e-6)?;
        point += direction * closest.t.min(1.0);
        if !inside_build_volume(point, radius, bed_size, foot_height) {
            return None;
        }

        if !intersects_any(mesh, bvh, obstacles, radius, (position, point))
            && !intersects_any(
                mesh,
                bvh,
                obstacles,
                radius,
                (point, point.xy().push(foot_height)),
            )
        {
            while point.z > foot_height + radius + 1.0 {
                let lowered = point.xy().push(point.z - 1.0);
                if intersects_any(mesh, bvh, obstacles, radius, (position, lowered))
                    || intersects_any(
                        mesh,
                        bvh,
                        obstacles,
                        radius,
                        (lowered, lowered.xy().push(foot_height)),
                    )
                {
                    break;
                }
                point = lowered;
            }

            return Some(point);
        }
    }

    None
}

fn intersects_any(
    mesh: &Mesh,
    bvh: &Bvh,
    obstacles: &[MeshObstacle],
    radius: f32,
    segment: (Vector3<f32>, Vector3<f32>),
) -> bool {
    intersect_cylinder(mesh, bvh, radius, segment)
        || obstacles
            .iter()
            .any(|obstacle| intersect_cylinder(&obstacle.mesh, &obstacle.bvh, radius, segment))
}

fn inside_build_volume(
    point: Vector3<f32>,
    radius: f32,
    bed_size: Vector3<f32>,
    foot_height: f32,
) -> bool {
    point.iter().all(|v| v.is_finite())
        && radius.is_finite()
        && radius > 0.0
        && foot_height.is_finite()
        && foot_height >= 0.0
        && point.z > foot_height + radius
        && point.z + radius <= bed_size.z
        && point.x.abs() + radius <= bed_size.x / 2.0
        && point.y.abs() + radius <= bed_size.y / 2.0
}

fn intersect_cylinder(
    mesh: &Mesh,
    bvh: &Bvh,
    radius: f32,
    (start, end): (Vector3<f32>, Vector3<f32>),
) -> bool {
    let n = 4;

    if (end - start).norm_squared() < 1e-8 {
        return false;
    }

    if bvh.intersect_segment(mesh, start, end).is_some() {
        return true;
    }

    let [u, v] = orthogonal_basis((end - start).normalize());
    for i in 0..n {
        let t = i as f32 / n as f32 * TAU;
        let offset = (u * t.cos() + v * t.sin()) * radius;

        if bvh
            .intersect_segment(mesh, start + offset, end + offset)
            .is_some()
        {
            return true;
        }
    }

    false
}

impl Default for PlacementConfig {
    fn default() -> Self {
        Self {
            min_spacing: 5.0,
            max_angle: 30.0,
            face_support_spacing: 50.0,
            edge_angle_delta: 0.1,
            edge_support_spacing: 20.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use common::progress::Progress;
    use nalgebra::Vector3;
    use slicer::geometry::{mesh::Mesh, partitioning::Bvh};

    use super::{MeshObstacle, intersects_any};

    #[test]
    fn support_route_detects_another_model_across_its_centerline() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        let empty_bvh = Bvh::default();
        let obstacle = Mesh::new(
            vec![
                Vector3::new(0.0, -5.0, 0.0),
                Vector3::new(0.0, 5.0, 0.0),
                Vector3::new(0.0, 0.0, 10.0),
            ],
            vec![[0, 1, 2]],
        );
        let obstacle_bvh = Arc::new(Bvh::build(obstacle.inner(), Progress::new()));
        let segment = (Vector3::new(-1.0, 0.0, 5.0), Vector3::new(1.0, 0.0, 5.0));

        assert!(!intersects_any(&empty, &empty_bvh, &[], 0.1, segment));
        assert!(intersects_any(
            &empty,
            &empty_bvh,
            &[MeshObstacle {
                mesh: obstacle,
                bvh: obstacle_bvh,
            }],
            0.1,
            segment,
        ));
    }
}
