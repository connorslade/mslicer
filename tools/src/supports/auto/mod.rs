use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use common::{
    progress::Progress,
    units::{Milimeter, Milimeters},
};
use nalgebra::Vector3;
use slicer::geometry::{
    mesh::{HalfEdgeMesh, Mesh},
    partitioning::Bvh,
    triangle::closest_point,
};
use tracing::info;

use crate::supports::{Support, mesh::SupportPreset};
use detect::SupportPlacement;

pub mod detect;
pub mod quazirandom;

pub struct MeshObstacle {
    pub mesh: Mesh,
    pub bvh: Arc<Bvh>,
}

#[derive(Clone)]
pub struct SupportPath {
    pub points: [Vector3<f32>; 3],
    pub radius: f32,
}

#[derive(Default)]
pub struct PlacementResult {
    pub candidates: usize,
    pub supports: Vec<[Vector3<f32>; 3]>,
}

impl From<&Support> for SupportPath {
    fn from(support: &Support) -> Self {
        Self {
            points: support.points,
            radius: support.radius,
        }
    }
}

pub struct AutoPlacement {
    pub placement: PlacementConfig,
    pub support: SupportPreset,

    pub bed_size: Vector3<Milimeters>,
    pub foot_height: f32,
    pub raft_offset: f32,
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
        raft_offset: f32,
    ) -> Self {
        Self {
            placement,
            support,

            bed_size,
            foot_height,
            raft_offset,
        }
    }

    pub fn generate_supports(
        &self,
        mesh: &Mesh,
        half_edge: &HalfEdgeMesh,
        bvh: &Bvh,
        obstacles: &[MeshObstacle],
        existing_supports: &[SupportPath],
        progress: &Progress,
        canceled: &AtomicBool,
    ) -> PlacementResult {
        let overhanging_faces = self.overhanging_faces(mesh, canceled);
        if canceled.load(Ordering::Relaxed) {
            return PlacementResult::default();
        }
        let faces = self.place_face_supports(mesh, &overhanging_faces, canceled);
        if canceled.load(Ordering::Relaxed) {
            return PlacementResult::default();
        }
        let edges = self.place_edge_supports(mesh, half_edge, &overhanging_faces, canceled);
        if canceled.load(Ordering::Relaxed) {
            return PlacementResult::default();
        }
        let points = self.place_point_supports(mesh, canceled);
        if canceled.load(Ordering::Relaxed) {
            return PlacementResult::default();
        }
        let mut overhangs = Vec::new();
        let radius = (self.support.radius + self.support.margin).get::<Milimeter>();
        let bed_size = self.bed_size.map(|v| v.raw());
        for mut candidates in [points, edges, faces] {
            candidates.sort_by(|a, b| {
                a.point
                    .x
                    .total_cmp(&b.point.x)
                    .then(a.point.y.total_cmp(&b.point.y))
                    .then(a.point.z.total_cmp(&b.point.z))
            });
            for candidate in candidates {
                if canceled.load(Ordering::Relaxed) {
                    return PlacementResult::default();
                }
                if !inside_build_volume(candidate.point, radius, bed_size, self.foot_height)
                    || !candidate.normal.iter().all(|v| v.is_finite())
                {
                    continue;
                }
                overhangs.push(candidate);
            }
        }
        info!("Placed {} candidate supports", overhangs.len());

        self.route_candidates(
            overhangs,
            existing_supports,
            progress,
            canceled,
            |contact, tip_start, paths| {
                route_support(
                    mesh,
                    bvh,
                    obstacles,
                    paths,
                    radius,
                    contact,
                    tip_start,
                    bed_size,
                    self.foot_height,
                    self.raft_offset,
                )
            },
        )
    }

    fn route_candidates(
        &self,
        overhangs: Vec<SupportPlacement>,
        existing_supports: &[SupportPath],
        progress: &Progress,
        canceled: &AtomicBool,
        mut route: impl FnMut(Vector3<f32>, Vector3<f32>, &[SupportPath]) -> Option<Vector3<f32>>,
    ) -> PlacementResult {
        if canceled.load(Ordering::Relaxed) {
            return PlacementResult::default();
        }
        let candidates = overhangs.len();
        progress.set_total(candidates as u64);
        let mut paths = existing_supports.to_vec();
        let mut routed = Vec::new();
        let mut accepted_contacts = Vec::new();
        let min_dist_sq = self.placement.min_spacing.max(0.0).powi(2);
        for candidate in overhangs {
            if canceled.load(Ordering::Relaxed) {
                return PlacementResult::default();
            }
            if accepted_contacts
                .iter()
                .any(|point: &Vector3<f32>| (*point - candidate.point).norm_squared() < min_dist_sq)
            {
                progress.add_complete(1);
                continue;
            }
            let tip_start =
                candidate.point + candidate.normal * self.support.tip_length.get::<Milimeter>();
            let mid = route(candidate.point, tip_start, &paths);
            progress.add_complete(1);
            if let Some(mid) = mid {
                let points = [candidate.point, tip_start, mid];
                accepted_contacts.push(candidate.point);
                paths.push(SupportPath {
                    points,
                    radius: self.support.radius.get::<Milimeter>(),
                });
                routed.push(points);
            }
        }
        if canceled.load(Ordering::Relaxed) {
            return PlacementResult::default();
        }
        PlacementResult {
            candidates,
            supports: routed,
        }
    }
}

/// Returns the middle of the three points defining a support. The final point
/// (that touches the build plate or raft) is this point projected to `foot_height`.
pub fn route_support(
    mesh: &Mesh,
    bvh: &Bvh,
    obstacles: &[MeshObstacle],
    support_paths: &[SupportPath],
    radius: f32,
    contact: Vector3<f32>,
    position: Vector3<f32>,
    bed_size: Vector3<f32>,
    foot_height: f32,
    raft_offset: f32,
) -> Option<Vector3<f32>> {
    let raft_offset = if foot_height > 0.0 { raft_offset } else { 0.0 };
    if !inside_build_volume(contact, radius, bed_size, foot_height)
        || !inside_build_volume(position, radius, bed_size, foot_height)
        || intersects_other(
            obstacles,
            support_paths,
            radius,
            (contact, position),
            foot_height,
        )
    {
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

        if foot_fits_plate(point, radius, raft_offset, bed_size)
            && !intersects_any(
                mesh,
                bvh,
                obstacles,
                support_paths,
                radius,
                (position, point),
                foot_height,
            )
            && !intersects_any(
                mesh,
                bvh,
                obstacles,
                support_paths,
                radius,
                (point, point.xy().push(foot_height)),
                foot_height,
            )
        {
            while point.z > foot_height + radius + 1.0 {
                let lowered = point.xy().push(point.z - 1.0);
                if intersects_any(
                    mesh,
                    bvh,
                    obstacles,
                    support_paths,
                    radius,
                    (position, lowered),
                    foot_height,
                ) || intersects_any(
                    mesh,
                    bvh,
                    obstacles,
                    support_paths,
                    radius,
                    (lowered, lowered.xy().push(foot_height)),
                    foot_height,
                ) {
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
    support_paths: &[SupportPath],
    radius: f32,
    segment: (Vector3<f32>, Vector3<f32>),
    foot_height: f32,
) -> bool {
    intersect_cylinder(mesh, bvh, radius, segment)
        || intersects_other(obstacles, support_paths, radius, segment, foot_height)
}

fn intersects_other(
    obstacles: &[MeshObstacle],
    support_paths: &[SupportPath],
    radius: f32,
    segment: (Vector3<f32>, Vector3<f32>),
    foot_height: f32,
) -> bool {
    obstacles
        .iter()
        .any(|obstacle| intersect_cylinder(&obstacle.mesh, &obstacle.bvh, radius, segment))
        || support_paths.iter().any(|support| {
            let [contact, tip, middle] = support.points;
            let foot = middle.xy().push(foot_height);
            let clearance_sq = (radius + support.radius).powi(2);
            [(contact, tip), (tip, middle), (middle, foot)]
                .iter()
                .any(|&path_segment| segment_distance_squared(segment, path_segment) < clearance_sq)
        })
}

fn segment_distance_squared(
    (p0, p1): (Vector3<f32>, Vector3<f32>),
    (q0, q1): (Vector3<f32>, Vector3<f32>),
) -> f32 {
    let u = p1 - p0;
    let v = q1 - q0;
    let w = p0 - q0;
    let a = u.dot(&u);
    let b = u.dot(&v);
    let c = v.dot(&v);
    let d = u.dot(&w);
    let e = v.dot(&w);
    let point_segment_distance =
        |point: Vector3<f32>, start: Vector3<f32>, vector: Vector3<f32>, length_sq: f32| {
            let t = if length_sq > 0.0 {
                ((point - start).dot(&vector) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (point - (start + vector * t)).norm_squared()
        };
    let mut distance = point_segment_distance(p0, q0, v, c)
        .min(point_segment_distance(p1, q0, v, c))
        .min(point_segment_distance(q0, p0, u, a))
        .min(point_segment_distance(q1, p0, u, a));

    let determinant = a * c - b * b;
    if determinant > 0.0 {
        let s = (b * e - c * d) / determinant;
        let t = (a * e - b * d) / determinant;
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            distance = distance.min((w + u * s - v * t).norm_squared());
        }
    }
    distance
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

fn foot_fits_plate(
    point: Vector3<f32>,
    radius: f32,
    raft_offset: f32,
    bed_size: Vector3<f32>,
) -> bool {
    // build_raft caps a sharp corner's miter at four times the offset.
    let clearance = radius + 4.0 * raft_offset;
    clearance.is_finite()
        && raft_offset.is_finite()
        && raft_offset >= 0.0
        && point.x.abs() + clearance <= bed_size.x / 2.0
        && point.y.abs() + clearance <= bed_size.y / 2.0
}

fn intersect_cylinder(
    mesh: &Mesh,
    bvh: &Bvh,
    radius: f32,
    (start, end): (Vector3<f32>, Vector3<f32>),
) -> bool {
    if (end - start).norm_squared() < 1e-8 {
        return false;
    }

    if bvh.intersect_segment(mesh, start, end).is_some() {
        return true;
    }
    let radius_sq = radius * radius;
    bvh.any_face_near_segment(mesh, start, end, radius, |face| {
        let triangle = mesh.face_verts(face);
        [start, end]
            .iter()
            .any(|&point| (point - closest_point(triangle, point)).norm_squared() < radius_sq)
            || [(0, 1), (1, 2), (2, 0)].iter().any(|&(a, b)| {
                segment_distance_squared((start, end), (triangle[a], triangle[b])) < radius_sq
            })
    })
}

impl Default for PlacementConfig {
    fn default() -> Self {
        Self {
            min_spacing: 3.0,
            max_angle: 50.0,
            face_support_spacing: 6.0,
            edge_angle_delta: 0.1,
            edge_support_spacing: 6.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;

    use common::{progress::Progress, units::Milimeters};
    use nalgebra::Vector3;
    use slicer::geometry::{
        mesh::{HalfEdgeMesh, Mesh},
        partitioning::Bvh,
    };

    use super::{
        AutoPlacement, MeshObstacle, PlacementConfig, SupportPath, detect::SupportPlacement,
        foot_fits_plate, intersects_any, segment_distance_squared,
    };
    use crate::supports::mesh::SupportPreset;

    fn placement() -> AutoPlacement {
        AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(40.0)),
            1.0,
            0.0,
        )
    }

    fn raised_box() -> Mesh {
        Mesh::new(
            vec![
                Vector3::new(-6.0, -6.0, 10.0),
                Vector3::new(-6.0, 6.0, 10.0),
                Vector3::new(6.0, -6.0, 10.0),
                Vector3::new(6.0, 6.0, 10.0),
                Vector3::new(-6.0, -6.0, 13.0),
                Vector3::new(-6.0, 6.0, 13.0),
                Vector3::new(6.0, -6.0, 13.0),
                Vector3::new(6.0, 6.0, 13.0),
            ],
            vec![
                [0, 1, 2],
                [2, 1, 3],
                [4, 6, 5],
                [6, 7, 5],
                [0, 2, 4],
                [2, 6, 4],
                [1, 5, 3],
                [5, 7, 3],
                [0, 4, 1],
                [4, 5, 1],
                [2, 3, 6],
                [3, 7, 6],
            ],
        )
    }

    #[test]
    fn auto_generation_routes_multiple_contacts_below_a_closed_box() {
        let mesh = raised_box();
        let half_edge = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let bvh = Bvh::build(mesh.inner(), Progress::new());
        let result = placement().generate_supports(
            &mesh,
            &half_edge,
            &bvh,
            &[],
            &[],
            &Progress::new(),
            &AtomicBool::new(false),
        );

        assert!(result.candidates >= 2);
        assert!(
            result.supports.len() >= 2,
            "routed {} supports",
            result.supports.len()
        );
        for [contact, tip, middle] in result.supports {
            assert!((contact.z - 10.0).abs() < 1e-4);
            assert!(((tip - contact).norm() - 2.0).abs() < 1e-4);
            assert!(tip.z < contact.z);
            assert!(middle.z > 1.0);
            assert!(middle.iter().all(|value| value.is_finite()));
        }
    }

    #[test]
    fn auto_generation_routes_on_an_open_non_manifold_mesh() {
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 10.0),
                Vector3::new(6.0, 0.0, 11.0),
                Vector3::new(0.0, 6.0, 11.0),
                Vector3::new(-6.0, 0.0, 11.0),
                Vector3::new(0.0, -6.0, 11.0),
            ],
            vec![[0, 2, 1], [0, 3, 2], [0, 2, 4]],
        );
        let half_edge = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let bvh = Bvh::build(mesh.inner(), Progress::new());
        let result = placement().generate_supports(
            &mesh,
            &half_edge,
            &bvh,
            &[],
            &[],
            &Progress::new(),
            &AtomicBool::new(false),
        );

        assert!(result.candidates > 0);
        assert!(!result.supports.is_empty());
        assert!(result.supports.iter().all(|[contact, tip, middle]| {
            [contact, tip, middle]
                .iter()
                .all(|point| point.iter().all(|value| value.is_finite()))
                && (10.0..=11.0).contains(&contact.z)
                && tip.z < contact.z
                && middle.z > 1.0
        }));
    }

    #[test]
    fn auto_generation_routes_both_wings_of_a_wider_non_manifold_mesh() {
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, -2.0, 10.0),
                Vector3::new(0.0, 2.0, 10.0),
                Vector3::new(-12.0, -2.0, 10.0),
                Vector3::new(-12.0, 2.0, 10.0),
                Vector3::new(12.0, -2.0, 10.0),
                Vector3::new(12.0, 2.0, 10.0),
                Vector3::new(0.0, 0.0, 13.0),
            ],
            vec![[0, 2, 1], [2, 3, 1], [0, 1, 4], [4, 1, 5], [0, 1, 6]],
        );
        let half_edge = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let bvh = Bvh::build(mesh.inner(), Progress::new());
        let result = placement().generate_supports(
            &mesh,
            &half_edge,
            &bvh,
            &[],
            &[],
            &Progress::new(),
            &AtomicBool::new(false),
        );

        assert!(result.supports.iter().any(|path| path[0].x < -3.0));
        assert!(result.supports.iter().any(|path| path[0].x > 3.0));
        assert!(result.supports.iter().all(|path| {
            path.iter()
                .all(|point| point.iter().all(|value| value.is_finite()))
        }));
    }

    #[test]
    fn blocked_contact_does_not_suppress_a_nearby_routable_contact() {
        let mesh = Mesh::new(
            vec![
                Vector3::new(-4.0, -1.0, 10.0),
                Vector3::new(-4.0, 1.0, 10.0),
                Vector3::new(-2.0, 0.0, 10.0),
                Vector3::new(2.0, -1.0, 10.0),
                Vector3::new(2.0, 1.0, 10.0),
                Vector3::new(4.0, 0.0, 10.0),
            ],
            vec![[0, 1, 2], [3, 4, 5]],
        );
        let half_edge = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let bvh = Bvh::build(mesh.inner(), Progress::new());
        let blocker = Mesh::new(
            vec![
                Vector3::new(-7.0, -5.0, 9.0),
                Vector3::new(-7.0, 5.0, 9.0),
                Vector3::new(0.0, -5.0, 9.0),
                Vector3::new(0.0, 5.0, 9.0),
            ],
            vec![[0, 1, 2], [2, 1, 3]],
        );
        let obstacles = [MeshObstacle {
            bvh: Arc::new(Bvh::build(blocker.inner(), Progress::new())),
            mesh: blocker,
        }];
        let mut placement = placement();
        placement.placement.face_support_spacing = 50.0;
        placement.placement.min_spacing = 8.0;

        let result = placement.generate_supports(
            &mesh,
            &half_edge,
            &bvh,
            &obstacles,
            &[],
            &Progress::new(),
            &AtomicBool::new(false),
        );

        assert_eq!(result.candidates, 2);
        assert_eq!(result.supports.len(), 1);
        assert!(result.supports[0][0].x > 0.0);
    }

    #[test]
    fn pre_canceled_auto_generation_returns_no_contacts_or_paths() {
        let mesh = raised_box();
        let half_edge = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let bvh = Bvh::build(mesh.inner(), Progress::new());

        let result = placement().generate_supports(
            &mesh,
            &half_edge,
            &bvh,
            &[],
            &[],
            &Progress::new(),
            &AtomicBool::new(true),
        );

        assert_eq!(result.candidates, 0);
        assert!(result.supports.is_empty());
    }

    #[test]
    fn cancellation_during_routing_discards_even_the_final_path() {
        for candidate_count in [1, 2] {
            let canceled = AtomicBool::new(false);
            let progress = Progress::new();
            let mut routes = 0;
            let candidates = (0..candidate_count)
                .map(|x| SupportPlacement {
                    point: Vector3::new(x as f32 * 6.0, 0.0, 10.0),
                    normal: -Vector3::z(),
                })
                .collect();

            let result = placement().route_candidates(
                candidates,
                &[],
                &progress,
                &canceled,
                |contact, _, _| {
                    routes += 1;
                    canceled.store(true, Ordering::Relaxed);
                    Some(contact.xy().push(3.0))
                },
            );

            assert_eq!(routes, 1);
            assert_eq!(progress.get_complete(), 1);
            assert_eq!(result.candidates, 0);
            assert!(result.supports.is_empty());
        }
    }

    #[test]
    fn raft_footprint_reserves_clearance_at_plate_edge() {
        let bed = Vector3::new(20.0, 20.0, 20.0);
        let near_edge = Vector3::new(8.0, 0.0, 5.0);
        let center = Vector3::new(0.0, 0.0, 5.0);
        assert!(foot_fits_plate(near_edge, 1.0, 0.0, bed));
        assert!(!foot_fits_plate(near_edge, 1.0, 0.5, bed));
        assert!(foot_fits_plate(center, 1.0, 0.5, bed));
    }

    #[test]
    fn support_route_detects_a_small_obstacle_inside_its_radius() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        let empty_bvh = Bvh::default();
        let obstacle = Mesh::new(
            vec![
                Vector3::new(0.25, 0.25, 5.0),
                Vector3::new(0.45, 0.25, 5.0),
                Vector3::new(0.35, 0.55, 5.0),
            ],
            vec![[0, 1, 2]],
        );
        let obstacle_bvh = Arc::new(Bvh::build(obstacle.inner(), Progress::new()));
        let segment = (Vector3::new(0.0, 0.0, 4.0), Vector3::new(0.0, 0.0, 6.0));

        assert!(intersects_any(
            &empty,
            &empty_bvh,
            &[MeshObstacle {
                mesh: obstacle,
                bvh: obstacle_bvh,
            }],
            &[],
            1.0,
            segment,
            1.0,
        ));
    }

    #[test]
    fn support_route_detects_a_small_obstacle_between_old_probe_rays() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        let empty_bvh = Bvh::default();
        let obstacle = Mesh::new(
            vec![
                Vector3::new(0.62, 0.23, 5.0),
                Vector3::new(0.68, 0.23, 5.0),
                Vector3::new(0.65, 0.29, 5.0),
            ],
            vec![[0, 1, 2]],
        );
        let obstacle_bvh = Arc::new(Bvh::build(obstacle.inner(), Progress::new()));
        let segment = (Vector3::new(0.0, 0.0, 4.0), Vector3::new(0.0, 0.0, 6.0));

        assert!(intersects_any(
            &empty,
            &empty_bvh,
            &[MeshObstacle {
                mesh: obstacle,
                bvh: obstacle_bvh,
            }],
            &[],
            1.0,
            segment,
            1.0,
        ));
    }

    #[test]
    fn support_route_uses_world_radius_for_a_scaled_obstacle() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        let empty_bvh = Bvh::default();
        let mut obstacle = Mesh::new(
            vec![
                Vector3::new(3.1, 0.23, 5.0),
                Vector3::new(3.4, 0.23, 5.0),
                Vector3::new(3.25, 0.29, 5.0),
            ],
            vec![[0, 1, 2]],
        );
        obstacle.set_scale(Vector3::new(0.2, 1.0, 1.0));
        let obstacle_bvh = Arc::new(Bvh::build(obstacle.inner(), Progress::new()));

        assert!(intersects_any(
            &empty,
            &empty_bvh,
            &[MeshObstacle {
                mesh: obstacle,
                bvh: obstacle_bvh,
            }],
            &[],
            1.0,
            (Vector3::new(0.0, 0.0, 4.0), Vector3::new(0.0, 0.0, 6.0)),
            1.0,
        ));
    }

    #[test]
    fn support_route_allows_a_triangle_inside_the_broadphase_box_but_outside_radius() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        let empty_bvh = Bvh::default();
        let obstacle = Mesh::new(
            vec![
                Vector3::new(0.86, 0.86, 5.0),
                Vector3::new(0.96, 0.86, 5.0),
                Vector3::new(0.86, 0.96, 5.0),
            ],
            vec![[0, 1, 2]],
        );
        let obstacle_bvh = Arc::new(Bvh::build(obstacle.inner(), Progress::new()));

        assert!(!intersects_any(
            &empty,
            &empty_bvh,
            &[MeshObstacle {
                mesh: obstacle,
                bvh: obstacle_bvh,
            }],
            &[],
            1.0,
            (Vector3::new(0.0, 0.0, 4.0), Vector3::new(0.0, 0.0, 6.0)),
            1.0,
        ));
    }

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

        assert!(!intersects_any(
            &empty,
            &empty_bvh,
            &[],
            &[],
            0.1,
            segment,
            1.0
        ));
        assert!(intersects_any(
            &empty,
            &empty_bvh,
            &[MeshObstacle {
                mesh: obstacle,
                bvh: obstacle_bvh,
            }],
            &[],
            0.1,
            segment,
            1.0,
        ));
    }

    #[test]
    fn route_checks_existing_support_stem_and_foot() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        let bvh = Bvh::default();
        let support = SupportPath {
            points: [
                Vector3::new(0.0, 0.0, 8.0),
                Vector3::new(0.0, 0.0, 7.0),
                Vector3::new(0.0, 0.0, 6.0),
            ],
            radius: 0.5,
        };
        let near_stem = (Vector3::new(-1.0, 0.0, 6.5), Vector3::new(1.0, 0.0, 6.5));
        let near_foot = (Vector3::new(-1.0, 0.0, 2.0), Vector3::new(1.0, 0.0, 2.0));
        let clear = (Vector3::new(2.0, 0.0, 2.0), Vector3::new(3.0, 0.0, 2.0));

        for segment in [near_stem, near_foot] {
            assert!(intersects_any(
                &empty,
                &bvh,
                &[],
                &[support.clone()],
                0.5,
                segment,
                1.0
            ));
        }
        assert!(!intersects_any(
            &empty,
            &bvh,
            &[],
            &[support],
            0.5,
            clear,
            1.0
        ));
    }

    #[test]
    fn segment_distance_checks_interior_crossing_and_degenerate_endpoint() {
        let horizontal = (Vector3::new(-1.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0));
        let crossing = (Vector3::new(0.0, -1.0, 0.5), Vector3::new(0.0, 1.0, 0.5));
        assert!((segment_distance_squared(horizontal, crossing) - 0.25).abs() < 1e-6);

        let point = (Vector3::new(2.0, 0.0, 0.0), Vector3::new(2.0, 0.0, 0.0));
        assert!((segment_distance_squared(point, horizontal) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn dense_placement_routes_at_minimum_face_spacing() {
        let mut vertices = Vec::new();
        for y in 0..=30 {
            for x in 0..=30 {
                vertices.push(Vector3::new(x as f32 - 15.0, y as f32 - 15.0, 10.0));
            }
        }
        let mut faces = Vec::new();
        for y in 0..30 {
            for x in 0..30 {
                let a = y * 31 + x;
                let b = a + 31;
                let c = a + 1;
                let d = b + 1;
                faces.extend([[a, b, c], [c, b, d]]);
            }
        }
        let mesh = Mesh::new(vertices, faces);
        let half_edge = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let bvh = Bvh::build(mesh.inner(), Progress::new());
        let mut placement = placement();
        placement.placement.face_support_spacing = 0.1;
        let start = Instant::now();
        let result = placement.generate_supports(
            &mesh,
            &half_edge,
            &bvh,
            &[],
            &[],
            &Progress::new(),
            &AtomicBool::new(false),
        );
        println!(
            "dense placement: {} candidates, {} supports, {:?}",
            result.candidates,
            result.supports.len(),
            start.elapsed()
        );
        assert!(result.candidates >= 80_000);
        assert!(!result.supports.is_empty());
        assert!(
            result
                .supports
                .iter()
                .flatten()
                .all(|point| point.iter().all(|component| component.is_finite()))
        );
    }
}
