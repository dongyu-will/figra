use crate::dual::Jet2;
use crate::lexer::ExprError;

/// 5-point stencil first derivative with adaptive step scaling.
pub fn derivative_1(f: &dyn Fn(f64) -> f64, x: f64) -> f64 {
    let h = 1e-4_f64.max(1e-5 * x.abs());
    let f_m2 = f(x - 2.0 * h);
    let f_m1 = f(x - h);
    let f_p1 = f(x + h);
    let f_p2 = f(x + 2.0 * h);
    let val = (-f_p2 + 8.0 * f_p1 - 8.0 * f_m1 + f_m2) / (12.0 * h);
    if val.is_finite() {
        val
    } else {
        (f_p1 - f_m1) / (2.0 * h)
    }
}

/// 5-point stencil second derivative.
pub fn derivative_2(f: &dyn Fn(f64) -> f64, x: f64) -> f64 {
    let h = 1e-3_f64.max(1e-4 * x.abs());
    let f_m2 = f(x - 2.0 * h);
    let f_m1 = f(x - h);
    let f_0 = f(x);
    let f_p1 = f(x + h);
    let f_p2 = f(x + 2.0 * h);
    (-f_p2 + 16.0 * f_p1 - 30.0 * f_0 + 16.0 * f_m1 - f_m2) / (12.0 * h * h)
}

/// Adaptive Simpson numerical integration over `[a, b]`.
pub fn integrate_simpson(
    f: &dyn Fn(f64) -> f64,
    a: f64,
    b: f64,
    tol: f64,
) -> Result<f64, ExprError> {
    if !a.is_finite() || !b.is_finite() || !tol.is_finite() || tol <= 0.0 {
        return Err(ExprError::IntegrationError(
            "invalid integration bounds or tolerance".to_owned(),
        ));
    }
    if (a - b).abs() < 1e-15 {
        return Ok(0.0);
    }
    let sign = if b < a { -1.0 } else { 1.0 };
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };

    let fa = f(lo);
    let fb = f(hi);
    let mid = 0.5 * (lo + hi);
    let fm = f(mid);
    if !fa.is_finite() || !fb.is_finite() || !fm.is_finite() {
        return Err(ExprError::IntegrationError(
            "integrand produced non-finite value".to_owned(),
        ));
    }
    let whole = (hi - lo) / 6.0 * (fa + 4.0 * fm + fb);
    let res = simpson_rec(f, lo, hi, tol, whole, fa, fb, fm, 16)?;
    Ok(sign * res)
}

#[allow(clippy::too_many_arguments)]
fn simpson_rec(
    f: &dyn Fn(f64) -> f64,
    a: f64,
    b: f64,
    tol: f64,
    whole: f64,
    fa: f64,
    fb: f64,
    fm: f64,
    depth: u8,
) -> Result<f64, ExprError> {
    let mid = 0.5 * (a + b);
    let lm = 0.5 * (a + mid);
    let rm = 0.5 * (mid + b);
    let flm = f(lm);
    let frm = f(rm);
    if !flm.is_finite() || !frm.is_finite() {
        return Err(ExprError::IntegrationError(
            "integrand produced non-finite value".to_owned(),
        ));
    }
    let left = (mid - a) / 6.0 * (fa + 4.0 * flm + fm);
    let right = (b - mid) / 6.0 * (fm + 4.0 * frm + fb);
    let delta = left + right - whole;
    if depth == 0 || delta.abs() <= 15.0 * tol {
        Ok(left + right + delta / 15.0)
    } else {
        let half_tol = 0.5 * tol;
        let l = simpson_rec(f, a, mid, half_tol, left, fa, fm, flm, depth - 1)?;
        let r = simpson_rec(f, mid, b, half_tol, right, fm, fb, frm, depth - 1)?;
        Ok(l + r)
    }
}

/// Finds real roots of `f(x) == 0` in `[a, b]` by scanning `samples` intervals and refining
/// sign changes (and near-zero minima) with Brent/bisection.
pub fn find_roots(f: &dyn Fn(f64) -> f64, a: f64, b: f64, samples: usize) -> Vec<f64> {
    let n = samples.max(16);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let dx = (hi - lo) / n as f64;
    let mut roots = Vec::new();

    let mut x_prev2 = lo;
    let mut y_prev2 = f(x_prev2);
    let mut x_prev = lo;
    let mut y_prev = y_prev2;
    if y_prev.is_finite() && y_prev.abs() < 1e-12 {
        roots.push(x_prev);
    }

    for i in 1..=n {
        let x_curr = if i == n { hi } else { lo + i as f64 * dx };
        let y_curr = f(x_curr);

        if y_prev.is_finite() && y_curr.is_finite() {
            if y_curr.abs() < 1e-12 {
                push_unique_root(&mut roots, x_curr, dx * 0.25);
            } else if (y_prev > 0.0 && y_curr < 0.0) || (y_prev < 0.0 && y_curr > 0.0) {
                if let Some(r) = refine_root_brent(f, x_prev, y_prev, x_curr, y_curr) {
                    // Reject poles masquerading as sign flips
                    if f(r).abs() < 1e-4 {
                        push_unique_root(&mut roots, r, 1e-6);
                    }
                }
            } else if i >= 2
                && y_prev2.is_finite()
                && y_prev.abs() <= y_prev2.abs()
                && y_prev.abs() <= y_curr.abs()
                && y_prev.abs() < 1.0
                && let Some(r) = refine_tangential_min(f, x_prev2, x_curr)
                && f(r).abs() < 1e-7
            {
                push_unique_root(&mut roots, r, 1e-5);
            }
        }
        x_prev2 = x_prev;
        y_prev2 = y_prev;
        x_prev = x_curr;
        y_prev = y_curr;
    }

    roots.sort_by(|u, v| u.total_cmp(v));
    roots
}

/// Golden-section 1D minimization on `[a, b]`.
pub fn minimize_1d(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64, tol: f64) -> f64 {
    if a > b {
        std::mem::swap(&mut a, &mut b);
    }
    const PHI: f64 = 0.618_033_988_749_894_9;
    let eps = tol.max(1e-13);
    let mut c = b - PHI * (b - a);
    let mut d = a + PHI * (b - a);
    let mut fc = f(c);
    let mut fd = f(d);

    for _ in 0..64 {
        if (b - a).abs() <= eps {
            break;
        }
        let pick_left = match (fc.is_finite(), fd.is_finite()) {
            (true, true) => fc < fd,
            (true, false) => true,
            (false, true) => false,
            (false, false) => break,
        };
        if pick_left {
            b = d;
            d = c;
            fd = fc;
            c = b - PHI * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + PHI * (b - a);
            fd = f(d);
        }
    }
    0.5 * (a + b)
}

fn refine_tangential_min(f: &dyn Fn(f64) -> f64, lo: f64, hi: f64) -> Option<f64> {
    let valid = std::cell::Cell::new(true);
    let r = minimize_1d(
        &|x| {
            let y = f(x).abs();
            if y.is_finite() {
                y
            } else {
                valid.set(false);
                f64::INFINITY
            }
        },
        lo,
        hi,
        1e-12,
    );
    valid.get().then_some(r)
}

fn push_unique_root(roots: &mut Vec<f64>, val: f64, tol: f64) {
    if !roots.iter().any(|r| (r - val).abs() < tol) {
        roots.push(val);
    }
}

fn refine_root_brent(f: &dyn Fn(f64) -> f64, a0: f64, fa0: f64, b0: f64, fb0: f64) -> Option<f64> {
    let mut a = a0;
    let mut b = b0;
    let mut fa = fa0;
    let mut fb = fb0;
    let mut c = a;
    let mut fc = fa;
    let mut d = b - a;
    let mut e = d;

    for _ in 0..80 {
        if (fb > 0.0 && fc > 0.0) || (fb < 0.0 && fc < 0.0) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }
        let tol = 2.0 * f64::EPSILON * b.abs() + 1e-12;
        let m = 0.5 * (c - b);
        if m.abs() <= tol || fb == 0.0 {
            return Some(b);
        }
        if e.abs() >= tol && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (p, q) = if (a - c).abs() < f64::EPSILON {
                (2.0 * m * s, 1.0 - s)
            } else {
                let q = fa / fc;
                let r = fb / fc;
                (
                    s * (2.0 * m * q * (q - r) - (b - a) * (r - 1.0)),
                    (q - 1.0) * (r - 1.0) * (s - 1.0),
                )
            };
            let (p, q) = if p > 0.0 { (p, -q) } else { (-p, q) };
            if 2.0 * p < (3.0 * m * q - (tol * q).abs()).min((e * q).abs()) {
                e = d;
                d = p / q;
            } else {
                d = m;
                e = m;
            }
        } else {
            d = m;
            e = m;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol { d } else { tol.copysign(m) };
        fb = f(b);
        if !fb.is_finite() {
            return None;
        }
    }
    Some(b)
}

/// Finds a local extremum (or stationary point) of `f` on `[a, b]` using finite differences.
pub fn find_extremum(
    f: &dyn Fn(f64) -> f64,
    a: f64,
    b: f64,
    maximize: bool,
    stationary_only: bool,
) -> Option<f64> {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return None;
    }

    let df = |x: f64| derivative_1(f, x);
    let roots = find_roots(&df, lo, hi, 64);
    if stationary_only {
        return roots.into_iter().next();
    }

    let mut best_x = None;
    let mut best_y = if maximize {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    };

    for r in roots {
        let y = f(r);
        let d2 = derivative_2(f, r);
        let matches_kind = if maximize { d2 <= 1e-6 } else { d2 >= -1e-6 };
        if y.is_finite() && matches_kind && ((maximize && y > best_y) || (!maximize && y < best_y))
        {
            best_y = y;
            best_x = Some(r);
        }
    }

    if let Some(x) = best_x {
        let span = (hi - lo) * 0.02;
        return Some(optimize_1d(
            f,
            (x - span).max(lo),
            (x + span).min(hi),
            maximize,
        ));
    }

    fallback_scan_extremum(f, lo, hi, maximize)
}

/// Finds a local extremum (or stationary point) of `f` on `[a, b]` using exact `Jet2` derivatives.
pub fn find_extremum_jet(
    f: &dyn Fn(f64) -> Jet2,
    a: f64,
    b: f64,
    maximize: bool,
    stationary_only: bool,
) -> Option<f64> {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return None;
    }

    let df = |x: f64| {
        let j = f(x);
        if j.value.is_finite() { j.d1 } else { f64::NAN }
    };
    let roots = find_roots(&df, lo, hi, 64);
    if stationary_only {
        return roots.into_iter().find(|&r| f(r).value.is_finite());
    }

    let mut best_x = None;
    let mut best_y = if maximize {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    };
    let eps = ((hi - lo) * 1e-5).max(1e-7);

    for r in roots {
        let jet = f(r);
        if !jet.value.is_finite() || !jet.d2.is_finite() {
            continue;
        }
        let matches_kind = if jet.d2.abs() <= 1e-9 {
            let yl = f((r - eps).max(lo)).value;
            let yr = f((r + eps).min(hi)).value;
            if maximize {
                yl.is_finite() && yr.is_finite() && jet.value >= yl && jet.value >= yr
            } else {
                yl.is_finite() && yr.is_finite() && jet.value <= yl && jet.value <= yr
            }
        } else if maximize {
            jet.d2 < 0.0
        } else {
            jet.d2 > 0.0
        };
        if matches_kind && ((maximize && jet.value > best_y) || (!maximize && jet.value < best_y)) {
            best_y = jet.value;
            best_x = Some(r);
        }
    }

    if let Some(x) = best_x {
        return Some(x);
    }

    let fv = |x: f64| f(x).value;
    fallback_scan_extremum(&fv, lo, hi, maximize)
}

fn fallback_scan_extremum(f: &dyn Fn(f64) -> f64, lo: f64, hi: f64, maximize: bool) -> Option<f64> {
    let steps = 128;
    let dx = (hi - lo) / steps as f64;
    let mut best_y = if maximize {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    };
    let mut idx_best = 0usize;
    for i in 0..=steps {
        let x = lo + i as f64 * dx;
        let y = f(x);
        if y.is_finite() && ((maximize && y > best_y) || (!maximize && y < best_y)) {
            best_y = y;
            idx_best = i;
        }
    }
    if !best_y.is_finite() {
        return None;
    }
    let sub_lo = lo + idx_best.saturating_sub(1) as f64 * dx;
    let sub_hi = (lo + (idx_best + 1) as f64 * dx).min(hi);
    Some(optimize_1d(f, sub_lo, sub_hi, maximize))
}

fn optimize_1d(f: &dyn Fn(f64) -> f64, a: f64, b: f64, maximize: bool) -> f64 {
    if maximize {
        minimize_1d(&|x| -f(x), a, b, 1e-11)
    } else {
        minimize_1d(f, a, b, 1e-11)
    }
}
