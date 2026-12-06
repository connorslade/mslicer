use std::{collections::HashMap, f32::consts::PI, range::Range, time::Instant};

use common::{geometry::convex_hull, units::Milimeters};
use nalgebra::{Vector2, Vector3};
use slicer::geometry::mesh::{Mesh, MeshBuilder};
use tracing::info;

use crate::supports::{Support, SupportId};

pub type FaceMap = HashMap<SupportId, Range<u32>>;

#[derive(Clone, PartialEq)]
pub struct SupportPreset {
    pub radius: Milimeters,
    pub margin: Milimeters,

    pub tip_radius: Milimeters,
    pub tip_length: Milimeters,
}

pub fn build_supports<'a>(
    supports: impl Iterator<Item = &'a Support>,
    resolution: u32,
    raft_offset: f32,
    raft_height: f32,
) -> Option<(Mesh, FaceMap)> {
    let start = Instant::now();
    let mut builder = MeshBuilder::new();
    let mut raft_points = Vec::new();
    let mut map = HashMap::new();

    let resolution = resolution.max(4);
    let raft_height = raft_height.max(0.0);
    for support in supports {
        let (r, p) = (support.radius, resolution);
        let points = support.points;
        if !valid_support_geometry(&points, r, support.tip_radius) {
            continue;
        }

        let start = builder.next_face_idx();
        build_support_path(&mut builder, points, r, support.tip_radius, p, raft_height);
        append_foot_ring(&mut raft_points, points[2], r, p);

        let end = builder.next_face_idx();
        map.insert(support.id, Range::from(start..end));
    }

    if raft_height > 0.0 {
        build_raft(
            raft_offset.max(0.0),
            raft_height,
            &raft_points,
            &mut builder,
        );
    }
    (!builder.is_empty()).then(|| {
        let mesh = builder.build();
        let (faces, duration) = (mesh.face_count(), start.elapsed());
        info!("Generated support mesh with {faces} faces in {duration:?}");
        (mesh, map)
    })
}

pub fn build_support_preview<'a>(
    points: [Vector3<f32>; 3],
    radius: f32,
    tip_radius: f32,
    existing: impl Iterator<Item = &'a Support>,
    resolution: u32,
    raft_offset: f32,
    raft_height: f32,
) -> Option<Mesh> {
    if !valid_support_geometry(&points, radius, tip_radius) {
        return None;
    }

    let resolution = resolution.max(4);
    let raft_height = raft_height.max(0.0);
    let mut builder = MeshBuilder::new();
    let mut raft_points = Vec::new();
    build_support_path(
        &mut builder,
        points,
        radius,
        tip_radius,
        resolution,
        raft_height,
    );
    if raft_height > 0.0 {
        for support in existing {
            if valid_support_geometry(&support.points, support.radius, support.tip_radius) {
                append_foot_ring(
                    &mut raft_points,
                    support.points[2],
                    support.radius,
                    resolution,
                );
            }
        }
        append_foot_ring(&mut raft_points, points[2], radius, resolution);
        build_raft(
            raft_offset.max(0.0),
            raft_height,
            &raft_points,
            &mut builder,
        );
    }
    Some(builder.build())
}

fn valid_support_geometry(points: &[Vector3<f32>; 3], radius: f32, tip_radius: f32) -> bool {
    radius.is_finite()
        && radius > 0.0
        && tip_radius.is_finite()
        && tip_radius > 0.0
        && points
            .iter()
            .all(|point| point.iter().all(|value| value.is_finite()))
}

fn append_foot_ring(
    points: &mut Vec<Vector2<f32>>,
    middle: Vector3<f32>,
    radius: f32,
    resolution: u32,
) {
    for i in 0..(resolution * 2) {
        let angle = i as f32 / resolution as f32 * PI;
        let normal = Vector2::new(angle.cos(), angle.sin());
        points.push(middle.xy() + normal * radius);
    }
}

pub fn build_support_path(
    builder: &mut MeshBuilder,
    points: [Vector3<f32>; 3],
    radius: f32,
    tip_radius: f32,
    resolution: u32,
    foot_height: f32,
) {
    let resolution = resolution.max(4);
    let segments = [
        (points[0], points[1], tip_radius, radius),
        (points[1], points[2], radius, radius),
        (points[2], points[2].xy().push(foot_height), radius, radius),
    ];
    for (a, b, ar, br) in segments {
        if (a - b).norm_squared() > 1e-8 {
            builder.add_cylinder((a, b), (ar, br), resolution);
        }
    }
    builder.add_sphere(points[0], tip_radius, resolution);
    builder.add_sphere(points[1], radius, resolution);
    builder.add_sphere(points[2], radius, resolution);
}

pub fn build_raft(
    raft_offset: f32,
    raft_height: f32,
    points: &[Vector2<f32>],
    builder: &mut MeshBuilder,
) {
    let hull = convex_hull(points);
    if hull.len() < 3 || raft_height <= 0.0 {
        return;
    }

    let center = hull.iter().copied().sum::<Vector2<f32>>() / hull.len() as f32;
    let bottom_center = builder.add_vertex(center.push(0.0));
    let top_center = builder.add_vertex(center.push(raft_height));
    let mut rings = Vec::with_capacity(hull.len());
    for i in 0..hull.len() {
        let point = hull[i];
        let next = hull[(i + 1) % hull.len()];
        let prev = hull[(i + hull.len() - 1) % hull.len()];

        let edge_1 = next - point;
        let edge_2 = point - prev;
        let n1 = Vector2::new(edge_1.y, -edge_1.x).normalize();
        let n2 = Vector2::new(edge_2.y, -edge_2.x).normalize();
        let bisector = (n1 + n2).normalize();
        let miter = raft_offset / bisector.dot(&n1).max(0.25);
        let outer = point + bisector * miter;
        rings.push((
            builder.add_vertex(outer.push(0.0)),
            builder.add_vertex(outer.push(raft_height)),
        ));
    }

    for i in 0..rings.len() {
        let (bottom, top) = rings[i];
        let (next_bottom, next_top) = rings[(i + 1) % rings.len()];
        builder.add_face([bottom_center, next_bottom, bottom]);
        builder.add_face([top_center, top, next_top]);
        builder.add_face([bottom, next_bottom, top]);
        builder.add_face([top, next_bottom, next_top]);
    }
}

impl SupportPreset {
    pub const LIGHT: Self = Self {
        radius: Milimeters::new(0.4),
        margin: Milimeters::new(0.5),
        tip_radius: Milimeters::new(0.2),
        tip_length: Milimeters::new(2.0),
    };

    pub const MDEIUM: Self = Self {
        radius: Milimeters::new(0.6),
        margin: Milimeters::new(0.5),
        tip_radius: Milimeters::new(0.2),
        tip_length: Milimeters::new(2.0),
    };

    pub const HEAVY: Self = Self {
        radius: Milimeters::new(0.8),
        margin: Milimeters::new(0.5),
        tip_radius: Milimeters::new(0.2),
        tip_length: Milimeters::new(2.0),
    };
}

impl Default for SupportPreset {
    fn default() -> Self {
        Self::MDEIUM
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use common::{container::rle, slice::SliceConfig, units::Milimeters};
    use nalgebra::{Vector2, Vector3};
    use slicer::{
        geometry::{
            bounds::Bounds3D,
            mesh::{Mesh, MeshBuilder},
        },
        slicer::{Slicer, SlicerModel},
    };

    use super::{build_raft, build_support_preview, build_supports};
    use crate::supports::{Support, SupportId};

    fn assert_closed_outward_shells(mesh: &Mesh, faces: &[[u32; 3]]) {
        assert!(!faces.is_empty());
        let mut edges = HashMap::new();
        let mut vertex_owner = HashMap::new();
        let mut parents = (0..faces.len()).collect::<Vec<_>>();
        let mut face_volumes = Vec::with_capacity(faces.len());
        fn root(parents: &mut [usize], index: usize) -> usize {
            let mut index = index;
            while parents[index] != index {
                index = parents[index];
            }
            index
        }
        for (index, &[a, b, c]) in faces.iter().enumerate() {
            for vertex in [a, b, c] {
                if let Some(&other) = vertex_owner.get(&vertex) {
                    let a = root(&mut parents, index);
                    let b = root(&mut parents, other);
                    parents[a.max(b)] = a.min(b);
                } else {
                    vertex_owner.insert(vertex, index);
                }
            }
            let [a, b, c] = [a, b, c].map(|idx| mesh.vertices()[idx as usize]);
            assert!(
                [a, b, c]
                    .iter()
                    .all(|point| point.iter().all(|value| value.is_finite()))
            );
            assert!((b - a).cross(&(c - a)).norm_squared() > 1e-10);
            face_volumes.push(a.dot(&b.cross(&c)) / 6.0);
        }
        let mut shell_volumes = HashMap::<usize, f32>::new();
        for (index, volume) in face_volumes.into_iter().enumerate() {
            *shell_volumes.entry(root(&mut parents, index)).or_default() += volume;
        }
        assert!(shell_volumes.values().all(|&volume| volume > 0.0));
        for &[a, b, c] in faces {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                let key = (from.min(to), from.max(to));
                let entry = edges.entry(key).or_insert((0, 0));
                entry.0 += 1;
                entry.1 += if from < to { 1 } else { -1 };
            }
        }
        assert!(
            edges
                .values()
                .all(|&(count, orientation)| count == 2 && orientation == 0)
        );
    }

    #[test]
    fn supports_and_raft_appear_without_raster_defects() {
        let support = Support {
            id: SupportId::new(),
            points: [
                Vector3::new(16.0, 16.0, 4.0),
                Vector3::new(16.0, 16.0, 3.0),
                Vector3::new(16.0, 16.0, 2.0),
            ],
            tip_radius: 0.4,
            radius: 0.8,
        };
        let angled_support = Support {
            id: SupportId::new(),
            points: [
                Vector3::new(20.0, 16.0, 4.0),
                Vector3::new(19.5, 16.0, 3.0),
                Vector3::new(19.0, 16.0, 2.0),
            ],
            tip_radius: 0.4,
            radius: 0.8,
        };
        let (mesh, map) =
            build_supports([&support, &angled_support].into_iter(), 12, 0.5, 1.0).unwrap();
        let raft_start = map.values().map(|range| range.end).max().unwrap() as usize;
        assert_closed_outward_shells(&mesh, &mesh.faces()[..raft_start]);
        let mut config = SliceConfig::default();
        config.platform_resolution = Vector2::new(128, 128);
        config.platform_size = Vector3::new(32.0, 32.0, 10.0).map(Milimeters::new);
        config.slice_height = Milimeters::new(0.1);
        let slicer_model = || SlicerModel {
            bounds: Bounds3D::from_mesh(&mesh),
            mesh: mesh.clone(),
            exposure: 255,
        };

        let raster = Slicer::new(config.clone(), vec![slicer_model()]).slice_raster();
        assert!(raster[1].area > 0, "raft absent from raster layer");
        assert!(raster[25].area > 0, "post absent from raster layer");
        for i in 9..=10 {
            let lower = rle::decode_vec(&*raster[i].data);
            let upper = rle::decode_vec(&*raster[i + 1].data);
            assert!(
                lower
                    .iter()
                    .zip(upper.iter())
                    .any(|(&a, &b)| a > 0 && b > 0),
                "post has no pixel connection to the raft between layers {i} and {}",
                i + 1
            );
        }
        assert!(
            raster.iter().all(|layer| layer.defects == 0),
            "support or raft has raster scanline defects"
        );

        let vector = Slicer::new(config, vec![slicer_model()]).slice_vector();
        assert!(!vector[1].is_empty(), "raft absent from vector layer");
        assert!(!vector[25].is_empty(), "post absent from vector layer");
    }

    #[test]
    fn light_tip_overlaps_flat_and_sloped_models_in_raster_layers() {
        for slope in [0.0, 0.5] {
            let model = Mesh::new(
                vec![
                    Vector3::new(-2.0, -2.0, 4.0 - 2.0 * slope),
                    Vector3::new(-2.0, 2.0, 4.0 - 2.0 * slope),
                    Vector3::new(2.0, -2.0, 4.0 + 2.0 * slope),
                    Vector3::new(2.0, 2.0, 4.0 + 2.0 * slope),
                    Vector3::new(-2.0, -2.0, 6.0),
                    Vector3::new(-2.0, 2.0, 6.0),
                    Vector3::new(2.0, -2.0, 6.0),
                    Vector3::new(2.0, 2.0, 6.0),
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
            );
            let support = Support {
                id: SupportId::new(),
                points: [
                    Vector3::new(0.0, 0.0, 4.0),
                    Vector3::new(0.0, 0.0, 2.0),
                    Vector3::new(0.0, 0.0, 1.5),
                ],
                tip_radius: 0.2,
                radius: 0.4,
            };
            let (support_mesh, _) = build_supports([&support].into_iter(), 12, 0.5, 1.0).unwrap();
            let mut config = SliceConfig::default();
            config.platform_resolution = Vector2::new(320, 320);
            config.platform_size = Vector3::new(32.0, 32.0, 10.0).map(Milimeters::new);
            config.slice_height = Milimeters::new(0.1);
            let prepare = |mut mesh: Mesh| {
                // Match the application conversion from model millimeters to pixels.
                mesh.set_scale_unchecked(Vector3::new(10.0, 10.0, 1.0));
                mesh.set_position_unchecked(Vector3::new(160.0, 160.0, -0.05));
                mesh.update_transformation_matrix();
                SlicerModel {
                    bounds: Bounds3D::from_mesh(&mesh),
                    mesh,
                    exposure: 255,
                }
            };
            let model = prepare(model);
            let support = prepare(support_mesh);
            let model_only = SlicerModel {
                bounds: Bounds3D::from_mesh(&model.mesh),
                mesh: model.mesh.clone(),
                exposure: model.exposure,
            };
            let support_only = SlicerModel {
                bounds: Bounds3D::from_mesh(&support.mesh),
                mesh: support.mesh.clone(),
                exposure: support.exposure,
            };
            let model_layers = Slicer::new(config.clone(), vec![model_only]).slice_raster();
            let support_layers = Slicer::new(config.clone(), vec![support_only]).slice_raster();
            let combined_layers = Slicer::new(config, vec![model, support]).slice_raster();
            let contact_layers = 40..=41; // Slice planes at the underside and 0.1 mm inside.
            for i in contact_layers {
                let model_pixels = rle::decode_vec(&*model_layers[i].data);
                let support_pixels = rle::decode_vec(&*support_layers[i].data);
                let combined_pixels = rle::decode_vec(&*combined_layers[i].data);
                assert!(
                    model_pixels
                        .iter()
                        .zip(support_pixels.iter())
                        .any(|(&model, &support)| model > 0 && support > 0),
                    "light support tip has no sliced overlap with slope {slope} at layer {i}"
                );
                assert!(
                    model_pixels
                        .iter()
                        .zip(support_pixels.iter())
                        .zip(combined_pixels.iter())
                        .all(|((&model, &support), &combined)| {
                            (model == 0 && support == 0) || combined > 0
                        }),
                    "combined raster lost model or support pixels at layer {i}"
                );
                assert_eq!(combined_layers[i].defects, 0);
            }
        }
    }

    #[test]
    fn manual_preview_uses_final_strut_and_combined_raft() {
        let support_at = |x| Support {
            id: SupportId::new(),
            points: [
                Vector3::new(x, 0.0, 5.0),
                Vector3::new(x, 0.0, 4.0),
                Vector3::new(x, 0.0, 2.0),
            ],
            tip_radius: 0.2,
            radius: 0.6,
        };
        let existing = support_at(-4.0);
        let candidate = support_at(4.0);
        let preview = build_support_preview(
            candidate.points,
            candidate.radius,
            candidate.tip_radius,
            [&existing].into_iter(),
            12,
            0.5,
            1.0,
        )
        .unwrap();
        let (final_mesh, map) =
            build_supports([&existing, &candidate].into_iter(), 12, 0.5, 1.0).unwrap();
        let candidate_range = &map[&candidate.id];
        let candidate_faces = (candidate_range.end - candidate_range.start) as usize;
        let final_raft_start = map.values().map(|range| range.end).max().unwrap() as usize;
        assert_eq!(
            preview.face_count(),
            candidate_faces + final_mesh.face_count() - final_raft_start
        );
        let face_vertices =
            |mesh: &Mesh, face: &[u32; 3]| face.map(|index| mesh.vertices()[index as usize]);
        for (preview_face, final_face) in preview.faces()[..candidate_faces]
            .iter()
            .zip(&final_mesh.faces()[candidate_range.start as usize..candidate_range.end as usize])
        {
            assert_eq!(
                face_vertices(&preview, preview_face),
                face_vertices(&final_mesh, final_face)
            );
        }
        for (preview_face, final_face) in preview.faces()[candidate_faces..]
            .iter()
            .zip(&final_mesh.faces()[final_raft_start..])
        {
            assert_eq!(
                face_vertices(&preview, preview_face),
                face_vertices(&final_mesh, final_face)
            );
        }
    }

    #[test]
    fn raft_shell_is_closed_for_single_overlapping_and_sharp_footprints() {
        let square = [
            Vector2::new(-1.0, -1.0),
            Vector2::new(1.0, -1.0),
            Vector2::new(1.0, 1.0),
            Vector2::new(-1.0, 1.0),
        ];
        let cases = [
            square.to_vec(),
            [square.as_slice(), square.as_slice()].concat(),
            vec![
                Vector2::new(-1.0, -1.0),
                Vector2::new(1.0, -1.0),
                Vector2::new(0.0, 10.0),
            ],
        ];
        for points in cases {
            let mut builder = MeshBuilder::new();
            build_raft(0.5, 1.0, &points, &mut builder);
            let mesh = builder.build();
            assert_closed_outward_shells(&mesh, mesh.faces());
        }
    }

    #[test]
    fn generated_foot_rings_make_closed_rafts_inside_the_plate() {
        let support_at = |x, y| Support {
            id: SupportId::new(),
            points: [
                Vector3::new(x, y, 5.0),
                Vector3::new(x, y, 4.0),
                Vector3::new(x, y, 2.0),
            ],
            tip_radius: 0.2,
            radius: 0.5,
        };
        let supports = [support_at(7.4, 0.0), support_at(-7.4, 1.0)];
        for count in [1, 2] {
            let (mesh, map) = build_supports(supports[..count].iter(), 12, 0.5, 1.0).unwrap();
            let raft_start = map.values().map(|range| range.end).max().unwrap() as usize;
            assert_closed_outward_shells(&mesh, &mesh.faces()[..raft_start]);
            let raft_faces = &mesh.faces()[raft_start..];
            assert_closed_outward_shells(&mesh, raft_faces);
            for face in raft_faces {
                for &index in face {
                    let vertex = mesh.vertices()[index as usize];
                    assert!(vertex.x.abs() <= 10.0 && vertex.y.abs() <= 10.0);
                    assert!((0.0..=1.0).contains(&vertex.z));
                }
            }
        }
    }
}
