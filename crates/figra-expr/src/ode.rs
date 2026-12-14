use crate::sampler::SamplePoint;

const MAX_COORD: f64 = 1e6;

fn integrate_segment(
    fx: &dyn Fn(f64, f64, f64) -> f64,
    fy: &dyn Fn(f64, f64, f64) -> f64,
    start: [f64; 2],
    t0: f64,
    t1: f64,
    steps: usize,
) -> Vec<SamplePoint> {
    let mut out = Vec::with_capacity(steps + 1);
    let [mut x, mut y] = start;
    if !x.is_finite() || !y.is_finite() || x.abs() > MAX_COORD || y.abs() > MAX_COORD {
        return out;
    }
    out.push(SamplePoint { x, y });
    if steps == 0 || (t1 - t0).abs() <= 1e-15 {
        return out;
    }

    let h = (t1 - t0) / steps as f64;
    for i in 0..steps {
        let t = t0 + i as f64 * h;
        let k1x = fx(x, y, t);
        let k1y = fy(x, y, t);
        if !k1x.is_finite() || !k1y.is_finite() {
            break;
        }

        let tm = t + 0.5 * h;
        let k2x = fx(x + 0.5 * h * k1x, y + 0.5 * h * k1y, tm);
        let k2y = fy(x + 0.5 * h * k1x, y + 0.5 * h * k1y, tm);
        if !k2x.is_finite() || !k2y.is_finite() {
            break;
        }

        let k3x = fx(x + 0.5 * h * k2x, y + 0.5 * h * k2y, tm);
        let k3y = fy(x + 0.5 * h * k2x, y + 0.5 * h * k2y, tm);
        if !k3x.is_finite() || !k3y.is_finite() {
            break;
        }

        let tn = t + h;
        let k4x = fx(x + h * k3x, y + h * k3y, tn);
        let k4y = fy(x + h * k3x, y + h * k3y, tn);
        if !k4x.is_finite() || !k4y.is_finite() {
            break;
        }

        let nx = x + (h / 6.0) * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
        let ny = y + (h / 6.0) * (k1y + 2.0 * k2y + 2.0 * k3y + k4y);
        if !nx.is_finite() || !ny.is_finite() || nx.abs() > MAX_COORD || ny.abs() > MAX_COORD {
            break;
        }
        x = nx;
        y = ny;
        out.push(SamplePoint { x, y });
    }
    out
}

/// Integrates a 2D autonomous or non-autonomous ODE system `(dx/dt, dy/dt)` using 4th-order Runge-Kutta.
///
/// When `t_range` spans zero (`t0 < 0 < t1`), integration starts at `start` at `t = 0` and
/// integrates both backward to `t0` and forward to `t1`. Otherwise integration starts at `start`
/// at `t = t0` and proceeds to `t1`.
pub fn integrate_ode_2d(
    fx: &dyn Fn(f64, f64, f64) -> f64,
    fy: &dyn Fn(f64, f64, f64) -> f64,
    start: [f64; 2],
    t_range: [f64; 2],
    steps: usize,
) -> Vec<SamplePoint> {
    let [t0, t1] = t_range;
    if !t0.is_finite() || !t1.is_finite() || !start[0].is_finite() || !start[1].is_finite() {
        return Vec::new();
    }
    let steps = steps.clamp(8, 1_000);
    if t0 < 0.0 && t1 > 0.0 {
        let span = t1 - t0;
        let raw_back = ((-t0 / span) * steps as f64).round() as usize;
        let steps_back = raw_back.clamp(4, steps.saturating_sub(4).max(4));
        let steps_fwd = steps.saturating_sub(steps_back).max(4);
        let mut back = integrate_segment(fx, fy, start, 0.0, t0, steps_back);
        back.reverse();
        let fwd = integrate_segment(fx, fy, start, 0.0, t1, steps_fwd);
        if back.is_empty() {
            return fwd;
        }
        if fwd.len() > 1 {
            back.extend_from_slice(&fwd[1..]);
        }
        back
    } else {
        integrate_segment(fx, fy, start, t0, t1, steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn harmonic_oscillator_preserves_radius() {
        let pts = integrate_ode_2d(
            &|_x, y, _t| -y,
            &|x, _y, _t| x,
            [2.0, 0.0],
            [0.0, 2.0 * PI],
            160,
        );
        assert_eq!(pts.len(), 161);
        for p in &pts {
            let r = p.x.hypot(p.y);
            assert!((r - 2.0).abs() < 1e-5, "radius drift {r}");
        }
        let end = pts.last().unwrap();
        assert!((end.x - 2.0).abs() < 1e-4);
        assert!(end.y.abs() < 1e-4);
    }

    #[test]
    fn bidirectional_range_integrates_through_start_at_zero() {
        let pts = integrate_ode_2d(&|_x, y, _t| -y, &|x, _y, _t| x, [1.0, 0.0], [-PI, PI], 120);
        assert!(pts.len() >= 100);
        // At t = -pi: (-1, 0); at t = +pi: (-1, 0); midpoint includes (1, 0)
        assert!((pts.first().unwrap().x + 1.0).abs() < 1e-4);
        assert!((pts.last().unwrap().x + 1.0).abs() < 1e-4);
        assert!(
            pts.iter()
                .any(|p| (p.x - 1.0).abs() < 1e-12 && p.y.abs() < 1e-12)
        );
    }

    #[test]
    fn lotka_volterra_closes_and_blowup_stops_cleanly() {
        let lv = integrate_ode_2d(
            &|x, y, _t| 1.1 * x - 0.4 * x * y,
            &|x, y, _t| 0.1 * x * y - 0.4 * y,
            [6.0, 2.5],
            [0.0, 12.0],
            300,
        );
        assert_eq!(lv.len(), 301);
        assert!(
            lv.iter()
                .all(|p| p.x > 0.0 && p.y > 0.0 && p.x.is_finite() && p.y.is_finite())
        );

        // dx/dt = x^2 starting at x=1 blows up at t=1
        let blowup = integrate_ode_2d(
            &|x, _y, _t| x * x,
            &|_x, _y, _t| 0.0,
            [1.0, 0.0],
            [0.0, 5.0],
            100,
        );
        assert!(blowup.len() < 101);
        assert!(blowup.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
}
