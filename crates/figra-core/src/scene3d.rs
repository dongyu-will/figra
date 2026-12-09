use crate::display::{DisplayItem, PathCommand, StrokePaint};
use crate::label::LabelMeasurer;
use crate::placement::{LabelPriority, PendingLabel};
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

#[derive(Debug, Clone)]
pub struct OccluderTri3d {
    pub p3: [Vec3; 3],
    pub s2: [ScreenPoint; 3],
    pub depth: [f64; 3],
    pub normal: Vec3,
}

impl OccluderTri3d {
    pub fn from_points(p0: Vec3, p1: Vec3, p2: Vec3, cam: &Camera3DTransform) -> Option<Self> {
        let normal = p1.sub(p0).cross(p2.sub(p0)).normalize()?;
        let (s0, d0) = cam.project(p0);
        let (mut s1, mut d1) = cam.project(p1);
        let (mut s2, mut d2) = cam.project(p2);
        let mut pts3 = [p0, p1, p2];

        let area2 = (s1.x - s0.x) * (s2.y - s0.y) - (s2.x - s0.x) * (s1.y - s0.y);
        if area2.abs() < 0.25 {
            return None;
        }
        // Ensure CCW in screen coordinates (y downward)
        if area2 < 0.0 {
            std::mem::swap(&mut s1, &mut s2);
            std::mem::swap(&mut d1, &mut d2);
            pts3.swap(1, 2);
        }

        Some(Self {
            p3: pts3,
            s2: [s0, s1, s2],
            depth: [d0, d1, d2],
            normal,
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

/// Splits a 3D segment `[a, b]` into `(t0, t1, visible)` intervals against `occluders`.
pub fn split_edge_visibility(
    a: Vec3,
    b: Vec3,
    occluders: &[OccluderTri3d],
    cam: &Camera3DTransform,
) -> Vec<(f64, f64, bool)> {
    let (sa, da) = cam.project(a);
    let (sb, db) = cam.project(b);
    let dsx = sb.x - sa.x;
    let dsy = sb.y - sa.y;
    if dsx.hypot(dsy) < 0.5 {
        return vec![(0.0, 1.0, true)];
    }

    let perspective = cam.is_perspective();
    let mut occluded: Vec<(f64, f64)> = Vec::new();

    for tri in occluders {
        // Never self-occlude coplanar edges (edges lying in this triangle's plane)
        let plane_dist_a = a.sub(tri.p3[0]).dot(tri.normal).abs();
        let plane_dist_b = b.sub(tri.p3[0]).dot(tri.normal).abs();
        if plane_dist_a < 2e-4 && plane_dist_b < 2e-4 {
            continue;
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
            continue;
        }

        // Check depth across [t0, t1], splitting once if the edge pierces the triangle plane.
        let p_start = ScreenPoint::new(sa.x + dsx * t0, sa.y + dsy * t0);
        let p_end = ScreenPoint::new(sa.x + dsx * t1, sa.y + dsy * t1);
        let Some(td0) = tri_depth_at_screen(tri, p_start, perspective) else {
            continue;
        };
        let Some(td1) = tri_depth_at_screen(tri, p_end, perspective) else {
            continue;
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

pub fn emit_3d_axes(
    cam: &Camera3D,
    cam_tf: &Camera3DTransform,
    measurer: &dyn LabelMeasurer,
    items: &mut Vec<DisplayItem>,
    pending_labels: &mut Vec<PendingLabel>,
) {
    let origin = Vec3::new(0.0, 0.0, 0.0);
    let len = cam.axis_length;
    let (so, _) = cam_tf.project(origin);
    let axis_stroke = StrokePaint {
        color: ColorSpec::Role(ColorRole::Axis),
        width: 1.3,
        dash: DashPattern::Solid,
        opacity: 0.85,
    };

    let axes = [
        (Vec3::new(len, 0.0, 0.0), "x"),
        (Vec3::new(0.0, len, 0.0), "y"),
        (Vec3::new(0.0, 0.0, len), "z"),
    ];
    for (end, label) in axes {
        let (se, _) = cam_tf.project(end);
        items.push(DisplayItem::Path {
            source: None,
            commands: vec![
                PathCommand::MoveTo { x: so.x, y: so.y },
                PathCommand::LineTo { x: se.x, y: se.y },
            ],
            stroke: axis_stroke.clone(),
            clipped: true,
        });
        let dx = se.x - so.x;
        let dy = se.y - so.y;
        let dlen = dx.hypot(dy);
        if dlen > 1e-4 {
            items.push(DisplayItem::ArrowHead {
                source: None,
                tip: se,
                dir: [dx / dlen, dy / dlen],
                size_px: 7.0,
                color: ColorSpec::Role(ColorRole::Axis),
            });
        }
        if let Ok(metrics) = measurer.measure(label, 13.0) {
            pending_labels.push(PendingLabel {
                source: None,
                anchor: se,
                latex: label.to_owned(),
                font_size: 13.0,
                color: ColorSpec::Role(ColorRole::Axis),
                placement: LabelPlacement::Auto {
                    prefer: Some(Direction8::Ne),
                    offset_px: 6.0,
                },
                centered_preferred: false,
                priority: LabelPriority::AxisTick,
                metrics,
            });
        }
    }
    if let Ok(metrics) = measurer.measure("O", 12.5) {
        pending_labels.push(PendingLabel {
            source: None,
            anchor: so,
            latex: "O".to_owned(),
            font_size: 12.5,
            color: ColorSpec::Role(ColorRole::Axis),
            placement: LabelPlacement::Auto {
                prefer: Some(Direction8::Sw),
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
