use crate::ast::{BinaryOp, Expr, UnaryOp};
use crate::eval::eval_with_map;
use crate::marching::{MarchingGrid, SignRule, extract_marching_contours};
use std::collections::HashMap;
use std::f64::consts::{E, PI};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearCoeffs {
    pub a: f64,
    pub b: f64,
    pub c: f64,
}

impl LinearCoeffs {
    const fn constant(c: f64) -> Self {
        Self { a: 0.0, b: 0.0, c }
    }

    fn is_constant(&self) -> bool {
        self.a == 0.0 && self.b == 0.0
    }
}

pub fn inspect_linear_xy(expr: &Expr, base_vars: &HashMap<String, f64>) -> Option<LinearCoeffs> {
    match expr {
        Expr::Number(n) => Some(LinearCoeffs::constant(*n)),
        Expr::ConstPi => Some(LinearCoeffs::constant(PI)),
        Expr::ConstE => Some(LinearCoeffs::constant(E)),
        Expr::Var(name) => match name.as_str() {
            "x" => Some(LinearCoeffs {
                a: 1.0,
                b: 0.0,
                c: 0.0,
            }),
            "y" => Some(LinearCoeffs {
                a: 0.0,
                b: 1.0,
                c: 0.0,
            }),
            _ => base_vars.get(name).copied().map(LinearCoeffs::constant),
        },
        Expr::Unary(UnaryOp::Neg, inner) => {
            let k = inspect_linear_xy(inner, base_vars)?;
            Some(LinearCoeffs {
                a: -k.a,
                b: -k.b,
                c: -k.c,
            })
        }
        Expr::Binary(op, lhs, rhs) => {
            let l = inspect_linear_xy(lhs, base_vars)?;
            let r = inspect_linear_xy(rhs, base_vars)?;
            match op {
                BinaryOp::Add => Some(LinearCoeffs {
                    a: l.a + r.a,
                    b: l.b + r.b,
                    c: l.c + r.c,
                }),
                BinaryOp::Sub => Some(LinearCoeffs {
                    a: l.a - r.a,
                    b: l.b - r.b,
                    c: l.c - r.c,
                }),
                BinaryOp::Mul => {
                    if l.is_constant() {
                        Some(LinearCoeffs {
                            a: l.c * r.a,
                            b: l.c * r.b,
                            c: l.c * r.c,
                        })
                    } else if r.is_constant() {
                        Some(LinearCoeffs {
                            a: l.a * r.c,
                            b: l.b * r.c,
                            c: l.c * r.c,
                        })
                    } else {
                        None
                    }
                }
                BinaryOp::Div => {
                    if r.is_constant() && r.c.abs() > 1e-15 {
                        Some(LinearCoeffs {
                            a: l.a / r.c,
                            b: l.b / r.c,
                            c: l.c / r.c,
                        })
                    } else {
                        None
                    }
                }
                BinaryOp::Pow => {
                    if r.is_constant() {
                        if (r.c - 1.0).abs() < 1e-12 {
                            Some(l)
                        } else if r.c.abs() < 1e-12 {
                            Some(LinearCoeffs::constant(1.0))
                        } else if l.is_constant() {
                            let v = l.c.powf(r.c);
                            v.is_finite().then_some(LinearCoeffs::constant(v))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            }
        }
        Expr::Call(_, args) => {
            for arg in args {
                if !inspect_linear_xy(arg, base_vars)?.is_constant() {
                    return None;
                }
            }
            let val = eval_with_map(expr, base_vars);
            val.is_finite().then_some(LinearCoeffs::constant(val))
        }
    }
}

/// Clips a polygon against the half-plane `a * x + b * y + c <= 0` using Sutherland-Hodgman.
pub fn clip_polygon_half_plane(poly: &[[f64; 2]], a: f64, b: f64, c: f64) -> Vec<[f64; 2]> {
    if poly.is_empty() {
        return Vec::new();
    }
    let scale = (a * a + b * b).sqrt().max(1.0);
    let eps = 1e-11 * scale;
    let eval = |p: [f64; 2]| a * p[0] + b * p[1] + c;

    let mut out = Vec::with_capacity(poly.len() + 2);
    let n = poly.len();
    for i in 0..n {
        let cur = poly[i];
        let next = poly[(i + 1) % n];
        let d_cur = eval(cur);
        let d_next = eval(next);
        let in_cur = d_cur <= eps;
        let in_next = d_next <= eps;

        match (in_cur, in_next) {
            (true, true) => out.push(next),
            (true, false) => {
                let denom = d_cur - d_next;
                if denom.abs() > 1e-15 {
                    let t = (d_cur / denom).clamp(0.0, 1.0);
                    out.push([
                        cur[0] + t * (next[0] - cur[0]),
                        cur[1] + t * (next[1] - cur[1]),
                    ]);
                }
            }
            (false, true) => {
                let denom = d_cur - d_next;
                if denom.abs() > 1e-15 {
                    let t = (d_cur / denom).clamp(0.0, 1.0);
                    out.push([
                        cur[0] + t * (next[0] - cur[0]),
                        cur[1] + t * (next[1] - cur[1]),
                    ]);
                }
                out.push(next);
            }
            (false, false) => {}
        }
    }
    out
}

/// Samples closed polygon loops for the feasible region `eval_max(x, y) <= 0`
/// over `x_range x y_range` using padded Marching Squares so contours close cleanly
/// along the viewport boundary.
pub fn sample_inequality_regions(
    eval_max: &dyn Fn(f64, f64) -> f64,
    x_range: [f64; 2],
    y_range: [f64; 2],
    nx: usize,
    ny: usize,
) -> Vec<Vec<[f64; 2]>> {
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

    // Padded grid has (nx + 3) x (ny + 3) vertices:
    // interior indices 1..=nx+1 map to [x0, x1], outer ring (0 and nx+2) is strictly infeasible (+1.0).
    let gw = nx + 2;
    let gh = ny + 2;
    let stride = gw + 1;
    let xs: Vec<f64> = (0..=gw)
        .map(|i| {
            if i == nx + 1 {
                x1
            } else {
                x0 + (i as f64 - 1.0) * dx
            }
        })
        .collect();
    let ys: Vec<f64> = (0..=gh)
        .map(|j| {
            if j == ny + 1 {
                y1
            } else {
                y0 + (j as f64 - 1.0) * dy
            }
        })
        .collect();

    let mut values = vec![1.0_f64; stride * (gh + 1)];
    for j in 1..=ny + 1 {
        let y = ys[j];
        for i in 1..=nx + 1 {
            let x = xs[i];
            let v = eval_max(x, y);
            values[j * stride + i] = if v.is_finite() { v } else { 1.0 };
        }
    }

    let grid = MarchingGrid {
        xs: &xs,
        ys: &ys,
        values: &values,
        level: 0.0,
        sign_rule: SignRule::StrictlyPositive,
        clamp_bounds: Some(([x0, x1], [y0, y1])),
    };

    let chains = extract_marching_contours(
        &grid,
        &|cx, cy| {
            let vc = eval_max(cx.clamp(x0, x1), cy.clamp(y0, y1));
            !vc.is_finite() || vc > 0.0
        },
        None,
    );

    let min_area = 1e-9 * (x1 - x0) * (y1 - y0);
    let mut polygons = Vec::new();
    for chain in chains {
        let mut loop_pts = chain.points;
        if let (Some(&first), Some(&last)) = (loop_pts.first(), loop_pts.last())
            && loop_pts.len() >= 2
            && (chain.closed || (first[0] - last[0]).hypot(first[1] - last[1]) < 1e-12)
        {
            loop_pts.pop();
        }
        if loop_pts.len() >= 3 && polygon_area(&loop_pts).abs() > min_area {
            polygons.push(loop_pts);
        }
    }

    polygons
}

fn polygon_area(pts: &[[f64; 2]]) -> f64 {
    let mut acc = 0.0;
    let n = pts.len();
    for i in 0..n {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % n];
        acc += p0[0] * p1[1] - p1[0] * p0[1];
    }
    0.5 * acc
}
