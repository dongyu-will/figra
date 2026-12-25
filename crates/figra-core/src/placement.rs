use crate::label::LabelMetrics;
use figra_scene::{ColorSpec, Direction8, LabelPlacement, NodeId, ScreenPoint, ScreenRect};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

const GRID_CELL_SIZE: f64 = 64.0;
const MAX_GRID_DIM: usize = 64;
const QUERY_EPS: f64 = 1e-6;

#[derive(Debug, Default)]
struct SpatialGrid {
    cols: usize,
    rows: usize,
    cell_w: f64,
    cell_h: f64,
    canvas_width_bits: u64,
    canvas_height_bits: u64,
    chunk_cells: Vec<Vec<usize>>,
    point_cells: Vec<Vec<usize>>,
    placed_cells: Vec<Vec<usize>>,
    indexed_chunks: usize,
    indexed_points: usize,
    indexed_placed: usize,
    built: bool,
}

impl SpatialGrid {
    fn invalidate(&mut self) {
        self.built = false;
    }

    fn reset(&mut self, canvas_width: f64, canvas_height: f64) {
        let (cols, rows, cell_w, cell_h) = if canvas_width.is_finite()
            && canvas_height.is_finite()
            && canvas_width > 0.0
            && canvas_height > 0.0
        {
            let cols = (canvas_width / GRID_CELL_SIZE)
                .ceil()
                .clamp(1.0, MAX_GRID_DIM as f64) as usize;
            let rows = (canvas_height / GRID_CELL_SIZE)
                .ceil()
                .clamp(1.0, MAX_GRID_DIM as f64) as usize;
            let cell_w = (canvas_width / cols as f64).max(GRID_CELL_SIZE);
            let cell_h = (canvas_height / rows as f64).max(GRID_CELL_SIZE);
            (cols, rows, cell_w, cell_h)
        } else {
            (1, 1, GRID_CELL_SIZE, GRID_CELL_SIZE)
        };

        let total_cells = cols * rows;
        self.cols = cols;
        self.rows = rows;
        self.cell_w = cell_w;
        self.cell_h = cell_h;
        self.canvas_width_bits = canvas_width.to_bits();
        self.canvas_height_bits = canvas_height.to_bits();
        self.chunk_cells.clear();
        self.chunk_cells.resize_with(total_cells, Vec::new);
        self.point_cells.clear();
        self.point_cells.resize_with(total_cells, Vec::new);
        self.placed_cells.clear();
        self.placed_cells.resize_with(total_cells, Vec::new);
        self.indexed_chunks = 0;
        self.indexed_points = 0;
        self.indexed_placed = 0;
        self.built = true;
    }

    fn cell_range(
        &self,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
    ) -> Option<(usize, usize, usize, usize)> {
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
            return None;
        }
        let max_col = (self.cols - 1) as f64;
        let max_row = (self.rows - 1) as f64;
        let x0 = (min_x / self.cell_w).floor().clamp(0.0, max_col) as usize;
        let x1 = (max_x / self.cell_w).floor().clamp(0.0, max_col) as usize;
        let y0 = (min_y / self.cell_h).floor().clamp(0.0, max_row) as usize;
        let y1 = (max_y / self.cell_h).floor().clamp(0.0, max_row) as usize;
        Some((x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1)))
    }

    fn insert_range(
        cells: &mut [Vec<usize>],
        cols: usize,
        range: (usize, usize, usize, usize),
        idx: usize,
    ) {
        let (x0, x1, y0, y1) = range;
        for cy in y0..=y1 {
            let row_offset = cy * cols;
            for cx in x0..=x1 {
                cells[row_offset + cx].push(idx);
            }
        }
    }

    fn insert_chunk(&mut self, idx: usize, bounds: ScreenRect) {
        let min_x = bounds.x.min(bounds.right());
        let max_x = bounds.x.max(bounds.right());
        let min_y = bounds.y.min(bounds.bottom());
        let max_y = bounds.y.max(bounds.bottom());
        if let Some(range) = self.cell_range(min_x, min_y, max_x, max_y) {
            Self::insert_range(&mut self.chunk_cells, self.cols, range, idx);
        }
    }

    fn insert_point(&mut self, idx: usize, pt: ScreenPoint, radius: f64) {
        if !radius.is_finite() {
            return;
        }
        let r = radius.max(0.0);
        if let Some(range) = self.cell_range(pt.x - r, pt.y - r, pt.x + r, pt.y + r) {
            Self::insert_range(&mut self.point_cells, self.cols, range, idx);
        }
    }

    fn insert_placed(&mut self, idx: usize, rect: ScreenRect) {
        let min_x = rect.x.min(rect.right());
        let max_x = rect.x.max(rect.right());
        let min_y = rect.y.min(rect.bottom());
        let max_y = rect.y.max(rect.bottom());
        if let Some(range) = self.cell_range(min_x, min_y, max_x, max_y) {
            Self::insert_range(&mut self.placed_cells, self.cols, range, idx);
        }
    }

    fn is_canvas_matching(&self, canvas_width: f64, canvas_height: f64) -> bool {
        self.built
            && self.canvas_width_bits == canvas_width.to_bits()
            && self.canvas_height_bits == canvas_height.to_bits()
    }

    fn is_chunks_valid(&self, chunk_count: usize, canvas_width: f64, canvas_height: f64) -> bool {
        self.is_canvas_matching(canvas_width, canvas_height) && self.indexed_chunks == chunk_count
    }

    fn is_points_valid(&self, point_count: usize, canvas_width: f64, canvas_height: f64) -> bool {
        self.is_canvas_matching(canvas_width, canvas_height) && self.indexed_points == point_count
    }

    fn is_placed_valid(&self, placed_count: usize, canvas_width: f64, canvas_height: f64) -> bool {
        self.is_canvas_matching(canvas_width, canvas_height) && self.indexed_placed == placed_count
    }

    fn query_cells<'a>(
        &'a self,
        cells: &'a [Vec<usize>],
        rect: ScreenRect,
        margin: f64,
        scratch: &'a mut Vec<usize>,
    ) -> Option<&'a [usize]> {
        if !margin.is_finite() {
            return None;
        }
        let pad = margin.max(0.0) + QUERY_EPS;
        let min_x = rect.x.min(rect.right()) - pad;
        let max_x = rect.x.max(rect.right()) + pad;
        let min_y = rect.y.min(rect.bottom()) - pad;
        let max_y = rect.y.max(rect.bottom()) + pad;
        let (x0, x1, y0, y1) = self.cell_range(min_x, min_y, max_x, max_y)?;

        if x0 == x1 && y0 == y1 {
            return Some(&cells[y0 * self.cols + x0]);
        }

        scratch.clear();
        for cy in y0..=y1 {
            let row_offset = cy * self.cols;
            for cx in x0..=x1 {
                scratch.extend_from_slice(&cells[row_offset + cx]);
            }
        }
        scratch.sort_unstable();
        scratch.dedup();
        Some(scratch.as_slice())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LabelPriority {
    Point = 0,
    Angle = 1,
    CurveOrRegion = 2,
    AxisTick = 3,
}

#[derive(Debug, Clone)]
pub struct PendingLabel {
    pub source: Option<NodeId>,
    pub anchor: ScreenPoint,
    pub alt_anchors: Vec<ScreenPoint>,
    pub latex: String,
    pub font_size: f64,
    pub color: ColorSpec,
    pub placement: LabelPlacement,
    pub centered_preferred: bool,
    pub priority: LabelPriority,
    pub metrics: LabelMetrics,
}

#[derive(Debug, Clone)]
pub struct PlacedLabel {
    pub source: Option<NodeId>,
    pub box_rect: ScreenRect,
    pub baseline_y: f64,
    pub anchor: ScreenPoint,
    pub latex: String,
    pub font_size: f64,
    pub color: ColorSpec,
}

#[derive(Debug, Clone, Copy)]
pub struct SegmentChunk {
    pub bounds: ScreenRect,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Default)]
pub struct ObstacleField {
    pub segments: Vec<(ScreenPoint, ScreenPoint)>,
    pub chunks: Vec<SegmentChunk>,
    pub point_markers: Vec<(ScreenPoint, f64)>,
    pub placed_rects: Vec<ScreenRect>,
    pub canvas_width: f64,
    pub canvas_height: f64,
    grid: SpatialGrid,
    #[cfg(test)]
    chunk_checks: AtomicUsize,
}

pub const MAX_OBSTACLE_SEGMENTS: usize = 24_000;

impl ObstacleField {
    pub fn new(canvas_width: f64, canvas_height: f64) -> Self {
        Self {
            segments: Vec::new(),
            chunks: Vec::new(),
            point_markers: Vec::new(),
            placed_rects: Vec::new(),
            canvas_width,
            canvas_height,
            grid: SpatialGrid::default(),
            #[cfg(test)]
            chunk_checks: AtomicUsize::new(0),
        }
    }

    fn rebuild_grid(&mut self) {
        self.grid.reset(self.canvas_width, self.canvas_height);
        for (idx, chunk) in self.chunks.iter().enumerate() {
            self.grid.insert_chunk(idx, chunk.bounds);
        }
        self.grid.indexed_chunks = self.chunks.len();

        for (idx, &(pt, r)) in self.point_markers.iter().enumerate() {
            self.grid.insert_point(idx, pt, r);
        }
        self.grid.indexed_points = self.point_markers.len();

        for (idx, &rect) in self.placed_rects.iter().enumerate() {
            self.grid.insert_placed(idx, rect);
        }
        self.grid.indexed_placed = self.placed_rects.len();
    }

    pub fn add_polyline(&mut self, pts: &[ScreenPoint]) {
        if pts.len() < 2 || self.segments.len() >= MAX_OBSTACLE_SEGMENTS {
            return;
        }
        self.grid.invalidate();
        const CHUNK_SIZE: usize = 16;
        let mut iter = pts.windows(2).peekable();
        while iter.peek().is_some() && self.segments.len() < MAX_OBSTACLE_SEGMENTS {
            let start = self.segments.len();
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for _ in 0..CHUNK_SIZE {
                if self.segments.len() >= MAX_OBSTACLE_SEGMENTS {
                    break;
                }
                let Some(w) = iter.next() else {
                    break;
                };
                let (a, b) = (w[0], w[1]);
                min_x = min_x.min(a.x).min(b.x);
                min_y = min_y.min(a.y).min(b.y);
                max_x = max_x.max(a.x).max(b.x);
                max_y = max_y.max(a.y).max(b.y);
                self.segments.push((a, b));
            }
            let end = self.segments.len();
            if end > start {
                self.chunks.push(SegmentChunk {
                    bounds: ScreenRect::new(min_x, min_y, max_x - min_x, max_y - min_y),
                    start,
                    end,
                });
            }
        }
    }

    pub fn add_point(&mut self, center: ScreenPoint, radius_px: f64) {
        self.grid.invalidate();
        self.point_markers.push((center, radius_px));
    }

    pub fn place_all(&mut self, mut pending: Vec<PendingLabel>) -> Vec<PlacedLabel> {
        pending.sort_by_key(|p| p.priority);
        self.rebuild_grid();
        let mut scratch = Vec::new();
        let mut out = Vec::with_capacity(pending.len());

        for item in pending {
            let placed = self.place_one(&item, &mut scratch);
            let placed_idx = self.placed_rects.len();
            self.placed_rects.push(placed.box_rect);
            self.grid.insert_placed(placed_idx, placed.box_rect);
            self.grid.indexed_placed = self.placed_rects.len();
            out.push(placed);
        }
        out
    }

    fn place_one(&self, item: &PendingLabel, scratch: &mut Vec<usize>) -> PlacedLabel {
        let w = item.metrics.width;
        let h = item.metrics.total_height();
        let margin = 4.0;

        let make_rect_from_center =
            |cx: f64, cy: f64| -> ScreenRect { ScreenRect::new(cx - 0.5 * w, cy - 0.5 * h, w, h) };

        let (box_rect, best_anchor) = match &item.placement {
            LabelPlacement::Fixed { dx_px, dy_px } => {
                let raw = make_rect_from_center(item.anchor.x + dx_px, item.anchor.y + dy_px);
                (
                    clamp_rect_to_canvas(raw, self.canvas_width, self.canvas_height, margin),
                    item.anchor,
                )
            }
            LabelPlacement::Auto { prefer, offset_px } => {
                let mut dirs = Vec::with_capacity(8);
                if let Some(pref) = prefer {
                    dirs.push(*pref);
                }
                for d in Direction8::ALL {
                    if prefer.is_none_or(|p| p != d) {
                        dirs.push(d);
                    }
                }

                let mut best_score = f64::INFINITY;
                let mut best_rect = make_rect_from_center(item.anchor.x, item.anchor.y);
                let mut best_anchor = item.anchor;

                let try_anchor = |anchor: ScreenPoint,
                                  base_penalty: f64,
                                  rings: &[f64],
                                  ring_step_penalty: f64,
                                  allow_center: bool,
                                  best_score: &mut f64,
                                  best_rect: &mut ScreenRect,
                                  best_anchor: &mut ScreenPoint,
                                  scratch: &mut Vec<usize>| {
                    if allow_center && item.centered_preferred {
                        let center_rect = make_rect_from_center(anchor.x, anchor.y);
                        if base_penalty < *best_score {
                            let score = self.score_rect(
                                center_rect,
                                item.priority,
                                *best_score - base_penalty,
                                scratch,
                            ) + base_penalty;
                            if score < *best_score {
                                *best_score = score;
                                *best_rect = center_rect;
                                *best_anchor = anchor;
                            }
                        }
                    }
                    for (ring_idx, radius) in rings.iter().enumerate() {
                        for (dir_idx, dir) in dirs.iter().enumerate() {
                            let pref_penalty = base_penalty
                                + ring_idx as f64 * ring_step_penalty
                                + dir_idx as f64 * 4.0
                                + if item.centered_preferred { 20.0 } else { 0.0 };
                            if pref_penalty >= *best_score {
                                continue;
                            }
                            let [ux, uy] = dir.unit_vec();
                            let cx = anchor.x + ux * (radius + 0.5 * w);
                            let cy = anchor.y + uy * (radius + 0.5 * h);
                            let rect = make_rect_from_center(cx, cy);
                            let score = self.score_rect(
                                rect,
                                item.priority,
                                *best_score - pref_penalty,
                                scratch,
                            ) + pref_penalty;
                            if score < *best_score {
                                *best_score = score;
                                *best_rect = rect;
                                *best_anchor = anchor;
                            }
                        }
                    }
                };

                let base_rings = [*offset_px, offset_px + 11.0];
                try_anchor(
                    item.anchor,
                    0.0,
                    &base_rings,
                    45.0,
                    true,
                    &mut best_score,
                    &mut best_rect,
                    &mut best_anchor,
                    scratch,
                );

                if best_score > 12.0 && !item.alt_anchors.is_empty() {
                    for &alt in &item.alt_anchors {
                        try_anchor(
                            alt,
                            18.0,
                            &base_rings,
                            45.0,
                            false,
                            &mut best_score,
                            &mut best_rect,
                            &mut best_anchor,
                            scratch,
                        );
                    }
                }

                if best_score > 200.0 {
                    try_anchor(
                        item.anchor,
                        110.0,
                        &[offset_px + 22.0],
                        0.0,
                        false,
                        &mut best_score,
                        &mut best_rect,
                        &mut best_anchor,
                        scratch,
                    );
                }

                (
                    clamp_rect_to_canvas(best_rect, self.canvas_width, self.canvas_height, margin),
                    best_anchor,
                )
            }
        };

        PlacedLabel {
            source: item.source.clone(),
            box_rect,
            baseline_y: box_rect.y + item.metrics.ascent,
            anchor: best_anchor,
            latex: item.latex.clone(),
            font_size: item.font_size,
            color: item.color.clone(),
        }
    }

    fn score_rect(
        &self,
        rect: ScreenRect,
        priority: LabelPriority,
        cutoff: f64,
        scratch: &mut Vec<usize>,
    ) -> f64 {
        let mut score = 0.0;
        let pad = 3.0;

        if rect.x < pad {
            score += 100_000.0 + (pad - rect.x) * 500.0;
        }
        if rect.y < pad {
            score += 100_000.0 + (pad - rect.y) * 500.0;
        }
        if rect.right() > self.canvas_width - pad {
            score += 100_000.0 + (rect.right() - (self.canvas_width - pad)) * 500.0;
        }
        if rect.bottom() > self.canvas_height - pad {
            score += 100_000.0 + (rect.bottom() - (self.canvas_height - pad)) * 500.0;
        }
        if score >= cutoff {
            return score;
        }

        let placed_candidates = if self.grid.is_placed_valid(
            self.placed_rects.len(),
            self.canvas_width,
            self.canvas_height,
        ) {
            self.grid
                .query_cells(&self.grid.placed_cells, rect, 2.5, scratch)
        } else {
            None
        };
        if let Some(candidates) = placed_candidates {
            for &idx in candidates {
                if accumulate_placed_rect_penalty(rect, &self.placed_rects[idx], &mut score, cutoff)
                {
                    return score;
                }
            }
        } else {
            for placed in &self.placed_rects {
                if accumulate_placed_rect_penalty(rect, placed, &mut score, cutoff) {
                    return score;
                }
            }
        }

        let point_candidates = if self.grid.is_points_valid(
            self.point_markers.len(),
            self.canvas_width,
            self.canvas_height,
        ) {
            self.grid
                .query_cells(&self.grid.point_cells, rect, 1.5, scratch)
        } else {
            None
        };
        if let Some(candidates) = point_candidates {
            for &idx in candidates {
                let (pt, r) = self.point_markers[idx];
                if accumulate_point_marker_penalty(rect, pt, r, &mut score, cutoff) {
                    return score;
                }
            }
        } else {
            for &(pt, r) in &self.point_markers {
                if accumulate_point_marker_penalty(rect, pt, r, &mut score, cutoff) {
                    return score;
                }
            }
        }

        let seg_weight = match priority {
            LabelPriority::AxisTick => 350.0,
            _ => 900.0,
        };
        let chunk_candidates =
            if self
                .grid
                .is_chunks_valid(self.chunks.len(), self.canvas_width, self.canvas_height)
            {
                self.grid
                    .query_cells(&self.grid.chunk_cells, rect, 1.5, scratch)
            } else {
                None
            };
        if let Some(candidates) = chunk_candidates {
            for &idx in candidates {
                #[cfg(test)]
                self.chunk_checks.fetch_add(1, Ordering::Relaxed);
                if accumulate_chunk_penalty(
                    rect,
                    &self.chunks[idx],
                    &self.segments,
                    seg_weight,
                    &mut score,
                    cutoff,
                ) {
                    return score;
                }
            }
        } else {
            for chunk in &self.chunks {
                #[cfg(test)]
                self.chunk_checks.fetch_add(1, Ordering::Relaxed);
                if accumulate_chunk_penalty(
                    rect,
                    chunk,
                    &self.segments,
                    seg_weight,
                    &mut score,
                    cutoff,
                ) {
                    return score;
                }
            }
        }

        score
    }

    pub fn count_segment_hits(&self, rect: ScreenRect, margin: f64) -> usize {
        if self
            .grid
            .is_chunks_valid(self.chunks.len(), self.canvas_width, self.canvas_height)
        {
            let mut scratch = Vec::new();
            if let Some(candidates) =
                self.grid
                    .query_cells(&self.grid.chunk_cells, rect, margin, &mut scratch)
            {
                let mut hits = 0usize;
                for &idx in candidates {
                    hits += count_chunk_hits(rect, &self.chunks[idx], &self.segments, margin);
                }
                return hits;
            }
        }

        let mut hits = 0usize;
        for chunk in &self.chunks {
            hits += count_chunk_hits(rect, chunk, &self.segments, margin);
        }
        hits
    }
}

#[inline]
fn accumulate_placed_rect_penalty(
    rect: ScreenRect,
    placed: &ScreenRect,
    score: &mut f64,
    cutoff: f64,
) -> bool {
    if rect.intersects(placed, 2.5) {
        let ox = (rect.right().min(placed.right()) - rect.x.max(placed.x)).max(0.0);
        let oy = (rect.bottom().min(placed.bottom()) - rect.y.max(placed.y)).max(0.0);
        *score += 40_000.0 + (ox * oy) * 100.0;
        if *score >= cutoff {
            return true;
        }
    }
    false
}

#[inline]
fn accumulate_point_marker_penalty(
    rect: ScreenRect,
    pt: ScreenPoint,
    r: f64,
    score: &mut f64,
    cutoff: f64,
) -> bool {
    let inflated = ScreenRect::new(
        rect.x - r - 1.5,
        rect.y - r - 1.5,
        rect.width + 2.0 * (r + 1.5),
        rect.height + 2.0 * (r + 1.5),
    );
    if pt.x >= inflated.x
        && pt.x <= inflated.right()
        && pt.y >= inflated.y
        && pt.y <= inflated.bottom()
    {
        *score += 12_000.0;
        if *score >= cutoff {
            return true;
        }
    }
    false
}

#[inline]
fn accumulate_chunk_penalty(
    rect: ScreenRect,
    chunk: &SegmentChunk,
    segments: &[(ScreenPoint, ScreenPoint)],
    seg_weight: f64,
    score: &mut f64,
    cutoff: f64,
) -> bool {
    if !rect.intersects(&chunk.bounds, 1.5) {
        return false;
    }
    for &(a, b) in &segments[chunk.start..chunk.end] {
        if segment_intersects_rect(a, b, rect, 1.5) {
            *score += seg_weight;
            if *score >= cutoff {
                return true;
            }
        }
    }
    false
}

#[inline]
fn count_chunk_hits(
    rect: ScreenRect,
    chunk: &SegmentChunk,
    segments: &[(ScreenPoint, ScreenPoint)],
    margin: f64,
) -> usize {
    if !rect.intersects(&chunk.bounds, margin) {
        return 0;
    }
    let mut hits = 0usize;
    for &(a, b) in &segments[chunk.start..chunk.end] {
        if segment_intersects_rect(a, b, rect, margin) {
            hits += 1;
        }
    }
    hits
}

fn clamp_rect_to_canvas(rect: ScreenRect, width: f64, height: f64, margin: f64) -> ScreenRect {
    let max_x = (width - rect.width - margin).max(margin);
    let max_y = (height - rect.height - margin).max(margin);
    ScreenRect::new(
        rect.x.clamp(margin, max_x),
        rect.y.clamp(margin, max_y),
        rect.width,
        rect.height,
    )
}

fn segment_intersects_rect(a: ScreenPoint, b: ScreenPoint, rect: ScreenRect, margin: f64) -> bool {
    let rx0 = rect.x - margin;
    let ry0 = rect.y - margin;
    let rx1 = rect.right() + margin;
    let ry1 = rect.bottom() + margin;

    if a.x.max(b.x) < rx0 || a.x.min(b.x) > rx1 || a.y.max(b.y) < ry0 || a.y.min(b.y) > ry1 {
        return false;
    }

    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;

    for (p, q) in [
        (-dx, a.x - rx0),
        (dx, rx1 - a.x),
        (-dy, a.y - ry0),
        (dy, ry1 - a.y),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return false;
                }
                t1 = t1.min(r);
            }
        }
    }
    t0 <= t1
}

#[cfg(test)]
mod tests {
    use super::*;
    use figra_scene::ColorRole;
    use std::time::Instant;

    fn clone_field(src: &ObstacleField) -> ObstacleField {
        let mut dst = ObstacleField::new(src.canvas_width, src.canvas_height);
        dst.segments = src.segments.clone();
        dst.chunks = src.chunks.clone();
        dst.point_markers = src.point_markers.clone();
        dst.placed_rects = src.placed_rects.clone();
        dst
    }

    fn brute_force_score_rect(
        field: &ObstacleField,
        rect: ScreenRect,
        priority: LabelPriority,
        cutoff: f64,
    ) -> f64 {
        let mut score = 0.0;
        let pad = 3.0;

        if rect.x < pad {
            score += 100_000.0 + (pad - rect.x) * 500.0;
        }
        if rect.y < pad {
            score += 100_000.0 + (pad - rect.y) * 500.0;
        }
        if rect.right() > field.canvas_width - pad {
            score += 100_000.0 + (rect.right() - (field.canvas_width - pad)) * 500.0;
        }
        if rect.bottom() > field.canvas_height - pad {
            score += 100_000.0 + (rect.bottom() - (field.canvas_height - pad)) * 500.0;
        }
        if score >= cutoff {
            return score;
        }

        for placed in &field.placed_rects {
            if accumulate_placed_rect_penalty(rect, placed, &mut score, cutoff) {
                return score;
            }
        }

        for &(pt, r) in &field.point_markers {
            if accumulate_point_marker_penalty(rect, pt, r, &mut score, cutoff) {
                return score;
            }
        }

        let seg_weight = match priority {
            LabelPriority::AxisTick => 350.0,
            _ => 900.0,
        };
        for chunk in &field.chunks {
            if accumulate_chunk_penalty(
                rect,
                chunk,
                &field.segments,
                seg_weight,
                &mut score,
                cutoff,
            ) {
                return score;
            }
        }

        score
    }

    fn brute_force_place_all(
        field: &mut ObstacleField,
        mut pending: Vec<PendingLabel>,
    ) -> Vec<PlacedLabel> {
        pending.sort_by_key(|p| p.priority);
        let mut out = Vec::with_capacity(pending.len());
        for item in pending {
            let w = item.metrics.width;
            let h = item.metrics.total_height();
            let margin = 4.0;
            let make_rect_from_center = |cx: f64, cy: f64| -> ScreenRect {
                ScreenRect::new(cx - 0.5 * w, cy - 0.5 * h, w, h)
            };

            let (box_rect, best_anchor) = match &item.placement {
                LabelPlacement::Fixed { dx_px, dy_px } => {
                    let raw = make_rect_from_center(item.anchor.x + dx_px, item.anchor.y + dy_px);
                    (
                        clamp_rect_to_canvas(raw, field.canvas_width, field.canvas_height, margin),
                        item.anchor,
                    )
                }
                LabelPlacement::Auto { prefer, offset_px } => {
                    let mut dirs = Vec::with_capacity(8);
                    if let Some(pref) = prefer {
                        dirs.push(*pref);
                    }
                    for d in Direction8::ALL {
                        if prefer.is_none_or(|p| p != d) {
                            dirs.push(d);
                        }
                    }

                    let mut best_score = f64::INFINITY;
                    let mut best_rect = make_rect_from_center(item.anchor.x, item.anchor.y);
                    let mut best_anchor = item.anchor;

                    let try_anchor =
                        |anchor: ScreenPoint,
                         base_penalty: f64,
                         rings: &[f64],
                         ring_step_penalty: f64,
                         allow_center: bool,
                         best_score: &mut f64,
                         best_rect: &mut ScreenRect,
                         best_anchor: &mut ScreenPoint| {
                            if allow_center && item.centered_preferred {
                                let center_rect = make_rect_from_center(anchor.x, anchor.y);
                                if base_penalty < *best_score {
                                    let score = brute_force_score_rect(
                                        field,
                                        center_rect,
                                        item.priority,
                                        *best_score - base_penalty,
                                    ) + base_penalty;
                                    if score < *best_score {
                                        *best_score = score;
                                        *best_rect = center_rect;
                                        *best_anchor = anchor;
                                    }
                                }
                            }
                            for (ring_idx, radius) in rings.iter().enumerate() {
                                for (dir_idx, dir) in dirs.iter().enumerate() {
                                    let pref_penalty = base_penalty
                                        + ring_idx as f64 * ring_step_penalty
                                        + dir_idx as f64 * 4.0
                                        + if item.centered_preferred { 20.0 } else { 0.0 };
                                    if pref_penalty >= *best_score {
                                        continue;
                                    }
                                    let [ux, uy] = dir.unit_vec();
                                    let cx = anchor.x + ux * (radius + 0.5 * w);
                                    let cy = anchor.y + uy * (radius + 0.5 * h);
                                    let rect = make_rect_from_center(cx, cy);
                                    let score = brute_force_score_rect(
                                        field,
                                        rect,
                                        item.priority,
                                        *best_score - pref_penalty,
                                    ) + pref_penalty;
                                    if score < *best_score {
                                        *best_score = score;
                                        *best_rect = rect;
                                        *best_anchor = anchor;
                                    }
                                }
                            }
                        };

                    let base_rings = [*offset_px, offset_px + 11.0];
                    try_anchor(
                        item.anchor,
                        0.0,
                        &base_rings,
                        45.0,
                        true,
                        &mut best_score,
                        &mut best_rect,
                        &mut best_anchor,
                    );
                    if best_score > 12.0 && !item.alt_anchors.is_empty() {
                        for &alt in &item.alt_anchors {
                            try_anchor(
                                alt,
                                18.0,
                                &base_rings,
                                45.0,
                                false,
                                &mut best_score,
                                &mut best_rect,
                                &mut best_anchor,
                            );
                        }
                    }
                    if best_score > 200.0 {
                        try_anchor(
                            item.anchor,
                            110.0,
                            &[offset_px + 22.0],
                            0.0,
                            false,
                            &mut best_score,
                            &mut best_rect,
                            &mut best_anchor,
                        );
                    }
                    (
                        clamp_rect_to_canvas(
                            best_rect,
                            field.canvas_width,
                            field.canvas_height,
                            margin,
                        ),
                        best_anchor,
                    )
                }
            };

            let placed = PlacedLabel {
                source: item.source.clone(),
                box_rect,
                baseline_y: box_rect.y + item.metrics.ascent,
                anchor: best_anchor,
                latex: item.latex.clone(),
                font_size: item.font_size,
                color: item.color.clone(),
            };
            field.placed_rects.push(placed.box_rect);
            out.push(placed);
        }
        out
    }

    fn brute_force_count_segment_hits(
        field: &ObstacleField,
        rect: ScreenRect,
        margin: f64,
    ) -> usize {
        let mut hits = 0usize;
        for chunk in &field.chunks {
            hits += count_chunk_hits(rect, chunk, &field.segments, margin);
        }
        hits
    }

    fn assert_placed_bit_identical(actual: &[PlacedLabel], expected: &[PlacedLabel]) {
        assert_eq!(actual.len(), expected.len());
        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(a.latex, e.latex, "label {i} latex mismatch");
            assert_eq!(
                a.box_rect.x.to_bits(),
                e.box_rect.x.to_bits(),
                "label {i} box_rect.x mismatch"
            );
            assert_eq!(
                a.box_rect.y.to_bits(),
                e.box_rect.y.to_bits(),
                "label {i} box_rect.y mismatch"
            );
            assert_eq!(
                a.box_rect.width.to_bits(),
                e.box_rect.width.to_bits(),
                "label {i} box_rect.width mismatch"
            );
            assert_eq!(
                a.box_rect.height.to_bits(),
                e.box_rect.height.to_bits(),
                "label {i} box_rect.height mismatch"
            );
            assert_eq!(
                a.baseline_y.to_bits(),
                e.baseline_y.to_bits(),
                "label {i} baseline_y mismatch"
            );
            assert_eq!(
                a.anchor.x.to_bits(),
                e.anchor.x.to_bits(),
                "label {i} anchor.x mismatch"
            );
            assert_eq!(
                a.anchor.y.to_bits(),
                e.anchor.y.to_bits(),
                "label {i} anchor.y mismatch"
            );
        }
    }

    fn build_dense_24k_scene() -> (ObstacleField, Vec<PendingLabel>) {
        let mut field = ObstacleField::new(1000.0, 800.0);
        // 1,500 polylines of 16 segments each = 24,000 segments distributed across the canvas
        let cols = 50usize;
        let rows = 30usize;
        for row in 0..rows {
            for col in 0..cols {
                let base_x = 20.0 + (col as f64 / cols as f64) * 960.0;
                let base_y = 20.0 + (row as f64 / rows as f64) * 760.0;
                let mut pts = Vec::with_capacity(17);
                for k in 0..=16 {
                    let t = k as f64 / 16.0;
                    let x = base_x + t * 18.0;
                    let y = base_y + (t * std::f64::consts::TAU).sin() * 8.0;
                    pts.push(ScreenPoint::new(x, y));
                }
                field.add_polyline(&pts);
            }
        }
        assert_eq!(field.segments.len(), MAX_OBSTACLE_SEGMENTS);

        for i in 0..80 {
            let x = 30.0 + ((i * 73) % 940) as f64;
            let y = 30.0 + ((i * 137) % 740) as f64;
            field.add_point(ScreenPoint::new(x, y), 3.5);
        }

        let pending = build_synthetic_labels(100, 1000.0, 800.0);
        (field, pending)
    }

    fn build_dense_3d_edges_scene(edge_count: usize) -> (ObstacleField, Vec<PendingLabel>) {
        let mut field = ObstacleField::new(960.0, 720.0);
        // Single-segment chunks mimicking 3D wireframe/surface edge emission.
        for i in 0..edge_count {
            let fx = (i % 160) as f64 / 160.0;
            let fy = (i / 160) as f64 / ((edge_count / 160).max(1) as f64);
            let x0 = 15.0 + fx * 910.0;
            let y0 = 15.0 + fy * 670.0;
            let angle = (i as f64) * 0.618_033_988_75;
            let x1 = x0 + angle.cos() * 14.0;
            let y1 = y0 + angle.sin() * 14.0;
            field.add_polyline(&[ScreenPoint::new(x0, y0), ScreenPoint::new(x1, y1)]);
        }

        for i in 0..60 {
            let x = 20.0 + ((i * 89) % 920) as f64;
            let y = 20.0 + ((i * 113) % 680) as f64;
            field.add_point(ScreenPoint::new(x, y), 4.0 + (i % 3) as f64);
        }

        let pending = build_synthetic_labels(100, 960.0, 720.0);
        (field, pending)
    }

    fn build_synthetic_labels(count: usize, width: f64, height: f64) -> Vec<PendingLabel> {
        let mut pending = Vec::with_capacity(count);
        for i in 0..count {
            let x = 40.0 + ((i % 10) as f64) * ((width - 80.0) / 10.0);
            let y = 40.0 + ((i / 10) as f64) * ((height - 80.0) / ((count / 10).max(1) as f64));
            let priority = match i % 4 {
                0 => LabelPriority::Point,
                1 => LabelPriority::Angle,
                2 => LabelPriority::CurveOrRegion,
                _ => LabelPriority::AxisTick,
            };
            let placement = if i % 17 == 0 {
                LabelPlacement::Fixed {
                    dx_px: 10.0,
                    dy_px: -8.0,
                }
            } else {
                LabelPlacement::Auto {
                    prefer: if i % 3 == 0 {
                        None
                    } else {
                        Some(Direction8::ALL[i % 8])
                    },
                    offset_px: 8.0,
                }
            };
            pending.push(PendingLabel {
                source: None,
                anchor: ScreenPoint::new(x, y),
                alt_anchors: vec![
                    ScreenPoint::new(x + 18.0, y - 14.0),
                    ScreenPoint::new(x - 18.0, y + 14.0),
                ],
                latex: format!("L_{{{i}}}"),
                font_size: 13.0,
                color: ColorSpec::Role(ColorRole::LabelText),
                placement,
                centered_preferred: i % 5 == 0,
                priority,
                metrics: LabelMetrics {
                    width: 28.0 + (i % 4) as f64 * 6.0,
                    ascent: 11.0,
                    descent: 3.0,
                },
            });
        }
        pending
    }

    #[test]
    fn grid_matches_brute_force_on_dense_2d_and_3d_scenes() {
        // Dense 2D scene (24,000 segments in 16-segment chunks)
        let (mut grid_2d, pending_2d) = build_dense_24k_scene();
        let mut ref_2d = clone_field(&grid_2d);
        let actual_2d = grid_2d.place_all(pending_2d.clone());
        let expected_2d = brute_force_place_all(&mut ref_2d, pending_2d);
        assert_placed_bit_identical(&actual_2d, &expected_2d);

        for item in &actual_2d {
            for margin in [-0.5, 0.0, 0.5, 1.5, 4.0] {
                assert_eq!(
                    grid_2d.count_segment_hits(item.box_rect, margin),
                    brute_force_count_segment_hits(&ref_2d, item.box_rect, margin),
                    "2D count_segment_hits mismatch for margin {margin}"
                );
            }
        }

        // Dense 3D-style scene (4,000 single-segment chunks)
        let (mut grid_3d, pending_3d) = build_dense_3d_edges_scene(4_000);
        let mut ref_3d = clone_field(&grid_3d);
        let actual_3d = grid_3d.place_all(pending_3d.clone());
        let expected_3d = brute_force_place_all(&mut ref_3d, pending_3d);
        assert_placed_bit_identical(&actual_3d, &expected_3d);

        for item in &actual_3d {
            for margin in [0.0, 0.5, 2.0] {
                assert_eq!(
                    grid_3d.count_segment_hits(item.box_rect, margin),
                    brute_force_count_segment_hits(&ref_3d, item.box_rect, margin),
                    "3D count_segment_hits mismatch for margin {margin}"
                );
            }
        }
    }

    #[test]
    fn grid_handles_out_of_bounds_non_finite_and_direct_mutations() {
        // 1. Out-of-bounds obstacles, negative radius, pre-populated placed_rects, and non-finite bounds
        let mut field = ObstacleField::new(400.0, 300.0);
        field.add_polyline(&[
            ScreenPoint::new(-120.0, -40.0),
            ScreenPoint::new(50.0, 50.0),
            ScreenPoint::new(520.0, 410.0),
        ]);
        field.add_point(ScreenPoint::new(-10.0, 20.0), 15.0);
        field.add_point(ScreenPoint::new(200.0, 150.0), -2.0);
        field.add_point(ScreenPoint::new(f64::NAN, 100.0), 4.0);
        field.add_point(ScreenPoint::new(100.0, 100.0), f64::INFINITY);
        field
            .placed_rects
            .push(ScreenRect::new(90.0, 90.0, 40.0, 16.0));
        field.chunks.push(SegmentChunk {
            bounds: ScreenRect::new(f64::NAN, 0.0, 10.0, 10.0),
            start: 0,
            end: 0,
        });

        let pending = vec![
            PendingLabel {
                source: None,
                anchor: ScreenPoint::new(-20.0, 10.0),
                alt_anchors: vec![ScreenPoint::new(450.0, 320.0)],
                latex: "OOB".to_string(),
                font_size: 12.0,
                color: ColorSpec::Role(ColorRole::LabelText),
                placement: LabelPlacement::Auto {
                    prefer: Some(Direction8::Ne),
                    offset_px: 8.0,
                },
                centered_preferred: false,
                priority: LabelPriority::Point,
                metrics: LabelMetrics {
                    width: 30.0,
                    ascent: 10.0,
                    descent: 3.0,
                },
            },
            PendingLabel {
                source: None,
                anchor: ScreenPoint::new(200.0, 150.0),
                alt_anchors: vec![],
                latex: "Mid".to_string(),
                font_size: 12.0,
                color: ColorSpec::Role(ColorRole::LabelText),
                placement: LabelPlacement::Auto {
                    prefer: None,
                    offset_px: 6.0,
                },
                centered_preferred: true,
                priority: LabelPriority::CurveOrRegion,
                metrics: LabelMetrics {
                    width: 24.0,
                    ascent: 10.0,
                    descent: 3.0,
                },
            },
        ];

        let mut ref_field = clone_field(&field);
        let actual = field.place_all(pending.clone());
        let expected = brute_force_place_all(&mut ref_field, pending);
        assert_placed_bit_identical(&actual, &expected);

        // 2. Direct public field mutation without calling place_all triggers linear fallback in count_segment_hits
        let mut direct = ObstacleField::new(400.0, 300.0);
        direct.add_polyline(&[ScreenPoint::new(10.0, 10.0), ScreenPoint::new(90.0, 90.0)]);
        let probe = ScreenRect::new(40.0, 40.0, 20.0, 20.0);
        assert_eq!(direct.count_segment_hits(probe, 0.5), 1);

        // Build grid via place_all, then mutate chunks directly without re-running place_all
        let _ = direct.place_all(Vec::new());
        assert_eq!(direct.count_segment_hits(probe, 0.5), 1);
        let seg_start = direct.segments.len();
        direct
            .segments
            .push((ScreenPoint::new(45.0, 35.0), ScreenPoint::new(45.0, 65.0)));
        direct.chunks.push(SegmentChunk {
            bounds: ScreenRect::new(45.0, 35.0, 0.0, 30.0),
            start: seg_start,
            end: seg_start + 1,
        });
        assert_eq!(direct.count_segment_hits(probe, 0.5), 2);

        // 3. Non-positive and non-finite canvas dimensions fall back to a 1x1 grid
        for (w, h) in [
            (0.0, 300.0),
            (400.0, -50.0),
            (f64::NAN, 300.0),
            (400.0, f64::INFINITY),
        ] {
            let mut deg = ObstacleField::new(w, h);
            deg.add_polyline(&[ScreenPoint::new(10.0, 10.0), ScreenPoint::new(80.0, 80.0)]);
            let _ = deg.place_all(Vec::new());
            assert_eq!(deg.grid.cols, 1);
            assert_eq!(deg.grid.rows, 1);
            assert_eq!(
                deg.count_segment_hits(ScreenRect::new(30.0, 30.0, 20.0, 20.0), 0.5),
                1
            );
        }

        // 4. Huge canvas dimensions stay bounded by MAX_GRID_DIM
        let mut huge = ObstacleField::new(100_000.0, 100_000.0);
        huge.add_polyline(&[
            ScreenPoint::new(90_000.0, 90_000.0),
            ScreenPoint::new(90_050.0, 90_050.0),
        ]);
        let _ = huge.place_all(Vec::new());
        assert!(huge.grid.cols <= MAX_GRID_DIM);
        assert!(huge.grid.rows <= MAX_GRID_DIM);
        assert_eq!(
            huge.count_segment_hits(ScreenRect::new(90_010.0, 90_010.0, 20.0, 20.0), 0.5),
            1
        );
    }

    #[test]
    fn regression_24k_segments_avoids_full_chunk_scan() {
        // 2D 16-segment chunked scene (24,000 segments, 1,500 chunks)
        let (mut field_2d, pending_2d) = build_dense_24k_scene();
        field_2d.chunk_checks.store(0, Ordering::Relaxed);
        let placed_2d = field_2d.place_all(pending_2d);
        assert_eq!(placed_2d.len(), 100);
        let checks_2d = field_2d.chunk_checks.load(Ordering::Relaxed);
        // A full linear scan over 1,500 chunks for 100 labels (>=16 candidates each) inspects > 2,000,000 chunks.
        // With the spatial grid, each candidate only inspects local cells.
        let linear_lower_bound_2d = 100 * 16 * field_2d.chunks.len();
        assert!(
            checks_2d < linear_lower_bound_2d / 5,
            "expected spatial grid to inspect far fewer chunks than linear scan: checks={checks_2d}, linear_lower_bound={linear_lower_bound_2d}"
        );

        // 3D single-segment chunked scene (24,000 segments, 24,000 chunks)
        let (mut field_3d, pending_3d) = build_dense_3d_edges_scene(MAX_OBSTACLE_SEGMENTS);
        assert_eq!(field_3d.chunks.len(), MAX_OBSTACLE_SEGMENTS);
        field_3d.chunk_checks.store(0, Ordering::Relaxed);
        let placed_3d = field_3d.place_all(pending_3d);
        assert_eq!(placed_3d.len(), 100);
        let checks_3d = field_3d.chunk_checks.load(Ordering::Relaxed);
        let linear_lower_bound_3d = 100 * 16 * field_3d.chunks.len();
        assert!(
            checks_3d < linear_lower_bound_3d / 5,
            "expected spatial grid to inspect far fewer chunks on 3D edges: checks={checks_3d}, linear_lower_bound={linear_lower_bound_3d}"
        );
    }

    #[test]
    fn benchmark_dense_24k_scene_timing() {
        for (name, (mut grid_field, pending)) in [
            ("2d_24k_1500_chunks", build_dense_24k_scene()),
            (
                "3d_24k_24000_chunks",
                build_dense_3d_edges_scene(MAX_OBSTACLE_SEGMENTS),
            ),
        ] {
            let mut bf_field = clone_field(&grid_field);

            let t_bf_place = Instant::now();
            let bf_placed = brute_force_place_all(&mut bf_field, pending.clone());
            let bf_place_elapsed = t_bf_place.elapsed();

            let t_bf_hits = Instant::now();
            let mut bf_hits = 0usize;
            for item in &bf_placed {
                bf_hits += brute_force_count_segment_hits(&bf_field, item.box_rect, 0.5);
            }
            let bf_hits_elapsed = t_bf_hits.elapsed();

            let t_grid_place = Instant::now();
            let grid_placed = grid_field.place_all(pending);
            let grid_place_elapsed = t_grid_place.elapsed();

            let t_grid_hits = Instant::now();
            let mut grid_hits = 0usize;
            for item in &grid_placed {
                grid_hits += grid_field.count_segment_hits(item.box_rect, 0.5);
            }
            let grid_hits_elapsed = t_grid_hits.elapsed();

            assert_placed_bit_identical(&grid_placed, &bf_placed);
            assert_eq!(grid_hits, bf_hits);

            eprintln!(
                "{name} (24000 segs, {} chunks, 100 labels): \
                 place_all brute_force={bf_place_elapsed:?} vs grid={grid_place_elapsed:?}; \
                 count_segment_hits(100x) brute_force={bf_hits_elapsed:?} vs grid={grid_hits_elapsed:?}; \
                 hits={grid_hits}",
                grid_field.chunks.len()
            );
        }
    }
}
