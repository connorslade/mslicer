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
    let scale = size.x.max(size.y);
    let count = if spacing.is_finite() && spacing > 0.0 {
        ((scale / spacing).powi(2) as usize).max(1)
    } else {
        0
    };

    (0..count).filter_map(move |i| {
        let point = if i == 0 {
            size / 2.0
        } else {
            quazirandom_2d(i) * scale
        };
        (point.x < size.x && point.y < size.y).then_some(point)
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
}
