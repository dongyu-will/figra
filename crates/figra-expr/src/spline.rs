use crate::sampler::SamplePoint;

fn pchip_slopes(pts: &[[f64; 2]]) -> Vec<f64> {
    let n = pts.len();
    let mut h = Vec::with_capacity(n - 1);
    let mut delta = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let dx = pts[i + 1][0] - pts[i][0];
        let dy = pts[i + 1][1] - pts[i][1];
        h.push(dx);
        delta.push(dy / dx);
    }

    let mut d = vec![0.0_f64; n];
    for i in 1..n - 1 {
        if delta[i - 1] * delta[i] > 0.0 {
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            d[i] = (w1 + w2) / (w1 / delta[i - 1] + w2 / delta[i]);
        }
    }

    let endpoint_slope = |h0: f64, h1: f64, del0: f64, del1: f64| -> f64 {
        let mut s = ((2.0 * h0 + h1) * del0 - h0 * del1) / (h0 + h1);
        if s * del0 <= 0.0 {
            s = 0.0;
        } else if (del0 * del1 <= 0.0) && (s.abs() > 3.0 * del0.abs()) {
            s = 3.0 * del0;
        }
        s
    };

    if n == 2 {
        d[0] = delta[0];
        d[1] = delta[0];
    } else {
        d[0] = endpoint_slope(h[0], h[1], delta[0], delta[1]);
        d[n - 1] = endpoint_slope(h[n - 2], h[n - 3], delta[n - 2], delta[n - 3]);
    }
    d
}

/// Samples a shape-preserving monotone cubic Hermite spline (Fritsch-Carlson PCHIP)
/// over strictly increasing `x` coordinates, preventing overshoot on step-like curves.
pub fn sample_monotone_cubic_spline(pts: &[[f64; 2]], samples_per_seg: usize) -> Vec<SamplePoint> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    if n < 3 {
        return pts.iter().map(|&[x, y]| SamplePoint { x, y }).collect();
    }
    if !pts.windows(2).all(|w| w[1][0] > w[0][0] + 1e-12) {
        return sample_catmull_rom_spline(pts, false, samples_per_seg);
    }

    let sub = samples_per_seg.clamp(2, 64);
    let d = pchip_slopes(pts);
    let mut out = Vec::with_capacity((n - 1) * sub + 1);

    for i in 0..n - 1 {
        let x0 = pts[i][0];
        let y0 = pts[i][1];
        let x1 = pts[i + 1][0];
        let y1 = pts[i + 1][1];
        let h = x1 - x0;
        let m0 = d[i];
        let m1 = d[i + 1];

        let start_k = usize::from(i > 0);
        for k in start_k..=sub {
            let t = k as f64 / sub as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            let x = x0 + t * h;
            let y = h00 * y0 + h10 * h * m0 + h01 * y1 + h11 * h * m1;
            out.push(SamplePoint { x, y });
        }
    }
    out
}

fn knot_advance(p: [f64; 2], q: [f64; 2]) -> f64 {
    let dist = (q[0] - p[0]).hypot(q[1] - p[1]);
    dist.sqrt().max(1e-6)
}

fn eval_centripetal_catmull_rom(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    p3: [f64; 2],
    t_frac: f64,
) -> [f64; 2] {
    let t0 = 0.0_f64;
    let t1 = t0 + knot_advance(p0, p1);
    let t2 = t1 + knot_advance(p1, p2);
    let t3 = t2 + knot_advance(p2, p3);
    let t = t1 + t_frac * (t2 - t1);

    let lerp2 = |a: [f64; 2], b: [f64; 2], ta: f64, tb: f64| -> [f64; 2] {
        let denom = tb - ta;
        if denom.abs() < 1e-12 {
            return a;
        }
        let wa = (tb - t) / denom;
        let wb = (t - ta) / denom;
        [wa * a[0] + wb * b[0], wa * a[1] + wb * b[1]]
    };

    let a1 = lerp2(p0, p1, t0, t1);
    let a2 = lerp2(p1, p2, t1, t2);
    let a3 = lerp2(p2, p3, t2, t3);
    let b1 = lerp2(a1, a2, t0, t2);
    let b2 = lerp2(a2, a3, t1, t3);
    lerp2(b1, b2, t1, t2)
}

/// Samples a centripetal Catmull-Rom spline (`alpha = 0.5`) through arbitrary 2D control points,
/// supporting both open and closed loops without cusps or self-intersections.
pub fn sample_catmull_rom_spline(
    pts: &[[f64; 2]],
    closed: bool,
    samples_per_seg: usize,
) -> Vec<SamplePoint> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    if n < 3 {
        let mut out: Vec<SamplePoint> = pts.iter().map(|&[x, y]| SamplePoint { x, y }).collect();
        if closed && n == 2 {
            out.push(out[0]);
        }
        return out;
    }

    let sub = samples_per_seg.clamp(2, 64);
    let segs = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(segs * sub + 1);

    for i in 0..segs {
        let (p0, p1, p2, p3) = if closed {
            (
                pts[(i + n - 1) % n],
                pts[i % n],
                pts[(i + 1) % n],
                pts[(i + 2) % n],
            )
        } else {
            let p1 = pts[i];
            let p2 = pts[i + 1];
            let p0 = if i == 0 {
                [2.0 * p1[0] - p2[0], 2.0 * p1[1] - p2[1]]
            } else {
                pts[i - 1]
            };
            let p3 = if i + 2 >= n {
                [2.0 * p2[0] - p1[0], 2.0 * p2[1] - p1[1]]
            } else {
                pts[i + 2]
            };
            (p0, p1, p2, p3)
        };

        let start_k = usize::from(i > 0);
        for k in start_k..=sub {
            let frac = k as f64 / sub as f64;
            let [x, y] = eval_centripetal_catmull_rom(p0, p1, p2, p3, frac);
            out.push(SamplePoint { x, y });
        }
    }
    out
}

/// Automatically chooses Fritsch-Carlson PCHIP for open strictly-increasing-`x` curves and
/// centripetal Catmull-Rom for general or closed 2D curves.
pub fn sample_smooth_curve(
    pts: &[[f64; 2]],
    closed: bool,
    samples_per_seg: usize,
) -> Vec<SamplePoint> {
    if pts.len() < 3 {
        let mut out: Vec<SamplePoint> = pts.iter().map(|&[x, y]| SamplePoint { x, y }).collect();
        if closed && pts.len() >= 2 {
            out.push(out[0]);
        }
        return out;
    }
    if !closed && pts.windows(2).all(|w| w[1][0] > w[0][0] + 1e-12) {
        sample_monotone_cubic_spline(pts, samples_per_seg)
    } else {
        sample_catmull_rom_spline(pts, closed, samples_per_seg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titration_pchip_has_zero_overshoot_and_interpolates_points() {
        let ctrl = [
            [0.0, 2.8],
            [10.0, 4.5],
            [20.0, 5.2],
            [24.5, 6.2],
            [25.0, 8.7],
            [25.5, 11.2],
            [30.0, 12.1],
            [40.0, 12.5],
        ];
        let sampled = sample_smooth_curve(&ctrl, false, 10);
        assert_eq!(sampled.len(), (ctrl.len() - 1) * 10 + 1);
        for (i, &[cx, cy]) in ctrl.iter().enumerate() {
            let p = sampled[i * 10];
            assert!((p.x - cx).abs() < 1e-12);
            assert!((p.y - cy).abs() < 1e-12);
        }
        for w in sampled.windows(2) {
            assert!(w[1].x > w[0].x);
            assert!(
                w[1].y >= w[0].y - 1e-12,
                "monotone curve must not overshoot"
            );
        }
    }

    #[test]
    fn closed_catmull_rom_closes_smoothly() {
        let lens = [[0.0, 0.0], [0.5, 0.4], [1.0, 0.0], [0.5, -0.4]];
        let sampled = sample_smooth_curve(&lens, true, 8);
        assert_eq!(sampled.len(), 4 * 8 + 1);
        let first = sampled.first().unwrap();
        let last = sampled.last().unwrap();
        assert!((first.x - last.x).abs() < 1e-12);
        assert!((first.y - last.y).abs() < 1e-12);
    }
}
