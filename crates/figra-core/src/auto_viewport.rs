use crate::scene3d::{Camera3DTransform, Vec3};
use crate::session::{EvaluatedNode, SceneSession};
use crate::viewport::{ViewportTransform, map_axis, unmap_axis};
use figra_scene::{AxisScale, NodeId, NodeKind};
use std::collections::{HashMap, HashSet};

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

        let x_scale = self
            .compiled
            .scene
            .axes
            .as_ref()
            .map(|a| a.x_scale)
            .unwrap_or(AxisScale::Linear);
        let y_scale = self
            .compiled
            .scene
            .axes
            .as_ref()
            .map(|a| a.y_scale)
            .unwrap_or(AxisScale::Linear);

        let mut seed_vp = self.viewport.clone();
        if seed_vp.auto_x {
            seed_vp.x_range = if x_scale == AxisScale::Log10 {
                [0.1, 100.0]
            } else {
                [-8.0, 8.0]
            };
        }
        if seed_vp.auto_y {
            seed_vp.y_range = if y_scale == AxisScale::Log10 {
                [0.1, 100.0]
            } else {
                [-8.0, 8.0]
            };
        }
        let seed_tf =
            ViewportTransform::from_viewport_with_axes(&seed_vp, self.compiled.scene.axes.as_ref());
        let _ = self.evaluate_dirty_nodes(&seed_tf);

        if need_2d {
            self.resolve_auto_2d(&seed_tf);
            self.mark_viewport_dependent_dirty();
            let final_tf = ViewportTransform::from_viewport_with_axes(
                &self.viewport,
                self.compiled.scene.axes.as_ref(),
            );
            let _ = self.evaluate_dirty_nodes(&final_tf);
        }

        if self.camera3d.as_ref().is_some_and(|c| c.auto_fit) {
            self.resolve_auto_3d();
        }
    }

    fn resolve_auto_2d(&mut self, seed_tf: &ViewportTransform) {
        let param_steps: Vec<figra_scene::StepSpec> = self
            .compiled
            .scene
            .steps
            .iter()
            .filter(|s| !s.params.is_empty())
            .cloned()
            .collect();

        struct DeferredUnboundedFunc {
            expr: figra_expr::CompiledExpr,
            var: String,
            params: HashMap<String, f64>,
            include_x: bool,
            include_y: bool,
            explicit_x_range: Option<[f64; 2]>,
        }

        let mut hard_xs: Vec<f64> = Vec::new();
        let mut hard_ys: Vec<f64> = Vec::new();
        let mut curve_xs: Vec<f64> = Vec::new();
        let mut curve_ys: Vec<f64> = Vec::new();
        let mut deferred_unbounded: Vec<DeferredUnboundedFunc> = Vec::new();

        if param_steps.is_empty() {
            let params = self.collect_param_map();
            let mut def = Vec::new();
            self.collect_auto_2d_pass(
                seed_tf,
                &params,
                None,
                &mut hard_xs,
                &mut hard_ys,
                &mut curve_xs,
                &mut curve_ys,
                &mut def,
            );
            for (expr, var) in def {
                deferred_unbounded.push(DeferredUnboundedFunc {
                    expr,
                    var,
                    params: params.clone(),
                    include_x: true,
                    include_y: true,
                    explicit_x_range: None,
                });
            }
        } else {
            let saved_step_params = self.step_param_overrides.clone();
            let saved_user_params = self.param_overrides.clone();

            if !saved_step_params.is_empty() || !saved_user_params.is_empty() {
                self.apply_param_overrides_incremental(HashMap::new(), HashMap::new());
                let _ = self.evaluate_dirty_nodes(seed_tf);
            }
            let base_params = self.collect_param_map();
            let mut base_def = Vec::new();
            self.collect_auto_2d_pass(
                seed_tf,
                &base_params,
                None,
                &mut hard_xs,
                &mut hard_ys,
                &mut curve_xs,
                &mut curve_ys,
                &mut base_def,
            );
            for (expr, var) in base_def {
                deferred_unbounded.push(DeferredUnboundedFunc {
                    expr,
                    var,
                    params: base_params.clone(),
                    include_x: true,
                    include_y: true,
                    explicit_x_range: None,
                });
            }

            for spec in &param_steps {
                let explicit_x_range = spec.range.as_ref().and_then(|r| r.x_range);
                let include_x = explicit_x_range.is_none();
                let include_y = spec.range.as_ref().and_then(|r| r.y_range).is_none();
                let next_step_params: HashMap<NodeId, f64> = spec
                    .params
                    .iter()
                    .map(|ov| (ov.param.clone(), ov.value))
                    .collect();
                self.apply_param_overrides_incremental(next_step_params, HashMap::new());
                let _ = self.evaluate_dirty_nodes(seed_tf);
                let step_params = self.collect_param_map();
                let mut hxs = Vec::new();
                let mut hys = Vec::new();
                let mut cxs = Vec::new();
                let mut cys = Vec::new();
                let mut def = Vec::new();
                self.collect_auto_2d_pass(
                    seed_tf,
                    &step_params,
                    explicit_x_range,
                    &mut hxs,
                    &mut hys,
                    &mut cxs,
                    &mut cys,
                    &mut def,
                );
                if include_x {
                    hard_xs.extend(hxs);
                    curve_xs.extend(cxs);
                }
                if include_y {
                    hard_ys.extend(hys);
                    curve_ys.extend(cys);
                }
                for (expr, var) in def {
                    deferred_unbounded.push(DeferredUnboundedFunc {
                        expr,
                        var,
                        params: step_params.clone(),
                        include_x,
                        include_y,
                        explicit_x_range,
                    });
                }
            }

            self.apply_param_overrides_incremental(saved_step_params, saved_user_params);
            let _ = self.evaluate_dirty_nodes(seed_tf);
        }

        // Sample unbounded FunctionPlots over the resolved or anchor-derived x probe window
        if !deferred_unbounded.is_empty() {
            let probe_x = if !self.viewport.auto_x {
                self.viewport.x_range
            } else {
                let mut known_x = hard_xs.clone();
                known_x.extend_from_slice(&curve_xs);
                if known_x.is_empty() {
                    if seed_tf.x_scale == AxisScale::Log10 {
                        [0.1, 100.0]
                    } else {
                        [-4.0, 4.0]
                    }
                } else if seed_tf.x_scale == AxisScale::Log10 {
                    finalize_log_axis(&known_x)
                } else {
                    let [a, b] = finalize_axis(&known_x, self.compiled.scene.axes.is_some(), false);
                    let mid = 0.5 * (a + b);
                    let half = (0.5 * (b - a)).max(2.0);
                    [mid - half, mid + half]
                }
            };
            let had_x_anchors = !hard_xs.is_empty() || !curve_xs.is_empty();
            for item in deferred_unbounded {
                let mut tmp_xs = Vec::new();
                let mut tmp_ys = Vec::new();
                let sample_x = item.explicit_x_range.unwrap_or(probe_x);
                sample_func_into(
                    &item.expr,
                    &item.var,
                    sample_x,
                    (seed_tf.x_scale, seed_tf.y_scale),
                    &item.params,
                    &mut tmp_xs,
                    &mut tmp_ys,
                );
                if item.include_y {
                    curve_ys.extend(tmp_ys);
                }
                if item.include_x && !had_x_anchors && curve_xs.is_empty() {
                    curve_xs.extend_from_slice(&sample_x);
                }
            }
        }

        // Suppress asymptote/pole blow-ups in curve_ys using IQR fence
        let mut filtered_curve_ys = filter_asymptote_outliers_scaled(&curve_ys, seed_tf.y_scale);
        let has_axes = self.compiled.scene.axes.is_some();

        if self.viewport.auto_x {
            let mut all_xs = hard_xs;
            all_xs.extend(curve_xs);
            if all_xs.is_empty() {
                self.viewport.x_range = seed_tf.world_x_range;
            } else if seed_tf.x_scale == AxisScale::Log10 {
                self.viewport.x_range = finalize_log_axis(&all_xs);
            } else {
                self.viewport.x_range = finalize_axis(&all_xs, has_axes, has_axes);
            }
            self.viewport.auto_x = false;
        }

        if self.viewport.auto_y {
            let mut all_ys = hard_ys;
            all_ys.append(&mut filtered_curve_ys);
            if all_ys.is_empty() {
                self.viewport.y_range = if seed_tf.y_scale == AxisScale::Log10 {
                    [0.1, 100.0]
                } else {
                    [-3.0, 3.0]
                };
            } else if seed_tf.y_scale == AxisScale::Log10 {
                self.viewport.y_range = finalize_log_axis(&all_ys);
            } else {
                self.viewport.y_range = finalize_axis(&all_ys, has_axes, has_axes);
            }
            self.viewport.auto_y = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_auto_2d_pass(
        &self,
        seed_tf: &ViewportTransform,
        params: &HashMap<String, f64>,
        explicit_x_range: Option<[f64; 2]>,
        hard_xs: &mut Vec<f64>,
        hard_ys: &mut Vec<f64>,
        curve_xs: &mut Vec<f64>,
        curve_ys: &mut Vec<f64>,
        deferred_unbounded_funcs: &mut Vec<(figra_expr::CompiledExpr, String)>,
    ) {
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
                    push_xy_scaled(hard_xs, hard_ys, p.x, p.y, seed_tf.x_scale, seed_tf.y_scale);
                }
                EvaluatedNode::Label {
                    pos,
                    callout_target,
                } => {
                    push_xy(hard_xs, hard_ys, pos.x, pos.y);
                    if let Some(t) = callout_target {
                        push_xy(hard_xs, hard_ys, t.x, t.y);
                    }
                }
                EvaluatedNode::Segment(a, b) | EvaluatedNode::Brace { a, b } => {
                    push_xy(hard_xs, hard_ys, a.x, a.y);
                    push_xy(hard_xs, hard_ys, b.x, b.y);
                }
                EvaluatedNode::Line { ray_origin, .. } => {
                    if let Some(o) = ray_origin {
                        push_xy(hard_xs, hard_ys, o.x, o.y);
                    }
                }
                EvaluatedNode::Polygon(pts) => {
                    for p in pts {
                        push_xy(hard_xs, hard_ys, p.x, p.y);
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
                            push_xy(hard_xs, hard_ys, center.x, center.y);
                        }
                        let steps = 16usize;
                        for i in 0..=steps {
                            let th = start_angle
                                + (*end_angle - *start_angle) * (i as f64 / steps as f64);
                            push_xy(
                                hard_xs,
                                hard_ys,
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
                        push_xy(hard_xs, hard_ys, p.x, p.y);
                    }
                }
                EvaluatedNode::InequalityRegion { polygons, .. } => {
                    for poly in polygons {
                        for p in poly {
                            push_xy(hard_xs, hard_ys, p.x, p.y);
                        }
                    }
                }
                EvaluatedNode::Band { horizontal, lo, hi } => {
                    if *horizontal {
                        push_finite(hard_ys, *lo);
                        push_finite(hard_ys, *hi);
                    } else {
                        push_finite(hard_xs, *lo);
                        push_finite(hard_xs, *hi);
                    }
                }
                EvaluatedNode::Asymptote(line) => {
                    if line.dir[0].abs() < 1e-9 {
                        push_finite(hard_xs, line.p.x);
                    } else if line.dir[1].abs() < 1e-9 {
                        push_finite(hard_ys, line.p.y);
                    }
                }
                EvaluatedNode::Parametric {
                    x_expr,
                    y_expr,
                    var,
                    domain: [d0, d1],
                } => {
                    let bx = x_expr.bind_1(params, var);
                    let by = y_expr.bind_1(params, var);
                    let steps = 96usize;
                    for i in 0..=steps {
                        let t = d0 + (d1 - d0) * (i as f64 / steps as f64);
                        let x = bx.eval(t);
                        let y = by.eval(t);
                        push_xy(hard_xs, hard_ys, x, y);
                    }
                }
                EvaluatedNode::Polar {
                    r_expr,
                    var,
                    domain: [d0, d1],
                } => {
                    let br = r_expr.bind_1(params, var);
                    let steps = 96usize;
                    for i in 0..=steps {
                        let th = d0 + (d1 - d0) * (i as f64 / steps as f64);
                        let r = br.eval(th);
                        if r.is_finite() {
                            push_xy(hard_xs, hard_ys, r * th.cos(), r * th.sin());
                        }
                    }
                }
                EvaluatedNode::Piecewise { var, branches } => {
                    for br in branches {
                        let [d0, d1] = br.domain;
                        push_finite(hard_xs, d0);
                        push_finite(hard_xs, d1);
                        let bound = br.expr.bind_1(params, var);
                        let steps = 48usize;
                        for i in 0..=steps {
                            let x = d0 + (d1 - d0) * (i as f64 / steps as f64);
                            let y = bound.eval(x);
                            if y.is_finite() && y.abs() <= 1e5 {
                                push_finite(curve_xs, x);
                                push_finite(curve_ys, y);
                            }
                        }
                    }
                }
                EvaluatedNode::Interval { lo, hi, level, .. } => {
                    if let Some(v) = lo {
                        push_finite(hard_xs, *v);
                    }
                    if let Some(v) = hi {
                        push_finite(hard_xs, *v);
                    }
                    push_finite(hard_ys, *level);
                    push_finite(hard_ys, 0.0);
                }
                EvaluatedNode::Function { expr, var, domain } => {
                    if let Some([d0, d1]) = domain {
                        let lo = if let Some(xr) = explicit_x_range {
                            d0.max(xr[0])
                        } else if !self.viewport.auto_x {
                            d0.max(self.viewport.x_range[0])
                        } else if seed_tf.x_scale == AxisScale::Log10 && *d0 <= 0.0 {
                            (*d1 * 1e-4).max(1e-6)
                        } else {
                            *d0
                        };
                        let hi = if let Some(xr) = explicit_x_range {
                            d1.min(xr[1])
                        } else if !self.viewport.auto_x {
                            d1.min(self.viewport.x_range[1])
                        } else {
                            *d1
                        };
                        if lo < hi {
                            push_axis_val(hard_xs, lo, seed_tf.x_scale);
                            push_axis_val(hard_xs, hi, seed_tf.x_scale);
                            sample_func_into(
                                expr,
                                var,
                                [lo, hi],
                                (seed_tf.x_scale, seed_tf.y_scale),
                                params,
                                curve_xs,
                                curve_ys,
                            );
                        }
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
                    let bound = expr.bind_2(params, "x", "y");
                    let n = 36usize;
                    let stride = n + 1;
                    let (xs, ys, grid) = eval_vertex_grid(|x, y| bound.eval(x, y), xr, yr, n);
                    for ix in 0..n {
                        let x0 = xs[ix];
                        let x1 = xs[ix + 1];
                        let row0 = ix * stride;
                        let row1 = (ix + 1) * stride;
                        for iy in 0..n {
                            let vals = [
                                grid[row0 + iy],
                                grid[row1 + iy],
                                grid[row1 + iy + 1],
                                grid[row0 + iy + 1],
                            ];
                            if vals.iter().all(|v| v.is_finite()) {
                                let has_pos = vals.iter().any(|v| *v >= 0.0);
                                let has_neg = vals.iter().any(|v| *v <= 0.0);
                                if has_pos && has_neg {
                                    curve_xs.push(0.5 * (x0 + x1));
                                    curve_ys.push(0.5 * (ys[iy] + ys[iy + 1]));
                                }
                            }
                        }
                    }
                }
                EvaluatedNode::Contour { expr, levels } => {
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
                    let bound = expr.bind_2(params, "x", "y");
                    let n = 32usize;
                    let stride = n + 1;
                    let (xs, ys, grid) = eval_vertex_grid(|x, y| bound.eval(x, y), xr, yr, n);
                    for ix in 0..n {
                        let x0 = xs[ix];
                        let x1 = xs[ix + 1];
                        let row0 = ix * stride;
                        let row1 = (ix + 1) * stride;
                        for iy in 0..n {
                            let vals = [
                                grid[row0 + iy],
                                grid[row1 + iy],
                                grid[row1 + iy + 1],
                                grid[row0 + iy + 1],
                            ];
                            if vals.iter().all(|v| v.is_finite()) {
                                for &lv in levels {
                                    if vals.iter().any(|v| *v >= lv)
                                        && vals.iter().any(|v| *v <= lv)
                                    {
                                        curve_xs.push(0.5 * (x0 + x1));
                                        curve_ys.push(0.5 * (ys[iy] + ys[iy + 1]));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                EvaluatedNode::OdeCurve { points } => {
                    for p in points {
                        if !p.x.is_finite() || !p.y.is_finite() {
                            continue;
                        }
                        if seed_tf.x_scale == AxisScale::Log10 && p.x <= 0.0 {
                            continue;
                        }
                        if seed_tf.y_scale == AxisScale::Log10 && p.y <= 0.0 {
                            continue;
                        }
                        push_axis_val(curve_xs, p.x, seed_tf.x_scale);
                        push_axis_val(curve_ys, p.y, seed_tf.y_scale);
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
                            push_xy(hard_xs, hard_ys, p.x, p.y);
                        }
                    }
                }
                EvaluatedNode::ScanArrow { segments } => {
                    for (a, b) in segments {
                        push_xy(hard_xs, hard_ys, a.x, a.y);
                        push_xy(hard_xs, hard_ys, b.x, b.y);
                    }
                }
                EvaluatedNode::StemPlot { points } => {
                    push_finite(hard_ys, 0.0);
                    for p in points {
                        push_xy(hard_xs, hard_ys, p.x, p.y);
                    }
                }
                EvaluatedNode::StepPlot { points, domain } => {
                    push_finite(hard_xs, domain[0]);
                    push_finite(hard_xs, domain[1]);
                    push_finite(hard_ys, 0.0);
                    for p in points {
                        push_xy(hard_xs, hard_ys, p.x, p.y);
                    }
                }
                EvaluatedNode::DataSeries { points } => {
                    for (p, y_err) in points {
                        if !p.x.is_finite() || !p.y.is_finite() {
                            continue;
                        }
                        if seed_tf.x_scale == AxisScale::Log10 && p.x <= 0.0 {
                            continue;
                        }
                        if seed_tf.y_scale == AxisScale::Log10 && p.y <= 0.0 {
                            continue;
                        }
                        push_axis_val(hard_xs, p.x, seed_tf.x_scale);
                        push_axis_val(hard_ys, p.y, seed_tf.y_scale);
                        if let Some(err) = y_err {
                            let lo = p.y - *err;
                            if seed_tf.y_scale != AxisScale::Log10 || lo > 0.0 {
                                push_axis_val(hard_ys, lo, seed_tf.y_scale);
                            }
                            push_axis_val(hard_ys, p.y + *err, seed_tf.y_scale);
                        }
                    }
                }
            }
        }
    }

    fn resolve_auto_3d(&mut self) {
        let Some(mut cam) = self.camera3d.clone() else {
            return;
        };
        let param_steps: Vec<figra_scene::StepSpec> = self
            .compiled
            .scene
            .steps
            .iter()
            .filter(|s| !s.params.is_empty())
            .cloned()
            .collect();
        let mut pts = Vec::new();
        if param_steps.is_empty() {
            self.collect_auto_3d_points(&mut pts);
        } else {
            let saved_step_params = self.step_param_overrides.clone();
            let saved_user_params = self.param_overrides.clone();
            let tf = ViewportTransform::from_viewport(&self.viewport);
            if !saved_step_params.is_empty() || !saved_user_params.is_empty() {
                self.apply_param_overrides_incremental(HashMap::new(), HashMap::new());
                let _ = self.evaluate_dirty_nodes(&tf);
            }
            self.collect_auto_3d_points(&mut pts);
            for spec in &param_steps {
                let next_step_params: HashMap<NodeId, f64> = spec
                    .params
                    .iter()
                    .map(|ov| (ov.param.clone(), ov.value))
                    .collect();
                self.apply_param_overrides_incremental(next_step_params, HashMap::new());
                let _ = self.evaluate_dirty_nodes(&tf);
                self.collect_auto_3d_points(&mut pts);
            }
            self.apply_param_overrides_incremental(saved_step_params, saved_user_params);
            let _ = self.evaluate_dirty_nodes(&tf);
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

    fn collect_auto_3d_points(&self, pts: &mut Vec<Vec3>) {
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
    }

    fn apply_param_overrides_incremental(
        &mut self,
        next_step: HashMap<NodeId, f64>,
        next_user: HashMap<NodeId, f64>,
    ) {
        let mut touched: HashSet<NodeId> = HashSet::with_capacity(
            self.step_param_overrides.len()
                + self.param_overrides.len()
                + next_step.len()
                + next_user.len(),
        );
        touched.extend(self.step_param_overrides.keys().cloned());
        touched.extend(self.param_overrides.keys().cloned());
        touched.extend(next_step.keys().cloned());
        touched.extend(next_user.keys().cloned());

        if touched.is_empty() {
            self.step_param_overrides = next_step;
            self.param_overrides = next_user;
            return;
        }

        let mut old_effective: HashMap<NodeId, f64> = HashMap::with_capacity(touched.len());
        for pid in &touched {
            if let Some(node) = self.compiled.nodes_by_id.get(pid)
                && let NodeKind::Param { value, .. } = node.kind
            {
                old_effective.insert(pid.clone(), self.effective_param_value(pid, value));
            }
        }

        self.step_param_overrides = next_step;
        self.param_overrides = next_user;

        for pid in &touched {
            let changed = self
                .compiled
                .nodes_by_id
                .get(pid)
                .and_then(|node| match node.kind {
                    NodeKind::Param { value, .. } => {
                        let new_val = self.effective_param_value(pid, value);
                        Some(old_effective.get(pid).copied() != Some(new_val))
                    }
                    _ => None,
                })
                .unwrap_or(false);
            if changed {
                self.mark_dirty(pid);
            }
        }
    }
}

fn eval_vertex_grid(
    eval: impl Fn(f64, f64) -> f64,
    xr: [f64; 2],
    yr: [f64; 2],
    n: usize,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let stride = n + 1;
    let mut xs = Vec::with_capacity(stride);
    let mut ys = Vec::with_capacity(stride);
    for i in 0..stride {
        let t = i as f64 / n as f64;
        xs.push(xr[0] + (xr[1] - xr[0]) * t);
        ys.push(yr[0] + (yr[1] - yr[0]) * t);
    }
    let mut grid = Vec::with_capacity(stride * stride);
    for &x in &xs {
        for &y in &ys {
            grid.push(eval(x, y));
        }
    }
    (xs, ys, grid)
}

fn push_finite(vec: &mut Vec<f64>, v: f64) {
    if v.is_finite() && v.abs() < 1e7 {
        vec.push(v);
    }
}

fn push_axis_val(vec: &mut Vec<f64>, v: f64, scale: AxisScale) {
    match scale {
        AxisScale::Linear => push_finite(vec, v),
        AxisScale::Log10 => {
            if v.is_finite() && v > 0.0 && v <= 1e300 {
                vec.push(v);
            }
        }
    }
}

fn push_xy(xs: &mut Vec<f64>, ys: &mut Vec<f64>, x: f64, y: f64) {
    if x.is_finite() && y.is_finite() && x.abs() < 1e7 && y.abs() < 1e7 {
        xs.push(x);
        ys.push(y);
    }
}

fn push_xy_scaled(
    xs: &mut Vec<f64>,
    ys: &mut Vec<f64>,
    x: f64,
    y: f64,
    x_scale: AxisScale,
    y_scale: AxisScale,
) {
    let x_ok = match x_scale {
        AxisScale::Linear => x.is_finite() && x.abs() < 1e7,
        AxisScale::Log10 => x.is_finite() && x > 0.0 && x <= 1e300,
    };
    let y_ok = match y_scale {
        AxisScale::Linear => y.is_finite() && y.abs() < 1e7,
        AxisScale::Log10 => y.is_finite() && y > 0.0 && y <= 1e300,
    };
    if x_ok && y_ok {
        xs.push(x);
        ys.push(y);
    }
}

fn sample_func_into(
    expr: &figra_expr::CompiledExpr,
    var: &str,
    [x0, x1]: [f64; 2],
    (x_scale, y_scale): (AxisScale, AxisScale),
    params: &HashMap<String, f64>,
    xs: &mut Vec<f64>,
    ys: &mut Vec<f64>,
) {
    let bound = expr.bind_1(params, var);
    let steps = 128usize;
    let accept_y = |y: f64| -> bool {
        match y_scale {
            AxisScale::Linear => y.is_finite() && y.abs() <= 1e5,
            AxisScale::Log10 => y.is_finite() && y > 0.0 && y <= 1e300,
        }
    };
    if x_scale == AxisScale::Log10 {
        let u0 = map_axis(x0.max(1e-300), AxisScale::Log10);
        let u1 = map_axis(x1, AxisScale::Log10);
        if !u0.is_finite() || !u1.is_finite() || u0 >= u1 {
            return;
        }
        for i in 0..=steps {
            let u = u0 + (u1 - u0) * (i as f64 / steps as f64);
            let x = unmap_axis(u, AxisScale::Log10);
            let y = bound.eval(x);
            if accept_y(y) {
                xs.push(x);
                ys.push(y);
            }
        }
        return;
    }
    for i in 0..=steps {
        let x = if i == steps {
            x1
        } else {
            x0 + (x1 - x0) * (i as f64 / steps as f64)
        };
        let y = bound.eval(x);
        if accept_y(y) {
            xs.push(x);
            ys.push(y);
        }
    }
}

fn finalize_log_axis(vals: &[f64]) -> [f64; 2] {
    let mut min_u = f64::INFINITY;
    let mut max_u = f64::NEG_INFINITY;
    for &v in vals {
        if v.is_finite() && v > 0.0 {
            let u = v.log10();
            if u.is_finite() {
                min_u = min_u.min(u);
                max_u = max_u.max(u);
            }
        }
    }
    if !min_u.is_finite() || !max_u.is_finite() {
        return [0.1, 100.0];
    }
    let mut span = max_u - min_u;
    if span < 1e-6 {
        min_u -= 0.5;
        max_u += 0.5;
        span = 1.0;
    }
    let pad = 0.08 * span;
    let lo_u = (min_u - pad).clamp(-200.0, 200.0);
    let hi_u = (max_u + pad).clamp(-200.0, 200.0);
    let lo = 10_f64.powf(lo_u).max(f64::MIN_POSITIVE);
    let hi = 10_f64.powf(hi_u);
    if lo.is_finite() && hi.is_finite() && lo > 0.0 && hi > lo {
        [lo, hi]
    } else {
        [0.1, 100.0]
    }
}

fn filter_asymptote_outliers_scaled(vals: &[f64], y_scale: AxisScale) -> Vec<f64> {
    if y_scale == AxisScale::Log10 {
        let mut finite: Vec<f64> = vals
            .iter()
            .copied()
            .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1e300)
            .collect();
        if finite.len() < 16 {
            return finite;
        }
        let mut sorted_u: Vec<f64> = finite.iter().map(|v| v.log10()).collect();
        sorted_u.sort_by(|a, b| a.total_cmp(b));
        let n = sorted_u.len();
        let q1 = sorted_u[n / 4];
        let q3 = sorted_u[(3 * n) / 4];
        let iqr = (q3 - q1).max(0.5);
        let lo = q1 - 3.5 * iqr;
        let hi = q3 + 3.5 * iqr;
        finite.retain(|v| {
            let u = v.log10();
            u >= lo && u <= hi
        });
        if finite.is_empty() {
            vec![10_f64.powf(sorted_u[n / 2])]
        } else {
            finite
        }
    } else {
        filter_asymptote_outliers(vals)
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

    #[test]
    fn semilogx_auto_viewport_ticks_and_data_series_render() {
        let json = r#"{
            "viewport": { "width": 540, "height": 360, "x_range": [0.01, 1000], "auto_y": true },
            "axes": { "x_scale": "log10", "y_scale": "linear", "grid": true, "x_ticks": "auto", "y_ticks": "auto" },
            "nodes": [
                { "id": "H", "kind": "function_plot", "expr": "-10*log10(1 + x^2)", "domain": [0.01, 1000] },
                {
                    "id": "meas",
                    "kind": "data_series",
                    "points": [{ "x": 0.1, "y": -0.04, "y_err": 0.5 }, { "x": 1, "y": -3.0, "y_err": 0.8 }, { "x": 10, "y": -20.0, "y_err": 1.2 }],
                    "connect": false,
                    "marker": "square"
                }
            ]
        }"#;
        let scene = Scene::from_json_str(json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl.world_y_range[0] <= -59.0 && dl.world_y_range[1] >= 0.0);
        assert!(dl.items.iter().any(|it| matches!(
            it,
            crate::DisplayItem::MathLabel { latex, .. } if latex == "10^{2}" || latex == "10^{-2}"
        )));
    }

    #[test]
    fn stepped_2d_auto_viewport_incremental_dirty_tracks_overrides_and_reverts() {
        let json = r#"{
            "viewport": { "width": 540, "height": 360, "auto_x": true, "auto_y": true },
            "axes": { "grid": true },
            "steps": [
                { "step": 1, "params": [{ "param": "a", "value": 8 }] },
                { "step": 2, "params": [{ "param": "b", "value": -6 }] }
            ],
            "nodes": [
                { "id": "a", "kind": "param", "value": 1 },
                { "id": "b", "kind": "param", "value": 2 },
                { "id": "P", "kind": "point", "def": { "type": "free", "x": "a", "y": "a + b" } },
                { "id": "S", "kind": "point", "def": { "type": "free", "x": -1, "y": 1 } },
                {
                    "id": "f",
                    "kind": "function_plot",
                    "expr": "0.25*x + b",
                    "domain": [-2, 4],
                    "label": { "latex": "f(x)", "param": "a" }
                }
            ]
        }"#;
        let scene = Scene::from_json_str(json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);

        // Base: P=(1, 3); Step 1: a=8, b=2 -> P=(8, 10); Step 2: a reverts to 1, b=-6 -> P=(1, -5).
        // Static S=(-1, 1) and f over [-2, 4] must remain framed, and base state must be restored.
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl.world_x_range[0] <= -2.0 && dl.world_x_range[1] >= 8.0);
        assert!(dl.world_y_range[0] <= -6.5 && dl.world_y_range[1] >= 10.0);

        // Verify base-state restoration after auto-viewport sweep.
        let p_base = session
            .evaluated_point(&figra_scene::NodeId::from("P"))
            .unwrap();
        assert!((p_base.x - 1.0).abs() < 1e-9);
        assert!((p_base.y - 3.0).abs() < 1e-9);
        assert!(dl.items.iter().any(|it| matches!(
            it,
            crate::DisplayItem::MathLabel { latex, .. } if latex == "f(x)"
        )));
    }

    #[test]
    fn stepped_3d_auto_fit_incremental_dirty_frames_all_steps_and_reverts() {
        let json = r#"{
            "viewport": { "width": 540, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
            "axes": null,
            "camera3d": { "auto_fit": true, "yaw_deg": -50, "pitch_deg": 24 },
            "steps": [
                { "step": 1, "params": [{ "param": "shift", "value": 4 }] },
                { "step": 2, "params": [{ "param": "height", "value": 6 }] }
            ],
            "nodes": [
                { "id": "shift", "kind": "param", "value": 0 },
                { "id": "height", "kind": "param", "value": 0 },
                { "id": "A", "kind": "point3d", "def": { "type": "free", "x": "shift", "y": 0, "z": "height" } },
                { "id": "B", "kind": "point3d", "def": { "type": "free", "x": 0, "y": 2, "z": 0 } }
            ]
        }"#;
        let scene = Scene::from_json_str(json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);

        // Across base (0,0,0), step 1 (4,0,0), step 2 (0,0,6), and static B (0,2,0):
        // bounding box is x in [0, 4], y in [0, 2], z in [0, 6] => center (2, 1, 3).
        let cam = session.camera3d().unwrap();
        assert!((cam.target[0] - 2.0).abs() < 1e-6);
        assert!((cam.target[1] - 1.0).abs() < 1e-6);
        assert!((cam.target[2] - 3.0).abs() < 1e-6);

        // Base state must be restored after 3D sweep.
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(!dl.items.is_empty());
        assert_eq!(session.param_values().get("shift"), Some(&0.0));
        assert_eq!(session.param_values().get("height"), Some(&0.0));
    }

    #[test]
    fn auto_viewport_shared_grid_frames_implicit_and_contour() {
        let implicit_json = r#"{
            "viewport": { "width": 540, "height": 360, "auto_x": true, "auto_y": true },
            "axes": { "grid": true },
            "nodes": [
                { "id": "circ", "kind": "implicit_plot", "expr": "(x - 1)^2 + (y + 2)^2 - 4" }
            ]
        }"#;
        let implicit_scene = Scene::from_json_str(implicit_json).unwrap();
        let implicit_compiled = CompiledScene::compile(implicit_scene).unwrap();
        let mut implicit_session = SceneSession::new(implicit_compiled);
        let implicit_dl = implicit_session.render(&HeuristicLabelMeasurer).unwrap();
        // Circle centered at (1, -2) with radius 2 spans x in [-1, 3], y in [-4, 0].
        assert!(implicit_dl.world_x_range[0] <= -1.0 && implicit_dl.world_x_range[1] >= 3.0);
        assert!(implicit_dl.world_y_range[0] <= -4.0 && implicit_dl.world_y_range[1] >= 0.0);

        let contour_json = r#"{
            "viewport": { "width": 540, "height": 360, "auto_x": true, "auto_y": true },
            "axes": { "grid": true },
            "nodes": [
                {
                    "id": "iso",
                    "kind": "contour_plot",
                    "expr": "(x + 1)^2 + (y - 1)^2",
                    "levels": [1, 4]
                }
            ]
        }"#;
        let contour_scene = Scene::from_json_str(contour_json).unwrap();
        let contour_compiled = CompiledScene::compile(contour_scene).unwrap();
        let mut contour_session = SceneSession::new(contour_compiled);
        let contour_dl = contour_session.render(&HeuristicLabelMeasurer).unwrap();
        // Outer level=4 circle centered at (-1, 1) with radius 2 spans x in [-3, 1], y in [-1, 3].
        assert!(contour_dl.world_x_range[0] <= -3.0 && contour_dl.world_x_range[1] >= 1.0);
        assert!(contour_dl.world_y_range[0] <= -1.0 && contour_dl.world_y_range[1] >= 3.0);
    }
}
