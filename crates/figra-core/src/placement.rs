use crate::label::LabelMetrics;
use figra_scene::{ColorSpec, Direction8, LabelPlacement, NodeId, ScreenPoint, ScreenRect};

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
        }
    }

    pub fn add_polyline(&mut self, pts: &[ScreenPoint]) {
        if pts.len() < 2 || self.segments.len() >= MAX_OBSTACLE_SEGMENTS {
            return;
        }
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
        self.point_markers.push((center, radius_px));
    }

    pub fn place_all(&mut self, mut pending: Vec<PendingLabel>) -> Vec<PlacedLabel> {
        pending.sort_by_key(|p| p.priority);
        let mut out = Vec::with_capacity(pending.len());

        for item in pending {
            let placed = self.place_one(&item);
            self.placed_rects.push(placed.box_rect);
            out.push(placed);
        }
        out
    }

    fn place_one(&self, item: &PendingLabel) -> PlacedLabel {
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
                                  best_anchor: &mut ScreenPoint| {
                    if allow_center && item.centered_preferred {
                        let center_rect = make_rect_from_center(anchor.x, anchor.y);
                        if base_penalty < *best_score {
                            let score = self.score_rect(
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
                            let score =
                                self.score_rect(rect, item.priority, *best_score - pref_penalty)
                                    + pref_penalty;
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

    fn score_rect(&self, rect: ScreenRect, priority: LabelPriority, cutoff: f64) -> f64 {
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

        for placed in &self.placed_rects {
            if rect.intersects(placed, 2.5) {
                let ox = (rect.right().min(placed.right()) - rect.x.max(placed.x)).max(0.0);
                let oy = (rect.bottom().min(placed.bottom()) - rect.y.max(placed.y)).max(0.0);
                score += 40_000.0 + (ox * oy) * 100.0;
                if score >= cutoff {
                    return score;
                }
            }
        }

        for (pt, r) in &self.point_markers {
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
                score += 12_000.0;
                if score >= cutoff {
                    return score;
                }
            }
        }

        let seg_weight = match priority {
            LabelPriority::AxisTick => 350.0,
            _ => 900.0,
        };
        for chunk in &self.chunks {
            if !rect.intersects(&chunk.bounds, 1.5) {
                continue;
            }
            for &(a, b) in &self.segments[chunk.start..chunk.end] {
                if segment_intersects_rect(a, b, rect, 1.5) {
                    score += seg_weight;
                    if score >= cutoff {
                        return score;
                    }
                }
            }
        }

        score
    }

    pub fn count_segment_hits(&self, rect: ScreenRect, margin: f64) -> usize {
        let mut hits = 0usize;
        for chunk in &self.chunks {
            if !rect.intersects(&chunk.bounds, margin) {
                continue;
            }
            for &(a, b) in &self.segments[chunk.start..chunk.end] {
                if segment_intersects_rect(a, b, rect, margin) {
                    hits += 1;
                }
            }
        }
        hits
    }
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
