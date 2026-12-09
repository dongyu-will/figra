use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::simplify::SimplifyShape;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PolygonWithHoles2d {
    pub(crate) outer: Vec<[f64; 2]>,
    pub(crate) holes: Vec<Vec<[f64; 2]>>,
}

/// Signed polygon area (positive for CCW, negative for CW).
pub(crate) fn signed_area_2d(ring: &[[f64; 2]]) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let mut acc = 0.0;
    let n = ring.len();
    for i in 0..n {
        let p = ring[i];
        let q = ring[(i + 1) % n];
        acc += p[0] * q[1] - q[0] * p[1];
    }
    0.5 * acc
}

fn bounds_span_2d<'a>(rings: impl IntoIterator<Item = &'a [[f64; 2]]>) -> Option<f64> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0usize;
    for ring in rings {
        for &p in ring {
            if p[0].is_finite() && p[1].is_finite() {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_y = min_y.min(p[1]);
                max_y = max_y.max(p[1]);
                count += 1;
            }
        }
    }
    if count < 3 {
        return None;
    }
    let span = (max_x - min_x).max(max_y - min_y);
    (span.is_finite() && span > 0.0).then_some(span)
}

fn near_eq_2d(a: [f64; 2], b: [f64; 2], eps: f64) -> bool {
    (a[0] - b[0]).abs() < eps && (a[1] - b[1]).abs() < eps
}

fn clean_ring_indices(ring: &[[f64; 2]], eps: f64) -> Vec<usize> {
    let mut indices = Vec::with_capacity(ring.len());
    for (idx, &p) in ring.iter().enumerate() {
        if !p[0].is_finite() || !p[1].is_finite() {
            continue;
        }
        if let Some(&last_idx) = indices.last()
            && near_eq_2d(ring[last_idx], p, eps)
        {
            continue;
        }
        indices.push(idx);
    }
    if indices.len() >= 2 && near_eq_2d(ring[indices[0]], ring[*indices.last().unwrap()], eps) {
        indices.pop();
    }
    indices
}

fn clean_ring_points(ring: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    clean_ring_indices(ring, eps)
        .into_iter()
        .map(|i| ring[i])
        .collect()
}

/// Triangulates a simple (possibly concave) 2D polygon into local vertex index triples.
pub(crate) fn triangulate_polygon_2d(ring: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let Some(span) = bounds_span_2d([ring]) else {
        return Vec::new();
    };
    let eps = (span * 1e-12).max(1e-30);
    let min_cross = (span * span * 1e-12).max(1e-30);

    let clean = clean_ring_indices(ring, eps);
    if clean.len() < 3 {
        return Vec::new();
    }
    if clean.len() == 3 {
        let [a, b, c] = [ring[clean[0]], ring[clean[1]], ring[clean[2]]];
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        return if cross.abs() > min_cross {
            vec![[clean[0], clean[1], clean[2]]]
        } else {
            Vec::new()
        };
    }

    let mut coords = Vec::with_capacity(clean.len() * 2);
    for &idx in &clean {
        coords.push(ring[idx][0]);
        coords.push(ring[idx][1]);
    }
    let Ok(tri_indices) = earcutr::earcut(&coords, &[], 2) else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(tri_indices.len() / 3);
    for &[c0, c1, c2] in tri_indices.as_chunks::<3>().0 {
        let i0 = clean[c0];
        let i1 = clean[c1];
        let i2 = clean[c2];
        let [a, b, c] = [ring[i0], ring[i1], ring[i2]];
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if cross.abs() > min_cross {
            out.push([i0, i1, i2]);
        }
    }
    out
}

/// Computes the exact 2D union of potentially overlapping/opposite-winding polygons.
pub(crate) fn union_polygons_2d(polys: &[Vec<[f64; 2]>]) -> Vec<PolygonWithHoles2d> {
    let Some(span) = bounds_span_2d(polys.iter().map(|p| p.as_slice())) else {
        return Vec::new();
    };
    let point_eps = (span * 1e-12).max(1e-30);
    let min_input_area = (span * span * 1e-12).max(1e-30);
    let min_output_area = (span * span * 1e-10).max(1e-30);

    let mut cleaned: Vec<Vec<[f64; 2]>> = Vec::with_capacity(polys.len());
    for poly in polys {
        let mut pts = clean_ring_points(poly, point_eps);
        if pts.len() < 3 {
            continue;
        }
        let area = signed_area_2d(&pts);
        if area.abs() <= min_input_area {
            continue;
        }
        // Normalize all faces to CCW so front/back 3D faces union instead of canceling out.
        if area < 0.0 {
            pts.reverse();
        }
        cleaned.push(pts);
    }
    if cleaned.is_empty() {
        return Vec::new();
    }

    let shapes = cleaned.simplify_shape(FillRule::NonZero);
    let mut out = Vec::with_capacity(shapes.len());
    for shape in shapes {
        let mut contours = shape.into_iter();
        let Some(outer) = contours.next() else {
            continue;
        };
        if outer.len() < 3 || signed_area_2d(&outer).abs() <= min_output_area {
            continue;
        }
        let holes = contours
            .filter(|h| h.len() >= 3 && signed_area_2d(h).abs() > min_output_area)
            .collect();
        out.push(PolygonWithHoles2d { outer, holes });
    }
    out.sort_by(|a, b| {
        signed_area_2d(&b.outer)
            .abs()
            .total_cmp(&signed_area_2d(&a.outer).abs())
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulate_concave_l_polygon_preserves_exact_area() {
        let l_shape = vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let tris = triangulate_polygon_2d(&l_shape);
        assert_eq!(tris.len(), 4);
        let tri_area: f64 = tris
            .iter()
            .map(|&[i0, i1, i2]| {
                let [a, b, c] = [l_shape[i0], l_shape[i1], l_shape[i2]];
                0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()
            })
            .sum();
        assert!((tri_area - 3.0).abs() < 1e-9);
    }

    #[test]
    fn union_opposite_winding_and_tiny_scale_preserve_true_footprint() {
        // Two overlapping quads with opposite winding (simulating folded 3D surface)
        let cw = vec![[0.0, 0.0], [0.0, 1.0], [1.5, 1.0], [1.5, 0.0]];
        let ccw = vec![[0.5, 0.0], [2.0, 0.0], [2.0, 1.0], [0.5, 1.0]];
        let res = union_polygons_2d(&[cw, ccw]);
        assert_eq!(res.len(), 1);
        assert!(res[0].holes.is_empty());
        let area = signed_area_2d(&res[0].outer).abs();
        assert!((area - 2.0).abs() < 1e-6);

        // Micro-scale square (edge 5e-5, area 2.5e-9) must not be dropped by fixed world area floors
        let tiny = vec![[0.0, 0.0], [5e-5, 0.0], [5e-5, 5e-5], [0.0, 5e-5]];
        let res_tiny = union_polygons_2d(&[tiny]);
        assert_eq!(res_tiny.len(), 1);
        assert!((signed_area_2d(&res_tiny[0].outer).abs() - 2.5e-9).abs() < 1e-13);
    }
}
