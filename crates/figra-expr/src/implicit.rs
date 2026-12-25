use crate::marching::{
    EdgeAxis, EdgeMeta, MarchingGrid, MarchingWorkspace, SignRule, extract_marching_contours,
};
use crate::sampler::SamplePoint;

const MAX_NEWTON_STEPS: usize = 2;
const MAX_CELL_STEP: f64 = 0.75;
const MIN_CELL_STEP: f64 = 1e-11;
const MIN_GRAD_SQ: f64 = 1e-30;
const MIN_AXIS_DERIV: f64 = 1e-15;

/// Samples an implicit curve `f(x, y) = 0` over `x_range x y_range` using Marching Squares
/// with saddle disambiguation and exact topological edge chaining.
pub fn sample_implicit(
    f: &dyn Fn(f64, f64) -> f64,
    x_range: [f64; 2],
    y_range: [f64; 2],
    nx: usize,
    ny: usize,
) -> Vec<Vec<SamplePoint>> {
    sample_implicit_inner(f, None, x_range, y_range, nx, ny)
}

/// Samples an implicit curve `f(x, y) = 0` over `x_range x y_range`, refining linear
/// edge intersections onto the zero set via guarded Newton gradient projection.
pub fn sample_implicit_with_grad(
    f: &dyn Fn(f64, f64) -> f64,
    f_grad: &dyn Fn(f64, f64) -> (f64, f64, f64),
    x_range: [f64; 2],
    y_range: [f64; 2],
    nx: usize,
    ny: usize,
) -> Vec<Vec<SamplePoint>> {
    sample_implicit_inner(f, Some(f_grad), x_range, y_range, nx, ny)
}

/// Samples multiple contour levels `f(x, y) = level` over `x_range x y_range`, evaluating
/// `f` on the grid once and refining each level curve via guarded Newton gradient projection.
pub fn sample_contours_with_grad(
    f: &dyn Fn(f64, f64) -> f64,
    f_grad: &dyn Fn(f64, f64) -> (f64, f64, f64),
    levels: &[f64],
    x_range: [f64; 2],
    y_range: [f64; 2],
    nx: usize,
    ny: usize,
) -> Vec<(f64, Vec<Vec<SamplePoint>>)> {
    let nx = nx.max(8);
    let ny = ny.max(8);
    let [x0, x1] = x_range;
    let [y0, y1] = y_range;
    if levels.is_empty()
        || !x0.is_finite()
        || !x1.is_finite()
        || !y0.is_finite()
        || !y1.is_finite()
        || x0 >= x1
        || y0 >= y1
    {
        return Vec::new();
    }

    let dx = (x1 - x0) / nx as f64;
    let dy = (y1 - y0) / ny as f64;
    let xs: Vec<f64> = (0..=nx)
        .map(|i| if i == nx { x1 } else { x0 + i as f64 * dx })
        .collect();
    let ys: Vec<f64> = (0..=ny)
        .map(|j| if j == ny { y1 } else { y0 + j as f64 * dy })
        .collect();

    let mut base_values = Vec::with_capacity((nx + 1) * (ny + 1));
    for &y in &ys {
        for &x in &xs {
            base_values.push(f(x, y));
        }
    }

    let domain = GridDomain {
        x_range,
        y_range,
        dx,
        dy,
    };

    let mut workspace = MarchingWorkspace::new();
    let mut out = Vec::with_capacity(levels.len());
    for &level in levels {
        if !level.is_finite() {
            continue;
        }
        let grid = MarchingGrid {
            xs: &xs,
            ys: &ys,
            values: &base_values,
            level,
            sign_rule: SignRule::NonNegativeFinite,
            clamp_bounds: None,
        };
        let shifted_f = |x: f64, y: f64| f(x, y) - level;
        let shifted_grad = |x: f64, y: f64| {
            let (v, gx, gy) = f_grad(x, y);
            (v - level, gx, gy)
        };
        let refine_fn = |p0: [f64; 2], meta: EdgeMeta| {
            refine_implicit_point(p0, meta, &shifted_f, &shifted_grad, domain)
        };
        let branches = workspace
            .extract(
                &grid,
                &|cx, cy| (f(cx, cy) - level) >= 0.0,
                Some(&refine_fn),
            )
            .into_iter()
            .filter(|chain| chain.points.len() >= 2)
            .map(|chain| {
                chain
                    .points
                    .into_iter()
                    .map(|[x, y]| SamplePoint { x, y })
                    .collect()
            })
            .collect();
        out.push((level, branches));
    }
    out
}

fn sample_implicit_inner(
    f: &dyn Fn(f64, f64) -> f64,
    f_grad: Option<&dyn Fn(f64, f64) -> (f64, f64, f64)>,
    x_range: [f64; 2],
    y_range: [f64; 2],
    nx: usize,
    ny: usize,
) -> Vec<Vec<SamplePoint>> {
    let nx = nx.max(8);
    let ny = ny.max(8);
    let [x0, x1] = x_range;
    let [y0, y1] = y_range;
    if !x0.is_finite()
        || !x1.is_finite()
        || !y0.is_finite()
        || !y1.is_finite()
        || x0 >= x1
        || y0 >= y1
    {
        return Vec::new();
    }

    let dx = (x1 - x0) / nx as f64;
    let dy = (y1 - y0) / ny as f64;
    let xs: Vec<f64> = (0..=nx)
        .map(|i| if i == nx { x1 } else { x0 + i as f64 * dx })
        .collect();
    let ys: Vec<f64> = (0..=ny)
        .map(|j| if j == ny { y1 } else { y0 + j as f64 * dy })
        .collect();

    let mut values = Vec::with_capacity((nx + 1) * (ny + 1));
    for &y in &ys {
        for &x in &xs {
            values.push(f(x, y));
        }
    }

    let grid = MarchingGrid {
        xs: &xs,
        ys: &ys,
        values: &values,
        level: 0.0,
        sign_rule: SignRule::NonNegativeFinite,
        clamp_bounds: None,
    };

    let domain = GridDomain {
        x_range,
        y_range,
        dx,
        dy,
    };

    let refine_fn;
    let refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]> = match f_grad {
        Some(grad_fn) => {
            refine_fn =
                |p0: [f64; 2], meta: EdgeMeta| refine_implicit_point(p0, meta, f, grad_fn, domain);
            Some(&refine_fn)
        }
        None => None,
    };

    extract_marching_contours(&grid, &|cx, cy| f(cx, cy) >= 0.0, refine)
        .into_iter()
        .filter(|chain| chain.points.len() >= 2)
        .map(|chain| {
            chain
                .points
                .into_iter()
                .map(|[x, y]| SamplePoint { x, y })
                .collect()
        })
        .collect()
}

#[derive(Clone, Copy)]
struct GridDomain {
    x_range: [f64; 2],
    y_range: [f64; 2],
    dx: f64,
    dy: f64,
}

fn refine_implicit_point(
    p0: [f64; 2],
    meta: EdgeMeta,
    f: &dyn Fn(f64, f64) -> f64,
    f_grad: &dyn Fn(f64, f64) -> (f64, f64, f64),
    domain: GridDomain,
) -> [f64; 2] {
    let mut cur = p0;
    let (mut cur_val, mut gx, mut gy) = f_grad(cur[0], cur[1]);

    for step_idx in 0..MAX_NEWTON_STEPS {
        if !cur_val.is_finite() || !gx.is_finite() || !gy.is_finite() || cur_val == 0.0 {
            break;
        }
        let (sx, sy) = if meta.on_border {
            match meta.axis {
                EdgeAxis::Horizontal => {
                    if gx.abs() <= MIN_AXIS_DERIV {
                        break;
                    }
                    (-cur_val / gx, 0.0)
                }
                EdgeAxis::Vertical => {
                    if gy.abs() <= MIN_AXIS_DERIV {
                        break;
                    }
                    (0.0, -cur_val / gy)
                }
            }
        } else {
            let g2 = gx * gx + gy * gy;
            if !g2.is_finite() || g2 <= MIN_GRAD_SQ {
                break;
            }
            (-cur_val * gx / g2, -cur_val * gy / g2)
        };
        if !sx.is_finite() || !sy.is_finite() {
            break;
        }
        let norm_step = (sx / domain.dx).hypot(sy / domain.dy);
        if !norm_step.is_finite() || !(MIN_CELL_STEP..=MAX_CELL_STEP).contains(&norm_step) {
            break;
        }

        let cand = [cur[0] + sx, cur[1] + sy];
        let in_edge_span = match meta.axis {
            EdgeAxis::Horizontal => {
                (meta.span[0]..=meta.span[1]).contains(&cand[0])
                    && (domain.y_range[0]..=domain.y_range[1]).contains(&cand[1])
            }
            EdgeAxis::Vertical => {
                (domain.x_range[0]..=domain.x_range[1]).contains(&cand[0])
                    && (meta.span[0]..=meta.span[1]).contains(&cand[1])
            }
        };
        if !in_edge_span
            || ((cand[0] - p0[0]) / domain.dx).hypot((cand[1] - p0[1]) / domain.dy) > MAX_CELL_STEP
        {
            break;
        }

        if step_idx + 1 < MAX_NEWTON_STEPS {
            let (nv, ngx, ngy) = f_grad(cand[0], cand[1]);
            if !nv.is_finite() || nv.abs() >= cur_val.abs() {
                break;
            }
            cur = cand;
            cur_val = nv;
            gx = ngx;
            gy = ngy;
        } else {
            let nv = f(cand[0], cand[1]);
            if !nv.is_finite() || nv.abs() >= cur_val.abs() {
                break;
            }
            cur = cand;
        }
    }

    cur
}
