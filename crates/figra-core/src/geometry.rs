use figra_scene::{ScreenPoint, WorldPoint};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InfiniteLine {
    pub p: WorldPoint,
    /// Unit direction vector.
    pub dir: [f64; 2],
}

impl InfiniteLine {
    pub fn from_two_points(a: WorldPoint, b: WorldPoint) -> Option<Self> {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len = dx.hypot(dy);
        if len < 1e-12 {
            return None;
        }
        Some(Self {
            p: a,
            dir: [dx / len, dy / len],
        })
    }

    pub fn perpendicular_through(point: WorldPoint, to: Self) -> Self {
        Self {
            p: point,
            dir: [-to.dir[1], to.dir[0]],
        }
    }

    pub fn parallel_through(point: WorldPoint, to: Self) -> Self {
        Self {
            p: point,
            dir: to.dir,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircleGeom {
    pub center: WorldPoint,
    pub radius: f64,
}

pub fn midpoint(a: WorldPoint, b: WorldPoint) -> WorldPoint {
    WorldPoint::new(0.5 * (a.x + b.x), 0.5 * (a.y + b.y))
}

pub fn centroid(a: WorldPoint, b: WorldPoint, c: WorldPoint) -> WorldPoint {
    WorldPoint::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0)
}

pub fn incircle(a: WorldPoint, b: WorldPoint, c: WorldPoint) -> Option<CircleGeom> {
    let la = (c.x - b.x).hypot(c.y - b.y);
    let lb = (c.x - a.x).hypot(c.y - a.y);
    let lc = (b.x - a.x).hypot(b.y - a.y);
    let perim = la + lb + lc;
    let twice_area = ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs();
    if perim < 1e-12 || twice_area <= 1e-12 * perim * perim {
        return None;
    }
    let center = WorldPoint::new(
        (la * a.x + lb * b.x + lc * c.x) / perim,
        (la * a.y + lb * b.y + lc * c.y) / perim,
    );
    Some(CircleGeom {
        center,
        radius: twice_area / perim,
    })
}

pub fn orthocenter(a: WorldPoint, b: WorldPoint, c: WorldPoint) -> Option<WorldPoint> {
    let bc = InfiniteLine::from_two_points(b, c)?;
    let ac = InfiniteLine::from_two_points(a, c)?;
    let alt_a = InfiniteLine::perpendicular_through(a, bc);
    let alt_b = InfiniteLine::perpendicular_through(b, ac);
    line_line_intersection(alt_a, alt_b)
}

pub fn reflect_point(p: WorldPoint, line: InfiniteLine) -> WorldPoint {
    let f = foot_of_perpendicular(p, line);
    WorldPoint::new(2.0 * f.x - p.x, 2.0 * f.y - p.y)
}

pub fn rotate_point(p: WorldPoint, center: WorldPoint, angle_rad: f64) -> WorldPoint {
    let (s, c) = angle_rad.sin_cos();
    let dx = p.x - center.x;
    let dy = p.y - center.y;
    WorldPoint::new(center.x + dx * c - dy * s, center.y + dx * s + dy * c)
}

pub fn foot_of_perpendicular(p: WorldPoint, line: InfiniteLine) -> WorldPoint {
    let vx = p.x - line.p.x;
    let vy = p.y - line.p.y;
    let t = vx * line.dir[0] + vy * line.dir[1];
    WorldPoint::new(line.p.x + t * line.dir[0], line.p.y + t * line.dir[1])
}

pub fn line_line_intersection(l1: InfiniteLine, l2: InfiniteLine) -> Option<WorldPoint> {
    let det = l1.dir[0] * l2.dir[1] - l1.dir[1] * l2.dir[0];
    if det.abs() < 1e-12 {
        return None;
    }
    let dx = l2.p.x - l1.p.x;
    let dy = l2.p.y - l1.p.y;
    let t = (dx * l2.dir[1] - dy * l2.dir[0]) / det;
    Some(WorldPoint::new(
        l1.p.x + t * l1.dir[0],
        l1.p.y + t * l1.dir[1],
    ))
}

pub fn line_circle_intersections(line: InfiniteLine, circle: CircleGeom) -> Vec<WorldPoint> {
    if circle.radius <= 0.0 || !circle.radius.is_finite() {
        return Vec::new();
    }
    let fx = line.p.x - circle.center.x;
    let fy = line.p.y - circle.center.y;
    let b = fx * line.dir[0] + fy * line.dir[1];
    let c = fx * fx + fy * fy - circle.radius * circle.radius;
    let disc = b * b - c;
    if disc < -1e-11 {
        Vec::new()
    } else if disc <= 1e-11 {
        let t = -b;
        vec![WorldPoint::new(
            line.p.x + t * line.dir[0],
            line.p.y + t * line.dir[1],
        )]
    } else {
        let s = disc.sqrt();
        vec![
            WorldPoint::new(
                line.p.x + (-b - s) * line.dir[0],
                line.p.y + (-b - s) * line.dir[1],
            ),
            WorldPoint::new(
                line.p.x + (-b + s) * line.dir[0],
                line.p.y + (-b + s) * line.dir[1],
            ),
        ]
    }
}

pub fn circle_circle_intersections(c1: CircleGeom, c2: CircleGeom) -> Vec<WorldPoint> {
    let dx = c2.center.x - c1.center.x;
    let dy = c2.center.y - c1.center.y;
    let d = dx.hypot(dy);
    if d < 1e-12 || d > c1.radius + c2.radius + 1e-11 || d < (c1.radius - c2.radius).abs() - 1e-11 {
        return Vec::new();
    }
    let a = (c1.radius * c1.radius - c2.radius * c2.radius + d * d) / (2.0 * d);
    let h2 = (c1.radius * c1.radius - a * a).max(0.0);
    let h = h2.sqrt();
    let ux = dx / d;
    let uy = dy / d;
    let mx = c1.center.x + a * ux;
    let my = c1.center.y + a * uy;
    if h < 1e-11 {
        vec![WorldPoint::new(mx, my)]
    } else {
        vec![
            WorldPoint::new(mx + h * (-uy), my + h * ux),
            WorldPoint::new(mx - h * (-uy), my - h * ux),
        ]
    }
}

pub fn circumcircle(a: WorldPoint, b: WorldPoint, c: WorldPoint) -> Option<CircleGeom> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let a2 = a.x * a.x + a.y * a.y;
    let b2 = b.x * b.x + b.y * b.y;
    let c2 = c.x * c.x + c.y * c.y;
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let center = WorldPoint::new(ux, uy);
    let radius = (a.x - ux).hypot(a.y - uy);
    Some(CircleGeom { center, radius })
}

/// Clips an infinite line against `[x_min, x_max] x [y_min, y_max]`.
pub fn clip_line_to_rect(
    line: InfiniteLine,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
) -> Option<[WorldPoint; 2]> {
    let mut t_lo = f64::NEG_INFINITY;
    let mut t_hi = f64::INFINITY;

    let mut update = |p0: f64, d: f64, min_b: f64, max_b: f64| -> bool {
        if d.abs() < 1e-14 {
            p0 >= min_b && p0 <= max_b
        } else {
            let mut t1 = (min_b - p0) / d;
            let mut t2 = (max_b - p0) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_lo = t_lo.max(t1);
            t_hi = t_hi.min(t2);
            t_lo <= t_hi
        }
    };

    if !update(line.p.x, line.dir[0], x_min, x_max) || !update(line.p.y, line.dir[1], y_min, y_max)
    {
        return None;
    }
    if !t_lo.is_finite() || !t_hi.is_finite() {
        return None;
    }
    Some([
        WorldPoint::new(line.p.x + t_lo * line.dir[0], line.p.y + t_lo * line.dir[1]),
        WorldPoint::new(line.p.x + t_hi * line.dir[0], line.p.y + t_hi * line.dir[1]),
    ])
}

/// Clips a ray starting at `origin` along `dir` against `[x_min, x_max] x [y_min, y_max]`.
pub fn clip_ray_to_rect(
    origin: WorldPoint,
    dir: [f64; 2],
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
) -> Option<[WorldPoint; 2]> {
    let mut t_lo = 0.0_f64;
    let mut t_hi = f64::INFINITY;

    let mut update = |p0: f64, d: f64, min_b: f64, max_b: f64| -> bool {
        if d.abs() < 1e-14 {
            p0 >= min_b && p0 <= max_b
        } else {
            let mut t1 = (min_b - p0) / d;
            let mut t2 = (max_b - p0) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_lo = t_lo.max(t1);
            t_hi = t_hi.min(t2);
            t_lo <= t_hi
        }
    };

    if !update(origin.x, dir[0], x_min, x_max) || !update(origin.y, dir[1], y_min, y_max) {
        return None;
    }
    if !t_hi.is_finite() {
        return None;
    }
    Some([
        WorldPoint::new(origin.x + t_lo * dir[0], origin.y + t_lo * dir[1]),
        WorldPoint::new(origin.x + t_hi * dir[0], origin.y + t_hi * dir[1]),
    ])
}

/// Computes the 3 screen-space polyline points `[p_on_va, corner, p_on_vb]` for a right-angle mark
/// at `vertex` toward `a` and `b`. Works in screen pixel coordinates directly so right angles
/// stay square even if aspect_lock is false.
pub fn right_angle_square_screen(
    a: ScreenPoint,
    vertex: ScreenPoint,
    b: ScreenPoint,
    size_px: f64,
) -> Option<[ScreenPoint; 3]> {
    let va = [a.x - vertex.x, a.y - vertex.y];
    let vb = [b.x - vertex.x, b.y - vertex.y];
    let la = va[0].hypot(va[1]);
    let lb = vb[0].hypot(vb[1]);
    if la < 1e-6 || lb < 1e-6 {
        return None;
    }
    let ua = [va[0] / la, va[1] / la];
    let ub = [vb[0] / lb, vb[1] / lb];
    let p1 = ScreenPoint::new(vertex.x + ua[0] * size_px, vertex.y + ua[1] * size_px);
    let corner = ScreenPoint::new(
        vertex.x + (ua[0] + ub[0]) * size_px,
        vertex.y + (ua[1] + ub[1]) * size_px,
    );
    let p2 = ScreenPoint::new(vertex.x + ub[0] * size_px, vertex.y + ub[1] * size_px);
    Some([p1, corner, p2])
}

/// Computes interior angle arc points (always sweeping the shortest `<= pi` arc) in screen space,
/// plus the outward unit bisector vector pointing into the angle interior for label placement.
pub fn angle_arc_screen(
    a: ScreenPoint,
    vertex: ScreenPoint,
    b: ScreenPoint,
    radius_px: f64,
) -> Option<(Vec<ScreenPoint>, [f64; 2])> {
    let va = [a.x - vertex.x, a.y - vertex.y];
    let vb = [b.x - vertex.x, b.y - vertex.y];
    let la = va[0].hypot(va[1]);
    let lb = vb[0].hypot(vb[1]);
    if la < 1e-6 || lb < 1e-6 {
        return None;
    }
    let ang_a = va[1].atan2(va[0]);
    let ang_b = vb[1].atan2(vb[0]);
    let mut delta = ang_b - ang_a;
    while delta <= -std::f64::consts::PI {
        delta += std::f64::consts::TAU;
    }
    while delta > std::f64::consts::PI {
        delta -= std::f64::consts::TAU;
    }
    let steps = ((delta.abs() * radius_px / 2.5).ceil() as usize).clamp(12, 48);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let ang = ang_a + delta * t;
        pts.push(ScreenPoint::new(
            vertex.x + radius_px * ang.cos(),
            vertex.y + radius_px * ang.sin(),
        ));
    }
    let mid_ang = ang_a + 0.5 * delta;
    Some((pts, [mid_ang.cos(), mid_ang.sin()]))
}

/// Computes the foot `D` on segment `a -- b` of the interior angle bisector from `vertex`
/// using the Angle Bisector Theorem (`|AD| / |DB| = |VA| / |VB|`).
pub fn angle_bisector_foot(a: WorldPoint, vertex: WorldPoint, b: WorldPoint) -> Option<WorldPoint> {
    let la = (a.x - vertex.x).hypot(a.y - vertex.y);
    let lb = (b.x - vertex.x).hypot(b.y - vertex.y);
    let sum = la + lb;
    if !sum.is_finite() || la < 1e-12 || lb < 1e-12 {
        return None;
    }
    Some(WorldPoint::new(
        (lb * a.x + la * b.x) / sum,
        (lb * a.y + la * b.y) / sum,
    ))
}

/// Computes the tangency point on `circle` for a tangent line drawn from an exterior `point`.
/// `side = 1` selects the CCW (+angle) tangency point relative to `point - center`; `side = -1`
/// selects the CW (-angle) tangency point.
pub fn circle_tangent_point(point: WorldPoint, circle: CircleGeom, side: i8) -> Option<WorldPoint> {
    let r = circle.radius;
    if !r.is_finite() || r <= 0.0 {
        return None;
    }
    let dx = point.x - circle.center.x;
    let dy = point.y - circle.center.y;
    let d = dx.hypot(dy);
    if !d.is_finite() || d <= r * (1.0 + 1e-12) {
        return None;
    }
    let cos_a = r / d;
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
    let ux = dx / d;
    let uy = dy / d;
    let s = if side >= 0 { 1.0 } else { -1.0 };
    Some(WorldPoint::new(
        circle.center.x + r * (ux * cos_a - s * uy * sin_a),
        circle.center.y + r * (s * ux * sin_a + uy * cos_a),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_bisector_and_circle_tangent_invariants() {
        let a = WorldPoint::new(0.0, 0.0);
        let v = WorldPoint::new(0.0, 3.0);
        let b = WorldPoint::new(4.0, 0.0);
        let d = angle_bisector_foot(a, v, b).expect("bisector foot exists");
        let la = (a.x - v.x).hypot(a.y - v.y); // 3
        let lb = (b.x - v.x).hypot(b.y - v.y); // 5
        let da = (d.x - a.x).hypot(d.y - a.y);
        let db = (d.x - b.x).hypot(d.y - b.y);
        assert!((da / db - la / lb).abs() < 1e-12);

        let circle = CircleGeom {
            center: WorldPoint::new(1.0, -1.0),
            radius: 2.0,
        };
        let p = WorldPoint::new(5.0, 1.0);
        for side in [1_i8, -1_i8] {
            let t = circle_tangent_point(p, circle, side).expect("tangent point exists");
            let r_len = (t.x - circle.center.x).hypot(t.y - circle.center.y);
            assert!((r_len - 2.0).abs() < 1e-12);
            let dot = (t.x - circle.center.x) * (p.x - t.x) + (t.y - circle.center.y) * (p.y - t.y);
            assert!(dot.abs() < 1e-12, "radius must be perpendicular to tangent");
        }

        let tiny = CircleGeom {
            center: WorldPoint::new(0.0, 0.0),
            radius: 1e-7,
        };
        let p_ext = WorldPoint::new(2e-7, 0.0);
        let t_tiny = circle_tangent_point(p_ext, tiny, 1).expect("scaled exterior tangent exists");
        let r_tiny = t_tiny.x.hypot(t_tiny.y);
        assert!((r_tiny - 1e-7).abs() < 1e-18);
        let dot_tiny = t_tiny.x * (p_ext.x - t_tiny.x) + t_tiny.y * (p_ext.y - t_tiny.y);
        assert!(dot_tiny.abs() < 1e-24);
        assert!(circle_tangent_point(WorldPoint::new(1e-7, 0.0), tiny, 1).is_none());
        let inside = WorldPoint::new(1.5, -1.0);
        assert!(circle_tangent_point(inside, circle, 1).is_none());
    }
}
