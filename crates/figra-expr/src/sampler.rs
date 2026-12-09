#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplePoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplerConfig {
    pub x_range: [f64; 2],
    pub y_visible: [f64; 2],
    pub scale_x: f64,
    pub scale_y: f64,
    pub flatness_px: f64,
    pub max_depth: u8,
    pub max_points: usize,
}

impl Default for SamplerConfig {
    fn default() -> Self {
        Self {
            x_range: [-5.0, 5.0],
            y_visible: [-5.0, 5.0],
            scale_x: 60.0,
            scale_y: 60.0,
            flatness_px: 0.45,
            max_depth: 10,
            max_points: 8_192,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SampleOutput {
    pub polylines: Vec<Vec<SamplePoint>>,
    pub evals: usize,
    pub truncated: bool,
}

struct SampleBudget {
    emitted: usize,
    max_points: usize,
    evals: usize,
    max_evals: usize,
    truncated: bool,
}

impl SampleBudget {
    fn new(max_points: usize, max_evals: usize) -> Self {
        let max_points = max_points.max(4);
        Self {
            emitted: 0,
            max_points,
            evals: 0,
            max_evals,
            truncated: false,
        }
    }

    fn exhausted(&self) -> bool {
        self.emitted >= self.max_points || self.evals >= self.max_evals
    }

    fn record_eval(&mut self) {
        self.evals = self.evals.saturating_add(1);
    }
}

/// Samples a cartesian function `y = f(x)` over `config.x_range`, adapting to screen-space
/// curvature and splitting into disjoint polylines at discontinuities / vertical asymptotes.
pub fn sample_function(f: &dyn Fn(f64) -> f64, config: &SamplerConfig) -> Vec<Vec<SamplePoint>> {
    let default_evals = config.max_points.max(4).saturating_mul(4).max(2_048);
    sample_function_counted(f, config, default_evals).polylines
}

pub fn sample_function_counted(
    f: &dyn Fn(f64) -> f64,
    config: &SamplerConfig,
    max_evals: usize,
) -> SampleOutput {
    let [x0, x1] = config.x_range;
    if !x0.is_finite() || !x1.is_finite() || x0 >= x1 {
        return SampleOutput {
            polylines: Vec::new(),
            evals: 0,
            truncated: false,
        };
    }
    if max_evals == 0 {
        return SampleOutput {
            polylines: Vec::new(),
            evals: 0,
            truncated: true,
        };
    }
    let y_span = (config.y_visible[1] - config.y_visible[0]).abs().max(1e-6);
    let y_guard_lo = config.y_visible[0] - 4.0 * y_span;
    let y_guard_hi = config.y_visible[1] + 4.0 * y_span;

    let max_points = config.max_points.max(4);
    let seed_count = 128usize.min(max_points.saturating_sub(1).max(2));
    let dx = (x1 - x0) / seed_count as f64;
    let mut polylines: Vec<Vec<SamplePoint>> = Vec::new();
    let mut current: Vec<SamplePoint> = Vec::new();
    let mut budget = SampleBudget::new(max_points, max_evals);

    let mut px_prev = x0;
    let mut py_prev = f(px_prev);
    budget.record_eval();

    for i in 1..=seed_count {
        if budget.exhausted() {
            budget.truncated = true;
            break;
        }
        let px_curr = if i == seed_count {
            x1
        } else {
            x0 + i as f64 * dx
        };
        let py_curr = f(px_curr);
        budget.record_eval();

        refine_fn_segment(
            f,
            px_prev,
            py_prev,
            px_curr,
            py_curr,
            config,
            y_guard_lo,
            y_guard_hi,
            0,
            &mut budget,
            &mut polylines,
            &mut current,
        );

        px_prev = px_curr;
        py_prev = py_curr;
    }

    if current.len() >= 2 {
        polylines.push(current);
    }
    SampleOutput {
        polylines,
        evals: budget.evals,
        truncated: budget.truncated,
    }
}

#[allow(clippy::too_many_arguments)]
fn refine_fn_segment(
    f: &dyn Fn(f64) -> f64,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    cfg: &SamplerConfig,
    y_guard_lo: f64,
    y_guard_hi: f64,
    depth: u8,
    budget: &mut SampleBudget,
    polylines: &mut Vec<Vec<SamplePoint>>,
    current: &mut Vec<SamplePoint>,
) {
    let max_depth = cfg.max_depth.min(12);
    let dx_px = (x1 - x0).abs() * cfg.scale_x;
    let f0 = y0.is_finite();
    let f1 = y1.is_finite();

    if !f0 || !f1 {
        if depth < max_depth && dx_px > 0.35 {
            if budget.exhausted() {
                budget.truncated = true;
                flush_polyline(polylines, current);
            } else {
                let xm = 0.5 * (x0 + x1);
                let ym = f(xm);
                budget.record_eval();
                refine_fn_segment(
                    f,
                    x0,
                    y0,
                    xm,
                    ym,
                    cfg,
                    y_guard_lo,
                    y_guard_hi,
                    depth + 1,
                    budget,
                    polylines,
                    current,
                );
                refine_fn_segment(
                    f,
                    xm,
                    ym,
                    x1,
                    y1,
                    cfg,
                    y_guard_lo,
                    y_guard_hi,
                    depth + 1,
                    budget,
                    polylines,
                    current,
                );
            }
        } else {
            flush_polyline(polylines, current);
        }
        return;
    }

    let both_above = y0 > y_guard_hi && y1 > y_guard_hi;
    let both_below = y0 < y_guard_lo && y1 < y_guard_lo;
    if both_above || both_below {
        flush_polyline(polylines, current);
        return;
    }

    let dy_px = (y1 - y0).abs() * cfg.scale_y;
    let opposite_far = (y0 < cfg.y_visible[0] && y1 > cfg.y_visible[1])
        || (y0 > cfg.y_visible[1] && y1 < cfg.y_visible[0]);

    // At smallest allowed subdivision step or exhausted budget, test if this is a jump/pole discontinuity.
    let at_limit = depth >= max_depth || dx_px <= 0.35;
    if at_limit || budget.exhausted() {
        if !at_limit && budget.exhausted() {
            budget.truncated = true;
        }
        if opposite_far || dy_px > 24.0 {
            flush_polyline(polylines, current);
            return;
        }
        push_point_budgeted(current, clamp_y(x0, y0, y_guard_lo, y_guard_hi), budget);
        push_point_budgeted(current, clamp_y(x1, y1, y_guard_lo, y_guard_hi), budget);
        return;
    }

    let xm = 0.5 * (x0 + x1);
    let ym = f(xm);
    budget.record_eval();
    if !ym.is_finite() {
        refine_fn_segment(
            f,
            x0,
            y0,
            xm,
            ym,
            cfg,
            y_guard_lo,
            y_guard_hi,
            depth + 1,
            budget,
            polylines,
            current,
        );
        refine_fn_segment(
            f,
            xm,
            ym,
            x1,
            y1,
            cfg,
            y_guard_lo,
            y_guard_hi,
            depth + 1,
            budget,
            polylines,
            current,
        );
        return;
    }

    // Check screen-space perpendicular flatness of midpoint `(xm, ym)` to `(x0, y0)-(x1, y1)`
    let err_px = point_segment_dist_px((x0, y0), (x1, y1), (xm, ym), (cfg.scale_x, cfg.scale_y));
    let needs_subdivide = opposite_far
        || dy_px > 48.0
        || err_px > cfg.flatness_px
        || ((y0 < y_guard_lo || y0 > y_guard_hi || y1 < y_guard_lo || y1 > y_guard_hi)
            && !(both_above || both_below));

    if needs_subdivide {
        refine_fn_segment(
            f,
            x0,
            y0,
            xm,
            ym,
            cfg,
            y_guard_lo,
            y_guard_hi,
            depth + 1,
            budget,
            polylines,
            current,
        );
        refine_fn_segment(
            f,
            xm,
            ym,
            x1,
            y1,
            cfg,
            y_guard_lo,
            y_guard_hi,
            depth + 1,
            budget,
            polylines,
            current,
        );
    } else {
        push_point_budgeted(current, clamp_y(x0, y0, y_guard_lo, y_guard_hi), budget);
        push_point_budgeted(current, clamp_y(x1, y1, y_guard_lo, y_guard_hi), budget);
    }
}

/// Samples a parametric curve `(x(t), y(t))` over `t_range`.
pub fn sample_parametric(
    f: &dyn Fn(f64) -> (f64, f64),
    t_range: [f64; 2],
    cfg: &SamplerConfig,
) -> Vec<Vec<SamplePoint>> {
    let default_evals = cfg.max_points.max(4).saturating_mul(4).max(2_048);
    sample_parametric_counted(f, t_range, cfg, default_evals).polylines
}

pub fn sample_parametric_counted(
    f: &dyn Fn(f64) -> (f64, f64),
    t_range: [f64; 2],
    cfg: &SamplerConfig,
    max_evals: usize,
) -> SampleOutput {
    let [t0, t1] = t_range;
    if !t0.is_finite() || !t1.is_finite() || t0 >= t1 {
        return SampleOutput {
            polylines: Vec::new(),
            evals: 0,
            truncated: false,
        };
    }
    if max_evals == 0 {
        return SampleOutput {
            polylines: Vec::new(),
            evals: 0,
            truncated: true,
        };
    }
    let max_points = cfg.max_points.max(4);
    let seed_count = 160usize.min(max_points.saturating_sub(1).max(2));
    let dt = (t1 - t0) / seed_count as f64;
    let mut polylines = Vec::new();
    let mut current = Vec::new();
    let mut budget = SampleBudget::new(max_points, max_evals);

    let mut t_prev = t0;
    let mut p_prev = f(t_prev);
    budget.record_eval();
    for i in 1..=seed_count {
        if budget.exhausted() {
            budget.truncated = true;
            break;
        }
        let t_curr = if i == seed_count {
            t1
        } else {
            t0 + i as f64 * dt
        };
        let p_curr = f(t_curr);
        budget.record_eval();
        refine_param_segment(
            f,
            t_prev,
            p_prev,
            t_curr,
            p_curr,
            cfg,
            0,
            &mut budget,
            &mut polylines,
            &mut current,
        );
        t_prev = t_curr;
        p_prev = p_curr;
    }

    if current.len() >= 2 {
        polylines.push(current);
    }
    SampleOutput {
        polylines,
        evals: budget.evals,
        truncated: budget.truncated,
    }
}

#[allow(clippy::too_many_arguments)]
fn refine_param_segment(
    f: &dyn Fn(f64) -> (f64, f64),
    t0: f64,
    p0: (f64, f64),
    t1: f64,
    p1: (f64, f64),
    cfg: &SamplerConfig,
    depth: u8,
    budget: &mut SampleBudget,
    polylines: &mut Vec<Vec<SamplePoint>>,
    current: &mut Vec<SamplePoint>,
) {
    let max_depth = cfg.max_depth.min(12);
    let f0 = p0.0.is_finite() && p0.1.is_finite();
    let f1 = p1.0.is_finite() && p1.1.is_finite();
    let seg_px = if f0 && f1 {
        (((p1.0 - p0.0) * cfg.scale_x).powi(2) + ((p1.1 - p0.1) * cfg.scale_y).powi(2)).sqrt()
    } else {
        f64::INFINITY
    };

    if !f0 || !f1 {
        if depth < max_depth {
            if budget.exhausted() {
                budget.truncated = true;
                flush_polyline(polylines, current);
            } else {
                let tm = 0.5 * (t0 + t1);
                let pm = f(tm);
                budget.record_eval();
                refine_param_segment(
                    f,
                    t0,
                    p0,
                    tm,
                    pm,
                    cfg,
                    depth + 1,
                    budget,
                    polylines,
                    current,
                );
                refine_param_segment(
                    f,
                    tm,
                    pm,
                    t1,
                    p1,
                    cfg,
                    depth + 1,
                    budget,
                    polylines,
                    current,
                );
            }
        } else {
            flush_polyline(polylines, current);
        }
        return;
    }

    let at_limit = depth >= max_depth || seg_px <= 0.6;
    if at_limit || budget.exhausted() {
        if !at_limit && budget.exhausted() {
            budget.truncated = true;
        }
        if seg_px > 48.0 {
            flush_polyline(polylines, current);
            return;
        }
        push_point_budgeted(current, SamplePoint { x: p0.0, y: p0.1 }, budget);
        push_point_budgeted(current, SamplePoint { x: p1.0, y: p1.1 }, budget);
        return;
    }

    let tm = 0.5 * (t0 + t1);
    let pm = f(tm);
    budget.record_eval();
    if !pm.0.is_finite() || !pm.1.is_finite() {
        refine_param_segment(
            f,
            t0,
            p0,
            tm,
            pm,
            cfg,
            depth + 1,
            budget,
            polylines,
            current,
        );
        refine_param_segment(
            f,
            tm,
            pm,
            t1,
            p1,
            cfg,
            depth + 1,
            budget,
            polylines,
            current,
        );
        return;
    }

    let err_px = point_segment_dist_px(p0, p1, pm, (cfg.scale_x, cfg.scale_y));
    if err_px > cfg.flatness_px || seg_px > 40.0 {
        refine_param_segment(
            f,
            t0,
            p0,
            tm,
            pm,
            cfg,
            depth + 1,
            budget,
            polylines,
            current,
        );
        refine_param_segment(
            f,
            tm,
            pm,
            t1,
            p1,
            cfg,
            depth + 1,
            budget,
            polylines,
            current,
        );
    } else {
        push_point_budgeted(current, SamplePoint { x: p0.0, y: p0.1 }, budget);
        push_point_budgeted(current, SamplePoint { x: p1.0, y: p1.1 }, budget);
    }
}

/// Samples a polar curve `r = f(theta)` over `theta_range`.
pub fn sample_polar(
    r_fn: &dyn Fn(f64) -> f64,
    theta_range: [f64; 2],
    cfg: &SamplerConfig,
) -> Vec<Vec<SamplePoint>> {
    let default_evals = cfg.max_points.max(4).saturating_mul(4).max(2_048);
    sample_polar_counted(r_fn, theta_range, cfg, default_evals).polylines
}

pub fn sample_polar_counted(
    r_fn: &dyn Fn(f64) -> f64,
    theta_range: [f64; 2],
    cfg: &SamplerConfig,
    max_evals: usize,
) -> SampleOutput {
    sample_parametric_counted(
        &|theta| {
            let r = r_fn(theta);
            (r * theta.cos(), r * theta.sin())
        },
        theta_range,
        cfg,
        max_evals,
    )
}

fn point_segment_dist_px(p0: (f64, f64), p1: (f64, f64), pm: (f64, f64), scale: (f64, f64)) -> f64 {
    let ax = (p1.0 - p0.0) * scale.0;
    let ay = (p1.1 - p0.1) * scale.1;
    let bx = (pm.0 - p0.0) * scale.0;
    let by = (pm.1 - p0.1) * scale.1;
    let len2 = ax * ax + ay * ay;
    if len2 < 1e-12 {
        return (bx * bx + by * by).sqrt();
    }
    let cross = (ax * by - ay * bx).abs();
    cross / len2.sqrt()
}

fn clamp_y(x: f64, y: f64, lo: f64, hi: f64) -> SamplePoint {
    SamplePoint {
        x,
        y: y.clamp(lo, hi),
    }
}

fn push_point_budgeted(current: &mut Vec<SamplePoint>, pt: SamplePoint, budget: &mut SampleBudget) {
    if let Some(last) = current.last()
        && (last.x - pt.x).abs() < 1e-12
        && (last.y - pt.y).abs() < 1e-12
    {
        return;
    }
    if budget.emitted >= budget.max_points {
        budget.truncated = true;
        return;
    }
    current.push(pt);
    budget.emitted = budget.emitted.saturating_add(1);
}

fn flush_polyline(polylines: &mut Vec<Vec<SamplePoint>>, current: &mut Vec<SamplePoint>) {
    if current.len() >= 2 {
        polylines.push(std::mem::take(current));
    } else {
        current.clear();
    }
}
