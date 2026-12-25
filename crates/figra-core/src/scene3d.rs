use crate::display::{DisplayItem, PathCommand, StrokePaint};
use crate::label::LabelMeasurer;
use crate::placement::{LabelPriority, ObstacleField, PendingLabel};
use crate::viewport::ViewportTransform;
use figra_scene::{
    Camera3D, ColorRole, ColorSpec, DashPattern, Direction8, LabelPlacement, Plane3d, Projection3D,
    ScreenPoint,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn normalize(self) -> Option<Self> {
        let l = self.len();
        (l > 1e-12).then(|| self.scale(1.0 / l))
    }

    pub fn lerp(self, o: Self, t: f64) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

pub fn foot_on_line_3d(p: Vec3, a: Vec3, b: Vec3) -> Option<Vec3> {
    let ab = b.sub(a);
    let denom = ab.dot(ab);
    if denom < 1e-14 {
        return None;
    }
    let t = p.sub(a).dot(ab) / denom;
    Some(a.add(ab.scale(t)))
}

pub fn foot_on_plane_3d(p: Vec3, p0: Vec3, p1: Vec3, p2: Vec3) -> Option<Vec3> {
    let n = p1.sub(p0).cross(p2.sub(p0)).normalize()?;
    let dist = p.sub(p0).dot(n);
    Some(p.sub(n.scale(dist)))
}

#[derive(Debug, Clone)]
pub struct Camera3DTransform {
    pub target: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub cam_dir: Vec3,
    pub projection: Projection3D,
    pub center_screen: ScreenPoint,
    pub px_per_unit: f64,
}

impl Camera3DTransform {
    pub fn from_camera(cam: &Camera3D, tf: &ViewportTransform) -> Self {
        let yaw = cam.yaw_deg.to_radians();
        let pitch = cam.pitch_deg.clamp(-89.0, 89.0).to_radians();
        let cam_dir = Vec3::new(
            pitch.cos() * yaw.cos(),
            pitch.cos() * yaw.sin(),
            pitch.sin(),
        );
        let world_up = Vec3::new(0.0, 0.0, 1.0);
        let right = world_up
            .cross(cam_dir)
            .normalize()
            .unwrap_or(Vec3::new(1.0, 0.0, 0.0));
        let up = cam_dir
            .cross(right)
            .normalize()
            .unwrap_or(Vec3::new(0.0, 0.0, 1.0));
        let center_screen = ScreenPoint::new(
            tf.plot_rect.x + tf.plot_rect.width * 0.5,
            tf.plot_rect.y + tf.plot_rect.height * 0.5,
        );
        let base_scale = tf.scale_x.min(tf.scale_y);
        let px_per_unit = base_scale * cam.zoom.max(0.05);

        Self {
            target: Vec3::new(cam.target[0], cam.target[1], cam.target[2]),
            right,
            up,
            cam_dir,
            projection: cam.projection,
            center_screen,
            px_per_unit,
        }
    }

    pub fn is_perspective(&self) -> bool {
        matches!(self.projection, Projection3D::Perspective { .. })
    }

    /// Projects a 3D world point to `(screen_point, view_depth)` where smaller `view_depth` is closer to the eye.
    pub fn project(&self, p: Vec3) -> (ScreenPoint, f64) {
        let rel = p.sub(self.target);
        let vx = rel.dot(self.right);
        let vy = rel.dot(self.up);
        let vz = rel.dot(self.cam_dir);

        let (px, py, depth) = match self.projection {
            Projection3D::Orthographic => (vx, vy, -vz),
            Projection3D::Perspective { distance } => {
                let d_eye = (distance - vz).max(0.25);
                let factor = distance / d_eye;
                (vx * factor, vy * factor, d_eye)
            }
        };

        (
            ScreenPoint::new(
                self.center_screen.x + px * self.px_per_unit,
                self.center_screen.y - py * self.px_per_unit,
            ),
            depth,
        )
    }
}

/// Returns an endpoint along `a -> b` whose projected screen point is `trim_px` pixels back
/// from `b` (or `b` itself when the projected edge is too short), accounting for perspective
/// foreshortening when `cam_tf` uses perspective projection.
pub fn trim_edge_end_3d(a: Vec3, b: Vec3, trim_px: f64, cam_tf: &Camera3DTransform) -> Vec3 {
    let (sa, _) = cam_tf.project(a);
    let (sb, _) = cam_tf.project(b);
    let len = (sb.x - sa.x).hypot(sb.y - sa.y);
    if !trim_px.is_finite() || trim_px <= 0.0 || len <= trim_px + 1.0 {
        return b;
    }
    let target = trim_px.min(len * 0.45);
    if !cam_tf.is_perspective() {
        return a.lerp(b, (1.0 - target / len).clamp(0.0, 1.0));
    }
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..20 {
        let mid = 0.5 * (lo + hi);
        let (sm, _) = cam_tf.project(a.lerp(b, mid));
        let dist = (sb.x - sm.x).hypot(sb.y - sm.y);
        if dist > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    a.lerp(b, 0.5 * (lo + hi))
}

#[derive(Debug, Clone)]
pub struct SolidMesh3d {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<Vec<usize>>,
    pub edges: Vec<(usize, usize)>,
    pub kind: SolidKind3d,
}

#[derive(Debug, Clone)]
pub enum SolidKind3d {
    Polyhedral,
    Cylinder {
        center: Vec3,
        radius: f64,
        height: f64,
        segments: usize,
    },
    Cone {
        base_center: Vec3,
        radius: f64,
        height: f64,
        segments: usize,
    },
    Sphere {
        center: Vec3,
        radius: f64,
        segments: usize,
    },
}

pub fn build_box_mesh(min: [f64; 3], max: [f64; 3]) -> SolidMesh3d {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let vertices = vec![
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
    ];
    let faces = vec![
        vec![0, 3, 2, 1], // bottom
        vec![4, 5, 6, 7], // top
        vec![0, 1, 5, 4], // front y0
        vec![1, 2, 6, 5], // right x1
        vec![2, 3, 7, 6], // back y1
        vec![3, 0, 4, 7], // left x0
    ];
    let edges = vec![
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Polyhedral,
    }
}

pub fn build_prism_mesh(base: &[Vec3], extrude: Vec3) -> SolidMesh3d {
    let n = base.len();
    let mut vertices = Vec::with_capacity(n * 2);
    vertices.extend_from_slice(base);
    for p in base {
        vertices.push(p.add(extrude));
    }

    let mut faces = Vec::with_capacity(n + 2);
    let bottom: Vec<usize> = (0..n).rev().collect();
    let top: Vec<usize> = (n..2 * n).collect();
    faces.push(bottom);
    faces.push(top);

    let mut edges = Vec::with_capacity(n * 3);
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, j, n + j, n + i]);
        edges.push((i, j));
        edges.push((n + i, n + j));
        edges.push((i, n + i));
    }
    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Polyhedral,
    }
}

pub fn build_pyramid_mesh(base: &[Vec3], apex: Vec3) -> SolidMesh3d {
    let n = base.len();
    let mut vertices = Vec::with_capacity(n + 1);
    vertices.extend_from_slice(base);
    vertices.push(apex);
    let apex_idx = n;

    let mut faces = Vec::with_capacity(n + 1);
    faces.push((0..n).rev().collect());
    let mut edges = Vec::with_capacity(n * 2);
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, j, apex_idx]);
        edges.push((i, j));
        edges.push((i, apex_idx));
    }
    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Polyhedral,
    }
}

pub fn build_polyhedron_mesh(vertices: Vec<Vec3>, faces: Vec<Vec<usize>>) -> SolidMesh3d {
    let mut edge_set = std::collections::HashSet::new();
    let mut edges = Vec::new();
    for face in &faces {
        let n = face.len();
        for i in 0..n {
            let a = face[i];
            let b = face[(i + 1) % n];
            let key = if a < b { (a, b) } else { (b, a) };
            if edge_set.insert(key) {
                edges.push((a, b));
            }
        }
    }
    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Polyhedral,
    }
}

pub fn build_cylinder_mesh(center: Vec3, radius: f64, height: f64, segments: usize) -> SolidMesh3d {
    let segs = segments.max(8);
    let mut vertices = Vec::with_capacity(segs * 2);
    for i in 0..segs {
        let th = (i as f64 / segs as f64) * std::f64::consts::TAU;
        vertices.push(Vec3::new(
            center.x + radius * th.cos(),
            center.y + radius * th.sin(),
            center.z,
        ));
    }
    for i in 0..segs {
        let th = (i as f64 / segs as f64) * std::f64::consts::TAU;
        vertices.push(Vec3::new(
            center.x + radius * th.cos(),
            center.y + radius * th.sin(),
            center.z + height,
        ));
    }

    let mut faces = Vec::with_capacity(segs + 2);
    faces.push((0..segs).rev().collect());
    faces.push((segs..2 * segs).collect());
    let mut edges = Vec::with_capacity(segs * 2);
    for i in 0..segs {
        let j = (i + 1) % segs;
        faces.push(vec![i, j, segs + j, segs + i]);
        edges.push((i, j));
        edges.push((segs + i, segs + j));
    }

    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Cylinder {
            center,
            radius,
            height,
            segments: segs,
        },
    }
}

pub fn build_cone_mesh(
    base_center: Vec3,
    radius: f64,
    height: f64,
    segments: usize,
) -> SolidMesh3d {
    let segs = segments.max(8);
    let mut vertices = Vec::with_capacity(segs + 1);
    for i in 0..segs {
        let th = (i as f64 / segs as f64) * std::f64::consts::TAU;
        vertices.push(Vec3::new(
            base_center.x + radius * th.cos(),
            base_center.y + radius * th.sin(),
            base_center.z,
        ));
    }
    let apex_idx = segs;
    vertices.push(Vec3::new(
        base_center.x,
        base_center.y,
        base_center.z + height,
    ));

    let mut faces = Vec::with_capacity(segs + 1);
    faces.push((0..segs).rev().collect());
    let mut edges = Vec::with_capacity(segs);
    for i in 0..segs {
        let j = (i + 1) % segs;
        faces.push(vec![i, j, apex_idx]);
        edges.push((i, j));
    }

    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Cone {
            base_center,
            radius,
            height,
            segments: segs,
        },
    }
}

pub fn build_sphere_mesh(center: Vec3, radius: f64, segments: usize) -> SolidMesh3d {
    let segs = segments.max(12);
    let rings = (segs / 2).max(6);
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    let mut edges = Vec::new();

    for r in 0..=rings {
        let phi = -std::f64::consts::FRAC_PI_2 + (r as f64 / rings as f64) * std::f64::consts::PI;
        let cp = phi.cos();
        let sp = phi.sin();
        for s in 0..segs {
            let th = (s as f64 / segs as f64) * std::f64::consts::TAU;
            vertices.push(Vec3::new(
                center.x + radius * cp * th.cos(),
                center.y + radius * cp * th.sin(),
                center.z + radius * sp,
            ));
        }
    }

    for r in 0..rings {
        for s in 0..segs {
            let sn = (s + 1) % segs;
            let a = r * segs + s;
            let b = r * segs + sn;
            let c = (r + 1) * segs + sn;
            let d = (r + 1) * segs + s;
            if r == 0 {
                faces.push(vec![a, c, d]);
            } else if r + 1 == rings {
                faces.push(vec![a, b, c]);
            } else {
                faces.push(vec![a, b, c, d]);
            }
        }
    }

    let eq_ring = rings / 2;
    for s in 0..segs {
        let sn = (s + 1) % segs;
        edges.push((eq_ring * segs + s, eq_ring * segs + sn));
    }

    SolidMesh3d {
        vertices,
        faces,
        edges,
        kind: SolidKind3d::Sphere {
            center,
            radius,
            segments: segs,
        },
    }
}

/// Returns view-dependent silhouette segments `(a, b, always_visible)` for curved solids.
pub fn solid_silhouette_segments(kind: &SolidKind3d, cam: &Camera3DTransform) -> Vec<(Vec3, Vec3)> {
    match kind {
        SolidKind3d::Polyhedral => Vec::new(),
        SolidKind3d::Cylinder {
            center,
            radius,
            height,
            ..
        } => {
            let perp = Vec3::new(-cam.cam_dir.y, cam.cam_dir.x, 0.0)
                .normalize()
                .unwrap_or(Vec3::new(1.0, 0.0, 0.0));
            let mut segs = Vec::with_capacity(2);
            for sign in [-1.0_f64, 1.0_f64] {
                let offset = perp.scale(sign * (*radius));
                let p_bot = center.add(offset);
                let p_top = p_bot.add(Vec3::new(0.0, 0.0, *height));
                segs.push((p_bot, p_top));
            }
            segs
        }
        SolidKind3d::Cone {
            base_center,
            radius,
            height,
            ..
        } => {
            let apex = Vec3::new(base_center.x, base_center.y, base_center.z + *height);
            let perp = Vec3::new(-cam.cam_dir.y, cam.cam_dir.x, 0.0)
                .normalize()
                .unwrap_or(Vec3::new(1.0, 0.0, 0.0));
            let mut segs = Vec::with_capacity(2);
            for sign in [-1.0_f64, 1.0_f64] {
                let p_bot = base_center.add(perp.scale(sign * (*radius)));
                segs.push((p_bot, apex));
            }
            segs
        }
        SolidKind3d::Sphere {
            center,
            radius,
            segments,
        } => {
            let segs_n = (*segments).max(24);
            let mut out = Vec::with_capacity(segs_n);
            let mut prev = center
                .add(cam.right.scale(*radius))
                .add(cam.cam_dir.scale(radius * 0.02));
            for i in 1..=segs_n {
                let th = (i as f64 / segs_n as f64) * std::f64::consts::TAU;
                let cur = center
                    .add(cam.right.scale(*radius * th.cos()))
                    .add(cam.up.scale(*radius * th.sin()))
                    .add(cam.cam_dir.scale(radius * 0.02));
                out.push((prev, cur));
                prev = cur;
            }
            out
        }
    }
}

const AABB_PRUNE_EPS: f64 = 1e-2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenAabb {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

struct SegmentScreenBox {
    sa: ScreenPoint,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    inv_dir: Option<(f64, f64)>,
}

impl SegmentScreenBox {
    fn new(sa: ScreenPoint, sb: ScreenPoint) -> Option<Self> {
        let dsx = sb.x - sa.x;
        let dsy = sb.y - sa.y;
        if !sa.x.is_finite()
            || !sa.y.is_finite()
            || !sb.x.is_finite()
            || !sb.y.is_finite()
            || dsx.hypot(dsy) < 0.5
        {
            return None;
        }
        Some(Self {
            sa,
            min_x: sa.x.min(sb.x),
            max_x: sa.x.max(sb.x),
            min_y: sa.y.min(sb.y),
            max_y: sa.y.max(sb.y),
            inv_dir: (dsx.abs() >= 1e-9 && dsy.abs() >= 1e-9).then_some((1.0 / dsx, 1.0 / dsy)),
        })
    }
}

impl ScreenAabb {
    pub fn from_tri(pts: [ScreenPoint; 3]) -> Self {
        Self {
            min_x: pts[0].x.min(pts[1].x).min(pts[2].x),
            min_y: pts[0].y.min(pts[1].y).min(pts[2].y),
            max_x: pts[0].x.max(pts[1].x).max(pts[2].x),
            max_y: pts[0].y.max(pts[1].y).max(pts[2].y),
        }
    }

    #[inline]
    fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    #[inline]
    fn center_x(self) -> f64 {
        0.5 * (self.min_x + self.max_x)
    }

    #[inline]
    fn center_y(self) -> f64 {
        0.5 * (self.min_y + self.max_y)
    }

    fn intersects_segment(&self, seg: &SegmentScreenBox, eps: f64) -> bool {
        if seg.max_x < self.min_x - eps
            || seg.min_x > self.max_x + eps
            || seg.max_y < self.min_y - eps
            || seg.min_y > self.max_y + eps
        {
            return false;
        }
        if let Some((inv_dx, inv_dy)) = seg.inv_dir {
            let tx0 = (self.min_x - eps - seg.sa.x) * inv_dx;
            let tx1 = (self.max_x + eps - seg.sa.x) * inv_dx;
            let ty0 = (self.min_y - eps - seg.sa.y) * inv_dy;
            let ty1 = (self.max_y + eps - seg.sa.y) * inv_dy;
            let t_enter = tx0.min(tx1).max(ty0.min(ty1)).max(0.0);
            let t_exit = tx0.max(tx1).min(ty0.max(ty1)).min(1.0);
            return t_enter <= t_exit;
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct OccluderTri3d {
    p3: [Vec3; 3],
    s2: [ScreenPoint; 3],
    depth: [f64; 3],
    normal: Vec3,
    screen_aabb: ScreenAabb,
}

impl OccluderTri3d {
    pub fn p3(&self) -> &[Vec3; 3] {
        &self.p3
    }

    pub fn s2(&self) -> &[ScreenPoint; 3] {
        &self.s2
    }

    pub fn depth(&self) -> &[f64; 3] {
        &self.depth
    }

    pub fn normal(&self) -> Vec3 {
        self.normal
    }

    pub fn screen_aabb(&self) -> ScreenAabb {
        self.screen_aabb
    }

    pub fn from_points(p0: Vec3, p1: Vec3, p2: Vec3, cam: &Camera3DTransform) -> Option<Self> {
        let normal = p1.sub(p0).cross(p2.sub(p0)).normalize()?;
        let (s0, d0) = cam.project(p0);
        let (mut s1, mut d1) = cam.project(p1);
        let (mut s2, mut d2) = cam.project(p2);
        let mut pts3 = [p0, p1, p2];

        let area2 = (s1.x - s0.x) * (s2.y - s0.y) - (s2.x - s0.x) * (s1.y - s0.y);
        if !area2.is_finite() || area2.abs() < 0.25 {
            return None;
        }
        // Ensure CCW in screen coordinates (y downward)
        if area2 < 0.0 {
            std::mem::swap(&mut s1, &mut s2);
            std::mem::swap(&mut d1, &mut d2);
            pts3.swap(1, 2);
        }

        let s2_pts = [s0, s1, s2];
        Some(Self {
            p3: pts3,
            s2: s2_pts,
            depth: [d0, d1, d2],
            normal,
            screen_aabb: ScreenAabb::from_tri(s2_pts),
        })
    }
}

fn point_near_3d(a: Vec3, b: Vec3) -> bool {
    a.sub(b).len() < 1e-5
}

fn interp_depth(d0: f64, d1: f64, t: f64, perspective: bool) -> f64 {
    if perspective {
        let inv = (1.0 - t) / d0.max(0.1) + t / d1.max(0.1);
        if inv > 1e-9 { 1.0 / inv } else { d0 }
    } else {
        d0 + (d1 - d0) * t
    }
}

fn tri_depth_at_screen(tri: &OccluderTri3d, p: ScreenPoint, perspective: bool) -> Option<f64> {
    let [a, b, c] = tri.s2;
    let denom = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if denom.abs() < 1e-6 {
        return None;
    }
    let w0 = ((b.y - c.y) * (p.x - c.x) + (c.x - b.x) * (p.y - c.y)) / denom;
    let w1 = ((c.y - a.y) * (p.x - c.x) + (a.x - c.x) * (p.y - c.y)) / denom;
    let w2 = 1.0 - w0 - w1;
    if perspective {
        let inv =
            w0 / tri.depth[0].max(0.1) + w1 / tri.depth[1].max(0.1) + w2 / tri.depth[2].max(0.1);
        (inv > 1e-9).then_some(1.0 / inv)
    } else {
        Some(w0 * tri.depth[0] + w1 * tri.depth[1] + w2 * tri.depth[2])
    }
}

const BVH_LEAF_SIZE: usize = 8;

struct BvhNode {
    bounds: ScreenAabb,
    first: usize,
    count: usize,
    right: usize,
}

/// Flat 2D screen-space BVH indexing projected occluding triangles for fast edge visibility queries.
pub struct OccluderIndex<'a> {
    occluders: &'a [OccluderTri3d],
    indices: Vec<usize>,
    nodes: Vec<BvhNode>,
}

impl<'a> OccluderIndex<'a> {
    pub fn new(occluders: &'a [OccluderTri3d]) -> Self {
        if occluders.is_empty() {
            return Self {
                occluders,
                indices: Vec::new(),
                nodes: Vec::new(),
            };
        }
        let mut indices: Vec<usize> = (0..occluders.len()).collect();
        let cap = (occluders.len() / (BVH_LEAF_SIZE / 2)).max(1) * 2;
        let mut nodes = Vec::with_capacity(cap);
        build_bvh_node(occluders, &mut indices, 0, &mut nodes);
        Self {
            occluders,
            indices,
            nodes,
        }
    }

    pub fn split_edge_visibility(
        &self,
        a: Vec3,
        b: Vec3,
        cam: &Camera3DTransform,
    ) -> Vec<(f64, f64, bool)> {
        self.split_edge_visibility_inner(a, b, cam).0
    }

    #[cfg(test)]
    fn split_edge_visibility_counted(
        &self,
        a: Vec3,
        b: Vec3,
        cam: &Camera3DTransform,
    ) -> (Vec<(f64, f64, bool)>, usize) {
        self.split_edge_visibility_inner(a, b, cam)
    }

    fn split_edge_visibility_inner(
        &self,
        a: Vec3,
        b: Vec3,
        cam: &Camera3DTransform,
    ) -> (Vec<(f64, f64, bool)>, usize) {
        if self.nodes.is_empty() {
            return (vec![(0.0, 1.0, true)], 0);
        }
        let (sa, da) = cam.project(a);
        let (sb, db) = cam.project(b);
        let Some(seg_box) = SegmentScreenBox::new(sa, sb) else {
            return (vec![(0.0, 1.0, true)], 0);
        };
        let dsx = sb.x - sa.x;
        let dsy = sb.y - sa.y;
        let perspective = cam.is_perspective();
        let mut occluded: Vec<(f64, f64)> = Vec::new();
        let mut tested = 0usize;

        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp]];
            if !node.bounds.intersects_segment(&seg_box, AABB_PRUNE_EPS) {
                continue;
            }
            if node.count > 0 {
                let end = node.first + node.count;
                for &idx in &self.indices[node.first..end] {
                    let tri = &self.occluders[idx];
                    if !tri.screen_aabb.intersects_segment(&seg_box, AABB_PRUNE_EPS) {
                        continue;
                    }
                    tested += 1;
                    test_occluder_tri(tri, a, b, sa, da, db, dsx, dsy, perspective, &mut occluded);
                }
            } else {
                stack[sp] = node.right;
                stack[sp + 1] = node.first;
                sp += 2;
            }
        }

        (merge_occluded_intervals(occluded), tested)
    }
}

fn build_bvh_node(
    occluders: &[OccluderTri3d],
    indices: &mut [usize],
    base: usize,
    nodes: &mut Vec<BvhNode>,
) -> usize {
    let first_aabb = occluders[indices[0]].screen_aabb;
    let mut bounds = first_aabb;
    let mut min_cx = first_aabb.center_x();
    let mut max_cx = min_cx;
    let mut min_cy = first_aabb.center_y();
    let mut max_cy = min_cy;
    for &idx in &indices[1..] {
        let aabb = occluders[idx].screen_aabb;
        bounds = bounds.union(aabb);
        let cx = aabb.center_x();
        let cy = aabb.center_y();
        min_cx = min_cx.min(cx);
        max_cx = max_cx.max(cx);
        min_cy = min_cy.min(cy);
        max_cy = max_cy.max(cy);
    }

    let node_idx = nodes.len();
    if indices.len() <= BVH_LEAF_SIZE {
        nodes.push(BvhNode {
            bounds,
            first: base,
            count: indices.len(),
            right: 0,
        });
        return node_idx;
    }

    let use_x = (max_cx - min_cx) >= (max_cy - min_cy);
    let mid = indices.len() / 2;
    indices.select_nth_unstable_by(mid, |&lhs, &rhs| {
        let la = occluders[lhs].screen_aabb;
        let ra = occluders[rhs].screen_aabb;
        if use_x {
            la.center_x().total_cmp(&ra.center_x())
        } else {
            la.center_y().total_cmp(&ra.center_y())
        }
    });

    nodes.push(BvhNode {
        bounds,
        first: 0,
        count: 0,
        right: 0,
    });
    let (left_slice, right_slice) = indices.split_at_mut(mid);
    let left = build_bvh_node(occluders, left_slice, base, nodes);
    let right = build_bvh_node(occluders, right_slice, base + mid, nodes);
    nodes[node_idx].first = left;
    nodes[node_idx].right = right;
    node_idx
}

#[allow(clippy::too_many_arguments)]
fn test_occluder_tri(
    tri: &OccluderTri3d,
    a: Vec3,
    b: Vec3,
    sa: ScreenPoint,
    da: f64,
    db: f64,
    dsx: f64,
    dsy: f64,
    perspective: bool,
    occluded: &mut Vec<(f64, f64)>,
) {
    // Never self-occlude coplanar edges (edges lying in this triangle's plane)
    let plane_dist_a = a.sub(tri.p3[0]).dot(tri.normal).abs();
    let plane_dist_b = b.sub(tri.p3[0]).dot(tri.normal).abs();
    if plane_dist_a < 2e-4 && plane_dist_b < 2e-4 {
        return;
    }
    // Skip if edge shares an endpoint with triangle and lies mostly on/front of it
    let shares_endpoint = tri
        .p3
        .iter()
        .any(|&v| point_near_3d(v, a) || point_near_3d(v, b));

    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let mut inside = true;
    for i in 0..3 {
        let p0 = tri.s2[i];
        let p1 = tri.s2[(i + 1) % 3];
        let ex = p1.x - p0.x;
        let ey = p1.y - p0.y;
        let nx = -ey;
        let ny = ex;
        let num = nx * (sa.x - p0.x) + ny * (sa.y - p0.y);
        let den = nx * dsx + ny * dsy;

        if den.abs() < 1e-9 {
            if num < -1e-6 {
                inside = false;
                break;
            }
        } else {
            let t = -num / den;
            if den > 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 >= t1 - 1e-5 {
                inside = false;
                break;
            }
        }
    }
    if !inside || t1 - t0 < 1e-4 {
        return;
    }

    // Check depth across [t0, t1], splitting once if the edge pierces the triangle plane.
    let p_start = ScreenPoint::new(sa.x + dsx * t0, sa.y + dsy * t0);
    let p_end = ScreenPoint::new(sa.x + dsx * t1, sa.y + dsy * t1);
    let Some(td0) = tri_depth_at_screen(tri, p_start, perspective) else {
        return;
    };
    let Some(td1) = tri_depth_at_screen(tri, p_end, perspective) else {
        return;
    };
    let ed0 = interp_depth(da, db, t0, perspective);
    let ed1 = interp_depth(da, db, t1, perspective);
    let diff0 = ed0 - td0;
    let diff1 = ed1 - td1;

    let tol = if shares_endpoint { 2e-3 } else { 5e-4 };
    if (diff0 > tol && diff1 < -tol) || (diff0 < -tol && diff1 > tol) {
        let tc = t0 + (t1 - t0) * (diff0 / (diff0 - diff1));
        if diff0 > tol && tc - t0 > 1e-4 {
            occluded.push((t0, tc));
        } else if diff1 > tol && t1 - tc > 1e-4 {
            occluded.push((tc, t1));
        }
    } else {
        let tm = 0.5 * (t0 + t1);
        let pm = ScreenPoint::new(sa.x + dsx * tm, sa.y + dsy * tm);
        if let Some(tdm) = tri_depth_at_screen(tri, pm, perspective) {
            let edm = interp_depth(da, db, tm, perspective);
            if edm - tdm > tol {
                occluded.push((t0, t1));
            }
        }
    }
}

fn merge_occluded_intervals(mut occluded: Vec<(f64, f64)>) -> Vec<(f64, f64, bool)> {
    if occluded.is_empty() {
        return vec![(0.0, 1.0, true)];
    }

    occluded.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(occluded.len());
    for (s, e) in occluded {
        if let Some(last) = merged.last_mut()
            && s <= last.1 + 1e-4
        {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }

    let mut out = Vec::new();
    let mut cur = 0.0_f64;
    for (s, e) in merged {
        if s > cur + 1e-4 {
            out.push((cur, s, true));
        }
        if e > s + 1e-4 {
            out.push((s, e, false));
        }
        cur = cur.max(e);
    }
    if cur < 1.0 - 1e-4 {
        out.push((cur, 1.0, true));
    }
    if out.is_empty() {
        out.push((0.0, 1.0, true));
    }
    out
}

/// Splits a 3D segment `[a, b]` into `(t0, t1, visible)` intervals against `occluders`.
pub fn split_edge_visibility(
    a: Vec3,
    b: Vec3,
    occluders: &[OccluderTri3d],
    cam: &Camera3DTransform,
) -> Vec<(f64, f64, bool)> {
    split_edge_visibility_impl::<true>(a, b, occluders, cam)
}

fn split_edge_visibility_impl<const PRUNE_AABB: bool>(
    a: Vec3,
    b: Vec3,
    occluders: &[OccluderTri3d],
    cam: &Camera3DTransform,
) -> Vec<(f64, f64, bool)> {
    let (sa, da) = cam.project(a);
    let (sb, db) = cam.project(b);
    let Some(seg_box) = SegmentScreenBox::new(sa, sb) else {
        return vec![(0.0, 1.0, true)];
    };
    let dsx = sb.x - sa.x;
    let dsy = sb.y - sa.y;

    let perspective = cam.is_perspective();
    let mut occluded: Vec<(f64, f64)> = Vec::new();

    for tri in occluders {
        if PRUNE_AABB && !tri.screen_aabb.intersects_segment(&seg_box, AABB_PRUNE_EPS) {
            continue;
        }
        test_occluder_tri(tri, a, b, sa, da, db, dsx, dsy, perspective, &mut occluded);
    }

    merge_occluded_intervals(occluded)
}

pub fn emit_3d_axes(
    cam: &Camera3D,
    cam_tf: &Camera3DTransform,
    occluders: &[OccluderTri3d],
    measurer: &dyn LabelMeasurer,
    items: &mut Vec<DisplayItem>,
    obstacles: &mut ObstacleField,
    pending_labels: &mut Vec<PendingLabel>,
) {
    let occluder_index = OccluderIndex::new(occluders);
    emit_3d_axes_with_index(
        cam,
        cam_tf,
        &occluder_index,
        measurer,
        items,
        obstacles,
        pending_labels,
    );
}

pub fn emit_3d_axes_with_index(
    cam: &Camera3D,
    cam_tf: &Camera3DTransform,
    occluders: &OccluderIndex<'_>,
    measurer: &dyn LabelMeasurer,
    items: &mut Vec<DisplayItem>,
    obstacles: &mut ObstacleField,
    pending_labels: &mut Vec<PendingLabel>,
) {
    let origin = Vec3::new(0.0, 0.0, 0.0);
    let len = cam.axis_length;
    let (so, _) = cam_tf.project(origin);
    let axis_stroke = StrokePaint {
        color: ColorSpec::Role(ColorRole::Axis),
        width: 1.35,
        dash: DashPattern::Solid,
        opacity: 0.88,
    };
    let axis_hidden_stroke = StrokePaint {
        color: ColorSpec::Role(ColorRole::Axis),
        width: 1.05,
        dash: DashPattern::Dashed,
        opacity: 0.42,
    };

    let axes = [
        (Vec3::new(len, 0.0, 0.0), "x"),
        (Vec3::new(0.0, len, 0.0), "y"),
        (Vec3::new(0.0, 0.0, len), "z"),
    ];
    let mut sum_ux = 0.0_f64;
    let mut sum_uy = 0.0_f64;
    for (end, label) in axes {
        let (se, _) = cam_tf.project(end);
        let dx = se.x - so.x;
        let dy = se.y - so.y;
        let dlen = dx.hypot(dy);
        let end_draw = if dlen > 8.0 {
            trim_edge_end_3d(origin, end, 7.0 * 0.62, cam_tf)
        } else {
            end
        };
        let (se_draw, _) = cam_tf.project(end_draw);
        for (t0, t1, visible) in occluders.split_edge_visibility(origin, end_draw, cam_tf) {
            let p0 = ScreenPoint::new(
                so.x + (se_draw.x - so.x) * t0,
                so.y + (se_draw.y - so.y) * t0,
            );
            let p1 = ScreenPoint::new(
                so.x + (se_draw.x - so.x) * t1,
                so.y + (se_draw.y - so.y) * t1,
            );
            if visible {
                obstacles.add_polyline(&[p0, p1]);
            }
            items.push(DisplayItem::Path {
                source: None,
                commands: vec![
                    PathCommand::MoveTo { x: p0.x, y: p0.y },
                    PathCommand::LineTo { x: p1.x, y: p1.y },
                ],
                stroke: if visible {
                    axis_stroke.clone()
                } else {
                    axis_hidden_stroke.clone()
                },
                clipped: true,
                label_bound: false,
            });
        }
        let prefer = if dlen > 1e-4 {
            let ux = dx / dlen;
            let uy = dy / dlen;
            sum_ux += ux;
            sum_uy += uy;
            items.push(DisplayItem::ArrowHead {
                source: None,
                tip: se,
                dir: [ux, uy],
                size_px: 7.0,
                color: ColorSpec::Role(ColorRole::Axis),
                opacity: 1.0,
                label_bound: false,
            });
            crate::session::emit_2d::direction_from_vec(ux, uy)
        } else {
            Direction8::Ne
        };
        if let Ok(metrics) = measurer.measure(label, 13.0) {
            pending_labels.push(PendingLabel {
                source: None,
                anchor: se,
                alt_anchors: Vec::new(),
                latex: label.to_owned(),
                font_size: 13.0,
                color: ColorSpec::Role(ColorRole::Axis),
                placement: LabelPlacement::Auto {
                    prefer: Some(prefer),
                    offset_px: 7.0,
                },
                centered_preferred: false,
                priority: LabelPriority::AxisTick,
                metrics,
            });
        }
    }
    let origin_prefer = if sum_ux.hypot(sum_uy) > 1e-3 {
        crate::session::emit_2d::direction_from_vec(-sum_ux, -sum_uy)
    } else {
        Direction8::Sw
    };
    if let Ok(metrics) = measurer.measure("O", 12.5) {
        pending_labels.push(PendingLabel {
            source: None,
            anchor: so,
            alt_anchors: Vec::new(),
            latex: "O".to_owned(),
            font_size: 12.5,
            color: ColorSpec::Role(ColorRole::Axis),
            placement: LabelPlacement::Auto {
                prefer: Some(origin_prefer),
                offset_px: 5.0,
            },
            centered_preferred: false,
            priority: LabelPriority::AxisTick,
            metrics,
        });
    }
}

#[derive(Debug, Clone)]
pub struct SurfaceQuadMesh3d {
    pub vertices: Vec<Vec3>,
    pub quads: Vec<[usize; 4]>,
    pub cap_faces: Vec<Vec<usize>>,
}

pub fn build_grid_surface_mesh(
    grid: &[Option<Vec3>],
    u_steps: usize,
    v_steps: usize,
    cap_rings: bool,
) -> SurfaceQuadMesh3d {
    let mut vertices = Vec::with_capacity(grid.len());
    let mut index_map = vec![None; grid.len()];
    for (idx, pt) in grid.iter().enumerate() {
        if let Some(v) = pt
            && v.x.is_finite()
            && v.y.is_finite()
            && v.z.is_finite()
        {
            index_map[idx] = Some(vertices.len());
            vertices.push(*v);
        }
    }

    let stride = v_steps + 1;
    let mut quads = Vec::with_capacity(u_steps * v_steps);
    for iu in 0..u_steps {
        for iv in 0..v_steps {
            let a = index_map[iu * stride + iv];
            let b = index_map[(iu + 1) * stride + iv];
            let c = index_map[(iu + 1) * stride + (iv + 1)];
            let d = index_map[iu * stride + (iv + 1)];
            if let (Some(i0), Some(i1), Some(i2), Some(i3)) = (a, b, c, d) {
                quads.push([i0, i1, i2, i3]);
            }
        }
    }

    let mut cap_faces = Vec::new();
    if cap_rings && v_steps >= 3 {
        let collect_ring = |iu: usize| -> Option<Vec<usize>> {
            let mut ring = Vec::with_capacity(v_steps);
            for iv in 0..v_steps {
                ring.push(index_map[iu * stride + iv]?);
            }
            let first = vertices[ring[0]];
            let max_d = ring
                .iter()
                .map(|&idx| vertices[idx].sub(first).len())
                .fold(0.0_f64, f64::max);
            (max_d > 1e-5).then_some(ring)
        };
        if let Some(mut r0) = collect_ring(0) {
            r0.reverse();
            cap_faces.push(r0);
        }
        if let Some(r1) = collect_ring(u_steps) {
            cap_faces.push(r1);
        }
    }

    SurfaceQuadMesh3d {
        vertices,
        quads,
        cap_faces,
    }
}

pub fn project_point_to_plane(p: Vec3, plane: Plane3d, coord: f64) -> Vec3 {
    match plane {
        Plane3d::Xy => Vec3::new(p.x, p.y, coord),
        Plane3d::Xz => Vec3::new(p.x, coord, p.z),
        Plane3d::Yz => Vec3::new(coord, p.y, p.z),
    }
}

pub fn plane_coords_2d(p: Vec3, plane: Plane3d) -> [f64; 2] {
    match plane {
        Plane3d::Xy => [p.x, p.y],
        Plane3d::Xz => [p.x, p.z],
        Plane3d::Yz => [p.y, p.z],
    }
}

pub fn lift_plane_2d(uv: [f64; 2], plane: Plane3d, coord: f64) -> Vec3 {
    match plane {
        Plane3d::Xy => Vec3::new(uv[0], uv[1], coord),
        Plane3d::Xz => Vec3::new(uv[0], coord, uv[1]),
        Plane3d::Yz => Vec3::new(coord, uv[0], uv[1]),
    }
}

/// Andrew's monotone chain 2D convex hull in CCW order.
pub fn convex_hull_2d(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut sorted: Vec<[f64; 2]> = pts
        .iter()
        .copied()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    if sorted.len() <= 2 {
        return sorted;
    }
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])));
    sorted.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    if sorted.len() <= 2 {
        return sorted;
    }

    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| -> f64 {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };

    let mut lower: Vec<[f64; 2]> = Vec::new();
    for &p in &sorted {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 1e-12
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<[f64; 2]> = Vec::new();
    for &p in sorted.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 1e-12
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Computes an average unit normal for a 3D polygon face using Newell's method.
pub fn face_normal_newell(vertices: &[Vec3], face: &[usize]) -> Option<Vec3> {
    if face.len() < 3 {
        return None;
    }
    let mut nx = 0.0;
    let mut ny = 0.0;
    let mut nz = 0.0;
    let n = face.len();
    for i in 0..n {
        let a = *vertices.get(face[i])?;
        let b = *vertices.get(face[(i + 1) % n])?;
        nx += (a.y - b.y) * (a.z + b.z);
        ny += (a.z - b.z) * (a.x + b.x);
        nz += (a.x - b.x) * (a.y + b.y);
    }
    Vec3::new(nx, ny, nz).normalize()
}

fn triangulate_face_3d(vertices: &[Vec3], face: &[usize]) -> Vec<[usize; 3]> {
    if face.len() < 3 {
        return Vec::new();
    }
    if face.len() == 3 {
        return vec![[face[0], face[1], face[2]]];
    }
    let Some(normal) = face_normal_newell(vertices, face) else {
        return if face.len() == 4 {
            vec![[face[0], face[1], face[2]], [face[0], face[2], face[3]]]
        } else {
            Vec::new()
        };
    };
    let ref_axis = if normal.x.abs() < 0.9 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let Some(u) = normal.cross(ref_axis).normalize() else {
        return Vec::new();
    };
    let v = normal.cross(u);
    let origin = vertices[face[0]];
    let poly2d: Vec<[f64; 2]> = face
        .iter()
        .filter_map(|&idx| {
            vertices.get(idx).map(|p| {
                let d = p.sub(origin);
                [d.dot(u), d.dot(v)]
            })
        })
        .collect();
    if poly2d.len() != face.len() {
        return Vec::new();
    }
    crate::poly2d::triangulate_polygon_2d(&poly2d)
        .into_iter()
        .map(|[i0, i1, i2]| [face[i0], face[i1], face[i2]])
        .collect()
}

/// Triangulates a convex or concave 3D face on its Newell tangent plane and appends screen occluders.
pub fn push_occluder_face(
    vertices: &[Vec3],
    face: &[usize],
    cam: &Camera3DTransform,
    out: &mut Vec<OccluderTri3d>,
) {
    for [v0, v1, v2] in triangulate_face_3d(vertices, face) {
        if let Some(tri) = OccluderTri3d::from_points(vertices[v0], vertices[v1], vertices[v2], cam)
        {
            out.push(tri);
        }
    }
}

/// Computes the exact 2D union footprint of projected 3D faces on `plane = coord`, preserving outer loops and holes.
pub fn project_faces_footprint<F, I>(
    vertices: &[Vec3],
    faces: I,
    plane: Plane3d,
    coord: f64,
) -> Vec<Vec<Vec3>>
where
    F: AsRef<[usize]>,
    I: IntoIterator<Item = F>,
{
    let mut polys2d = Vec::new();
    for face in faces {
        let indices = face.as_ref();
        if indices.len() < 3 {
            continue;
        }
        // Split quads along mesh diagonals before 2D projection so twisted/folded quads cannot
        // self-intersect into bowties whose signed areas cancel out.
        if indices.len() == 4 {
            if let (Some(v0), Some(v1), Some(v2), Some(v3)) = (
                vertices.get(indices[0]),
                vertices.get(indices[1]),
                vertices.get(indices[2]),
                vertices.get(indices[3]),
            ) {
                let p0 = plane_coords_2d(*v0, plane);
                let p1 = plane_coords_2d(*v1, plane);
                let p2 = plane_coords_2d(*v2, plane);
                let p3 = plane_coords_2d(*v3, plane);
                polys2d.push(vec![p0, p1, p2]);
                polys2d.push(vec![p0, p2, p3]);
            }
        } else {
            for [v0, v1, v2] in triangulate_face_3d(vertices, indices) {
                if let (Some(p0), Some(p1), Some(p2)) =
                    (vertices.get(v0), vertices.get(v1), vertices.get(v2))
                {
                    polys2d.push(vec![
                        plane_coords_2d(*p0, plane),
                        plane_coords_2d(*p1, plane),
                        plane_coords_2d(*p2, plane),
                    ]);
                }
            }
        }
    }
    let shapes = crate::poly2d::union_polygons_2d(&polys2d);
    let mut loops = Vec::new();
    for shape in shapes {
        loops.push(
            shape
                .outer
                .into_iter()
                .map(|uv| lift_plane_2d(uv, plane, coord))
                .collect(),
        );
        for hole in shape.holes {
            loops.push(
                hole.into_iter()
                    .map(|uv| lift_plane_2d(uv, plane, coord))
                    .collect(),
            );
        }
    }
    loops
}

#[cfg(test)]
mod tests {
    use super::*;
    use figra_scene::{Padding, Viewport};

    fn make_test_cam(projection: Projection3D) -> Camera3DTransform {
        let vp = Viewport {
            width: 800.0,
            height: 600.0,
            x_range: [-4.0, 4.0],
            y_range: [-3.0, 3.0],
            auto_x: false,
            auto_y: false,
            aspect_lock: true,
            padding: Padding::default(),
        };
        let tf = ViewportTransform::from_viewport(&vp);
        let cam = Camera3D {
            projection,
            yaw_deg: -55.0,
            pitch_deg: 24.0,
            target: [0.0, 0.0, 0.0],
            zoom: 1.0,
            show_axes: false,
            axis_length: 3.0,
            auto_fit: false,
        };
        Camera3DTransform::from_camera(&cam, &tf)
    }

    struct Lcg(u64);

    impl Lcg {
        fn next_u64(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0
        }

        fn next_unit(&mut self) -> f64 {
            ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
        }

        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.next_unit()
        }
    }

    #[test]
    fn occluder_tri_from_points_computes_exact_aabb_and_rejects_degenerate_or_non_finite() {
        for cam in [
            make_test_cam(Projection3D::Orthographic),
            make_test_cam(Projection3D::Perspective { distance: 10.0 }),
        ] {
            let p0 = Vec3::new(-1.0, -0.5, 0.2);
            let p1 = Vec3::new(1.5, -0.2, -0.4);
            let p2 = Vec3::new(0.1, 1.3, 0.8);

            let (s0, _) = cam.project(p0);
            let (s1, _) = cam.project(p1);
            let (s2, _) = cam.project(p2);
            let raw_area2 = (s1.x - s0.x) * (s2.y - s0.y) - (s2.x - s0.x) * (s1.y - s0.y);
            assert!(raw_area2.abs() >= 0.25);

            let expected = ScreenAabb {
                min_x: s0.x.min(s1.x).min(s2.x),
                min_y: s0.y.min(s1.y).min(s2.y),
                max_x: s0.x.max(s1.x).max(s2.x),
                max_y: s0.y.max(s1.y).max(s2.y),
            };

            let tri_a = OccluderTri3d::from_points(p0, p1, p2, &cam).expect("valid tri A");
            let tri_b = OccluderTri3d::from_points(p0, p2, p1, &cam).expect("valid tri B");
            assert_eq!(tri_a.screen_aabb, expected);
            assert_eq!(tri_b.screen_aabb, expected);

            for tri in [&tri_a, &tri_b] {
                let a2 = (tri.s2[1].x - tri.s2[0].x) * (tri.s2[2].y - tri.s2[0].y)
                    - (tri.s2[2].x - tri.s2[0].x) * (tri.s2[1].y - tri.s2[0].y);
                assert!(a2 >= 0.25);
            }

            assert!(
                OccluderTri3d::from_points(
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(1.0, 2.0, -1.0),
                    Vec3::new(2.0, 4.0, -2.0),
                    &cam
                )
                .is_none()
            );

            assert!(
                OccluderTri3d::from_points(
                    cam.target,
                    cam.target.add(cam.right),
                    cam.target.add(cam.cam_dir),
                    &cam
                )
                .is_none()
            );

            let tiny_u = cam.right.scale(0.4 / cam.px_per_unit);
            let tiny_v = cam.up.scale(0.4 / cam.px_per_unit);
            assert!(
                OccluderTri3d::from_points(
                    cam.target,
                    cam.target.add(tiny_u),
                    cam.target.add(tiny_v),
                    &cam
                )
                .is_none()
            );

            for bad in [
                Vec3::new(f64::NAN, 0.0, 0.0),
                Vec3::new(0.0, f64::INFINITY, 0.0),
                Vec3::new(0.0, 0.0, f64::NEG_INFINITY),
            ] {
                assert!(OccluderTri3d::from_points(bad, p1, p2, &cam).is_none());
            }
        }
    }

    #[test]
    fn screen_aabb_intersects_segment_handles_horizontal_vertical_diagonal_and_touching() {
        let aabb = ScreenAabb::from_tri([
            ScreenPoint::new(100.0, 200.0),
            ScreenPoint::new(160.0, 210.0),
            ScreenPoint::new(120.0, 280.0),
        ]);
        assert_eq!(
            aabb,
            ScreenAabb {
                min_x: 100.0,
                min_y: 200.0,
                max_x: 160.0,
                max_y: 280.0,
            }
        );

        let check = |ax: f64, ay: f64, bx: f64, by: f64| -> bool {
            let seg = SegmentScreenBox::new(ScreenPoint::new(ax, ay), ScreenPoint::new(bx, by))
                .expect("valid test segment");
            aabb.intersects_segment(&seg, AABB_PRUNE_EPS)
        };

        assert!(!check(80.0, 199.0, 180.0, 199.0));
        assert!(!check(80.0, 281.0, 180.0, 281.0));
        assert!(!check(20.0, 240.0, 99.0, 240.0));
        assert!(!check(161.0, 240.0, 220.0, 240.0));

        assert!(!check(99.0, 180.0, 99.0, 300.0));
        assert!(!check(161.0, 180.0, 161.0, 300.0));
        assert!(!check(130.0, 100.0, 130.0, 199.0));
        assert!(!check(130.0, 281.0, 130.0, 350.0));

        assert!(!check(80.0, 215.0, 125.0, 170.0));
        assert!(!check(140.0, 170.0, 190.0, 220.0));
        assert!(!check(80.0, 265.0, 125.0, 310.0));
        assert!(!check(145.0, 305.0, 190.0, 260.0));
        assert!(!check(50.0, 150.0, 90.0, 190.0));
        assert!(!check(170.0, 290.0, 210.0, 330.0));

        assert!(check(80.0, 240.0, 180.0, 240.0));
        assert!(check(130.0, 180.0, 130.0, 300.0));
        assert!(check(80.0, 180.0, 180.0, 300.0));
        assert!(check(180.0, 300.0, 80.0, 180.0));
        assert!(check(110.0, 220.0, 145.0, 265.0));
        assert!(check(80.0, 220.0, 120.0, 180.0));
        assert!(check(90.0, 199.995, 170.0, 199.995));

        assert!(
            SegmentScreenBox::new(
                ScreenPoint::new(f64::NAN, 0.0),
                ScreenPoint::new(10.0, 10.0)
            )
            .is_none()
        );
        assert!(
            SegmentScreenBox::new(
                ScreenPoint::new(10.0, 10.0),
                ScreenPoint::new(f64::INFINITY, 10.0)
            )
            .is_none()
        );
        assert!(
            SegmentScreenBox::new(ScreenPoint::new(10.0, 10.0), ScreenPoint::new(10.3, 10.2))
                .is_none()
        );
        let horiz = SegmentScreenBox::new(ScreenPoint::new(0.0, 5.0), ScreenPoint::new(20.0, 5.0))
            .expect("horizontal");
        assert!(horiz.inv_dir.is_none());
        let vert = SegmentScreenBox::new(ScreenPoint::new(5.0, 0.0), ScreenPoint::new(5.0, 20.0))
            .expect("vertical");
        assert!(vert.inv_dir.is_none());
        let diag = SegmentScreenBox::new(ScreenPoint::new(0.0, 0.0), ScreenPoint::new(20.0, 15.0))
            .expect("diagonal");
        assert!(diag.inv_dir.is_some());
    }

    #[test]
    fn split_edge_visibility_matches_unpruned_reference_across_meshes_and_random_segments() {
        let mut total_segments = 0usize;
        let mut occluded_segments = 0usize;
        let mut multi_interval_segments = 0usize;
        let mut horiz_count = 0usize;
        let mut vert_count = 0usize;
        let mut diag_count = 0usize;

        for (cam_idx, projection) in [
            Projection3D::Orthographic,
            Projection3D::Perspective { distance: 10.0 },
        ]
        .into_iter()
        .enumerate()
        {
            let cam = make_test_cam(projection);
            let mut occluders = Vec::new();
            let mut structured_segments: Vec<(Vec3, Vec3)> = Vec::new();

            let box_mesh = build_box_mesh([-1.2, -0.9, -0.7], [1.2, 0.9, 0.7]);
            for face in &box_mesh.faces {
                push_occluder_face(&box_mesh.vertices, face, &cam, &mut occluders);
            }
            for &(ia, ib) in &box_mesh.edges {
                structured_segments.push((box_mesh.vertices[ia], box_mesh.vertices[ib]));
            }

            let pyr = build_pyramid_mesh(
                &[
                    Vec3::new(0.8, 0.3, -0.5),
                    Vec3::new(2.1, 0.2, -0.3),
                    Vec3::new(2.0, 1.4, -0.2),
                    Vec3::new(0.9, 1.3, -0.4),
                ],
                Vec3::new(1.5, 0.8, 1.3),
            );
            for face in &pyr.faces {
                push_occluder_face(&pyr.vertices, face, &cam, &mut occluders);
            }
            for &(ia, ib) in &pyr.edges {
                structured_segments.push((pyr.vertices[ia], pyr.vertices[ib]));
            }

            let prism = build_prism_mesh(
                &[
                    Vec3::new(-2.2, -1.4, -0.6),
                    Vec3::new(-1.3, -1.6, -0.5),
                    Vec3::new(-1.7, -0.6, -0.6),
                ],
                Vec3::new(0.1, 0.2, 1.4),
            );
            for face in &prism.faces {
                push_occluder_face(&prism.vertices, face, &cam, &mut occluders);
            }
            for &(ia, ib) in &prism.edges {
                structured_segments.push((prism.vertices[ia], prism.vertices[ib]));
            }

            let mut grid = Vec::new();
            let u_steps = 3usize;
            let v_steps = 3usize;
            for iu in 0..=u_steps {
                let u = -1.5 + 3.0 * (iu as f64 / u_steps as f64);
                for iv in 0..=v_steps {
                    let v = -1.5 + 3.0 * (iv as f64 / v_steps as f64);
                    grid.push(Some(Vec3::new(u, v, -1.0 + 0.2 * (u * v))));
                }
            }
            let surf = build_grid_surface_mesh(&grid, u_steps, v_steps, false);
            for quad in &surf.quads {
                for tri_idx in [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]] {
                    if let Some(tri) = OccluderTri3d::from_points(
                        surf.vertices[tri_idx[0]],
                        surf.vertices[tri_idx[1]],
                        surf.vertices[tri_idx[2]],
                        &cam,
                    ) {
                        occluders.push(tri);
                    }
                }
            }

            let needle_base = cam.target.add(cam.cam_dir.scale(0.9));
            let needles = [
                (
                    needle_base
                        .add(cam.right.scale(-2.0))
                        .add(cam.up.scale(0.8)),
                    needle_base
                        .add(cam.right.scale(2.0))
                        .add(cam.up.scale(0.82)),
                    needle_base
                        .add(cam.right.scale(-1.9))
                        .add(cam.up.scale(0.85)),
                ),
                (
                    needle_base
                        .add(cam.right.scale(0.6))
                        .add(cam.up.scale(-1.8)),
                    needle_base
                        .add(cam.right.scale(0.63))
                        .add(cam.up.scale(1.8)),
                    needle_base
                        .add(cam.right.scale(0.66))
                        .add(cam.up.scale(-1.7)),
                ),
                (
                    needle_base
                        .add(cam.right.scale(-1.6))
                        .add(cam.up.scale(-1.2)),
                    needle_base.add(cam.right.scale(1.6)).add(cam.up.scale(1.2)),
                    needle_base
                        .add(cam.right.scale(-1.55))
                        .add(cam.up.scale(-1.12)),
                ),
            ];
            for (n0, n1, n2) in needles {
                let tri = OccluderTri3d::from_points(n0, n1, n2, &cam).expect("needle tri");
                occluders.push(tri);
                structured_segments.push((n0, n1));
                structured_segments.push((n1, n2));
            }

            for z in [-0.4, 0.0, 0.5] {
                structured_segments.push((
                    Vec3::new(0.0, 0.0, z).sub(cam.cam_dir.scale(2.2)),
                    Vec3::new(0.2, -0.1, z).add(cam.cam_dir.scale(2.2)),
                ));
            }
            for step in -4..=4 {
                let offset = step as f64 * 0.45;
                let depth_back = cam.cam_dir.scale(-2.0);
                let h_center = cam.target.add(cam.up.scale(offset)).add(depth_back);
                structured_segments.push((
                    h_center.sub(cam.right.scale(2.8)),
                    h_center.add(cam.right.scale(2.8)),
                ));
                let v_center = cam.target.add(cam.right.scale(offset)).add(depth_back);
                structured_segments.push((
                    v_center.sub(cam.up.scale(2.4)),
                    v_center.add(cam.up.scale(2.4)),
                ));
            }
            structured_segments.push((
                cam.target,
                cam.target.add(cam.right.scale(0.15 / cam.px_per_unit)),
            ));

            let mut rng = Lcg(0x5EED_CAFE_0000_0001 + cam_idx as u64);
            let mut all_segments = structured_segments;
            for i in 0..350 {
                let seg = match i % 5 {
                    0 => {
                        let y = rng.range(-2.5, 2.5);
                        let z = rng.range(-2.5, 2.5);
                        let x0 = rng.range(-3.0, 1.0);
                        let x1 = rng.range(x0 + 0.1, 3.2);
                        let base = cam.target.add(cam.up.scale(y)).add(cam.cam_dir.scale(z));
                        (base.add(cam.right.scale(x0)), base.add(cam.right.scale(x1)))
                    }
                    1 => {
                        let x = rng.range(-2.5, 2.5);
                        let z = rng.range(-2.5, 2.5);
                        let y0 = rng.range(-2.5, 1.0);
                        let y1 = rng.range(y0 + 0.1, 2.8);
                        let base = cam.target.add(cam.right.scale(x)).add(cam.cam_dir.scale(z));
                        (base.add(cam.up.scale(y0)), base.add(cam.up.scale(y1)))
                    }
                    _ => (
                        Vec3::new(
                            rng.range(-2.8, 2.8),
                            rng.range(-2.8, 2.8),
                            rng.range(-2.5, 2.5),
                        ),
                        Vec3::new(
                            rng.range(-2.8, 2.8),
                            rng.range(-2.8, 2.8),
                            rng.range(-2.5, 2.5),
                        ),
                    ),
                };
                all_segments.push(seg);
            }

            let occluder_index = OccluderIndex::new(&occluders);
            let empty_index = OccluderIndex::new(&[]);

            for &(a, b) in &all_segments {
                let (sa, _) = cam.project(a);
                let (sb, _) = cam.project(b);
                let dsx = sb.x - sa.x;
                let dsy = sb.y - sa.y;
                if dsy.abs() < 1e-9 {
                    horiz_count += 1;
                } else if dsx.abs() < 1e-9 {
                    vert_count += 1;
                } else {
                    diag_count += 1;
                }

                let actual = split_edge_visibility(a, b, &occluders, &cam);
                let expected = split_edge_visibility_impl::<false>(a, b, &occluders, &cam);
                let bvh_actual = occluder_index.split_edge_visibility(a, b, &cam);
                assert_eq!(actual, expected, "mismatch for segment ({a:?}, {b:?})");
                assert_eq!(
                    bvh_actual, expected,
                    "BVH mismatch for segment ({a:?}, {b:?})"
                );

                total_segments += 1;
                if actual.iter().any(|&(_, _, vis)| !vis) {
                    occluded_segments += 1;
                }
                if actual.len() > 1 {
                    multi_interval_segments += 1;
                }
            }

            assert_eq!(
                empty_index.split_edge_visibility(
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(1.0, 0.0, 0.0),
                    &cam,
                ),
                vec![(0.0, 1.0, true)]
            );
            let nan_res = occluder_index.split_edge_visibility(
                Vec3::new(f64::NAN, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                &cam,
            );
            assert_eq!(nan_res, vec![(0.0, 1.0, true)]);
        }

        assert!(total_segments >= 800);
        assert!(occluded_segments > 20);
        assert!(multi_interval_segments > 20);
        assert!(horiz_count > 10);
        assert!(vert_count > 10);
        assert!(diag_count > 100);
    }

    #[test]
    fn bvh_occluder_index_prunes_dense_surface_with_exact_parity() {
        let cam = make_test_cam(Projection3D::Perspective { distance: 10.0 });
        let u_steps = 40usize;
        let v_steps = 40usize;
        let mut grid = Vec::with_capacity((u_steps + 1) * (v_steps + 1));
        for iu in 0..=u_steps {
            let u = -2.2 + 4.4 * (iu as f64 / u_steps as f64);
            for iv in 0..=v_steps {
                let v = -2.2 + 4.4 * (iv as f64 / v_steps as f64);
                let z = 0.45 * (u * 1.4).sin() * (v * 1.4).cos();
                grid.push(Some(Vec3::new(u, v, z)));
            }
        }
        let surf = build_grid_surface_mesh(&grid, u_steps, v_steps, false);
        let mut occluders = Vec::with_capacity(surf.quads.len() * 2);
        for quad in &surf.quads {
            for tri_idx in [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]] {
                if let Some(tri) = OccluderTri3d::from_points(
                    surf.vertices[tri_idx[0]],
                    surf.vertices[tri_idx[1]],
                    surf.vertices[tri_idx[2]],
                    &cam,
                ) {
                    occluders.push(tri);
                }
            }
        }
        let index = OccluderIndex::new(&occluders);
        let mut rng = Lcg(0xB440_2D00_1234_5678);
        let mut total_tested = 0usize;
        let edge_count = 300usize;
        for _ in 0..edge_count {
            let a = Vec3::new(
                rng.range(-2.4, 2.4),
                rng.range(-2.4, 2.4),
                rng.range(-1.2, 1.2),
            );
            let b = Vec3::new(
                rng.range(-2.4, 2.4),
                rng.range(-2.4, 2.4),
                rng.range(-1.2, 1.2),
            );
            let (actual, tested) = index.split_edge_visibility_counted(a, b, &cam);
            let expected = split_edge_visibility(a, b, &occluders, &cam);
            assert_eq!(actual, expected);
            total_tested += tested;
        }
        let brute_force = edge_count * occluders.len();
        assert!(
            total_tested * 7 < brute_force,
            "expected BVH to test < ~14% of triangles, got {total_tested} / {brute_force}"
        );
    }
}
