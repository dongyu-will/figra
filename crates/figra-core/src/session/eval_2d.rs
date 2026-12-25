use super::*;

impl SceneSession {
    pub(crate) fn evaluate_dirty_nodes(&mut self, tf: &ViewportTransform) -> Result<(), CoreError> {
        if self.dirty_nodes.is_empty() {
            return Ok(());
        }
        let needed_when_stepped: Option<HashSet<NodeId>> = if self.active_step.is_some() {
            let mut needed = HashSet::new();
            for id in self.compiled.topo_order.iter().rev() {
                let node = &self.compiled.nodes_by_id[id];
                let child_needs = self
                    .compiled
                    .dependents
                    .get(id)
                    .is_some_and(|ch| ch.iter().any(|c| needed.contains(c)));
                if self.is_node_visible(node) || child_needs {
                    needed.insert(id.clone());
                }
            }
            Some(needed)
        } else {
            None
        };

        let mut params = self.collect_param_map();
        for idx in 0..self.compiled.topo_order.len() {
            let id = &self.compiled.topo_order[idx];
            if !self.dirty_nodes.contains(id) {
                continue;
            }
            if let Some(needed) = &needed_when_stepped
                && !needed.contains(id)
            {
                continue;
            }
            let node = &self.compiled.nodes_by_id[id];
            let evaluated = self.evaluate_single_node(node, &params, tf)?;
            if let EvaluatedNode::Param(v) = evaluated {
                params.insert(id.0.clone(), v);
            }
            let id = &self.compiled.topo_order[idx];
            self.curve_sample_cache.remove(id);
            self.dirty_nodes.remove(id);
            if let Some(slot) = self.geo_cache.get_mut(id) {
                *slot = evaluated;
            } else {
                self.geo_cache.insert(id.clone(), evaluated);
            }
        }
        Ok(())
    }

    fn evaluate_single_node(
        &self,
        node: &SceneNode,
        params: &HashMap<String, f64>,
        tf: &ViewportTransform,
    ) -> Result<EvaluatedNode, CoreError> {
        let id = node.id.as_str();
        match &node.kind {
            NodeKind::Param { value, .. } => {
                let v = self.effective_param_value(&node.id, *value);
                Ok(EvaluatedNode::Param(v))
            }
            NodeKind::FunctionPlot {
                expr, var, domain, ..
            } => {
                let compiled = self.compiled.expr_cache.get(expr).unwrap().clone();
                let dom = match domain {
                    Some([a, b]) => {
                        let d0 = self.eval_expr_or_num(id, a, params)?;
                        let d1 = self.eval_expr_or_num(id, b, params)?;
                        if !d0.is_finite() || !d1.is_finite() || d0 > d1 {
                            return Err(CoreError::Eval {
                                node: id.to_owned(),
                                reason: "function domain must satisfy lo <= hi and be finite"
                                    .to_owned(),
                            });
                        }
                        Some([d0, d1])
                    }
                    None => None,
                };
                Ok(EvaluatedNode::Function {
                    expr: compiled,
                    var: var.clone().unwrap_or_else(|| "x".to_owned()),
                    domain: dom,
                })
            }
            NodeKind::ParametricPlot {
                x_expr,
                y_expr,
                var,
                domain: [a, b],
                ..
            } => {
                let d0 = self.eval_expr_or_num(id, a, params)?;
                let d1 = self.eval_expr_or_num(id, b, params)?;
                if !d0.is_finite() || !d1.is_finite() || d0 > d1 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "parametric domain must satisfy lo <= hi and be finite".to_owned(),
                    });
                }
                Ok(EvaluatedNode::Parametric {
                    x_expr: self.compiled.expr_cache.get(x_expr).unwrap().clone(),
                    y_expr: self.compiled.expr_cache.get(y_expr).unwrap().clone(),
                    var: var.clone().unwrap_or_else(|| "t".to_owned()),
                    domain: [d0, d1],
                })
            }
            NodeKind::PolarPlot {
                r_expr,
                var,
                domain: [a, b],
                ..
            } => {
                let d0 = self.eval_expr_or_num(id, a, params)?;
                let d1 = self.eval_expr_or_num(id, b, params)?;
                if !d0.is_finite() || !d1.is_finite() || d0 > d1 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "polar domain must satisfy lo <= hi and be finite".to_owned(),
                    });
                }
                Ok(EvaluatedNode::Polar {
                    r_expr: self.compiled.expr_cache.get(r_expr).unwrap().clone(),
                    var: var.clone().unwrap_or_else(|| "theta".to_owned()),
                    domain: [d0, d1],
                })
            }
            NodeKind::ImplicitPlot { expr, .. } => Ok(EvaluatedNode::Implicit(
                self.compiled.expr_cache.get(expr).unwrap().clone(),
            )),
            NodeKind::Band { span, .. } => {
                let (horizontal, [a, b]) = match span {
                    BandSpan::Horizontal(pair) => (true, pair),
                    BandSpan::Vertical(pair) => (false, pair),
                };
                let v0 = self.eval_expr_or_num(id, a, params)?;
                let v1 = self.eval_expr_or_num(id, b, params)?;
                let (lo, hi) = if v0 <= v1 { (v0, v1) } else { (v1, v0) };
                Ok(EvaluatedNode::Band { horizontal, lo, hi })
            }
            NodeKind::Asymptote { orientation, .. } => {
                let line = match orientation {
                    AsymptoteKind::Vertical(v) => {
                        let x = self.eval_expr_or_num(id, v, params)?;
                        InfiniteLine {
                            p: WorldPoint::new(x, 0.0),
                            dir: [0.0, 1.0],
                        }
                    }
                    AsymptoteKind::Horizontal(v) => {
                        let y = self.eval_expr_or_num(id, v, params)?;
                        InfiniteLine {
                            p: WorldPoint::new(0.0, y),
                            dir: [1.0, 0.0],
                        }
                    }
                    AsymptoteKind::Oblique { k, b } => {
                        let kv = self.eval_expr_or_num(id, k, params)?;
                        let bv = self.eval_expr_or_num(id, b, params)?;
                        let len = 1.0_f64.hypot(kv);
                        InfiniteLine {
                            p: WorldPoint::new(0.0, bv),
                            dir: [1.0 / len, kv / len],
                        }
                    }
                };
                Ok(EvaluatedNode::Asymptote(line))
            }
            NodeKind::Point { def, .. } => {
                let pt = self.evaluate_point_def(id, &node.id, def, params, tf)?;
                Ok(EvaluatedNode::Point(pt))
            }
            NodeKind::Segment { a, b, .. } => {
                let pa = self.eval_vec2_endpoint(id, a, params)?;
                let pb = self.eval_vec2_endpoint(id, b, params)?;
                Ok(EvaluatedNode::Segment(pa, pb))
            }
            NodeKind::Line { def, .. } => {
                let (line, ray_origin) = match def {
                    LineDef::Through { a, b } => {
                        let pa = self.require_point(id, a)?;
                        let pb = self.require_point(id, b)?;
                        let l = InfiniteLine::from_two_points(pa, pb).ok_or_else(|| {
                            CoreError::Eval {
                                node: id.to_owned(),
                                reason: "degenerate line points".to_owned(),
                            }
                        })?;
                        (l, None)
                    }
                    LineDef::Ray { origin, through } => {
                        let po = self.require_point(id, origin)?;
                        let pt = self.require_point(id, through)?;
                        let l = InfiniteLine::from_two_points(po, pt).ok_or_else(|| {
                            CoreError::Eval {
                                node: id.to_owned(),
                                reason: "degenerate ray points".to_owned(),
                            }
                        })?;
                        (l, Some(po))
                    }
                    LineDef::Perpendicular { point, to } => {
                        let pp = self.require_point(id, point)?;
                        let base = self.resolve_line_ref(id, to)?;
                        (InfiniteLine::perpendicular_through(pp, base), None)
                    }
                    LineDef::Parallel { point, to } => {
                        let pp = self.require_point(id, point)?;
                        let base = self.resolve_line_ref(id, to)?;
                        (InfiniteLine::parallel_through(pp, base), None)
                    }
                };
                Ok(EvaluatedNode::Line { line, ray_origin })
            }
            NodeKind::TangentLine {
                curve,
                at,
                normal,
                span,
                ..
            } => {
                let (pt, dir) = self.evaluate_tangent(id, curve, at, *normal, params)?;
                match span {
                    LineSpan::Keyword(LineSpanKeyword::Infinite) => Ok(EvaluatedNode::Line {
                        line: InfiniteLine { p: pt, dir },
                        ray_origin: None,
                    }),
                    LineSpan::Local { dx_neg, dx_pos } => {
                        let scale = if dir[0].abs() > 1e-6 {
                            1.0 / dir[0].abs()
                        } else {
                            1.0
                        };
                        let p0 = WorldPoint::new(
                            pt.x - dx_neg * dir[0] * scale,
                            pt.y - dx_neg * dir[1] * scale,
                        );
                        let p1 = WorldPoint::new(
                            pt.x + dx_pos * dir[0] * scale,
                            pt.y + dx_pos * dir[1] * scale,
                        );
                        Ok(EvaluatedNode::Segment(p0, p1))
                    }
                    LineSpan::Radius { radius } => {
                        let p0 = WorldPoint::new(pt.x - radius * dir[0], pt.y - radius * dir[1]);
                        let p1 = WorldPoint::new(pt.x + radius * dir[0], pt.y + radius * dir[1]);
                        Ok(EvaluatedNode::Segment(p0, p1))
                    }
                }
            }
            NodeKind::Polygon { vertices, .. } => {
                let mut pts = Vec::with_capacity(vertices.len());
                for v in vertices {
                    pts.push(self.require_point(id, v)?);
                }
                Ok(EvaluatedNode::Polygon(pts))
            }
            NodeKind::Circle { def, .. } => {
                let cg = match def {
                    CircleDef::CenterRadius { center, radius } => CircleGeom {
                        center: self.require_point(id, center)?,
                        radius: self.eval_expr_or_num(id, radius, params)?,
                    },
                    CircleDef::CenterThrough { center, through } => {
                        let c = self.require_point(id, center)?;
                        let t = self.require_point(id, through)?;
                        CircleGeom {
                            center: c,
                            radius: (t.x - c.x).hypot(t.y - c.y),
                        }
                    }
                    CircleDef::Circumcircle { a, b, c } => {
                        let pa = self.require_point(id, a)?;
                        let pb = self.require_point(id, b)?;
                        let pc = self.require_point(id, c)?;
                        circumcircle(pa, pb, pc).ok_or_else(|| CoreError::Eval {
                            node: id.to_owned(),
                            reason: "collinear points have no circumcircle".to_owned(),
                        })?
                    }
                    CircleDef::Diameter { a, b } => {
                        let pa = self.require_point(id, a)?;
                        let pb = self.require_point(id, b)?;
                        let radius = 0.5 * (pb.x - pa.x).hypot(pb.y - pa.y);
                        if !radius.is_finite() || radius < 1e-12 {
                            return Err(CoreError::Eval {
                                node: id.to_owned(),
                                reason: "diameter endpoints must be distinct".to_owned(),
                            });
                        }
                        CircleGeom {
                            center: midpoint(pa, pb),
                            radius,
                        }
                    }
                    CircleDef::Incircle { a, b, c } => {
                        let pa = self.require_point(id, a)?;
                        let pb = self.require_point(id, b)?;
                        let pc = self.require_point(id, c)?;
                        incircle(pa, pb, pc).ok_or_else(|| CoreError::Eval {
                            node: id.to_owned(),
                            reason: "collinear points have no incircle".to_owned(),
                        })?
                    }
                };
                Ok(EvaluatedNode::Circle(cg))
            }
            NodeKind::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ..
            } => {
                let r = self.eval_expr_or_num(id, radius, params)?;
                if !r.is_finite() || r <= 0.0 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "arc radius must be positive and finite".to_owned(),
                    });
                }
                Ok(EvaluatedNode::Arc {
                    center: self.require_point(id, center)?,
                    radius: r,
                    start_angle: self.eval_expr_or_num(id, start_angle, params)?,
                    end_angle: self.eval_expr_or_num(id, end_angle, params)?,
                })
            }
            NodeKind::Ellipse {
                center,
                rx,
                ry,
                rotation,
                ..
            } => {
                let c = self.require_point(id, center)?;
                let rx_v = self.eval_expr_or_num(id, rx, params)?;
                let ry_v = self.eval_expr_or_num(id, ry, params)?;
                let rot_v = self.eval_expr_or_num(id, rotation, params)?;
                if !rx_v.is_finite() || rx_v <= 0.0 || !ry_v.is_finite() || ry_v <= 0.0 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "ellipse radii rx and ry must be positive and finite".to_owned(),
                    });
                }
                Ok(EvaluatedNode::Ellipse {
                    center: c,
                    rx: rx_v,
                    ry: ry_v,
                    rotation: rot_v,
                })
            }
            NodeKind::AreaBetween {
                upper,
                lower,
                x_range,
                flat_rect,
                ..
            } => {
                let x0 = self.eval_scalar_ref(id, &x_range[0], params)?;
                let x1 = self.eval_scalar_ref(id, &x_range[1], params)?;
                let (lo, hi) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
                if *flat_rect {
                    let mid = 0.5 * (lo + hi);
                    let yu = self.eval_curve_bound(id, upper, mid, params)?;
                    let yl = self.eval_curve_bound(id, lower, mid, params)?;
                    let polygon_world = vec![
                        WorldPoint::new(lo, yl),
                        WorldPoint::new(hi, yl),
                        WorldPoint::new(hi, yu),
                        WorldPoint::new(lo, yu),
                    ];
                    let centroid = WorldPoint::new(mid, 0.5 * (yl + yu));
                    return Ok(EvaluatedNode::Area {
                        polygon_world,
                        centroid,
                    });
                }
                let steps = 160usize;
                let dx = (hi - lo) / steps as f64;
                let mut upper_pts = Vec::with_capacity(steps + 1);
                let mut lower_pts = Vec::with_capacity(steps + 1);
                let mut sum_x = 0.0;
                let mut sum_y = 0.0;
                let mut weight = 0.0;

                for i in 0..=steps {
                    let x = if i == steps { hi } else { lo + i as f64 * dx };
                    let yu = self.eval_curve_bound(id, upper, x, params)?;
                    let yl = self.eval_curve_bound(id, lower, x, params)?;
                    upper_pts.push(WorldPoint::new(x, yu));
                    lower_pts.push(WorldPoint::new(x, yl));
                    let h = (yu - yl).abs();
                    sum_x += x * h;
                    sum_y += 0.5 * (yu + yl) * h;
                    weight += h;
                }

                let centroid = if weight > 1e-12 {
                    WorldPoint::new(sum_x / weight, sum_y / weight)
                } else {
                    WorldPoint::new(0.5 * (lo + hi), 0.0)
                };

                let mut poly = upper_pts;
                lower_pts.reverse();
                poly.extend(lower_pts);

                Ok(EvaluatedNode::Area {
                    polygon_world: poly,
                    centroid,
                })
            }
            NodeKind::PolarArea {
                r_outer,
                r_inner,
                theta_range,
                ..
            } => {
                let t0 = self.eval_expr_or_num(id, &theta_range[0], params)?;
                let t1 = self.eval_expr_or_num(id, &theta_range[1], params)?;
                let (lo, hi) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
                let steps = 128usize;
                let dt = (hi - lo) / steps as f64;
                let mut outer_pts = Vec::with_capacity(steps + 1);
                let mut inner_pts = Vec::with_capacity(steps + 1);
                let mut sum_x = 0.0;
                let mut sum_y = 0.0;
                let mut weight = 0.0;

                for i in 0..=steps {
                    let th = if i == steps { hi } else { lo + i as f64 * dt };
                    let r_out = self.eval_polar_bound(id, r_outer, th, params)?;
                    let r_in = self.eval_polar_bound(id, r_inner, th, params)?;
                    let (sin_t, cos_t) = th.sin_cos();
                    outer_pts.push(WorldPoint::new(r_out * cos_t, r_out * sin_t));
                    inner_pts.push(WorldPoint::new(r_in * cos_t, r_in * sin_t));

                    let denom = r_out * r_out - r_in * r_in;
                    let w = 0.5 * denom.abs();
                    if w > 1e-12 {
                        let r_c = (2.0 / 3.0) * (r_out.powi(3) - r_in.powi(3)) / denom;
                        sum_x += r_c * cos_t * w;
                        sum_y += r_c * sin_t * w;
                        weight += w;
                    }
                }

                let centroid = if weight > 1e-12 {
                    WorldPoint::new(sum_x / weight, sum_y / weight)
                } else {
                    let mid_t = 0.5 * (lo + hi);
                    WorldPoint::new(0.5 * mid_t.cos(), 0.5 * mid_t.sin())
                };

                let mut poly = outer_pts;
                inner_pts.reverse();
                poly.extend(inner_pts);

                Ok(EvaluatedNode::Area {
                    polygon_world: poly,
                    centroid,
                })
            }
            NodeKind::AngleMark { .. } => Ok(EvaluatedNode::AngleMark),
            NodeKind::Label {
                anchor, callout, ..
            } => {
                let pos = self.resolve_label_anchor(id, anchor, params)?;
                let callout_target = match callout.as_ref().and_then(|c| c.target.as_ref()) {
                    Some(t) => Some(self.resolve_label_anchor(id, t, params)?),
                    None => None,
                };
                Ok(EvaluatedNode::Label {
                    pos,
                    callout_target,
                })
            }
            NodeKind::Brace { a, b, .. } => {
                let pa = self.eval_brace_endpoint(id, a, params)?;
                let pb = self.eval_brace_endpoint(id, b, params)?;
                Ok(EvaluatedNode::Brace { a: pa, b: pb })
            }
            NodeKind::PiecewisePlot { var, branches, .. } => {
                let mut eval_branches = Vec::with_capacity(branches.len());
                for br in branches {
                    let compiled = self.compiled.expr_cache.get(&br.expr).unwrap().clone();
                    let d0 = self.eval_expr_or_num(id, &br.domain[0], params)?;
                    let d1 = self.eval_expr_or_num(id, &br.domain[1], params)?;
                    let (lo, hi, lc, rc) = if d0 <= d1 {
                        (d0, d1, br.left_closed, br.right_closed)
                    } else {
                        (d1, d0, br.right_closed, br.left_closed)
                    };
                    eval_branches.push(EvaluatedPiecewiseBranch {
                        expr: compiled,
                        domain: [lo, hi],
                        left_closed: lc,
                        right_closed: rc,
                    });
                }
                Ok(EvaluatedNode::Piecewise {
                    var: var.clone().unwrap_or_else(|| "x".to_owned()),
                    branches: eval_branches,
                })
            }
            NodeKind::Interval {
                range,
                left_closed,
                right_closed,
                level,
                ..
            } => {
                let lo = match &range[0] {
                    IntervalBound::Inf(InfBound::NegInf) => None,
                    IntervalBound::Inf(InfBound::PosInf) => {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: "interval lower bound cannot be +inf".to_owned(),
                        });
                    }
                    IntervalBound::Finite(eon) => Some(self.eval_expr_or_num(id, eon, params)?),
                };
                let hi = match &range[1] {
                    IntervalBound::Inf(InfBound::PosInf) => None,
                    IntervalBound::Inf(InfBound::NegInf) => {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: "interval upper bound cannot be -inf".to_owned(),
                        });
                    }
                    IntervalBound::Finite(eon) => Some(self.eval_expr_or_num(id, eon, params)?),
                };
                Ok(EvaluatedNode::Interval {
                    lo,
                    hi,
                    left_closed: *left_closed,
                    right_closed: *right_closed,
                    level: *level,
                })
            }
            NodeKind::InequalityRegion {
                constraints,
                resolution,
                ..
            } => {
                let mut compiled_list = Vec::with_capacity(constraints.len());
                let mut linear_list = Vec::with_capacity(constraints.len());
                let mut all_linear = true;
                for c in constraints {
                    let comp = self.compiled.expr_cache.get(&c.expr).unwrap().clone();
                    if all_linear {
                        if let Some(lin) = comp.as_linear_xy(params) {
                            let sign = match c.op {
                                InequalityOp::Le | InequalityOp::Lt => 1.0,
                                InequalityOp::Ge | InequalityOp::Gt => -1.0,
                            };
                            linear_list.push((lin.a * sign, lin.b * sign, lin.c * sign));
                        } else {
                            all_linear = false;
                        }
                    }
                    compiled_list.push((comp, c.op));
                }

                let polygons: Vec<Vec<WorldPoint>> = if all_linear {
                    let [x0, x1] = tf.world_x_range;
                    let [y0, y1] = tf.world_y_range;
                    let mut poly = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
                    for (a, b, c) in linear_list {
                        poly = clip_polygon_half_plane(&poly, a, b, c);
                        if poly.len() < 3 {
                            break;
                        }
                    }
                    if poly.len() >= 3 {
                        vec![
                            poly.into_iter()
                                .map(|p| WorldPoint::new(p[0], p[1]))
                                .collect(),
                        ]
                    } else {
                        Vec::new()
                    }
                } else {
                    let bound_list: Vec<_> = compiled_list
                        .iter()
                        .map(|(comp, op)| (comp.bind_2(params, "x", "y"), *op))
                        .collect();
                    let eval_max = |x: f64, y: f64| -> f64 {
                        let mut m = f64::NEG_INFINITY;
                        for (bound, op) in &bound_list {
                            let v = bound.eval(x, y);
                            if !v.is_finite() {
                                return 1.0;
                            }
                            let g = match op {
                                InequalityOp::Le | InequalityOp::Lt => v,
                                InequalityOp::Ge | InequalityOp::Gt => -v,
                            };
                            if g > m {
                                m = g;
                            }
                        }
                        m
                    };
                    let loops = sample_inequality_regions(
                        &eval_max,
                        tf.world_x_range,
                        tf.world_y_range,
                        *resolution,
                        *resolution,
                    );
                    loops
                        .into_iter()
                        .map(|pts| {
                            pts.into_iter()
                                .map(|p| WorldPoint::new(p[0], p[1]))
                                .collect()
                        })
                        .collect()
                };

                let centroid = compute_polygons_centroid(&polygons).unwrap_or_else(|| {
                    WorldPoint::new(
                        0.5 * (tf.world_x_range[0] + tf.world_x_range[1]),
                        0.5 * (tf.world_y_range[0] + tf.world_y_range[1]),
                    )
                });
                Ok(EvaluatedNode::InequalityRegion { polygons, centroid })
            }
            NodeKind::SlopeField {
                dy_dx_expr,
                grid_x,
                grid_y,
                length_factor,
                ..
            } => Ok(EvaluatedNode::SlopeField {
                dy_dx_expr: self.compiled.expr_cache.get(dy_dx_expr).unwrap().clone(),
                grid_x: *grid_x,
                grid_y: *grid_y,
                length_factor: *length_factor,
            }),
            NodeKind::RiemannSum {
                curve,
                x_range,
                n,
                mode,
                ..
            } => {
                let (expr, var) = match self.geo_cache.get(curve) {
                    Some(EvaluatedNode::Function { expr, var, .. }) => (expr, var),
                    _ => {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: format!("riemann curve `{}` must be function_plot", curve.0),
                        });
                    }
                };
                let x0 = self.eval_scalar_ref(id, &x_range[0], params)?;
                let x1 = self.eval_scalar_ref(id, &x_range[1], params)?;
                let (lo, hi) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
                if !lo.is_finite() || !hi.is_finite() || (hi - lo).abs() < 1e-12 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "riemann x_range must be finite and non-empty".to_owned(),
                    });
                }
                let bound = expr.bind_1(params, var);
                let steps = (*n).clamp(1, 128);
                let dx = (hi - lo) / steps as f64;
                let mut quads = Vec::with_capacity(steps);
                let mut sum_x = 0.0;
                let mut sum_y = 0.0;
                let mut weight = 0.0;
                for i in 0..steps {
                    let xa = lo + i as f64 * dx;
                    let xb = if i + 1 == steps {
                        hi
                    } else {
                        lo + (i + 1) as f64 * dx
                    };
                    let (ya, yb) = match mode {
                        RiemannMode::Left => {
                            let y = bound.eval(xa);
                            (y, y)
                        }
                        RiemannMode::Right => {
                            let y = bound.eval(xb);
                            (y, y)
                        }
                        RiemannMode::Midpoint => {
                            let y = bound.eval(0.5 * (xa + xb));
                            (y, y)
                        }
                        RiemannMode::Trapezoid => (bound.eval(xa), bound.eval(xb)),
                    };
                    if !ya.is_finite() || !yb.is_finite() {
                        continue;
                    }
                    let mut accum_trapezoid = |x0: f64, x1: f64, y0: f64, y1: f64| {
                        let h = x1 - x0;
                        let a = y0.abs();
                        let b = y1.abs();
                        let denom = a + b;
                        if h <= 1e-15 || denom <= 1e-15 {
                            return;
                        }
                        let area = 0.5 * denom * h;
                        let cx = x0 + h * (a + 2.0 * b) / (3.0 * denom);
                        let cy = (y0 * y0 + y0 * y1 + y1 * y1) / (3.0 * (y0 + y1));
                        sum_x += cx * area;
                        sum_y += cy * area;
                        weight += area;
                    };
                    if ya * yb < 0.0 {
                        let t = ya.abs() / (ya.abs() + yb.abs());
                        let xz = xa + (xb - xa) * t;
                        accum_trapezoid(xa, xz, ya, 0.0);
                        accum_trapezoid(xz, xb, 0.0, yb);
                    } else {
                        accum_trapezoid(xa, xb, ya, yb);
                    }
                    quads.push([
                        WorldPoint::new(xa, 0.0),
                        WorldPoint::new(xb, 0.0),
                        WorldPoint::new(xb, yb),
                        WorldPoint::new(xa, ya),
                    ]);
                }
                if quads.is_empty() {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "riemann produced no finite rectangles".to_owned(),
                    });
                }
                let centroid = if weight > 1e-12 {
                    WorldPoint::new(sum_x / weight, sum_y / weight)
                } else {
                    WorldPoint::new(0.5 * (lo + hi), 0.0)
                };
                Ok(EvaluatedNode::RiemannSum { quads, centroid })
            }
            NodeKind::VectorField {
                fx_expr,
                fy_expr,
                grid_x,
                grid_y,
                normalize,
                scale,
                ..
            } => Ok(EvaluatedNode::VectorField {
                fx_expr: self.compiled.expr_cache.get(fx_expr).unwrap().clone(),
                fy_expr: self.compiled.expr_cache.get(fy_expr).unwrap().clone(),
                grid_x: *grid_x,
                grid_y: *grid_y,
                normalize: *normalize,
                scale: *scale,
            }),
            NodeKind::Point3d { .. }
            | NodeKind::Segment3d { .. }
            | NodeKind::Polygon3d { .. }
            | NodeKind::Solid3d { .. }
            | NodeKind::Surface3d { .. }
            | NodeKind::Revolve3d { .. }
            | NodeKind::Curve3d { .. }
            | NodeKind::Projection3d { .. }
            | NodeKind::RightAngle3d { .. } => self.evaluate_3d_node(node, id, params),
            NodeKind::ScanArrow {
                region,
                direction,
                at,
                ..
            } => {
                let at_val = self.eval_expr_or_num(id, at, params)?;
                let polys: Vec<&[WorldPoint]> = match self.geo_cache.get(region) {
                    Some(EvaluatedNode::Area { polygon_world, .. }) => {
                        vec![polygon_world.as_slice()]
                    }
                    Some(EvaluatedNode::Polygon(pts)) => vec![pts.as_slice()],
                    Some(EvaluatedNode::InequalityRegion { polygons, .. }) => {
                        polygons.iter().map(|p| p.as_slice()).collect()
                    }
                    _ => {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: format!(
                                "scan_arrow region `{}` must be an area, polygon, or inequality region",
                                region.0
                            ),
                        });
                    }
                };
                let segments = compute_scan_segments(&polys, *direction, at_val);
                Ok(EvaluatedNode::ScanArrow { segments })
            }
            NodeKind::StemPlot { points, .. } => {
                let mut pts = Vec::with_capacity(points.len());
                for [px, py] in points {
                    pts.push(WorldPoint::new(
                        self.eval_expr_or_num(id, px, params)?,
                        self.eval_expr_or_num(id, py, params)?,
                    ));
                }
                Ok(EvaluatedNode::StemPlot { points: pts })
            }
            NodeKind::StepPlot { points, domain, .. } => {
                let mut pts = Vec::with_capacity(points.len());
                for [px, py] in points {
                    pts.push(WorldPoint::new(
                        self.eval_expr_or_num(id, px, params)?,
                        self.eval_expr_or_num(id, py, params)?,
                    ));
                }
                pts.sort_by(|a, b| a.x.total_cmp(&b.x));
                let dom = match domain {
                    Some([a, b]) => {
                        let d0 = self.eval_expr_or_num(id, a, params)?;
                        let d1 = self.eval_expr_or_num(id, b, params)?;
                        if d0 <= d1 { [d0, d1] } else { [d1, d0] }
                    }
                    None => [pts[0].x - 1.0, pts[pts.len() - 1].x + 1.0],
                };
                Ok(EvaluatedNode::StepPlot {
                    points: pts,
                    domain: dom,
                })
            }
            NodeKind::DataSeries { points, basis, .. } => {
                let frame = match basis {
                    Some([ba, bb]) => {
                        let pa = self.eval_vec2_endpoint(id, ba, params)?;
                        let pb = self.eval_vec2_endpoint(id, bb, params)?;
                        let dx = pb.x - pa.x;
                        let dy = pb.y - pa.y;
                        let len = dx.hypot(dy);
                        Some((pa, dx, dy, len))
                    }
                    None => None,
                };
                let mut out = Vec::with_capacity(points.len());
                for pt in points {
                    let x = self.eval_expr_or_num(id, &pt.x, params)?;
                    let y = self.eval_expr_or_num(id, &pt.y, params)?;
                    let y_err = match &pt.y_err {
                        Some(err_expr) => {
                            let err = self.eval_expr_or_num(id, err_expr, params)?;
                            if !err.is_finite() || err < 0.0 {
                                return Err(CoreError::Eval {
                                    node: id.to_owned(),
                                    reason: "data_series y_err must be finite and non-negative"
                                        .to_owned(),
                                });
                            }
                            Some(err)
                        }
                        None => None,
                    };
                    let wp = match frame {
                        Some((pa, dx, dy, len)) => {
                            if len < 1e-9 {
                                WorldPoint::new(pa.x + x * dx, pa.y + x * dy)
                            } else {
                                let nx = -dy / len;
                                let ny = dx / len;
                                WorldPoint::new(pa.x + x * dx + y * nx, pa.y + x * dy + y * ny)
                            }
                        }
                        None => WorldPoint::new(x, y),
                    };
                    out.push((wp, y_err));
                }
                Ok(EvaluatedNode::DataSeries { points: out })
            }
            NodeKind::OdeCurve {
                dx_expr,
                dy_expr,
                start,
                t_range: [t0_expr, t1_expr],
                steps,
                ..
            } => {
                let start_pt = self.eval_vec2_endpoint(id, start, params)?;
                let t0 = self.eval_expr_or_num(id, t0_expr, params)?;
                let t1 = self.eval_expr_or_num(id, t1_expr, params)?;
                let fx = self
                    .compiled
                    .expr_cache
                    .get(dx_expr)
                    .unwrap()
                    .bind_3(params, "x", "y", "t");
                let fy = self
                    .compiled
                    .expr_cache
                    .get(dy_expr)
                    .unwrap()
                    .bind_3(params, "x", "y", "t");
                let sampled = integrate_ode_2d(
                    &|x, y, t| fx.eval(x, y, t),
                    &|x, y, t| fy.eval(x, y, t),
                    [start_pt.x, start_pt.y],
                    [t0, t1],
                    *steps,
                );
                let points = sampled
                    .into_iter()
                    .map(|p| WorldPoint::new(p.x, p.y))
                    .collect();
                Ok(EvaluatedNode::OdeCurve { points })
            }
            NodeKind::ContourPlot { expr, levels, .. } => {
                let compiled = self.compiled.expr_cache.get(expr).unwrap().clone();
                let mut vals = Vec::with_capacity(levels.len());
                for lv in levels {
                    let v = self.eval_expr_or_num(id, lv, params)?;
                    if !v.is_finite() {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: "contour level must be finite".to_owned(),
                        });
                    }
                    vals.push(v);
                }
                Ok(EvaluatedNode::Contour {
                    expr: compiled,
                    levels: vals,
                })
            }
        }
    }

    pub(super) fn eval_vec2_endpoint(
        &self,
        caller: &str,
        ep: &VecEndpoint2d,
        params: &HashMap<String, f64>,
    ) -> Result<WorldPoint, CoreError> {
        match ep {
            VecEndpoint2d::World([x, y]) => Ok(WorldPoint::new(
                self.eval_expr_or_num(caller, x, params)?,
                self.eval_expr_or_num(caller, y, params)?,
            )),
            VecEndpoint2d::FrameOffset {
                a,
                b,
                t,
                along,
                normal,
            } => {
                let pa = self.eval_vec2_endpoint(caller, a, params)?;
                let pb = self.eval_vec2_endpoint(caller, b, params)?;
                let dx = pb.x - pa.x;
                let dy = pb.y - pa.y;
                let len = dx.hypot(dy);
                let px = pa.x + *t * dx;
                let py = pa.y + *t * dy;
                if len < 1e-9 {
                    Ok(WorldPoint::new(px, py))
                } else {
                    let ux = dx / len;
                    let uy = dy / len;
                    let nx = -uy;
                    let ny = ux;
                    Ok(WorldPoint::new(
                        px + *along * ux + *normal * nx,
                        py + *along * uy + *normal * ny,
                    ))
                }
            }
            VecEndpoint2d::Node(nid) => self.require_point(caller, nid),
        }
    }

    pub(super) fn eval_brace_endpoint(
        &self,
        caller: &str,
        end: &BraceEndpoint,
        params: &HashMap<String, f64>,
    ) -> Result<WorldPoint, CoreError> {
        match end {
            BraceEndpoint::Node(pid) => self.require_point(caller, pid),
            BraceEndpoint::World { x, y } => Ok(WorldPoint::new(
                self.eval_expr_or_num(caller, x, params)?,
                self.eval_expr_or_num(caller, y, params)?,
            )),
        }
    }

    pub(super) fn eval_curve_bound(
        &self,
        caller: &str,
        bound: &CurveBound,
        x: f64,
        params: &HashMap<String, f64>,
    ) -> Result<f64, CoreError> {
        match bound {
            CurveBound::Const(c) => self.eval_expr_or_num(caller, c, params),
            CurveBound::Curve(cid) => match self.geo_cache.get(cid) {
                Some(EvaluatedNode::Function { expr, var, .. }) => {
                    Ok(expr.eval_with_var(params, var, x))
                }
                _ => Err(CoreError::Eval {
                    node: caller.to_owned(),
                    reason: format!("curve bound `{}` must be a function_plot", cid.0),
                }),
            },
        }
    }

    pub(super) fn eval_polar_bound(
        &self,
        caller: &str,
        bound: &PolarBound,
        theta: f64,
        params: &HashMap<String, f64>,
    ) -> Result<f64, CoreError> {
        match bound {
            PolarBound::Const(c) => self.eval_expr_or_num(caller, c, params),
            PolarBound::Expr(src) => {
                let compiled =
                    self.compiled
                        .expr_cache
                        .get(src)
                        .ok_or_else(|| CoreError::Eval {
                            node: caller.to_owned(),
                            reason: format!("missing compiled expr `{src}`"),
                        })?;
                let val = compiled.eval_with_var(params, "theta", theta);
                if !val.is_finite() {
                    return Err(CoreError::Eval {
                        node: caller.to_owned(),
                        reason: format!("polar bound `{src}` evaluated to non-finite value"),
                    });
                }
                Ok(val)
            }
            PolarBound::Curve(cid) => match self.geo_cache.get(cid) {
                Some(EvaluatedNode::Polar { r_expr, var, .. }) => {
                    Ok(r_expr.eval_with_var(params, var, theta))
                }
                _ => Err(CoreError::Eval {
                    node: caller.to_owned(),
                    reason: format!("polar bound `{}` must be a polar_plot", cid.0),
                }),
            },
        }
    }

    fn resolve_label_anchor(
        &self,
        id: &str,
        anchor: &LabelAnchor,
        params: &HashMap<String, f64>,
    ) -> Result<WorldPoint, CoreError> {
        match anchor {
            LabelAnchor::World { x, y } => Ok(WorldPoint::new(
                self.eval_expr_or_num(id, x, params)?,
                self.eval_expr_or_num(id, y, params)?,
            )),
            LabelAnchor::Node(target) => self.node_anchor_world(id, target),
            LabelAnchor::Midpoint([a, b]) => Ok(midpoint(
                self.require_point(id, a)?,
                self.require_point(id, b)?,
            )),
            LabelAnchor::RegionCentroid(area_id) => match self.geo_cache.get(area_id) {
                Some(EvaluatedNode::Area { centroid, .. })
                | Some(EvaluatedNode::InequalityRegion { centroid, .. })
                | Some(EvaluatedNode::RiemannSum { centroid, .. }) => Ok(*centroid),
                _ => Err(CoreError::Eval {
                    node: id.to_owned(),
                    reason: format!("expected area/region/riemann `{}`", area_id.0),
                }),
            },
        }
    }

    pub(super) fn node_anchor_world(
        &self,
        caller: &str,
        target: &NodeId,
    ) -> Result<WorldPoint, CoreError> {
        match self.geo_cache.get(target) {
            Some(EvaluatedNode::Point(p)) => Ok(*p),
            Some(EvaluatedNode::Segment(a, b)) => Ok(midpoint(*a, *b)),
            Some(EvaluatedNode::Area { centroid, .. })
            | Some(EvaluatedNode::InequalityRegion { centroid, .. })
            | Some(EvaluatedNode::RiemannSum { centroid, .. }) => Ok(*centroid),
            Some(EvaluatedNode::Circle(c)) => Ok(c.center),
            Some(EvaluatedNode::Ellipse { center, .. }) => Ok(*center),
            _ => Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: format!("cannot resolve anchor for `{}`", target.0),
            }),
        }
    }

    pub(super) fn evaluate_point_def(
        &self,
        id: &str,
        node_id: &NodeId,
        def: &PointDef,
        params: &HashMap<String, f64>,
        tf: &ViewportTransform,
    ) -> Result<WorldPoint, CoreError> {
        match def {
            PointDef::Free { x, y } => {
                if let Some(ov) = self.free_point_overrides.get(node_id) {
                    return Ok(*ov);
                }
                Ok(WorldPoint::new(
                    self.eval_expr_or_num(id, x, params)?,
                    self.eval_expr_or_num(id, y, params)?,
                ))
            }
            PointDef::OnCurve { curve, param } => {
                let t = if let Some(ov) = self.on_curve_overrides.get(node_id) {
                    *ov
                } else {
                    self.eval_expr_or_num(id, param, params)?
                };
                match self.geo_cache.get(curve) {
                    Some(EvaluatedNode::Function { expr, var, .. }) => {
                        Ok(WorldPoint::new(t, expr.eval_with_var(params, var, t)))
                    }
                    Some(EvaluatedNode::Parametric {
                        x_expr,
                        y_expr,
                        var,
                        ..
                    }) => Ok(WorldPoint::new(
                        x_expr.eval_with_var(params, var, t),
                        y_expr.eval_with_var(params, var, t),
                    )),
                    Some(EvaluatedNode::Polar { r_expr, var, .. }) => {
                        let r = r_expr.eval_with_var(params, var, t);
                        Ok(WorldPoint::new(r * t.cos(), r * t.sin()))
                    }
                    Some(EvaluatedNode::Circle(c)) => Ok(WorldPoint::new(
                        c.center.x + c.radius * t.cos(),
                        c.center.y + c.radius * t.sin(),
                    )),
                    Some(EvaluatedNode::Ellipse {
                        center,
                        rx,
                        ry,
                        rotation,
                    }) => {
                        let lx = rx * t.cos();
                        let ly = ry * t.sin();
                        let (s, c) = rotation.sin_cos();
                        Ok(WorldPoint::new(
                            center.x + lx * c - ly * s,
                            center.y + lx * s + ly * c,
                        ))
                    }
                    _ => Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: format!("`{}` is not a parametric/function/polar curve", curve.0),
                    }),
                }
            }
            PointDef::Midpoint { a, b } => Ok(midpoint(
                self.require_point(id, a)?,
                self.require_point(id, b)?,
            )),
            PointDef::FootOfPerpendicular { point, to } => {
                let p = self.require_point(id, point)?;
                let line = self.resolve_line_ref(id, to)?;
                Ok(foot_of_perpendicular(p, line))
            }
            PointDef::Circumcenter { a, b, c } => {
                let pa = self.require_point(id, a)?;
                let pb = self.require_point(id, b)?;
                let pc = self.require_point(id, c)?;
                circumcircle(pa, pb, pc)
                    .map(|cc| cc.center)
                    .ok_or_else(|| CoreError::Eval {
                        node: id.to_owned(),
                        reason: "collinear points have no circumcenter".to_owned(),
                    })
            }
            PointDef::Extrema {
                curve,
                x_bracket: [a, b],
                mode,
            } => {
                let lo = self.eval_expr_or_num(id, a, params)?;
                let hi = self.eval_expr_or_num(id, b, params)?;
                let Some(EvaluatedNode::Function { expr, var, .. }) = self.geo_cache.get(curve)
                else {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: format!("extrema curve `{}` must be function_plot", curve.0),
                    });
                };
                let bound = expr.bind_1(params, var);
                let (maximize, stationary_only) = match mode {
                    ExtremaMode::Max => (true, false),
                    ExtremaMode::Min => (false, false),
                    ExtremaMode::Stationary => (true, true),
                };
                let x_opt =
                    find_extremum_jet(&|x| bound.eval_jet(x), lo, hi, maximize, stationary_only)
                        .ok_or_else(|| CoreError::Eval {
                            node: id.to_owned(),
                            reason: "failed to locate extremum".to_owned(),
                        })?;
                Ok(WorldPoint::new(x_opt, bound.eval(x_opt)))
            }
            PointDef::Intersection { a, b, selector } => {
                let candidates = self.solve_intersections(id, a, b, params, tf)?;
                self.select_intersection(id, candidates, selector, params)
            }
            PointDef::Lerp { a, b, t } => {
                let pa = self.require_point(id, a)?;
                let pb = self.require_point(id, b)?;
                let tv = self.eval_expr_or_num(id, t, params)?;
                Ok(WorldPoint::new(
                    pa.x + tv * (pb.x - pa.x),
                    pa.y + tv * (pb.y - pa.y),
                ))
            }
            PointDef::Polar { origin, r, theta } => {
                let orig = if let Some(oid) = origin {
                    self.require_point(id, oid)?
                } else {
                    WorldPoint::new(0.0, 0.0)
                };
                let rv = self.eval_expr_or_num(id, r, params)?;
                let th = self.eval_expr_or_num(id, theta, params)?;
                Ok(WorldPoint::new(
                    orig.x + rv * th.cos(),
                    orig.y + rv * th.sin(),
                ))
            }
            PointDef::Centroid { a, b, c } => Ok(centroid(
                self.require_point(id, a)?,
                self.require_point(id, b)?,
                self.require_point(id, c)?,
            )),
            PointDef::Incenter { a, b, c } => {
                let pa = self.require_point(id, a)?;
                let pb = self.require_point(id, b)?;
                let pc = self.require_point(id, c)?;
                incircle(pa, pb, pc)
                    .map(|cc| cc.center)
                    .ok_or_else(|| CoreError::Eval {
                        node: id.to_owned(),
                        reason: "collinear points have no incenter".to_owned(),
                    })
            }
            PointDef::Orthocenter { a, b, c } => {
                let pa = self.require_point(id, a)?;
                let pb = self.require_point(id, b)?;
                let pc = self.require_point(id, c)?;
                orthocenter(pa, pb, pc).ok_or_else(|| CoreError::Eval {
                    node: id.to_owned(),
                    reason: "collinear points have no orthocenter".to_owned(),
                })
            }
            PointDef::Reflect { point, over } => {
                let p = self.require_point(id, point)?;
                let line = self.resolve_line_ref(id, over)?;
                Ok(reflect_point(p, line))
            }
            PointDef::Rotate {
                point,
                center,
                angle,
            } => {
                let p = self.require_point(id, point)?;
                let c = self.require_point(id, center)?;
                let ang = self.eval_expr_or_num(id, angle, params)?;
                Ok(rotate_point(p, c, ang))
            }
            PointDef::AngleBisectorFoot { a, vertex, b } => {
                let pa = self.require_point(id, a)?;
                let pv = self.require_point(id, vertex)?;
                let pb = self.require_point(id, b)?;
                angle_bisector_foot(pa, pv, pb).ok_or_else(|| CoreError::Eval {
                    node: id.to_owned(),
                    reason: "degenerate triangle vertices have no angle bisector foot".to_owned(),
                })
            }
            PointDef::CircleTangent {
                point,
                circle,
                side,
            } => {
                let p = self.require_point(id, point)?;
                let cg = match self.geo_cache.get(circle) {
                    Some(EvaluatedNode::Circle(c)) => *c,
                    _ => {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: format!("`{}` is not a circle", circle.0),
                        });
                    }
                };
                circle_tangent_point(p, cg, *side).ok_or_else(|| CoreError::Eval {
                    node: id.to_owned(),
                    reason: "point is inside or on the circle; no external tangent exists"
                        .to_owned(),
                })
            }
        }
    }

    pub(super) fn solve_intersections(
        &self,
        caller: &str,
        a: &NodeId,
        b: &NodeId,
        params: &HashMap<String, f64>,
        tf: &ViewportTransform,
    ) -> Result<Vec<WorldPoint>, CoreError> {
        let na = self.geo_cache.get(a);
        let nb = self.geo_cache.get(b);
        let line_from = |n: Option<&EvaluatedNode>| -> Option<InfiniteLine> {
            match n {
                Some(EvaluatedNode::Line { line, .. }) | Some(EvaluatedNode::Asymptote(line)) => {
                    Some(*line)
                }
                Some(EvaluatedNode::Segment(p0, p1)) => InfiniteLine::from_two_points(*p0, *p1),
                _ => None,
            }
        };

        if let (Some(la), Some(lb)) = (line_from(na), line_from(nb)) {
            return Ok(line_line_intersection(la, lb).into_iter().collect());
        }

        match (na, nb) {
            (Some(EvaluatedNode::Circle(c)), _) if line_from(nb).is_some() => {
                Ok(line_circle_intersections(line_from(nb).unwrap(), *c))
            }
            (_, Some(EvaluatedNode::Circle(c))) if line_from(na).is_some() => {
                Ok(line_circle_intersections(line_from(na).unwrap(), *c))
            }
            (Some(EvaluatedNode::Circle(c1)), Some(EvaluatedNode::Circle(c2))) => {
                Ok(circle_circle_intersections(*c1, *c2))
            }
            (
                Some(EvaluatedNode::Function {
                    expr: ea,
                    var: va,
                    domain: da,
                }),
                Some(EvaluatedNode::Function {
                    expr: eb,
                    var: vb,
                    domain: db,
                }),
            ) => {
                let x_lo = da
                    .map(|d| d[0])
                    .unwrap_or(tf.world_x_range[0])
                    .max(db.map(|d| d[0]).unwrap_or(tf.world_x_range[0]));
                let x_hi = da
                    .map(|d| d[1])
                    .unwrap_or(tf.world_x_range[1])
                    .min(db.map(|d| d[1]).unwrap_or(tf.world_x_range[1]));
                if x_lo > x_hi {
                    return Ok(Vec::new());
                }
                let ba = ea.bind_1(params, va);
                let bb = eb.bind_1(params, vb);
                let diff = |x: f64| ba.eval(x) - bb.eval(x);
                let roots = find_roots(&diff, x_lo, x_hi, 256);
                Ok(roots
                    .into_iter()
                    .map(|x| WorldPoint::new(x, ba.eval(x)))
                    .collect())
            }
            (Some(EvaluatedNode::Function { expr, var, domain }), _) if line_from(nb).is_some() => {
                let line = line_from(nb).unwrap();
                self.intersect_function_and_line(expr, var, *domain, line, params, tf)
            }
            (_, Some(EvaluatedNode::Function { expr, var, domain })) if line_from(na).is_some() => {
                let line = line_from(na).unwrap();
                self.intersect_function_and_line(expr, var, *domain, line, params, tf)
            }
            (
                Some(EvaluatedNode::Circle(c)),
                Some(EvaluatedNode::Function { expr, var, domain }),
            )
            | (
                Some(EvaluatedNode::Function { expr, var, domain }),
                Some(EvaluatedNode::Circle(c)),
            ) => Ok(Self::intersect_function_and_circle(
                expr, var, *domain, *c, params,
            )),
            _ => Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: format!("unsupported intersection between `{}` and `{}`", a.0, b.0),
            }),
        }
    }

    pub(super) fn intersect_function_and_line(
        &self,
        expr: &CompiledExpr,
        var: &str,
        domain: Option<[f64; 2]>,
        line: InfiniteLine,
        params: &HashMap<String, f64>,
        tf: &ViewportTransform,
    ) -> Result<Vec<WorldPoint>, CoreError> {
        if line.dir[0].abs() < 1e-10 {
            let x = line.p.x;
            if let Some([d0, d1]) = domain
                && (x < d0 - 1e-12 || x > d1 + 1e-12)
            {
                return Ok(Vec::new());
            }
            let y = expr.eval_with_var(params, var, x);
            return Ok(if y.is_finite() {
                vec![WorldPoint::new(x, y)]
            } else {
                Vec::new()
            });
        }
        let slope = line.dir[1] / line.dir[0];
        let x_lo = domain.map(|d| d[0]).unwrap_or(tf.world_x_range[0]);
        let x_hi = domain.map(|d| d[1]).unwrap_or(tf.world_x_range[1]);
        if x_lo > x_hi {
            return Ok(Vec::new());
        }
        let bound = expr.bind_1(params, var);
        let diff = |x: f64| {
            let y_line = line.p.y + slope * (x - line.p.x);
            bound.eval(x) - y_line
        };
        let roots = find_roots(&diff, x_lo, x_hi, 256);
        Ok(roots
            .into_iter()
            .map(|x| WorldPoint::new(x, bound.eval(x)))
            .collect())
    }

    fn intersect_function_and_circle(
        expr: &CompiledExpr,
        var: &str,
        domain: Option<[f64; 2]>,
        circle: CircleGeom,
        params: &HashMap<String, f64>,
    ) -> Vec<WorldPoint> {
        let r = circle.radius;
        if !r.is_finite() || r <= 0.0 {
            return Vec::new();
        }
        let mut x_lo = circle.center.x - r;
        let mut x_hi = circle.center.x + r;
        if let Some([d0, d1]) = domain {
            x_lo = x_lo.max(d0);
            x_hi = x_hi.min(d1);
        }
        if x_lo > x_hi {
            return Vec::new();
        }
        let bound = expr.bind_1(params, var);
        let u_lo = ((x_lo - circle.center.x) / r).clamp(-1.0, 1.0);
        let u_hi = ((x_hi - circle.center.x) / r).clamp(-1.0, 1.0);
        let diff_u = |u: f64| {
            let x = circle.center.x + u * r;
            let y = bound.eval(x);
            if !y.is_finite() {
                return f64::NAN;
            }
            let dy = (y - circle.center.y) / r;
            u.hypot(dy) - 1.0
        };
        let mut u_roots = if (u_hi - u_lo).abs() <= 1e-12 {
            vec![0.5 * (u_lo + u_hi)]
        } else {
            const SAMPLES: usize = 256;
            let mut roots = find_roots(&diff_u, u_lo, u_hi, SAMPLES);
            let du = (u_hi - u_lo) / SAMPLES as f64;
            let abs_diff_u = |u: f64| {
                let v = diff_u(u);
                if v.is_finite() {
                    v.abs()
                } else {
                    f64::INFINITY
                }
            };
            for (seg_lo, seg_hi) in [(u_lo, (u_lo + du).min(u_hi)), ((u_hi - du).max(u_lo), u_hi)] {
                if seg_hi > seg_lo {
                    let cand = figra_expr::minimize_1d(&abs_diff_u, seg_lo, seg_hi, 1e-12);
                    let err = diff_u(cand);
                    if err.is_finite()
                        && err.abs() < 1e-5
                        && !roots.iter().any(|&existing| (existing - cand).abs() < 1e-5)
                    {
                        roots.push(cand);
                    }
                }
            }
            roots
        };
        u_roots.sort_by(|a, b| a.total_cmp(b));
        let mut out = Vec::new();
        let mut last_u: Option<f64> = None;
        for u in u_roots {
            let err = diff_u(u);
            if !err.is_finite() || err.abs() >= 1e-5 {
                continue;
            }
            if last_u.is_some_and(|prev| (u - prev).abs() < 1e-5) {
                continue;
            }
            let x = circle.center.x + u * r;
            let y = bound.eval(x);
            if y.is_finite() {
                last_u = Some(u);
                out.push(WorldPoint::new(x, y));
            }
        }
        out
    }

    pub(super) fn select_intersection(
        &self,
        caller: &str,
        mut pts: Vec<WorldPoint>,
        selector: &IntersectionSelector,
        params: &HashMap<String, f64>,
    ) -> Result<WorldPoint, CoreError> {
        if pts.is_empty() {
            return Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: "no intersection found".to_owned(),
            });
        }
        match selector {
            IntersectionSelector::Unique => {
                if pts.len() == 1 {
                    Ok(pts[0])
                } else {
                    Err(CoreError::Eval {
                        node: caller.to_owned(),
                        reason: format!(
                            "expected unique intersection, found {}; specify selector",
                            pts.len()
                        ),
                    })
                }
            }
            IntersectionSelector::Index(i) => pts.get(*i).copied().ok_or_else(|| CoreError::Eval {
                node: caller.to_owned(),
                reason: format!("intersection index {i} out of range (len {})", pts.len()),
            }),
            IntersectionSelector::Leftmost => {
                pts.sort_by(|a, b| a.x.total_cmp(&b.x));
                Ok(pts[0])
            }
            IntersectionSelector::Rightmost => {
                pts.sort_by(|a, b| b.x.total_cmp(&a.x));
                Ok(pts[0])
            }
            IntersectionSelector::Bottommost => {
                pts.sort_by(|a, b| a.y.total_cmp(&b.y));
                Ok(pts[0])
            }
            IntersectionSelector::Topmost => {
                pts.sort_by(|a, b| b.y.total_cmp(&a.y));
                Ok(pts[0])
            }
            IntersectionSelector::NearestTo { x, y } => {
                let tx = self.eval_expr_or_num(caller, x, params)?;
                let ty = self.eval_expr_or_num(caller, y, params)?;
                pts.sort_by(|a, b| {
                    let da = (a.x - tx).hypot(a.y - ty);
                    let db = (b.x - tx).hypot(b.y - ty);
                    da.total_cmp(&db)
                });
                Ok(pts[0])
            }
            IntersectionSelector::Bracket { x_range: [a, b] } => {
                let lo = self.eval_expr_or_num(caller, a, params)?;
                let hi = self.eval_expr_or_num(caller, b, params)?;
                let (xmin, xmax) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                pts.into_iter()
                    .find(|p| p.x >= xmin && p.x <= xmax)
                    .ok_or_else(|| CoreError::Eval {
                        node: caller.to_owned(),
                        reason: "no intersection inside bracket".to_owned(),
                    })
            }
        }
    }

    pub(super) fn evaluate_tangent(
        &self,
        caller: &str,
        curve: &NodeId,
        at: &TangentAt,
        normal: bool,
        params: &HashMap<String, f64>,
    ) -> Result<(WorldPoint, [f64; 2]), CoreError> {
        let Some(EvaluatedNode::Function { expr, var, .. }) = self.geo_cache.get(curve) else {
            return Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: format!("tangent curve `{}` must be function_plot", curve.0),
            });
        };
        let x0 = match at {
            TangentAt::Num(v) => *v,
            TangentAt::Tagged(TangentAtTagged::Param(p)) => {
                self.eval_expr_or_num(caller, p, params)?
            }
            TangentAt::Point(pid) | TangentAt::Tagged(TangentAtTagged::Point(pid)) => {
                self.require_point(caller, pid)?.x
            }
        };
        let bound = expr.bind_1(params, var);
        let jet = bound.eval_jet(x0);
        let y0 = jet.value;
        if !y0.is_finite() {
            return Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: "curve is undefined at tangent point".to_owned(),
            });
        }
        let mut slope = jet.d1;
        let mut is_vertical = slope.is_infinite() || (slope.is_finite() && slope.abs() > 1e5);
        if slope.is_nan() {
            // Try one-sided derivative at non-differentiable corners or domain endpoints
            let check_side = |dir: f64| -> Option<(f64, bool)> {
                let h_big = 1e-7 * dir;
                let h_small = 1e-10 * dir;
                let y_big = bound.eval(x0 + h_big);
                let y_small = bound.eval(x0 + h_small);
                if y_big.is_finite() && y_small.is_finite() {
                    let s_big = (y_big - y0) / h_big;
                    let s_small = (y_small - y0) / h_small;
                    let diverges =
                        s_small.abs() > 1e4 && s_small.abs() > 5.0 * s_big.abs().max(1.0);
                    Some((s_big, diverges || s_big.abs() > 1e5))
                } else {
                    None
                }
            };
            if let Some((s, vert)) = check_side(1.0).or_else(|| check_side(-1.0)) {
                slope = s;
                is_vertical = vert;
            }
        }
        let (dx, dy) = if is_vertical {
            if normal { (1.0, 0.0) } else { (0.0, 1.0) }
        } else if slope.is_finite() {
            if normal { (-slope, 1.0) } else { (1.0, slope) }
        } else {
            return Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: "curve derivative is undefined at tangent point".to_owned(),
            });
        };
        let len = dx.hypot(dy);
        if !len.is_finite() || len <= 1e-12 {
            return Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: "degenerate tangent direction".to_owned(),
            });
        }
        Ok((WorldPoint::new(x0, y0), [dx / len, dy / len]))
    }
}

pub(super) fn compute_polygons_centroid(polygons: &[Vec<WorldPoint>]) -> Option<WorldPoint> {
    let mut total_area = 0.0;
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    for poly in polygons {
        if poly.len() < 3 {
            continue;
        }
        let mut a2 = 0.0;
        let mut cx6 = 0.0;
        let mut cy6 = 0.0;
        for i in 0..poly.len() {
            let p0 = poly[i];
            let p1 = poly[(i + 1) % poly.len()];
            let cross = p0.x * p1.y - p1.x * p0.y;
            a2 += cross;
            cx6 += (p0.x + p1.x) * cross;
            cy6 += (p0.y + p1.y) * cross;
        }
        let area = 0.5 * a2;
        if area.abs() > 1e-10 {
            total_area += area.abs();
            let sign = area.signum();
            sum_x += sign * (cx6 / 6.0);
            sum_y += sign * (cy6 / 6.0);
        }
    }
    (total_area > 1e-10).then(|| WorldPoint::new(sum_x / total_area, sum_y / total_area))
}

pub(super) fn compute_scan_segments(
    polys: &[&[WorldPoint]],
    direction: ScanDirection,
    at: f64,
) -> Vec<(WorldPoint, WorldPoint)> {
    let mut out = Vec::new();
    for poly in polys {
        if poly.len() < 3 {
            continue;
        }
        match direction {
            ScanDirection::Vertical => {
                let mut ys = Vec::new();
                for i in 0..poly.len() {
                    let a = poly[i];
                    let b = poly[(i + 1) % poly.len()];
                    if (a.x <= at && b.x > at) || (b.x <= at && a.x > at) {
                        let t = (at - a.x) / (b.x - a.x);
                        ys.push(a.y + t * (b.y - a.y));
                    }
                }
                ys.sort_by(|a, b| a.total_cmp(b));
                for pair in ys.as_chunks::<2>().0 {
                    if pair[1] - pair[0] > 1e-7 {
                        out.push((WorldPoint::new(at, pair[0]), WorldPoint::new(at, pair[1])));
                    }
                }
            }
            ScanDirection::Horizontal => {
                let mut xs = Vec::new();
                for i in 0..poly.len() {
                    let a = poly[i];
                    let b = poly[(i + 1) % poly.len()];
                    if (a.y <= at && b.y > at) || (b.y <= at && a.y > at) {
                        let t = (at - a.y) / (b.y - a.y);
                        xs.push(a.x + t * (b.x - a.x));
                    }
                }
                xs.sort_by(|a, b| a.total_cmp(b));
                for pair in xs.as_chunks::<2>().0 {
                    if pair[1] - pair[0] > 1e-7 {
                        out.push((WorldPoint::new(pair[0], at), WorldPoint::new(pair[1], at)));
                    }
                }
            }
            ScanDirection::Polar => {
                let (dy, dx) = at.sin_cos();
                let perp = |p: WorldPoint| -p.x * dy + p.y * dx;
                let mut rs = Vec::new();
                for i in 0..poly.len() {
                    let a = poly[i];
                    let b = poly[(i + 1) % poly.len()];
                    let pa = perp(a);
                    let pb = perp(b);
                    if (pa <= 0.0 && pb > 0.0) || (pb <= 0.0 && pa > 0.0) {
                        let t = -pa / (pb - pa);
                        let px = a.x + t * (b.x - a.x);
                        let py = a.y + t * (b.y - a.y);
                        let r = px * dx + py * dy;
                        if r >= -1e-7 {
                            rs.push(r.max(0.0));
                        }
                    }
                }
                rs.sort_by(|a, b| a.total_cmp(b));
                if rs.len() % 2 == 1 {
                    rs.insert(0, 0.0);
                }
                for pair in rs.as_chunks::<2>().0 {
                    if pair[1] - pair[0] > 1e-7 {
                        out.push((
                            WorldPoint::new(pair[0] * dx, pair[0] * dy),
                            WorldPoint::new(pair[1] * dx, pair[1] * dy),
                        ));
                    }
                }
            }
        }
    }
    out
}
