use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::atomic::{AtomicBool, Ordering},
};

use common::container::ArrayCluster;
use nalgebra::{Vector2, Vector3};
use slicer::geometry::{
    Ray,
    mesh::{HalfEdgeMesh, Mesh},
    primitive,
    triangle::triangle_intersection,
};

use crate::supports::auto::{AutoPlacement, quazirandom::quazirandom_rect_2d};

pub struct SupportPlacement {
    pub point: Vector3<f32>,
    pub normal: Vector3<f32>,
}

struct SharpEdge {
    vertices: [u32; 2],
    normal: Vector3<f32>,
}

fn world_normal(mesh: &Mesh, face: usize) -> Option<Vector3<f32>> {
    let normal = mesh.transform_normal(&mesh.normal(face));
    normal
        .try_normalize(1e-6)
        .filter(|normal| normal.iter().all(|component| component.is_finite()))
}

fn connected_overhangs(
    mesh: &Mesh,
    overhangs: &[(usize, Vector3<f32>)],
    canceled: &AtomicBool,
) -> Vec<Vec<(usize, Vector3<f32>)>> {
    fn root(parents: &mut [usize], index: usize) -> usize {
        let mut current = index;
        while parents[current] != current {
            current = parents[current];
        }
        let root = current;
        let mut current = index;
        while parents[current] != current {
            let next = parents[current];
            parents[current] = root;
            current = next;
        }
        root
    }

    let mut parents = (0..overhangs.len()).collect::<Vec<_>>();
    let mut owners = HashMap::new();
    for (index, &(face, _)) in overhangs.iter().enumerate() {
        if canceled.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let vertices = mesh.face(face);
        for edge in 0..3 {
            let a = vertices[edge];
            let b = vertices[(edge + 1) % 3];
            let edge = (a.min(b), a.max(b));
            if let Some(&other) = owners.get(&edge) {
                let a = root(&mut parents, index);
                let b = root(&mut parents, other);
                parents[a.max(b)] = a.min(b);
            } else {
                owners.insert(edge, index);
            }
        }
    }

    let mut regions = BTreeMap::<usize, Vec<_>>::new();
    for (index, &overhang) in overhangs.iter().enumerate() {
        if canceled.load(Ordering::Relaxed) {
            return Vec::new();
        }
        regions
            .entry(root(&mut parents, index))
            .or_default()
            .push(overhang);
    }
    regions.into_values().collect()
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

        for edge in self.sharp_edges(mesh, half_edge, overhangs, canceled) {
            cluster.union(edge.vertices[0], edge.vertices[1]);
        }

        cluster.clusters().collect()
    }

    fn sharp_edges(
        &self,
        mesh: &Mesh,
        half_edge: &HalfEdgeMesh,
        overhangs: &[(usize, Vector3<f32>)],
        canceled: &AtomicBool,
    ) -> Vec<SharpEdge> {
        let mut edges = BTreeMap::new();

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
                    let Some(normal) = (*normal + neighbor_normal).try_normalize(1e-6) else {
                        continue;
                    };
                    let vertices = [edge.origin_vertex, edge.vertex];
                    let key = (vertices[0].min(vertices[1]), vertices[0].max(vertices[1]));
                    edges.entry(key).or_insert(SharpEdge { vertices, normal });
                }
            }
        }

        edges.into_values().collect()
    }

    pub fn place_face_supports(
        &self,
        mesh: &Mesh,
        overhangs: &[(usize, Vector3<f32>)],
        canceled: &AtomicBool,
    ) -> Vec<SupportPlacement> {
        let mut out = Vec::new();
        let bed_size = self.bed_size.xy().map(|x| x.raw());
        let ray_direction = mesh.inv_transform_normal(&Vector3::z());
        for region in connected_overhangs(mesh, overhangs, canceled) {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            let mut min = Vector2::repeat(f32::INFINITY);
            let mut max = Vector2::repeat(f32::NEG_INFINITY);
            let mut fallback = None;
            let mut cell_fallbacks = BTreeMap::<(i32, i32), Vec<SupportPlacement>>::new();
            let spacing = self.placement.face_support_spacing;
            let cell_for = |point: Vector3<f32>| {
                (
                    (point.x / spacing).floor() as i32,
                    (point.y / spacing).floor() as i32,
                )
            };
            let mut faces = Vec::with_capacity(region.len());
            for &(idx, normal) in &region {
                if canceled.load(Ordering::Relaxed) {
                    break;
                }
                let verts = mesh.face_verts(idx);
                let mut face_min = Vector2::repeat(f32::INFINITY);
                let mut face_max = Vector2::repeat(f32::NEG_INFINITY);
                for vertex in verts {
                    face_min = face_min.zip_map(&vertex.xy(), f32::min);
                    face_max = face_max.zip_map(&vertex.xy(), f32::max);
                }
                min = min.zip_map(&face_min, f32::min);
                max = max.zip_map(&face_max, f32::max);
                faces.push((idx, normal, face_min, face_max));
                let center = (verts[0] + verts[1] + verts[2]) / 3.0;
                if center.xy().iter().all(|v| v.is_finite())
                    && center.x.abs() <= bed_size.x / 2.0
                    && center.y.abs() <= bed_size.y / 2.0
                {
                    let candidate = SupportPlacement {
                        point: center,
                        normal,
                    };
                    if fallback
                        .as_ref()
                        .is_none_or(|best: &SupportPlacement| center.z < best.point.z)
                    {
                        fallback = Some(SupportPlacement {
                            point: center,
                            normal,
                        });
                    }
                    if spacing.is_finite() && spacing > 0.0 {
                        let cell = cell_for(center);
                        cell_fallbacks.entry(cell).or_default().push(candidate);
                    }
                }
            }
            min = min.zip_map(&(-bed_size / 2.0), f32::max);
            max = max.zip_map(&(bed_size / 2.0), f32::min);
            let size = max - min;
            if !size.iter().all(|v| v.is_finite() && *v > 0.0) {
                continue;
            }

            let start = out.len();
            // Sweep samples across X so each one only checks triangles whose
            // projected bounds can contain it. Dense spacing otherwise checks
            // every triangle for every sample in a connected overhang.
            faces.sort_by(|a, b| a.2.x.total_cmp(&b.2.x));
            let mut samples = Vec::new();
            for pos in quazirandom_rect_2d(size, spacing) {
                if canceled.load(Ordering::Relaxed) {
                    break;
                }
                samples.push(pos + min);
            }
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            samples.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut next_face = 0;
            let mut active_faces = Vec::new();
            for pos in samples {
                if canceled.load(Ordering::Relaxed) {
                    break;
                }
                while next_face < faces.len() && faces[next_face].2.x <= pos.x {
                    active_faces.push(next_face);
                    next_face += 1;
                }
                active_faces.retain(|&index| faces[index].3.x >= pos.x);
                let ray = Ray {
                    origin: mesh.inv_transform(&pos.push(0.0)),
                    direction: ray_direction,
                };
                for &index in &active_faces {
                    if canceled.load(Ordering::Relaxed) {
                        break;
                    }
                    let (idx, normal, face_min, face_max) = faces[index];
                    if pos.y < face_min.y || pos.y > face_max.y {
                        continue;
                    }
                    let face = (mesh.face_verts_raw(idx), mesh.normal(idx));
                    if let Some(mut intersection) =
                        triangle_intersection::<primitive::Ray>(face, ray)
                    {
                        intersection.1 = mesh.transform(&intersection.1);
                        out.push(SupportPlacement {
                            point: intersection.1,
                            normal,
                        });
                    }
                }
            }
            if !canceled.load(Ordering::Relaxed) {
                if spacing.is_finite() && spacing > 0.0 {
                    let covered_distance = spacing * 0.5;
                    let covered_distance_sq = covered_distance.powi(2);
                    let cover_cell = |point: Vector2<f32>| {
                        (
                            (point.x / covered_distance).floor() as i32,
                            (point.y / covered_distance).floor() as i32,
                        )
                    };
                    let mut covered = HashMap::<(i32, i32), Vec<Vector2<f32>>>::new();
                    for contact in &out[start..] {
                        covered
                            .entry(cover_cell(contact.point.xy()))
                            .or_default()
                            .push(contact.point.xy());
                    }
                    'fallbacks: for contacts in cell_fallbacks.into_values() {
                        for contact in contacts {
                            if canceled.load(Ordering::Relaxed) {
                                break 'fallbacks;
                            }
                            let point = contact.point.xy();
                            let (x, y) = cover_cell(point);
                            let nearby = (-1..=1).any(|dx| {
                                (-1..=1).any(|dy| {
                                    covered.get(&(x + dx, y + dy)).is_some_and(|points| {
                                        points.iter().any(|placed| {
                                            (*placed - point).norm_squared() < covered_distance_sq
                                        })
                                    })
                                })
                            });
                            if !nearby {
                                covered.entry((x, y)).or_default().push(point);
                                out.push(contact);
                            }
                        }
                    }
                } else if out.len() == start
                    && let Some(fallback) = fallback
                {
                    out.push(fallback);
                }
            }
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
        let edges = self.sharp_edges(mesh, half_edge, overhangs, canceled);
        let mut adjacency = HashMap::<u32, Vec<usize>>::new();
        for (index, edge) in edges.iter().enumerate() {
            if canceled.load(Ordering::Relaxed) {
                return Vec::new();
            }
            for vertex in edge.vertices {
                adjacency.entry(vertex).or_default().push(index);
            }
        }

        let mut out = Vec::new();
        let mut seen = HashSet::new();
        'edges: for (index, edge) in edges.iter().enumerate() {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            if seen.contains(&index) {
                continue;
            }
            let mut stack = vec![(edge.vertices[0], 0.0_f32)];

            while let Some((vertex, t)) = stack.pop() {
                if canceled.load(Ordering::Relaxed) {
                    break 'edges;
                }
                if let Some(incident) = adjacency.get(&vertex) {
                    for &edge_index in incident {
                        if !seen.insert(edge_index) {
                            continue;
                        }
                        let edge = &edges[edge_index];
                        let other = if edge.vertices[0] == vertex {
                            edge.vertices[1]
                        } else {
                            edge.vertices[0]
                        };
                        let a = mesh.transform(&mesh.vertices()[vertex as usize]);
                        let b = mesh.transform(&mesh.vertices()[other as usize]);
                        let vector = b - a;
                        let len = vector.magnitude();
                        if len <= 1e-6 {
                            stack.push((other, t));
                            continue;
                        }

                        let unit = vector / len;
                        let mut next_t = t.max(0.0);
                        while next_t < len {
                            if canceled.load(Ordering::Relaxed) {
                                break 'edges;
                            }
                            out.push(SupportPlacement {
                                point: a + unit * next_t,
                                normal: edge.normal,
                            });
                            next_t += self.placement.edge_support_spacing.max(0.1);
                        }
                        stack.push((other, next_t - len));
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
    use std::{
        collections::HashSet,
        sync::atomic::{AtomicBool, Ordering},
    };

    use common::units::Milimeters;
    use nalgebra::{Vector2, Vector3};
    use slicer::geometry::mesh::{HalfEdgeMesh, Mesh};

    use crate::supports::{
        auto::{PlacementConfig, quazirandom::quazirandom_rect_2d},
        mesh::SupportPreset,
    };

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
    fn dense_sampling_covers_each_cell_on_a_tessellated_overhang() {
        let mut config = PlacementConfig::default();
        config.face_support_spacing = 0.25;
        let placement = AutoPlacement::new(
            config,
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(30.0)),
            1.0,
            0.0,
        );
        let mut vertices = Vec::new();
        for y in 0..=10 {
            for x in 0..=10 {
                vertices.push(Vector3::new(x as f32, y as f32, 5.0));
            }
        }
        let mut faces = Vec::new();
        for y in 0..10 {
            for x in 0..10 {
                let a = y * 11 + x;
                let b = a + 11;
                let c = a + 1;
                let d = b + 1;
                faces.extend([[a, b, c], [c, b, d]]);
            }
        }
        let mesh = Mesh::new(vertices, faces);
        let canceled = AtomicBool::new(false);
        let overhangs = placement.overhanging_faces(&mesh, &canceled);
        assert_eq!(overhangs.len(), 200);
        let contacts = placement.place_face_supports(&mesh, &overhangs, &canceled);
        let xy = |point: Vector2<f32>| {
            (
                (point.x * 1000.0).round() as i32,
                (point.y * 1000.0).round() as i32,
            )
        };
        let covered = contacts
            .iter()
            .map(|contact| xy(contact.point.xy()))
            .collect::<HashSet<_>>();
        for sample in quazirandom_rect_2d(Vector2::repeat(10.0), 0.25) {
            assert!(
                covered.contains(&xy(sample)),
                "missing sample at {sample:?}"
            );
        }
    }

    #[test]
    fn face_sampling_covers_a_long_thin_overhang() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(100.0)),
            1.0,
            0.0,
        );
        let mesh = Mesh::new(
            vec![
                Vector3::new(-15.0, -1.0, 10.0),
                Vector3::new(-15.0, 1.0, 10.0),
                Vector3::new(15.0, -1.0, 10.0),
                Vector3::new(15.0, 1.0, 10.0),
            ],
            vec![[0, 1, 2], [2, 1, 3]],
        );
        let canceled = AtomicBool::new(false);
        let faces = placement.overhanging_faces(&mesh, &canceled);
        let contacts = placement.place_face_supports(&mesh, &faces, &canceled);
        assert!(contacts.len() >= 5, "only {} face contacts", contacts.len());
        for cell in 0..5 {
            let start = -15.0 + cell as f32 * 6.0;
            assert!(
                contacts
                    .iter()
                    .any(|contact| (start..start + 6.0).contains(&contact.point.x)),
                "no contact in cell {cell}"
            );
        }
    }

    #[test]
    fn default_angle_includes_a_forty_five_degree_overhang() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(100.0)),
            1.0,
            0.0,
        );
        let mut mesh = Mesh::new(
            vec![
                Vector3::new(-5.0, -5.0, 0.0),
                Vector3::new(-5.0, 5.0, 0.0),
                Vector3::new(5.0, -5.0, 0.0),
            ],
            vec![[0, 1, 2]],
        );
        mesh.set_rotation(Vector3::new(std::f32::consts::FRAC_PI_4, 0.0, 0.0));
        mesh.set_position(Vector3::new(0.0, 0.0, 10.0));

        let canceled = AtomicBool::new(false);
        assert_eq!(placement.overhanging_faces(&mesh, &canceled).len(), 1);
    }

    #[test]
    fn disconnected_overhangs_each_get_a_face_contact() {
        let mut config = PlacementConfig::default();
        config.face_support_spacing = 50.0;
        let placement = AutoPlacement::new(
            config,
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(100.0)),
            1.0,
            0.0,
        );
        let mesh = Mesh::new(
            vec![
                Vector3::new(-11.0, -1.0, 10.0),
                Vector3::new(-11.0, 1.0, 10.0),
                Vector3::new(-9.0, -1.0, 10.0),
                Vector3::new(9.0, -1.0, 10.0),
                Vector3::new(9.0, 1.0, 10.0),
                Vector3::new(11.0, -1.0, 10.0),
            ],
            vec![[0, 1, 2], [3, 4, 5]],
        );
        let canceled = AtomicBool::new(false);
        let faces = placement.overhanging_faces(&mesh, &canceled);
        let contacts = placement.place_face_supports(&mesh, &faces, &canceled);
        assert_eq!(contacts.len(), 2);
        assert!(contacts.iter().any(|contact| contact.point.x < -9.0));
        assert!(contacts.iter().any(|contact| contact.point.x > 9.0));
    }

    #[test]
    fn overhangs_touching_only_at_a_vertex_get_separate_samples() {
        let mut config = PlacementConfig::default();
        config.face_support_spacing = 50.0;
        let placement = AutoPlacement::new(
            config,
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(100.0)),
            1.0,
            0.0,
        );
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 10.0),
                Vector3::new(10.0, 2.0, 10.0),
                Vector3::new(10.0, -2.0, 10.0),
                Vector3::new(-10.0, -2.0, 10.0),
                Vector3::new(-10.0, 2.0, 10.0),
            ],
            vec![[0, 1, 2], [0, 3, 4]],
        );
        let canceled = AtomicBool::new(false);
        let faces = placement.overhanging_faces(&mesh, &canceled);
        let contacts = placement.place_face_supports(&mesh, &faces, &canceled);
        assert!(contacts.iter().any(|contact| contact.point.x > 2.0));
        assert!(contacts.iter().any(|contact| contact.point.x < -2.0));
    }

    #[test]
    fn narrow_ring_gets_contacts_around_its_hole() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(100.0)),
            1.0,
            0.0,
        );
        let mut vertices = Vec::new();
        for radius in [20.0, 19.0] {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                vertices.push(Vector3::new(x * radius, y * radius, 10.0));
            }
        }
        let mut faces = Vec::new();
        for side in 0..4 {
            let next = (side + 1) % 4;
            faces.push([side, side + 4, next + 4]);
            faces.push([side, next + 4, next]);
        }
        let mesh = Mesh::new(vertices, faces);
        let canceled = AtomicBool::new(false);
        let overhangs = placement.overhanging_faces(&mesh, &canceled);
        let contacts = placement.place_face_supports(&mesh, &overhangs, &canceled);
        assert!(contacts.iter().any(|contact| contact.point.x < -18.0));
        assert!(contacts.iter().any(|contact| contact.point.x > 18.0));
        assert!(contacts.iter().any(|contact| contact.point.y < -18.0));
        assert!(contacts.iter().any(|contact| contact.point.y > 18.0));
    }

    #[test]
    fn connected_overhang_keeps_separated_fallbacks_in_one_cell() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(20.0)),
            1.0,
            0.0,
        );
        // The three downward faces share edges. Their 6 x 2 mm bounds produce
        // one grid sample at (3, 1), which falls outside all three faces.
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 10.0),
                Vector3::new(0.0, 2.0, 10.0),
                Vector3::new(1.0, 0.1, 10.0),
                Vector3::new(4.0, 0.1, 10.0),
                Vector3::new(6.0, 2.0, 10.0),
            ],
            vec![[0, 1, 2], [1, 3, 2], [2, 4, 3]],
        );
        let canceled = AtomicBool::new(false);
        let overhangs = placement.overhanging_faces(&mesh, &canceled);
        let contacts = placement.place_face_supports(&mesh, &overhangs, &canceled);
        assert!(contacts.iter().any(|contact| contact.point.x < 1.0));
        assert!(contacts.iter().any(|contact| contact.point.x > 3.5));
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
    fn sharp_edge_on_open_fan_gets_a_contact() {
        let placement = AutoPlacement::new(
            PlacementConfig::default(),
            SupportPreset::default(),
            Vector3::repeat(Milimeters::new(20.0)),
            1.0,
            0.0,
        );
        let mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 5.0),
                Vector3::new(6.0, 0.0, 5.0),
                Vector3::new(0.0, 6.0, 5.0),
                Vector3::new(0.0, 0.0, 10.0),
            ],
            vec![[0, 1, 3], [0, 2, 1]],
        );
        let topology = HalfEdgeMesh::build_from_mesh(mesh.inner());
        let canceled = AtomicBool::new(false);
        let overhangs = placement.overhanging_faces(&mesh, &canceled);

        let contacts = placement.place_edge_supports(&mesh, &topology, &overhangs, &canceled);
        assert!(contacts.iter().any(|contact| contact.point.y == 0.0));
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
