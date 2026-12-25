#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub level: f64,
    pub sign_rule: SignRule,
    pub clamp_bounds: Option<([f64; 2], [f64; 2])>,
}

#[derive(Debug, Clone)]
pub(crate) struct ContourChain {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

const NO_EDGE: u32 = u32::MAX;
const NO_SEG: u32 = u32::MAX;

struct EdgeEntry {
    point: [f64; 2],
    segs: [u32; 2],
}

/// Reusable scratch buffers for marching-squares extraction across multiple contour levels.
pub(crate) struct MarchingWorkspace {
    h_edge_ids: Vec<u32>,
    v_edge_ids: Vec<u32>,
    touched_h: Vec<usize>,
    touched_v: Vec<usize>,
    entries: Vec<EdgeEntry>,
    segments: Vec<(u32, u32)>,
    visited: Vec<bool>,
}

impl MarchingWorkspace {
    pub(crate) fn new() -> Self {
        Self {
            h_edge_ids: Vec::new(),
            v_edge_ids: Vec::new(),
            touched_h: Vec::new(),
            touched_v: Vec::new(),
            entries: Vec::new(),
            segments: Vec::new(),
            visited: Vec::new(),
        }
    }

    fn prepare(&mut self, h_len: usize, v_len: usize) {
        if self.h_edge_ids.len() != h_len {
            self.h_edge_ids.clear();
            self.h_edge_ids.resize(h_len, NO_EDGE);
            self.touched_h.clear();
        } else {
            for slot in self.touched_h.drain(..) {
                self.h_edge_ids[slot] = NO_EDGE;
            }
        }
        if self.v_edge_ids.len() != v_len {
            self.v_edge_ids.clear();
            self.v_edge_ids.resize(v_len, NO_EDGE);
            self.touched_v.clear();
        } else {
            for slot in self.touched_v.drain(..) {
                self.v_edge_ids[slot] = NO_EDGE;
            }
        }
        self.entries.clear();
        self.segments.clear();
        self.visited.clear();
    }

    fn record_edge_seg(
        &mut self,
        grid: &MarchingGrid<'_>,
        refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]>,
        edge: GridEdge,
        seg_idx: u32,
    ) -> u32 {
        let stride = grid.xs.len();
        let cols = stride - 1;
        let existing = match edge {
            GridEdge::H(i, j) => self.h_edge_ids[j * cols + i],
            GridEdge::V(i, j) => self.v_edge_ids[j * stride + i],
        };
        if existing == NO_EDGE {
            let edge_id = self.entries.len() as u32;
            self.entries.push(EdgeEntry {
                point: compute_edge_point(grid, edge, refine),
                segs: [seg_idx, NO_SEG],
            });
            match edge {
                GridEdge::H(i, j) => {
                    let slot = j * cols + i;
                    self.h_edge_ids[slot] = edge_id;
                    self.touched_h.push(slot);
                }
                GridEdge::V(i, j) => {
                    let slot = j * stride + i;
                    self.v_edge_ids[slot] = edge_id;
                    self.touched_v.push(slot);
                }
            }
            edge_id
        } else {
            let entry = &mut self.entries[existing as usize];
            if entry.segs[0] == NO_SEG {
                entry.segs[0] = seg_idx;
            } else if entry.segs[1] == NO_SEG {
                entry.segs[1] = seg_idx;
            }
            existing
        }
    }

    pub(crate) fn extract(
        &mut self,
        grid: &MarchingGrid<'_>,
        saddle_bit: &dyn Fn(f64, f64) -> bool,
        refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]>,
    ) -> Vec<ContourChain> {
        let nx_pts = grid.xs.len();
        let ny_pts = grid.ys.len();
        if nx_pts < 2
            || ny_pts < 2
            || !grid.level.is_finite()
            || nx_pts.checked_mul(ny_pts) != Some(grid.values.len())
        {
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
        let h_len = cols * ny_pts;
        let v_len = rows * nx_pts;
        if h_len.saturating_add(v_len) >= NO_EDGE as usize {
            return Vec::new();
        }

        self.prepare(h_len, v_len);

        let level = grid.level;
        for j in 0..rows {
            let row0 = j * stride;
            let row1 = (j + 1) * stride;
            for i in 0..cols {
                let v0 = grid.values[row0 + i] - level;
                let v1 = grid.values[row0 + (i + 1)] - level;
                let v2 = grid.values[row1 + (i + 1)] - level;
                let v3 = grid.values[row1 + i] - level;

                let mask = match grid.sign_rule {
                    SignRule::NonNegativeFinite => {
                        if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() || !v3.is_finite()
                        {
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
                    let seg_idx = self.segments.len() as u32;
                    let ea_id = self.record_edge_seg(grid, refine, cell_edge(ea_idx), seg_idx);
                    let eb_id = self.record_edge_seg(grid, refine, cell_edge(eb_idx), seg_idx);
                    self.segments.push((ea_id, eb_id));
                }
            }
        }

        stitch_segments(&self.segments, &self.entries, &mut self.visited)
    }
}

pub(crate) fn extract_marching_contours(
    grid: &MarchingGrid<'_>,
    saddle_bit: &dyn Fn(f64, f64) -> bool,
    refine: Option<&dyn Fn([f64; 2], EdgeMeta) -> [f64; 2]>,
) -> Vec<ContourChain> {
    let mut workspace = MarchingWorkspace::new();
    workspace.extract(grid, saddle_bit, refine)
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
    let level = grid.level;

    let (raw_pt, meta) = match edge {
        GridEdge::H(i, j) => {
            let va = grid.values[j * stride + i] - level;
            let vb = grid.values[j * stride + (i + 1)] - level;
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
            let va = grid.values[j * stride + i] - level;
            let vb = grid.values[(j + 1) * stride + i] - level;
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

#[inline]
fn next_unvisited(entries: &[EdgeEntry], edge_id: u32, visited: &[bool]) -> Option<usize> {
    let segs = entries[edge_id as usize].segs;
    if segs[0] != NO_SEG && !visited[segs[0] as usize] {
        return Some(segs[0] as usize);
    }
    if segs[1] != NO_SEG && !visited[segs[1] as usize] {
        return Some(segs[1] as usize);
    }
    None
}

fn walk_from(
    segments: &[(u32, u32)],
    entries: &[EdgeEntry],
    visited: &mut [bool],
    mut cur_edge: u32,
    stop_edge: Option<u32>,
    out: &mut Vec<[f64; 2]>,
) -> bool {
    while let Some(seg_idx) = next_unvisited(entries, cur_edge, visited) {
        visited[seg_idx] = true;
        let (ea, eb) = segments[seg_idx];
        let next_edge = if ea == cur_edge { eb } else { ea };
        out.push(entries[next_edge as usize].point);
        cur_edge = next_edge;
        if stop_edge == Some(cur_edge) {
            return true;
        }
    }
    false
}

fn stitch_segments(
    segments: &[(u32, u32)],
    entries: &[EdgeEntry],
    visited: &mut Vec<bool>,
) -> Vec<ContourChain> {
    visited.clear();
    visited.resize(segments.len(), false);
    let mut chains = Vec::new();

    for start_idx in 0..segments.len() {
        if visited[start_idx] {
            continue;
        }
        visited[start_idx] = true;
        let (start_edge, end_edge) = segments[start_idx];

        let mut forward = vec![
            entries[start_edge as usize].point,
            entries[end_edge as usize].point,
        ];
        let closed = walk_from(
            segments,
            entries,
            visited,
            end_edge,
            Some(start_edge),
            &mut forward,
        );

        if !closed {
            let mut backward = Vec::new();
            walk_from(segments, entries, visited, start_edge, None, &mut backward);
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
