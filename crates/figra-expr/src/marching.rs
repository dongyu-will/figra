use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GridEdge {
    H(usize, usize),
    V(usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeAxis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct EdgeMeta {
    pub axis: EdgeAxis,
    pub span: [f64; 2],
    pub on_border: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SignRule {
    NonNegativeFinite,
    StrictlyPositive,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct MarchingGrid<'a> {
    pub xs: &'a [f64],
    pub ys: &'a [f64],
    pub values: &'a [f64],
    pub sign_rule: SignRule,
    pub clamp_bounds: Option<([f64; 2], [f64; 2])>,
}

#[derive(Debug, Clone)]
pub(crate) struct ContourChain {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

struct EdgeEntry {
    point: [f64; 2],
    segs: [Option<usize>; 2],
}

pub(crate) fn extract_marching_contours(
    grid: &MarchingGrid<'_>,
    saddle_bit: &dyn Fn(f64, f64) -> bool,
    refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]>,
) -> Vec<ContourChain> {
    let nx_pts = grid.xs.len();
    let ny_pts = grid.ys.len();
    if nx_pts < 2 || ny_pts < 2 || nx_pts.checked_mul(ny_pts) != Some(grid.values.len()) {
        return Vec::new();
    }
    if let Some(([bx0, bx1], [by0, by1])) = grid.clamp_bounds
        && (!bx0.is_finite()
            || !bx1.is_finite()
            || !by0.is_finite()
            || !by1.is_finite()
            || bx0 > bx1
            || by0 > by1)
    {
        return Vec::new();
    }

    let cols = nx_pts - 1;
    let rows = ny_pts - 1;
    let stride = nx_pts;

    let mut segments: Vec<(GridEdge, GridEdge)> = Vec::new();
    let mut edges: HashMap<GridEdge, EdgeEntry> = HashMap::new();

    for j in 0..rows {
        for i in 0..cols {
            let v0 = grid.values[j * stride + i];
            let v1 = grid.values[j * stride + (i + 1)];
            let v2 = grid.values[(j + 1) * stride + (i + 1)];
            let v3 = grid.values[(j + 1) * stride + i];

            let mask = match grid.sign_rule {
                SignRule::NonNegativeFinite => {
                    if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() || !v3.is_finite() {
                        continue;
                    }
                    u8::from(v0 >= 0.0)
                        | (u8::from(v1 >= 0.0) << 1)
                        | (u8::from(v2 >= 0.0) << 2)
                        | (u8::from(v3 >= 0.0) << 3)
                }
                SignRule::StrictlyPositive => {
                    u8::from(v0 > 0.0)
                        | (u8::from(v1 > 0.0) << 1)
                        | (u8::from(v2 > 0.0) << 2)
                        | (u8::from(v3 > 0.0) << 3)
                }
            };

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
                5 | 10 => {
                    let cx = 0.5 * (grid.xs[i] + grid.xs[i + 1]);
                    let cy = 0.5 * (grid.ys[j] + grid.ys[j + 1]);
                    if (mask == 5) == saddle_bit(cx, cy) {
                        pairs = [(3, 2), (0, 1)];
                    } else {
                        pairs = [(3, 0), (1, 2)];
                    }
                    2
                }
                _ => continue,
            };

            let cell_edge = |edge_idx: u8| -> GridEdge {
                match edge_idx {
                    0 => GridEdge::H(i, j),
                    1 => GridEdge::V(i + 1, j),
                    2 => GridEdge::H(i, j + 1),
                    _ => GridEdge::V(i, j),
                }
            };

            for &(ea_idx, eb_idx) in &pairs[..count] {
                let ea = cell_edge(ea_idx);
                let eb = cell_edge(eb_idx);
                let seg_idx = segments.len();
                segments.push((ea, eb));
                record_edge_seg(&mut edges, grid, refine, ea, seg_idx);
                record_edge_seg(&mut edges, grid, refine, eb, seg_idx);
            }
        }
    }

    stitch_segments(&segments, &edges)
}

fn interp_t(va: f64, vb: f64) -> f64 {
    let denom = va - vb;
    if denom.abs() < 1e-14 {
        0.5
    } else {
        (va / denom).clamp(0.0, 1.0)
    }
}

fn compute_edge_point(
    grid: &MarchingGrid<'_>,
    edge: GridEdge,
    refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]>,
) -> [f64; 2] {
    let stride = grid.xs.len();
    let cols = stride - 1;
    let rows = grid.ys.len() - 1;

    let (raw_pt, meta) = match edge {
        GridEdge::H(i, j) => {
            let va = grid.values[j * stride + i];
            let vb = grid.values[j * stride + (i + 1)];
            let t = interp_t(va, vb);
            let span = [grid.xs[i], grid.xs[i + 1]];
            let x = span[0] + t * (span[1] - span[0]);
            let y = grid.ys[j];
            let meta = EdgeMeta {
                axis: EdgeAxis::Horizontal,
                span,
                on_border: j == 0 || j == rows,
            };
            ([x, y], meta)
        }
        GridEdge::V(i, j) => {
            let va = grid.values[j * stride + i];
            let vb = grid.values[(j + 1) * stride + i];
            let t = interp_t(va, vb);
            let x = grid.xs[i];
            let span = [grid.ys[j], grid.ys[j + 1]];
            let y = span[0] + t * (span[1] - span[0]);
            let meta = EdgeMeta {
                axis: EdgeAxis::Vertical,
                span,
                on_border: i == 0 || i == cols,
            };
            ([x, y], meta)
        }
    };

    let mut pt = match refine {
        Some(refine_fn) => refine_fn(raw_pt, meta),
        None => raw_pt,
    };
    if let Some(([x0, x1], [y0, y1])) = grid.clamp_bounds {
        pt = [pt[0].clamp(x0, x1), pt[1].clamp(y0, y1)];
    }
    pt
}

fn record_edge_seg(
    edges: &mut HashMap<GridEdge, EdgeEntry>,
    grid: &MarchingGrid<'_>,
    refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]>,
    edge: GridEdge,
    seg_idx: usize,
) {
    let entry = edges.entry(edge).or_insert_with(|| EdgeEntry {
        point: compute_edge_point(grid, edge, refine),
        segs: [None, None],
    });
    if entry.segs[0].is_none() {
        entry.segs[0] = Some(seg_idx);
    } else if entry.segs[1].is_none() {
        entry.segs[1] = Some(seg_idx);
    }
}

fn next_unvisited(
    edges: &HashMap<GridEdge, EdgeEntry>,
    edge: GridEdge,
    visited: &[bool],
) -> Option<usize> {
    let entry = edges.get(&edge)?;
    entry
        .segs
        .iter()
        .flatten()
        .copied()
        .find(|&idx| !visited[idx])
}

fn walk_from(
    segments: &[(GridEdge, GridEdge)],
    edges: &HashMap<GridEdge, EdgeEntry>,
    visited: &mut [bool],
    mut cur_edge: GridEdge,
    stop_edge: Option<GridEdge>,
    out: &mut Vec<[f64; 2]>,
) -> bool {
    while let Some(seg_idx) = next_unvisited(edges, cur_edge, visited) {
        visited[seg_idx] = true;
        let (ea, eb) = segments[seg_idx];
        let next_edge = if ea == cur_edge { eb } else { ea };
        out.push(edges[&next_edge].point);
        cur_edge = next_edge;
        if stop_edge == Some(cur_edge) {
            return true;
        }
    }
    false
}

fn stitch_segments(
    segments: &[(GridEdge, GridEdge)],
    edges: &HashMap<GridEdge, EdgeEntry>,
) -> Vec<ContourChain> {
    let mut visited = vec![false; segments.len()];
    let mut chains = Vec::new();

    for start_idx in 0..segments.len() {
        if visited[start_idx] {
            continue;
        }
        visited[start_idx] = true;
        let (start_edge, end_edge) = segments[start_idx];

        let mut forward = vec![edges[&start_edge].point, edges[&end_edge].point];
        let closed = walk_from(
            segments,
            edges,
            &mut visited,
            end_edge,
            Some(start_edge),
            &mut forward,
        );

        if !closed {
            let mut backward = Vec::new();
            walk_from(
                segments,
                edges,
                &mut visited,
                start_edge,
                None,
                &mut backward,
            );
            if !backward.is_empty() {
                backward.reverse();
                backward.extend(forward);
                forward = backward;
            }
        }

        chains.push(ContourChain {
            points: forward,
            closed,
        });
    }

    chains
}
