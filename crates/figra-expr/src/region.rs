use crate::ast::{BinaryOp, Expr, UnaryOp};
use crate::eval::eval_with_map;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GridEdge {
    H(usize, usize),
    V(usize, usize),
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
    let gw = nx + 2; // number of cells in x
    let gh = ny + 2; // number of cells in y
    let stride = gw + 1;
    let mut grid = vec![1.0_f64; (gw + 1) * (gh + 1)];

    let coord_x = |i: usize| -> f64 { x0 + (i as f64 - 1.0) * dx };
    let coord_y = |j: usize| -> f64 { y0 + (j as f64 - 1.0) * dy };

    for j in 1..=ny + 1 {
        let y = if j == ny + 1 { y1 } else { coord_y(j) };
        for i in 1..=nx + 1 {
            let x = if i == nx + 1 { x1 } else { coord_x(i) };
            let v = eval_max(x, y);
            grid[j * stride + i] = if v.is_finite() { v } else { 1.0 };
        }
    }

    let mut segments: Vec<((GridEdge, [f64; 2]), (GridEdge, [f64; 2]))> = Vec::new();
    let mut edge_to_segs: HashMap<GridEdge, [Option<usize>; 2]> = HashMap::new();

    for j in 0..gh {
        let y_bot = coord_y(j);
        let y_top = coord_y(j + 1);
        for i in 0..gw {
            let x_left = coord_x(i);
            let x_right = coord_x(i + 1);

            let v0 = grid[j * stride + i];
            let v1 = grid[j * stride + (i + 1)];
            let v2 = grid[(j + 1) * stride + (i + 1)];
            let v3 = grid[(j + 1) * stride + i];

            // Outside bit = 1 iff v > 0.0; inside iff v <= 0.0.
            let mask = ((v0 > 0.0) as u8)
                | (((v1 > 0.0) as u8) << 1)
                | (((v2 > 0.0) as u8) << 2)
                | (((v3 > 0.0) as u8) << 3);

            if mask == 0 || mask == 15 {
                continue;
            }

            let eval_center = || -> f64 {
                if i == 0 || i == gw - 1 || j == 0 || j == gh - 1 {
                    1.0
                } else {
                    let cx = (0.5 * (x_left + x_right)).clamp(x0, x1);
                    let cy = (0.5 * (y_bot + y_top)).clamp(y0, y1);
                    let vc = eval_max(cx, cy);
                    if vc.is_finite() { vc } else { 1.0 }
                }
            };

            let pairs: [(u8, u8); 2];
            let count: usize = match mask {
                1 | 14 => {
                    pairs = [(3, 0), (0, 0)];
                    1
                }
                2 | 13 => {
                    pairs = [(0, 1), (0, 0)];
                    1
                }
                3 | 12 => {
                    pairs = [(3, 1), (0, 0)];
                    1
                }
                4 | 11 => {
                    pairs = [(1, 2), (0, 0)];
                    1
                }
                6 | 9 => {
                    pairs = [(0, 2), (0, 0)];
                    1
                }
                7 | 8 => {
                    pairs = [(3, 2), (0, 0)];
                    1
                }
                5 => {
                    if eval_center() > 0.0 {
                        pairs = [(3, 2), (0, 1)];
                    } else {
                        pairs = [(3, 0), (1, 2)];
                    }
                    2
                }
                10 => {
                    if eval_center() > 0.0 {
                        pairs = [(3, 0), (1, 2)];
                    } else {
                        pairs = [(3, 2), (0, 1)];
                    }
                    2
                }
                _ => continue,
            };

            let eval_edge = |edge_idx: u8| -> (GridEdge, [f64; 2]) {
                match edge_idx {
                    0 => {
                        let t = interp_zero(v0, v1);
                        let x = (x_left + t * (x_right - x_left)).clamp(x0, x1);
                        let y = y_bot.clamp(y0, y1);
                        (GridEdge::H(i, j), [x, y])
                    }
                    1 => {
                        let t = interp_zero(v1, v2);
                        let x = x_right.clamp(x0, x1);
                        let y = (y_bot + t * (y_top - y_bot)).clamp(y0, y1);
                        (GridEdge::V(i + 1, j), [x, y])
                    }
                    2 => {
                        let t = interp_zero(v3, v2);
                        let x = (x_left + t * (x_right - x_left)).clamp(x0, x1);
                        let y = y_top.clamp(y0, y1);
                        (GridEdge::H(i, j + 1), [x, y])
                    }
                    _ => {
                        let t = interp_zero(v0, v3);
                        let x = x_left.clamp(x0, x1);
                        let y = (y_bot + t * (y_top - y_bot)).clamp(y0, y1);
                        (GridEdge::V(i, j), [x, y])
                    }
                }
            };

            for &(ea, eb) in &pairs[..count] {
                let a = eval_edge(ea);
                let b = eval_edge(eb);
                let seg_idx = segments.len();
                segments.push((a, b));
                insert_edge_seg(&mut edge_to_segs, a.0, seg_idx);
                insert_edge_seg(&mut edge_to_segs, b.0, seg_idx);
            }
        }
    }

    let min_area = 1e-9 * (x1 - x0) * (y1 - y0);
    let mut visited = vec![false; segments.len()];
    let mut polygons = Vec::new();

    for start_idx in 0..segments.len() {
        if visited[start_idx] {
            continue;
        }
        visited[start_idx] = true;
        let ((start_edge, start_pt), (end_edge, end_pt)) = segments[start_idx];

        let mut loop_pts = vec![start_pt, end_pt];
        let mut cur_edge = end_edge;
        while let Some(next_idx) = next_unvisited(&edge_to_segs, cur_edge, &visited) {
            visited[next_idx] = true;
            let ((ea, pa), (eb, pb)) = segments[next_idx];
            if ea == cur_edge {
                loop_pts.push(pb);
                cur_edge = eb;
            } else {
                loop_pts.push(pa);
                cur_edge = ea;
            }
            if cur_edge == start_edge {
                break;
            }
        }

        // Remove closing duplicate if last == first
        if loop_pts.len() >= 2 {
            let first = loop_pts[0];
            let last = *loop_pts.last().unwrap();
            if (first[0] - last[0]).hypot(first[1] - last[1]) < 1e-12 {
                loop_pts.pop();
            }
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

fn interp_zero(va: f64, vb: f64) -> f64 {
    let denom = va - vb;
    if denom.abs() < 1e-14 {
        0.5
    } else {
        (va / denom).clamp(0.0, 1.0)
    }
}

fn insert_edge_seg(map: &mut HashMap<GridEdge, [Option<usize>; 2]>, edge: GridEdge, seg: usize) {
    let slot = map.entry(edge).or_insert([None, None]);
    if slot[0].is_none() {
        slot[0] = Some(seg);
    } else if slot[1].is_none() {
        slot[1] = Some(seg);
    }
}

fn next_unvisited(
    map: &HashMap<GridEdge, [Option<usize>; 2]>,
    edge: GridEdge,
    visited: &[bool],
) -> Option<usize> {
    let slots = map.get(&edge)?;
    for idx in slots.iter().flatten() {
        if !visited[*idx] {
            return Some(*idx);
        }
    }
    None
}
