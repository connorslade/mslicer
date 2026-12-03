//! References:
//! - [The Unreasonable Effectiveness of Quasirandom Sequences](https://extremelearning.com.au/unreasonable-effectiveness-of-quasirandom-sequences/)
//! - [weyl sequence](https://www.shadertoy.com/view/4dtBWH)

use nalgebra::Vector2;

const PLASTIC_RATIO: f32 = 1.324_718;
const A1: f32 = PLASTIC_RATIO.recip();
const A2: f32 = (PLASTIC_RATIO * PLASTIC_RATIO).recip();

// Output range: [0,1)
pub fn quazirandom_2d(i: usize) -> Vector2<f32> {
    Vector2::new(A1, A2).map(|a| (0.5 + i as f32 * a).fract())
}

// Output range: ⟨[0, width), [0, height)⟩
pub fn quazirandom_rect_2d(size: Vector2<f32>, spacing: f32) -> impl Iterator<Item = Vector2<f32>> {
    let (columns, rows) = if spacing.is_finite()
        && spacing > 0.0
        && size.iter().all(|value| value.is_finite() && *value > 0.0)
    {
        (
            (size.x / spacing).ceil().max(1.0) as usize,
            (size.y / spacing).ceil().max(1.0) as usize,
        )
    } else {
        (0, 0)
    };
    let cell = Vector2::new(size.x / columns.max(1) as f32, size.y / rows.max(1) as f32);

    (0..columns.saturating_mul(rows)).map(move |i| {
        let x = i % columns;
        let y = i / columns;
        // Keep one sample in every cell, with a small deterministic jitter.
        let jitter = if columns == 1 && rows == 1 {
            Vector2::zeros()
        } else {
            (quazirandom_2d(i + 1) - Vector2::repeat(0.5)) * 0.5
        };
        Vector2::new(x as f32 + 0.5 + jitter.x, y as f32 + 0.5 + jitter.y).component_mul(&cell)
    })
}

#[cfg(test)]
mod tests {
    use nalgebra::Vector2;

    use super::quazirandom_rect_2d;

    #[test]
    fn narrow_rectangle_gets_a_face_sample_when_budget_is_one() {
        let size = Vector2::new(20.0, 2.0);
        let points = quazirandom_rect_2d(size, 50.0).collect::<Vec<_>>();
        assert_eq!(points, vec![Vector2::new(10.0, 1.0)]);
    }

    #[test]
    fn thin_rectangle_gets_samples_along_its_length() {
        let points = quazirandom_rect_2d(Vector2::new(30.0, 2.0), 6.0).collect::<Vec<_>>();
        assert_eq!(points.len(), 5);
        for (cell, point) in points.iter().enumerate() {
            assert!((cell as f32 * 6.0..(cell + 1) as f32 * 6.0).contains(&point.x));
            assert!((0.0..2.0).contains(&point.y));
        }
    }
}
