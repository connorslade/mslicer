use std::{collections::HashSet, sync::Arc};

use common::{serde::Serializer, units::Milimeter};
use nalgebra::Vector2;
use ordered_float::OrderedFloat;
use rayon::iter::{IntoParallelIterator, ParallelIterator};
use svg::{Document, node::element};

use crate::{
    geometry::partitioning::Segments1D,
    slicer::{SEGMENT_LAYERS, Slicer},
};

/// Loop of points (endpoints are the same)
pub type Polygon = Vec<Vector2<f32>>;
/// Collection of polygons
pub type VectorLayer = Vec<Polygon>;

pub struct SvgFile {
    layers: Arc<Vec<VectorLayer>>,
    area: Vector2<u32>,
}

impl Slicer {
    pub fn slice_vector(&self) -> Vec<VectorLayer> {
        let segments = (self.models.iter())
            .map(|x| Segments1D::from_mesh(&x.mesh, &x.bounds, SEGMENT_LAYERS))
            .collect::<Vec<_>>();

        let layers = (0..self.layers)
            .into_par_iter()
            .inspect(|_| self.progress.add_complete(1))
            .map(|layer| {
                let height = layer as f32 * self.slice_config.slice_height.get::<Milimeter>();

                let segments = (self.models.iter().enumerate())
                    .flat_map(|(idx, model)| segments[idx].intersect_plane(&model.mesh, height))
                    .flat_map(|x| x.0)
                    .map(|x| x.xy())
                    .collect::<Vec<_>>();

                join_segments(&segments)
            })
            .collect::<Vec<_>>();

        self.progress.set_finished();
        layers
    }
}

// this can be made more efficient with some kinda spacial partitioning system
// (it's currently like n²), but it's like whatever. its fast enough for what
// i'm doing.
//
// actually i think matching points should be bit exact, so no need for any of this
fn join_segments(segments_raw: &[Vector2<f32>]) -> Vec<Vec<Vector2<f32>>> {
    const DISTANCE_CUTOFF: f32 = 0.5;

    let mut segments = HashSet::new();
    for [a, b] in segments_raw.as_chunks::<2>().0 {
        segments.insert((a.map(OrderedFloat), b.map(OrderedFloat)));
    }

    let mut polygons = Vec::new();
    while let Some(&start) = segments.iter().next() {
        let idx = polygons.len();
        polygons.push(Vec::new());

        let mut last = start.1;
        while let Some((x @ (a, b), [a_dist, b_dist])) = segments
            .iter()
            .map(|x @ (a, b)| (x, [a, b].map(|x| (last - x).map(|x| *x).magnitude())))
            .min_by_key(|(_, [a, b])| OrderedFloat(a.min(*b)))
        {
            let next = if a_dist < b_dist { b } else { a };
            if *next == start.1 || (a_dist > DISTANCE_CUTOFF && b_dist > DISTANCE_CUTOFF) {
                segments.remove(&{ *x });
                break;
            }

            polygons[idx].push(next.map(|x| *x));
            last = *next;
            segments.remove(&{ *x });
        }
    }

    polygons
}

impl SvgFile {
    pub fn new(area: Vector2<u32>, layers: Arc<Vec<VectorLayer>>) -> Self {
        Self { layers, area }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        let sides = self.layers.len().isqrt() + 1;
        let (width, height) = (self.area.x as f32, self.area.y as f32);
        let size = (width * sides as f32, height * sides as f32);

        let mut svg = Document::new()
            .set("viewBox", (0, 0, size.0, size.1))
            .set("width", format!("{}mm", size.0))
            .set("height", format!("{}mm", size.1));

        for (idx, layer) in self.layers.iter().enumerate() {
            let (x, y) = (idx % sides, idx / sides);
            let offset = Vector2::new(x as f32 * width, y as f32 * height);

            svg = svg.add(
                element::Rectangle::new()
                    .set("x", offset.x)
                    .set("y", offset.y)
                    .set("width", width)
                    .set("height", height)
                    .set("fill", "none")
                    .set("stroke", "gray")
                    .set("stroke-width", "0.1"),
            );

            for polygon in layer.iter() {
                let points = polygon
                    .iter()
                    .map(|x| x + offset)
                    .map(|x| (x.x, x.y))
                    .collect::<Vec<_>>();
                let poly = element::Polygon::new()
                    .set("points", points)
                    .set("fill", "none")
                    .set("stroke", "black")
                    .set("stroke-width", "0.1");
                svg = svg.add(poly);
            }
        }

        ser.write_bytes(svg.to_string().as_bytes());
    }

    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }
}
