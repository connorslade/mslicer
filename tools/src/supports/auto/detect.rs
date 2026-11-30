use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

use common::container::ArrayCluster;
use nalgebra::Vector3;
use slicer::geometry::{
    Ray,
    bounds::Bounds3D,
    mesh::{HalfEdgeMesh, Mesh},
    primitive,
    triangle::triangle_intersection,
};

use crate::supports::auto::{AutoPlacement, quazirandom::quazirandom_rect_2d};

pub struct SupportPlacement {
    pub point: Vector3<f32>,
    pub normal: Vector3<f32>,
}

fn world_normal(mesh: &Mesh, face: usize) -> Option<Vector3<f32>> {
    let normal = mesh.transform_normal(&mesh.normal(face));
    normal
        .try_normalize(1e-6)
        .filter(|normal| normal.iter().all(|component| component.is_finite()))
}

impl AutoPlacement {
    pub fn overhanging_faces(
        &self,
        mesh: &Mesh,
        canceled: &AtomicBool,
    ) -> Vec<(usize, Vector3<f32>)> {
        let max_angle = self.placement.max_angle.to_radians();
        let mut overhangs = Vec::new();

        for face in 0..mesh.face_count() {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            let Some(normal) = world_normal(mesh, face) else {
                continue;
            };

            let angle = (-normal.z).clamp(-1.0, 1.0).acos();
            (angle <= max_angle).then(|| overhangs.push((face, normal)));
        }

        overhangs
    }

    // Find edges that border two faces with different angles, at least one of
    // the faces must be overhanging.
    pub fn overhanging_edges(
        &self,
        mesh: &Mesh,
        half_edge: &HalfEdgeMesh,
        overhangs: &[(usize, Vector3<f32>)],
        canceled: &AtomicBool,
    ) -> Vec<HashSet<u32>> {
        let mut cluster = ArrayCluster::new(mesh.vertex_count());

        for (face, normal) in overhangs.iter() {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            let verts = mesh.face(*face);
            for i in 0..3 {
                let Some(edge) = half_edge.edge_for((verts[i], verts[(i + 1) % 3])) else {
                    continue;
                };

                let Some(twin) = edge.twin else { continue }; // ✌️
                let neighbor = half_edge.get_edge(twin).face as usize;

                let Some(neighbor_normal) = world_normal(mesh, neighbor) else {
                    continue;
                };
                let angle_diff = normal.angle(&neighbor_normal);

                // 0.1 rad ≈ 5°
                if angle_diff > self.placement.edge_angle_delta {
                    cluster.union(edge.origin_vertex, edge.vertex);
                }
            }
        }

        cluster
            .clusters()
            .map(|x| x.iter().copied().collect::<HashSet<_>>())
            .collect()
    }

    pub fn place_face_supports(
        &self,
        mesh: &Mesh,
        overhangs: &[(usize, Vector3<f32>)],
        canceled: &AtomicBool,
    ) -> Vec<SupportPlacement> {
        let mut out = Vec::new();
        let bed_size = self.bed_size.xy().map(|x| x.raw());
        let bounds = Bounds3D::from_mesh(mesh);
        let min = bounds.min.xy().zip_map(&(-bed_size / 2.0), f32::max);
        let max = bounds.max.xy().zip_map(&(bed_size / 2.0), f32::min);
        let size = max - min;
        if !size.iter().all(|v| v.is_finite() && *v > 0.0) {
            return out;
        }

        for pos in quazirandom_rect_2d(size, self.placement.face_support_spacing) {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            let pos = pos + min;
            let mut intersections = Vec::new();
            for (idx, _angle) in overhangs.iter() {
                if canceled.load(Ordering::Relaxed) {
                    break;
                }
                let ray = Ray {
                    origin: mesh.inv_transform(&pos.push(0.0)),
                    direction: mesh.inv_transform_normal(&Vector3::z()),
                };
                let face = (mesh.face_verts_raw(*idx), mesh.normal(*idx));
                if let Some(mut intersection) = triangle_intersection::<primitive::Ray>(face, ray) {
                    intersection.1 = mesh.transform(&intersection.1);
                    if let Some(normal) = world_normal(mesh, *idx) {
                        intersections.push(SupportPlacement {
                            point: intersection.1,
                            normal,
                        });
                    }
                }
            }

            out.extend(intersections);
        }

        out
    }

    pub fn place_edge_supports(
        &self,
        mesh: &Mesh,
        half_edge: &HalfEdgeMesh,
        overhangs: &[(usize, Vector3<f32>)],
        canceled: &AtomicBool,
    ) -> Vec<SupportPlacement> {
        let mut edge_runs = self.overhanging_edges(mesh, half_edge, overhangs, canceled);
        edge_runs.sort_by_key(|run| run.iter().copied().min());
        let mut out = Vec::new();

        for run in edge_runs.iter() {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            let mut seen = HashSet::new();
            let Some(start) = run.iter().copied().min() else {
                continue;
            };
            let mut stack = vec![(start, 0.0)];

            while let Some((vertex, t)) = stack.pop() {
                if canceled.load(Ordering::Relaxed) {
                    break;
                }
                let Some(start_edge) = half_edge.incident_edge(vertex) else {
                    continue;
                };
                let mut edge = start_edge;
                let mut traversed = HashSet::new();

                loop {
                    if canceled.load(Ordering::Relaxed) {
                        break;
                    }
                    if !traversed.insert((edge.origin_vertex, edge.vertex, edge.face)) {
                        break;
                    }
                    if run.contains(&edge.vertex) {
                        let canonical = (
                            edge.origin_vertex.min(edge.vertex),
                            edge.origin_vertex.max(edge.vertex),
                        );

                        if seen.insert(canonical)
                            && let Some(twin) = edge.twin
                        {
                            let [a, b] = [edge.origin_vertex, edge.vertex]
                                .map(|x| mesh.transform(&mesh.vertices()[x as usize]));

                            let vector = b - a;
                            let len = vector.magnitude();
                            if len > 1e-6 {
                                let unit = vector / len;
                                if let Some(normal) = world_normal(mesh, edge.face as usize)
                                    .zip(world_normal(mesh, half_edge.get_edge(twin).face as usize))
                                    .and_then(|(a, b)| (a + b).try_normalize(1e-6))
                                {
                                    let mut t = t;
                                    while t < len {
                                        if canceled.load(Ordering::Relaxed) {
                                            break;
                                        }
                                        let point = a + unit * t;
                                        out.push(SupportPlacement { point, normal });
                                        t += self.placement.edge_support_spacing.max(0.1);
                                    }

                                    stack.push((edge.vertex, t - len));
                                }
                            }
                        }
                    }

                    let Some(twin) = edge.twin else {
                        break;
                    };
                    edge = half_edge.get_edge(half_edge.get_edge(twin).next);
                    if edge == start_edge {
                        break;
                    }
                }
            }
        }

        out
    }

    /// Find all points that are both lower than their surrounding points and have down facing normals
    pub fn place_point_supports(
        &self,
        mesh: &Mesh,
        canceled: &AtomicBool,
    ) -> Vec<SupportPlacement> {
        let mut overhangs = Vec::new();
        let vertices = mesh.vertices();
        let mut neighbors = vec![Vec::new(); vertices.len()];
        let mut normals = vec![Vector3::zeros(); vertices.len()];
        for (face_idx, face) in mesh.faces().iter().enumerate() {
            if canceled.load(Ordering::Relaxed) {
                return overhangs;
            }
            let [a, b, c] = face.map(|vertex| vertex as usize);
            if [a, b, c].iter().any(|&vertex| vertex >= vertices.len()) {
                continue;
            }
            neighbors[a].extend([b, c]);
            neighbors[b].extend([a, c]);
            neighbors[c].extend([a, b]);

            let Some(normal) = world_normal(mesh, face_idx) else {
                continue;
            };
            normals[a] += normal;
            normals[b] += normal;
            normals[c] += normal;
        }

        for (vertex, adjacent) in neighbors.iter().enumerate() {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            let normal = normals[vertex];
            if adjacent.is_empty() || normal.z >= 0.0 || normal.norm_squared() <= 1e-12 {
                continue;
            }
            let point = mesh.transform(&vertices[vertex]);
            if adjacent
                .iter()
                .all(|&neighbor| point.z < mesh.transform(&vertices[neighbor]).z)
            {
                overhangs.push(SupportPlacement {
                    point,
                    normal: normal.normalize(),
                });
            }
        }

        overhangs
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use common::units::Milimeters;
    use nalgebra::Vector3;
    use slicer::geometry::mesh::{HalfEdgeMesh, Mesh};

    use crate::supports::{auto::PlacementConfig, mesh::SupportPreset};

    use super::AutoPlacement;

    #[test]
    fn scaled_downward_face_keeps_overhang_contact_and_unit_normal() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(20.0)),
            1.0,
            0.0,
        );
        let mut mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 20.0),
                Vector3::new(0.0, 1.0, 20.0),
                Vector3::new(1.0, 0.0, 20.0),
            ],
            vec![[0, 1, 2]],
        );
        mesh.set_scale(Vector3::new(1.0, 1.0, 0.25));
        let canceled = AtomicBool::new(false);

        let faces = placement.overhanging_faces(&mesh, &canceled);
        assert_eq!(faces.len(), 1);
        assert!((faces[0].1.norm() - 1.0).abs() < 1e-6);
        let contacts = placement.place_face_supports(&mesh, &faces, &canceled);
        assert!(!contacts.is_empty());
        assert!(contacts.iter().all(|contact| {
            (contact.normal.norm() - 1.0).abs() < 1e-6 && contact.normal.z < 0.0
        }));
    }

    #[test]
    fn default_face_sampling_covers_a_thirty_millimeter_overhang() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(100.0)),
            1.0,
            0.0,
        );
        let mesh = Mesh::new(
            vec![
                Vector3::new(-15.0, -15.0, 10.0),
                Vector3::new(-15.0, 15.0, 10.0),
                Vector3::new(15.0, -15.0, 10.0),
                Vector3::new(15.0, 15.0, 10.0),
            ],
            vec![[0, 1, 2], [2, 1, 3]],
        );
        let canceled = AtomicBool::new(false);
        let faces = placement.overhanging_faces(&mesh, &canceled);
        assert_eq!(faces.len(), 2);
        let contacts = placement.place_face_supports(&mesh, &faces, &canceled);
        assert!(
            contacts.len() >= 16,
            "only {} face contacts",
            contacts.len()
        );
    }

    #[test]
    fn point_contacts_consider_all_neighbors_on_an_open_fan() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(20.0)),
            1.0,
            0.0,
        );
        let mesh = |last_z| {
            Mesh::new(
                vec![
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(1.0, 0.0, 1.0),
                    Vector3::new(0.0, 1.0, 1.0),
                    Vector3::new(-1.0, 0.0, last_z),
                ],
                vec![[0, 2, 1], [0, 3, 2]],
            )
        };
        let canceled = AtomicBool::new(false);

        let low_point = placement.place_point_supports(&mesh(1.0), &canceled);
        assert!(
            low_point
                .iter()
                .any(|contact| contact.point == Vector3::zeros())
        );

        let not_low = placement.place_point_supports(&mesh(-1.0), &canceled);
        assert!(
            !not_low
                .iter()
                .any(|contact| contact.point == Vector3::zeros())
        );
    }

    #[test]
    fn edge_placement_terminates_on_a_non_manifold_edge() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(20.0)),
            1.0,
            0.0,
        );
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(1.0, 0.0, 1.0),
                Vector3::new(0.0, 1.0, 1.0),
                Vector3::new(-1.0, 0.0, 1.0),
                Vector3::new(0.0, -1.0, 1.0),
            ],
            vec![[0, 2, 1], [0, 3, 2], [0, 2, 4]],
        );
        let topology = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let overhangs = [(0, mesh.normal(0))];
        let canceled = AtomicBool::new(false);

        let runs = placement.overhanging_edges(&mesh, &topology, &overhangs, &canceled);
        assert!(runs.iter().any(|run| run.contains(&0)));
        let contacts = placement.place_edge_supports(&mesh, &topology, &overhangs, &canceled);
        assert!(
            contacts
                .iter()
                .all(|contact| contact.point.iter().all(|v| v.is_finite()))
        );
    }

    #[test]
    fn face_sampling_uses_model_bounds_and_clips_to_plate() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(20.0)),
            1.0,
            0.0,
        );
        let triangle = |x| {
            Mesh::new(
                vec![
                    Vector3::new(x, 0.0, 5.0),
                    Vector3::new(x, 1.0, 5.0),
                    Vector3::new(x + 1.0, 0.0, 5.0),
                ],
                vec![[0, 1, 2]],
            )
        };

        let on_plate = triangle(0.0);
        let canceled = AtomicBool::new(false);
        let contacts =
            placement.place_face_supports(&on_plate, &[(0, on_plate.normal(0))], &canceled);
        assert_eq!(contacts.len(), 1);
        assert!(contacts[0].point.x >= 0.0 && contacts[0].point.x <= 1.0);
        assert_eq!(contacts[0].point.z, 5.0);

        canceled.store(true, Ordering::Relaxed);
        assert!(
            placement
                .place_face_supports(&on_plate, &[(0, on_plate.normal(0))], &canceled)
                .is_empty()
        );
        canceled.store(false, Ordering::Relaxed);

        let off_plate = triangle(25.0);
        assert!(
            placement
                .place_face_supports(&off_plate, &[(0, off_plate.normal(0))], &canceled)
                .is_empty()
        );
    }
}
