use nalgebra::Vector2;
use slicer::slicer::vector::VectorLayer;
use svg::{Document, node::element};

pub fn grid(size: Vector2<f32>, layers: &[VectorLayer]) -> String {
    let sides = layers.len().isqrt() + 1;
    let view = size * sides as f32;

    let mut svg = Document::new()
        .set("viewBox", (0, 0, view.x, view.y))
        .set("width", format!("{}mm", view.x))
        .set("height", format!("{}mm", view.y));

    let offset = size / 2.0;
    for (idx, layer) in layers.iter().enumerate() {
        let position = Vector2::new(idx % sides, idx / sides)
            .map(|x| x as f32)
            .component_mul(&size);
        svg = svg.add(rectangle(position, size));

        for polygon in layer.iter() {
            let points = (polygon.iter())
                .map(|p| p + position + offset)
                .map(|p| (p.x, p.y))
                .collect::<Vec<_>>();
            let poly = element::Polygon::new()
                .set("points", points)
                .set("fill", "none")
                .set("stroke", "black")
                .set("stroke-width", "0.1");
            svg = svg.add(poly);
        }
    }

    svg.to_string()
}

fn rectangle(position: Vector2<f32>, size: Vector2<f32>) -> element::Rectangle {
    element::Rectangle::new()
        .set("x", position.x)
        .set("y", position.y)
        .set("width", size.x)
        .set("height", size.y)
        .set("fill", "none")
        .set("stroke", "gray")
        .set("stroke-width", "0.1")
}
