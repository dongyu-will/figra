use crate::scene3d::{Camera3DTransform, Vec3};
use crate::session::{EvaluatedNode, SceneSession};
use crate::viewport::ViewportTransform;
use std::collections::HashMap;

impl SceneSession {
    /// Resolves `viewport.auto_x` / `viewport.auto_y` and `camera3d.auto_fit` once at
    /// session construction time so both `extract_labels()` and `render()` observe
    /// the final world bounds and 3D framing.
    pub(crate) fn resolve_auto_framing(&mut self) {
        let need_2d = self.viewport.auto_x || self.viewport.auto_y;
        let need_3d = self.camera3d.as_ref().is_some_and(|c| c.auto_fit);
        if !need_2d && !need_3d {
            return;
        }

        let mut seed_vp = self.viewport.clone();
        if seed_vp.auto_x {
            seed_vp.x_range = [-8.0, 8.0];
        }
        if seed_vp.auto_y {
            seed_vp.y_range = [-8.0, 8.0];
        }
        let seed_tf = ViewportTransform::from_viewport(&seed_vp);
        let _ = self.evaluate_dirty_nodes(&seed_tf);

        if need_2d {
            self.resolve_auto_2d(&seed_tf);
            self.mark_viewport_dependent_dirty();
            let final_tf = ViewportTransform::from_viewport(&self.viewport);
            let _ = self.evaluate_dirty_nodes(&final_tf);
        }

        if self.camera3d.as_ref().is_some_and(|c| c.auto_fit) {
            self.resolve_auto_3d();
        }
    }

    fn resolve_auto_2d(&mut self, seed_tf: &ViewportTransform) {
        let params = self.collect_param_map();
        let mut hard_xs: Vec<f64> = Vec::new();
        let mut hard_ys: Vec<f64> = Vec::new();
        let mut curve_xs: Vec<f64> = Vec::new();
        let mut curve_ys: Vec<f64> = Vec::new();
        let mut deferred_unbounded_funcs = Vec::new();

        for node in &self.compiled.scene.nodes {
            if !self.is_node_framable(node) {
                continue;
            }
            let Some(ev) = self.geo_cache.get(&node.id) else {
                continue;
            };
            match ev {
                EvaluatedNode::Param(_) | EvaluatedNode::AngleMark => {}
                EvaluatedNode::Point(p) => {
                    push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                }
                EvaluatedNode::Label {
                    pos,
                    callout_target,
                } => {
                    push_xy(&mut hard_xs, &mut hard_ys, pos.x, pos.y);
                    if let Some(t) = callout_target {
                        push_xy(&mut hard_xs, &mut hard_ys, t.x, t.y);
                    }
                }
                EvaluatedNode::Segment(a, b) | EvaluatedNode::Brace { a, b } => {
                    push_xy(&mut hard_xs, &mut hard_ys, a.x, a.y);
                    push_xy(&mut hard_xs, &mut hard_ys, b.x, b.y);
                }
                EvaluatedNode::Line { ray_origin, .. } => {
                    if let Some(o) = ray_origin {
                        push_xy(&mut hard_xs, &mut hard_ys, o.x, o.y);
                    }
                }
                EvaluatedNode::Polygon(pts) => {
                    for p in pts {
                        push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                    }
                }
                EvaluatedNode::Circle(c) => {
                    if c.center.x.is_finite() && c.center.y.is_finite() && c.radius.is_finite() {
                        hard_xs.push(c.center.x - c.radius);
                        hard_xs.push(c.center.x + c.radius);
                        hard_ys.push(c.center.y - c.radius);
                        hard_ys.push(c.center.y + c.radius);
                    }
                }
                EvaluatedNode::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => {
                    if center.x.is_finite() && center.y.is_finite() && radius.is_finite() {
                        if matches!(node.kind, figra_scene::NodeKind::Arc { fill: Some(_), .. }) {
                            push_xy(&mut hard_xs, &mut hard_ys, center.x, center.y);
                        }
                        let steps = 16usize;
                        for i in 0..=steps {
                            let th = start_angle
                                + (*end_angle - *start_angle) * (i as f64 / steps as f64);
                            push_xy(
                                &mut hard_xs,
                                &mut hard_ys,
                                center.x + radius * th.cos(),
                                center.y + radius * th.sin(),
                            );
                        }
                    }
                }
                EvaluatedNode::Ellipse {
                    center,
                    rx,
                    ry,
                    rotation,
                } => {
                    if center.x.is_finite()
                        && center.y.is_finite()
                        && rx.is_finite()
                        && ry.is_finite()
                        && rotation.is_finite()
                    {
                        let (s, c) = rotation.sin_cos();
                        let hx = (rx * c).hypot(ry * s);
                        let hy = (rx * s).hypot(ry * c);
                        hard_xs.push(center.x - hx);
                        hard_xs.push(center.x + hx);
                        hard_ys.push(center.y - hy);
                        hard_ys.push(center.y + hy);
                    }
                }
                EvaluatedNode::Area { polygon_world, .. } => {
                    for p in polygon_world {
                        push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                    }
                }
                EvaluatedNode::InequalityRegion { polygons, .. } => {
                    for poly in polygons {
                        for p in poly {
                            push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                        }
                    }
                }
                EvaluatedNode::Band { horizontal, lo, hi } => {
                    if *horizontal {
                        push_finite(&mut hard_ys, *lo);
                        push_finite(&mut hard_ys, *hi);
                    } else {
                        push_finite(&mut hard_xs, *lo);
                        push_finite(&mut hard_xs, *hi);
                    }
                }
                EvaluatedNode::Asymptote(line) => {
                    if line.dir[0].abs() < 1e-9 {
                        push_finite(&mut hard_xs, line.p.x);
                    } else if line.dir[1].abs() < 1e-9 {
                        push_finite(&mut hard_ys, line.p.y);
                    }
                }
                EvaluatedNode::Parametric {
                    x_expr,
                    y_expr,
                    var,
                    domain: [d0, d1],
                } => {
                    let bx = x_expr.bind_1(&params, var);
                    let by = y_expr.bind_1(&params, var);
                    let steps = 96usize;
                    for i in 0..=steps {
                        let t = d0 + (d1 - d0) * (i as f64 / steps as f64);
                        let x = bx.eval(t);
                        let y = by.eval(t);
                        push_xy(&mut hard_xs, &mut hard_ys, x, y);
                    }
                }
                EvaluatedNode::Polar {
                    r_expr,
                    var,
                    domain: [d0, d1],
                } => {
                    let br = r_expr.bind_1(&params, var);
                    let steps = 96usize;
                    for i in 0..=steps {
                        let th = d0 + (d1 - d0) * (i as f64 / steps as f64);
                        let r = br.eval(th);
                        if r.is_finite() {
                            push_xy(&mut hard_xs, &mut hard_ys, r * th.cos(), r * th.sin());
                        }
                    }
                }
                EvaluatedNode::Piecewise { var, branches } => {
                    for br in branches {
                        let [d0, d1] = br.domain;
                        push_finite(&mut hard_xs, d0);
                        push_finite(&mut hard_xs, d1);
                        let bound = br.expr.bind_1(&params, var);
                        let steps = 48usize;
                        for i in 0..=steps {
                            let x = d0 + (d1 - d0) * (i as f64 / steps as f64);
                            let y = bound.eval(x);
                            if y.is_finite() && y.abs() <= 1e5 {
                                push_finite(&mut curve_xs, x);
                                push_finite(&mut curve_ys, y);
                            }
                        }
                    }
                }
                EvaluatedNode::Interval { lo, hi, level, .. } => {
                    if let Some(v) = lo {
                        push_finite(&mut hard_xs, *v);
                    }
                    if let Some(v) = hi {
                        push_finite(&mut hard_xs, *v);
                    }
                    push_finite(&mut hard_ys, *level);
                    push_finite(&mut hard_ys, 0.0);
                }
                EvaluatedNode::Function { expr, var, domain } => {
                    if let Some([d0, d1]) = domain {
                        push_finite(&mut hard_xs, *d0);
                        push_finite(&mut hard_xs, *d1);
                        sample_func_into(
                            expr,
                            var,
                            *d0,
                            *d1,
                            &params,
                            &mut curve_xs,
                            &mut curve_ys,
                        );
                    } else {
                        deferred_unbounded_funcs.push((expr.clone(), var.clone()));
                    }
                }
                EvaluatedNode::Implicit(expr) => {
                    let xr = if self.viewport.auto_x {
                        [-6.0, 6.0]
                    } else {
                        self.viewport.x_range
                    };
                    let yr = if self.viewport.auto_y {
                        [-6.0, 6.0]
                    } else {
                        self.viewport.y_range
                    };
                    let bound = expr.bind_2(&params, "x", "y");
                    let n = 36usize;
                    for ix in 0..n {
                        let x0 = xr[0] + (xr[1] - xr[0]) * (ix as f64 / n as f64);
                        let x1 = xr[0] + (xr[1] - xr[0]) * ((ix + 1) as f64 / n as f64);
                        for iy in 0..n {
                            let y0 = yr[0] + (yr[1] - yr[0]) * (iy as f64 / n as f64);
                            let y1 = yr[0] + (yr[1] - yr[0]) * ((iy + 1) as f64 / n as f64);
                            let vals = [
                                bound.eval(x0, y0),
                                bound.eval(x1, y0),
                                bound.eval(x1, y1),
                                bound.eval(x0, y1),
                            ];
                            if vals.iter().all(|v| v.is_finite()) {
                                let has_pos = vals.iter().any(|v| *v >= 0.0);
                                let has_neg = vals.iter().any(|v| *v <= 0.0);
                                if has_pos && has_neg {
                                    curve_xs.push(0.5 * (x0 + x1));
                                    curve_ys.push(0.5 * (y0 + y1));
                                }
                            }
                        }
                    }
                }
                EvaluatedNode::SlopeField { .. }
                | EvaluatedNode::VectorField { .. }
                | EvaluatedNode::Point3d(_)
                | EvaluatedNode::Segment3d { .. }
                | EvaluatedNode::Polygon3d { .. }
                | EvaluatedNode::Solid3d(_)
                | EvaluatedNode::Surface3d(_)
                | EvaluatedNode::Curve3d { .. }
                | EvaluatedNode::Projection3d { .. }
                | EvaluatedNode::RightAngle3d { .. } => {}
                EvaluatedNode::RiemannSum { quads, .. } => {
                    for q in quads {
                        for p in q {
                            push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                        }
                    }
                }
                EvaluatedNode::ScanArrow { segments } => {
                    for (a, b) in segments {
                        push_xy(&mut hard_xs, &mut hard_ys, a.x, a.y);
                        push_xy(&mut hard_xs, &mut hard_ys, b.x, b.y);
                    }
                }
                EvaluatedNode::StemPlot { points } => {
                    push_finite(&mut hard_ys, 0.0);
                    for p in points {
                        push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                    }
                }
                EvaluatedNode::StepPlot { points, domain } => {
                    push_finite(&mut hard_xs, domain[0]);
                    push_finite(&mut hard_xs, domain[1]);
                    push_finite(&mut hard_ys, 0.0);
                    for p in points {
                        push_xy(&mut hard_xs, &mut hard_ys, p.x, p.y);
                    }
                }
            }
        }

        // Sample unbounded FunctionPlots over the resolved or anchor-derived x probe window
        if !deferred_unbounded_funcs.is_empty() {
            let probe_x = if !self.viewport.auto_x {
                self.viewport.x_range
            } else {
                let mut known_x = hard_xs.clone();
                known_x.extend_from_slice(&curve_xs);
                if known_x.is_empty() {
                    [-4.0, 4.0]
                } else {
                    let [a, b] = finalize_axis(&known_x, self.compiled.scene.axes.is_some(), false);
                    let mid = 0.5 * (a + b);
                    let half = (0.5 * (b - a)).max(2.0);
                    [mid - half, mid + half]
                }
            };
            let had_x_anchors = !hard_xs.is_empty() || !curve_xs.is_empty();
            for (expr, var) in deferred_unbounded_funcs {
                let mut tmp_xs = Vec::new();
                sample_func_into(
                    &expr,
                    &var,
                    probe_x[0],
                    probe_x[1],
                    &params,
                    &mut tmp_xs,
                    &mut curve_ys,
                );
                if !had_x_anchors && curve_xs.is_empty() {
                    curve_xs.extend_from_slice(&probe_x);
                }
            }
        }

        // Suppress asymptote/pole blow-ups in curve_ys using IQR fence
        let mut filtered_curve_ys = filter_asymptote_outliers(&curve_ys);
        let has_axes = self.compiled.scene.axes.is_some();

        if self.viewport.auto_x {
            let mut all_xs = hard_xs;
            all_xs.extend(curve_xs);
            if all_xs.is_empty() {
                self.viewport.x_range = seed_tf.world_x_range;
            } else {
                self.viewport.x_range = finalize_axis(&all_xs, has_axes, has_axes);
            }
            self.viewport.auto_x = false;
        }

        if self.viewport.auto_y {
            let mut all_ys = hard_ys;
            all_ys.append(&mut filtered_curve_ys);
            if all_ys.is_empty() {
                self.viewport.y_range = [-3.0, 3.0];
            } else {
                self.viewport.y_range = finalize_axis(&all_ys, has_axes, has_axes);
            }
            self.viewport.auto_y = false;
        }
    }

    fn resolve_auto_3d(&mut self) {
        let Some(mut cam) = self.camera3d.clone() else {
            return;
        };
        let mut pts = Vec::new();
        for node in &self.compiled.scene.nodes {
            if !self.is_node_framable(node) {
                continue;
            }
            match self.geo_cache.get(&node.id) {
                Some(EvaluatedNode::Point3d(v)) => pts.push(*v),
                Some(EvaluatedNode::Segment3d { a, b }) => {
                    pts.push(*a);
                    pts.push(*b);
                }
                Some(EvaluatedNode::Polygon3d { vertices }) => pts.extend_from_slice(vertices),
                Some(EvaluatedNode::Solid3d(mesh)) => pts.extend_from_slice(&mesh.vertices),
                Some(EvaluatedNode::Surface3d(mesh)) => pts.extend_from_slice(&mesh.vertices),
                Some(EvaluatedNode::Curve3d { segments }) => {
                    for seg in segments {
                        pts.extend_from_slice(seg);
                    }
                }
                Some(EvaluatedNode::Projection3d {
                    polygons,
                    polylines,
                    point,
                    ..
                }) => {
                    for poly in polygons {
                        pts.extend_from_slice(poly);
                    }
                    for line in polylines {
                        pts.extend_from_slice(line);
                    }
                    if let Some(p) = point {
                        pts.push(*p);
                    }
                }
                Some(EvaluatedNode::RightAngle3d {
                    vertex,
                    p1,
                    corner,
                    p2,
                }) => {
                    pts.extend_from_slice(&[*vertex, *p1, *corner, *p2]);
                }
                _ => {}
            }
        }
        if pts.is_empty() {
            cam.auto_fit = false;
            self.camera3d = Some(cam);
            return;
        }

        let mut min_v = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max_v = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in &pts {
            if p.x.is_finite() && p.y.is_finite() && p.z.is_finite() {
                min_v.x = min_v.x.min(p.x);
                min_v.y = min_v.y.min(p.y);
                min_v.z = min_v.z.min(p.z);
                max_v.x = max_v.x.max(p.x);
                max_v.y = max_v.y.max(p.y);
                max_v.z = max_v.z.max(p.z);
            }
        }
        if !min_v.x.is_finite() {
            cam.auto_fit = false;
            self.camera3d = Some(cam);
            return;
        }

        cam.target = [
            0.5 * (min_v.x + max_v.x),
            0.5 * (min_v.y + max_v.y),
            0.5 * (min_v.z + max_v.z),
        ];
        cam.zoom = 1.0;

        let tf = ViewportTransform::from_viewport(&self.viewport);
        let cam_tf = Camera3DTransform::from_camera(&cam, &tf);
        let mut max_dx = 1e-3_f64;
        let mut max_dy = 1e-3_f64;
        for p in &pts {
            let (sp, _) = cam_tf.project(*p);
            max_dx = max_dx.max((sp.x - cam_tf.center_screen.x).abs());
            max_dy = max_dy.max((sp.y - cam_tf.center_screen.y).abs());
        }
        if cam.show_axes {
            let len = cam.axis_length;
            for axis_pt in [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(len, 0.0, 0.0),
                Vec3::new(0.0, len, 0.0),
                Vec3::new(0.0, 0.0, len),
            ] {
                let (sp, _) = cam_tf.project(axis_pt);
                max_dx = max_dx.max((sp.x - cam_tf.center_screen.x).abs());
                max_dy = max_dy.max((sp.y - cam_tf.center_screen.y).abs());
            }
        }
        let margin_px = if cam.show_axes { 16.0 } else { 0.0 };
        let half_w = (0.38 * tf.plot_rect.width - margin_px).max(16.0);
        let half_h = (0.38 * tf.plot_rect.height - margin_px).max(16.0);
        let zoom_x = half_w / max_dx;
        let zoom_y = half_h / max_dy;
        cam.zoom = zoom_x.min(zoom_y).clamp(0.25, 8.0);
        cam.auto_fit = false;
        self.camera3d = Some(cam);
    }
}

fn push_finite(vec: &mut Vec<f64>, v: f64) {
    if v.is_finite() && v.abs() < 1e7 {
        vec.push(v);
    }
}

fn push_xy(xs: &mut Vec<f64>, ys: &mut Vec<f64>, x: f64, y: f64) {
    if x.is_finite() && y.is_finite() && x.abs() < 1e7 && y.abs() < 1e7 {
        xs.push(x);
        ys.push(y);
    }
}

fn sample_func_into(
    expr: &figra_expr::CompiledExpr,
    var: &str,
    x0: f64,
    x1: f64,
    params: &HashMap<String, f64>,
    xs: &mut Vec<f64>,
    ys: &mut Vec<f64>,
) {
    let bound = expr.bind_1(params, var);
    let steps = 128usize;
    for i in 0..=steps {
        let x = if i == steps {
            x1
        } else {
            x0 + (x1 - x0) * (i as f64 / steps as f64)
        };
        let y = bound.eval(x);
        if y.is_finite() && y.abs() <= 1e5 {
            xs.push(x);
            ys.push(y);
        }
    }
}

fn filter_asymptote_outliers(vals: &[f64]) -> Vec<f64> {
    let mut finite: Vec<f64> = vals
        .iter()
        .copied()
        .filter(|v| v.is_finite() && v.abs() <= 1e5)
        .collect();
    if finite.len() < 16 {
        return finite;
    }
    let mut sorted = finite.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let q1 = sorted[n / 4];
    let q3 = sorted[(3 * n) / 4];
    let iqr = (q3 - q1).max(0.5);
    let lo = q1 - 3.5 * iqr;
    let hi = q3 + 3.5 * iqr;
    finite.retain(|v| *v >= lo && *v <= hi);
    if finite.is_empty() {
        vec![sorted[n / 2]]
    } else {
        finite
    }
}

fn finalize_axis(vals: &[f64], include_zero: bool, extra_hi_pad: bool) -> [f64; 2] {
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for &v in vals {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    if !min_v.is_finite() || !max_v.is_finite() {
        return [-4.0, 4.0];
    }
    if include_zero {
        let span = (max_v - min_v).max(1.0);
        if min_v > 0.0 && min_v <= 0.35 * span {
            min_v = 0.0;
        }
        if max_v < 0.0 && (-max_v) <= 0.35 * span {
            max_v = 0.0;
        }
    }
    let mut span = max_v - min_v;
    if span < 1e-6 {
        min_v -= 1.5;
        max_v += 1.5;
        span = 3.0;
    }
    let pad_lo = 0.14 * span;
    let pad_hi = if extra_hi_pad {
        0.18 * span
    } else {
        0.14 * span
    };
    [min_v - pad_lo, max_v + pad_hi]
}

#[cfg(test)]
mod tests {
    use crate::{CompiledScene, HeuristicLabelMeasurer, SceneSession};
    use figra_scene::Scene;

    #[test]
    fn auto_viewport_frames_curves_and_guards_asymptotes() {
        let json = r#"{
            "viewport": { "width": 540, "height": 360, "auto_x": true, "auto_y": true },
            "axes": { "grid": true },
            "nodes": [
                { "id": "f", "kind": "function_plot", "expr": "x/(x-1)", "domain": [-3, 5] },
                { "id": "A", "kind": "point", "def": { "type": "free", "x": 2, "y": 2 } }
            ]
        }"#;
        let scene = Scene::from_json_str(json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl.world_x_range[0] <= -3.0);
        assert!(dl.world_x_range[1] >= 5.0);
        assert!(
            dl.world_y_range[0] > -30.0 && dl.world_y_range[1] < 30.0,
            "asymptote spike must not blow up auto y_range: {:?}",
            dl.world_y_range
        );
        assert!(dl.world_y_range[0] <= 0.0 && dl.world_y_range[1] >= 2.0);
    }

    #[test]
    fn camera3d_auto_fit_centers_shifted_box() {
        let json = r#"{
            "viewport": { "width": 540, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
            "axes": null,
            "camera3d": { "auto_fit": true, "yaw_deg": -50, "pitch_deg": 24 },
            "nodes": [
                { "id": "cube", "kind": "solid3d", "solid": { "type": "box", "min": [2, 3, 4], "max": [4, 5, 6] } }
            ]
        }"#;
        let scene = Scene::from_json_str(json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(!dl.items.is_empty());
        let cam = session.camera3d().unwrap();
        assert!((cam.target[0] - 3.0).abs() < 1e-6);
        assert!((cam.target[1] - 4.0).abs() < 1e-6);
        assert!((cam.target[2] - 5.0).abs() < 1e-6);
    }
}
