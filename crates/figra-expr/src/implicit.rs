use crate::sampler::SamplePoint;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GridEdge {
    H(usize, usize),
    V(usize, usize),
}

/// Samples an implicit curve `f(x, y) = 0` over `x_range x y_range` using Marching Squares
/// with saddle disambiguation and exact topological edge chaining.
pub fn sample_implicit(
    f: &dyn Fn(f64, f64) -> f64,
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
    let stride = nx + 1;
    let mut grid = Vec::with_capacity((nx + 1) * (ny + 1));

    for j in 0..=ny {
        let y = if j == ny { y1 } else { y0 + j as f64 * dy };
        for i in 0..=nx {
            let x = if i == nx { x1 } else { x0 + i as f64 * dx };
            grid.push(f(x, y));
        }
    }

    let mut segments: Vec<((GridEdge, SamplePoint), (GridEdge, SamplePoint))> = Vec::new();
    let mut edge_to_segs: HashMap<GridEdge, [Option<usize>; 2]> = HashMap::new();

    for j in 0..ny {
        let y_bot = y0 + j as f64 * dy;
        let y_top = if j + 1 == ny {
            y1
        } else {
            y0 + (j + 1) as f64 * dy
        };
        for i in 0..nx {
            let x_left = x0 + i as f64 * dx;
            let x_right = if i + 1 == nx {
                x1
            } else {
                x0 + (i + 1) as f64 * dx
            };

            let v0 = grid[j * stride + i]; // BL
            let v1 = grid[j * stride + (i + 1)]; // BR
            let v2 = grid[(j + 1) * stride + (i + 1)]; // TR
            let v3 = grid[(j + 1) * stride + i]; // TL
            if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() || !v3.is_finite() {
                continue;
            }

            let mask = ((v0 >= 0.0) as u8)
                | (((v1 >= 0.0) as u8) << 1)
                | (((v2 >= 0.0) as u8) << 2)
                | (((v3 >= 0.0) as u8) << 3);

            if mask == 0 || mask == 15 {
                continue;
            }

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
                    let vc = f(0.5 * (x_left + x_right), 0.5 * (y_bot + y_top));
                    if vc >= 0.0 {
                        pairs = [(3, 2), (0, 1)];
                    } else {
                        pairs = [(3, 0), (1, 2)];
                    }
                    2
                }
                10 => {
                    let vc = f(0.5 * (x_left + x_right), 0.5 * (y_bot + y_top));
                    if vc >= 0.0 {
                        pairs = [(3, 0), (1, 2)];
                    } else {
                        pairs = [(3, 2), (0, 1)];
                    }
                    2
                }
                _ => continue,
            };

            let eval_edge = |edge_idx: u8| -> (GridEdge, SamplePoint) {
                match edge_idx {
                    0 => {
                        let t = interp_t(v0, v1);
                        (
                            GridEdge::H(i, j),
                            SamplePoint {
                                x: x_left + t * (x_right - x_left),
                                y: y_bot,
                            },
                        )
                    }
                    1 => {
                        let t = interp_t(v1, v2);
                        (
                            GridEdge::V(i + 1, j),
                            SamplePoint {
                                x: x_right,
                                y: y_bot + t * (y_top - y_bot),
                            },
                        )
                    }
                    2 => {
                        let t = interp_t(v3, v2);
                        (
                            GridEdge::H(i, j + 1),
                            SamplePoint {
                                x: x_left + t * (x_right - x_left),
                                y: y_top,
                            },
                        )
                    }
                    _ => {
                        let t = interp_t(v0, v3);
                        (
                            GridEdge::V(i, j),
                            SamplePoint {
                                x: x_left,
                                y: y_bot + t * (y_top - y_bot),
                            },
                        )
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

    let mut visited = vec![false; segments.len()];
    let mut polylines = Vec::new();

    for start_idx in 0..segments.len() {
        if visited[start_idx] {
            continue;
        }
        visited[start_idx] = true;
        let ((start_edge, start_pt), (end_edge, end_pt)) = segments[start_idx];

        let mut forward = vec![start_pt, end_pt];
        let mut cur_edge = end_edge;
        let mut closed = false;
        while let Some(next_idx) = next_unvisited(&edge_to_segs, cur_edge, &visited) {
            visited[next_idx] = true;
            let ((ea, pa), (eb, pb)) = segments[next_idx];
            if ea == cur_edge {
                forward.push(pb);
                cur_edge = eb;
            } else {
                forward.push(pa);
                cur_edge = ea;
            }
            if cur_edge == start_edge {
                closed = true;
                break;
            }
        }

        if !closed {
            let mut backward = Vec::new();
            let mut b_edge = start_edge;
            while let Some(prev_idx) = next_unvisited(&edge_to_segs, b_edge, &visited) {
                visited[prev_idx] = true;
                let ((ea, pa), (eb, pb)) = segments[prev_idx];
                if ea == b_edge {
                    backward.push(pb);
                    b_edge = eb;
                } else {
                    backward.push(pa);
                    b_edge = ea;
                }
            }
            if !backward.is_empty() {
                backward.reverse();
                backward.extend(forward);
                forward = backward;
            }
        }

        if forward.len() >= 2 {
            polylines.push(forward);
        }
    }

    polylines
}

fn interp_t(va: f64, vb: f64) -> f64 {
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
