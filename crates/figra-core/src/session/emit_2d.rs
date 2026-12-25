use super::*;

fn debit_curve_evals(evals: usize, remaining_curve_evals: &mut usize) -> Result<(), CoreError> {
    if evals > *remaining_curve_evals {
        return Err(CoreError::ResourceLimitExceeded(format!(
            "scene curve evaluation count exceeds limit ({MAX_SCENE_CURVE_EVALS})"
        )));
    }
    *remaining_curve_evals -= evals;
    Ok(())
}

fn consume_sample_output(
    out: SampleOutput,
    remaining_curve_evals: &mut usize,
) -> Result<(Vec<Vec<SamplePoint>>, usize), CoreError> {
    debit_curve_evals(out.evals, remaining_curve_evals)?;
    if out.truncated {
        return Err(CoreError::ResourceLimitExceeded(
            "curve sampling budget exhausted before reaching accuracy limit".to_owned(),
        ));
    }
    Ok((out.polylines, out.evals))
}

fn sample_cartesian_branch(
    f: &dyn Fn(f64) -> f64,
    x_domain: [f64; 2],
    tf: &ViewportTransform,
    base_cfg: &SamplerConfig,
    max_evals: usize,
) -> SampleOutput {
    if tf.x_scale == AxisScale::Linear && tf.y_scale == AxisScale::Linear {
        let cfg = SamplerConfig {
            x_range: x_domain,
            ..*base_cfg
        };
        return sample_function_counted(f, &cfg, max_evals);
    }
    let lo = if tf.x_scale == AxisScale::Log10 {
        x_domain[0].max(tf.world_x_range[0]).max(1e-300)
    } else {
        x_domain[0]
    };
    let hi = x_domain[1];
    let u0 = map_axis(lo, tf.x_scale);
    let u1 = map_axis(hi, tf.x_scale);
    if !u0.is_finite() || !u1.is_finite() || u0 >= u1 {
        return SampleOutput {
            polylines: Vec::new(),
            evals: 0,
            truncated: false,
        };
    }
    let cfg = SamplerConfig {
        x_range: [u0, u1],
        y_visible: tf.mapped_y_range,
        scale_x: tf.scale_x,
        scale_y: tf.scale_y,
        ..*base_cfg
    };
    let mut out = sample_function_counted(
        &|u| {
            let x = unmap_axis(u, tf.x_scale);
            map_axis(f(x), tf.y_scale)
        },
        &cfg,
        max_evals,
    );
    for poly in &mut out.polylines {
        for pt in poly {
            pt.x = unmap_axis(pt.x, tf.x_scale);
            pt.y = unmap_axis(pt.y, tf.y_scale);
        }
    }
    out
}

pub(super) fn point_marker_stroke(marker: PointMarker, style: &PointStyle) -> Option<StrokePaint> {
    match marker {
        PointMarker::Solid | PointMarker::Square => {
            style.stroke_color.as_ref().map(|c| StrokePaint {
                color: c.clone(),
                width: 1.5,
                dash: DashPattern::Solid,
                opacity: 1.0,
            })
        }
        PointMarker::Hollow
        | PointMarker::Cross
        | PointMarker::Plus
        | PointMarker::CircleCross
        | PointMarker::CircleDot => {
            let color = match &style.stroke_color {
                Some(c) if !matches!(c, ColorSpec::Role(ColorRole::PointStroke)) => c.clone(),
                _ => style.color.clone(),
            };
            Some(StrokePaint {
                color,
                width: 1.8,
                dash: DashPattern::Solid,
                opacity: 1.0,
            })
        }
        PointMarker::None => None,
    }
}

fn build_data_series_runs(
    points: &[(WorldPoint, Option<f64>)],
    interpolation: SeriesInterpolation,
    closed: bool,
    tf: &ViewportTransform,
) -> Vec<Vec<(ScreenPoint, WorldPoint)>> {
    let mut world_runs: Vec<Vec<WorldPoint>> = Vec::new();
    let mut cur_world_run: Vec<WorldPoint> = Vec::new();

    for &(wp, _) in points {
        let sp = tf.world_to_screen(wp);
        if !sp.x.is_finite() || !sp.y.is_finite() {
            if cur_world_run.len() >= 2 {
                world_runs.push(std::mem::take(&mut cur_world_run));
            } else {
                cur_world_run.clear();
            }
            continue;
        }
        cur_world_run.push(wp);
    }
    if cur_world_run.len() >= 2 {
        world_runs.push(cur_world_run);
    }

    world_runs
        .into_iter()
        .filter_map(|wrun| {
            let pts_w: Vec<WorldPoint> = match interpolation {
                SeriesInterpolation::Smooth => {
                    let raw: Vec<[f64; 2]> = wrun.iter().map(|p| [p.x, p.y]).collect();
                    sample_smooth_curve(&raw, closed, 12)
                        .into_iter()
                        .map(|p| WorldPoint::new(p.x, p.y))
                        .collect()
                }
                SeriesInterpolation::Linear => {
                    let mut pts = wrun;
                    if closed && pts.len() >= 2 {
                        pts.push(pts[0]);
                    }
                    pts
                }
            };
            let mapped: Vec<(ScreenPoint, WorldPoint)> = pts_w
                .into_iter()
                .filter_map(|wp| {
                    let sp = tf.world_to_screen(wp);
                    (sp.x.is_finite() && sp.y.is_finite()).then_some((sp, wp))
                })
                .collect();
            (mapped.len() >= 2).then_some(mapped)
        })
        .collect()
}

impl SceneSession {
    pub(super) fn emit_node_fills(
        &self,
        node: &SceneNode,
        tf: &ViewportTransform,
        items: &mut Vec<DisplayItem>,
    ) {
        let Some(eval) = self.geo_cache.get(&node.id) else {
            return;
        };
        match (&node.kind, eval) {
            (
                NodeKind::AreaBetween { style, .. } | NodeKind::PolarArea { style, .. },
                EvaluatedNode::Area { polygon_world, .. },
            ) => {
                if polygon_world.len() >= 3 {
                    let pts: Vec<ScreenPoint> = polygon_world
                        .iter()
                        .map(|p| tf.world_to_screen(*p))
                        .collect();
                    items.push(DisplayItem::Fill {
                        source: Some(node.id.clone()),
                        commands: polyline_to_closed_path(&pts),
                        fill: FillPaint::from(style),
                        clipped: true,
                    });
                }
            }
            (NodeKind::Band { fill, .. }, EvaluatedNode::Band { horizontal, lo, hi }) => {
                let (p0, p1) = if *horizontal {
                    (
                        tf.world_to_screen(WorldPoint::new(tf.world_x_range[0], *hi)),
                        tf.world_to_screen(WorldPoint::new(tf.world_x_range[1], *lo)),
                    )
                } else {
                    (
                        tf.world_to_screen(WorldPoint::new(*lo, tf.world_y_range[1])),
                        tf.world_to_screen(WorldPoint::new(*hi, tf.world_y_range[0])),
                    )
                };
                let rect_pts = [
                    ScreenPoint::new(p0.x, p0.y),
                    ScreenPoint::new(p1.x, p0.y),
                    ScreenPoint::new(p1.x, p1.y),
                    ScreenPoint::new(p0.x, p1.y),
                ];
                items.push(DisplayItem::Fill {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&rect_pts),
                    fill: FillPaint::from(fill),
                    clipped: true,
                });
            }
            (
                NodeKind::Polygon {
                    fill: Some(style), ..
                },
                EvaluatedNode::Polygon(pts_w),
            ) => {
                let pts: Vec<ScreenPoint> = pts_w.iter().map(|p| tf.world_to_screen(*p)).collect();
                items.push(DisplayItem::Fill {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&pts),
                    fill: FillPaint::from(style),
                    clipped: false,
                });
            }
            (
                NodeKind::Circle {
                    fill: Some(style), ..
                },
                EvaluatedNode::Circle(c),
            ) => {
                let pts = sample_circle_screen(c, tf);
                items.push(DisplayItem::Fill {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&pts),
                    fill: FillPaint::from(style),
                    clipped: false,
                });
            }
            (
                NodeKind::Arc {
                    fill: Some(style), ..
                },
                EvaluatedNode::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                },
            ) => {
                let steps = 48usize;
                let mut sector = Vec::with_capacity(steps + 2);
                sector.push(tf.world_to_screen(*center));
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    let ang = start_angle + t * (end_angle - start_angle);
                    sector.push(tf.world_to_screen(WorldPoint::new(
                        center.x + radius * ang.cos(),
                        center.y + radius * ang.sin(),
                    )));
                }
                items.push(DisplayItem::Fill {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&sector),
                    fill: FillPaint::from(style),
                    clipped: false,
                });
            }
            (
                NodeKind::Ellipse {
                    fill: Some(style), ..
                },
                EvaluatedNode::Ellipse {
                    center,
                    rx,
                    ry,
                    rotation,
                },
            ) => {
                let pts = sample_ellipse_screen(*center, *rx, *ry, *rotation, tf);
                items.push(DisplayItem::Fill {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&pts),
                    fill: FillPaint::from(style),
                    clipped: false,
                });
            }
            (
                NodeKind::InequalityRegion { style, .. },
                EvaluatedNode::InequalityRegion { polygons, .. },
            ) => {
                let mut all_cmds = Vec::new();
                for poly in polygons {
                    if poly.len() >= 3 {
                        let pts: Vec<ScreenPoint> =
                            poly.iter().map(|p| tf.world_to_screen(*p)).collect();
                        all_cmds.extend(polyline_to_closed_path(&pts));
                    }
                }
                if !all_cmds.is_empty() {
                    items.push(DisplayItem::Fill {
                        source: Some(node.id.clone()),
                        commands: all_cmds,
                        fill: FillPaint::from(style),
                        clipped: true,
                    });
                }
            }
            (
                NodeKind::Interval {
                    fill: Some(style), ..
                },
                EvaluatedNode::Interval { lo, hi, level, .. },
            ) => {
                let axis_y = 0.0_f64.clamp(tf.world_y_range[0], tf.world_y_range[1]);
                let x0 = lo.unwrap_or(tf.world_x_range[0]);
                let x1 = hi.unwrap_or(tf.world_x_range[1]);
                let p_bl = tf.world_to_screen(WorldPoint::new(x0, axis_y));
                let p_tr = tf.world_to_screen(WorldPoint::new(x1, axis_y + level));
                let rect_pts = [
                    ScreenPoint::new(p_bl.x, p_tr.y),
                    ScreenPoint::new(p_tr.x, p_tr.y),
                    ScreenPoint::new(p_tr.x, p_bl.y),
                    ScreenPoint::new(p_bl.x, p_bl.y),
                ];
                items.push(DisplayItem::Fill {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&rect_pts),
                    fill: FillPaint::from(style),
                    clipped: true,
                });
            }
            (NodeKind::RiemannSum { style, .. }, EvaluatedNode::RiemannSum { quads, .. }) => {
                let mut cmds = Vec::new();
                for q in quads {
                    let spts: Vec<ScreenPoint> = q.iter().map(|p| tf.world_to_screen(*p)).collect();
                    cmds.extend(polyline_to_closed_path(&spts));
                }
                if !cmds.is_empty() {
                    items.push(DisplayItem::Fill {
                        source: Some(node.id.clone()),
                        commands: cmds,
                        fill: FillPaint::from(style),
                        clipped: true,
                    });
                }
            }
            (
                NodeKind::DataSeries {
                    interpolation,
                    closed,
                    fill: Some(fill_style),
                    ..
                },
                EvaluatedNode::DataSeries { points },
            ) => {
                for run in build_data_series_runs(points, *interpolation, *closed, tf) {
                    if run.len() >= 3 {
                        let pts_s: Vec<ScreenPoint> = run.iter().map(|(s, _)| *s).collect();
                        items.push(DisplayItem::Fill {
                            source: Some(node.id.clone()),
                            commands: polyline_to_closed_path(&pts_s),
                            fill: FillPaint::from(fill_style),
                            clipped: true,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_node_strokes(
        &self,
        node: &SceneNode,
        tf: &ViewportTransform,
        params: &HashMap<String, f64>,
        measurer: &dyn LabelMeasurer,
        items: &mut Vec<DisplayItem>,
        obstacles: &mut ObstacleField,
        pending_labels: &mut Vec<PendingLabel>,
        hit_index: &mut HitIndex,
        remaining_curve_evals: &mut usize,
        curve_cache: &mut HashMap<NodeId, CachedCurveEntry>,
        #[cfg(test)] curve_misses: &mut usize,
    ) -> Result<(), CoreError> {
        let Some(eval) = self.geo_cache.get(&node.id) else {
            return Ok(());
        };
        let sampler_cfg = SamplerConfig {
            x_range: tf.world_x_range,
            y_visible: tf.world_y_range,
            scale_x: tf.scale_x,
            scale_y: tf.scale_y,
            ..Default::default()
        };
        let sample_key = CurveSampleKey::from_transform(tf);

        match (&node.kind, eval) {
            (
                NodeKind::FunctionPlot { style, .. },
                EvaluatedNode::Function { expr, var, domain },
            ) => {
                let bound = expr.bind_1(params, var);
                let cache_hit = matches!(
                    curve_cache.get(&node.id),
                    Some(entry)
                        if entry.key == sample_key
                            && matches!(entry.samples, CachedCurveSamples::Polylines { .. })
                );
                if !cache_hit {
                    let [x0, x1] = domain.unwrap_or(tf.world_x_range);
                    let out = sample_cartesian_branch(
                        &|x| bound.eval(x),
                        [x0.max(tf.world_x_range[0]), x1.min(tf.world_x_range[1])],
                        tf,
                        &sampler_cfg,
                        remaining_curve_evals.saturating_add(1),
                    );
                    let (polylines, evals) = consume_sample_output(out, remaining_curve_evals)?;
                    #[cfg(test)]
                    {
                        *curve_misses += 1;
                    }
                    curve_cache.insert(
                        node.id.clone(),
                        CachedCurveEntry {
                            key: sample_key,
                            samples: CachedCurveSamples::Polylines { polylines, evals },
                        },
                    );
                } else if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { evals, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    debit_curve_evals(*evals, remaining_curve_evals)?;
                }
                if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { polylines, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    self.emit_sampled_branches(
                        node,
                        polylines,
                        style,
                        true,
                        tf,
                        params,
                        Some(&|p| WorldPoint::new(p, bound.eval(p))),
                        measurer,
                        items,
                        obstacles,
                        pending_labels,
                        hit_index,
                    )?;
                }
            }
            (
                NodeKind::ParametricPlot { style, .. },
                EvaluatedNode::Parametric {
                    x_expr,
                    y_expr,
                    var,
                    domain,
                },
            ) => {
                let bx = x_expr.bind_1(params, var);
                let by = y_expr.bind_1(params, var);
                let cache_hit = matches!(
                    curve_cache.get(&node.id),
                    Some(entry)
                        if entry.key == sample_key
                            && matches!(entry.samples, CachedCurveSamples::Polylines { .. })
                );
                if !cache_hit {
                    let out = sample_parametric_counted(
                        &|t| (bx.eval(t), by.eval(t)),
                        *domain,
                        &sampler_cfg,
                        remaining_curve_evals.saturating_add(1),
                    );
                    let (polylines, evals) = consume_sample_output(out, remaining_curve_evals)?;
                    #[cfg(test)]
                    {
                        *curve_misses += 1;
                    }
                    curve_cache.insert(
                        node.id.clone(),
                        CachedCurveEntry {
                            key: sample_key,
                            samples: CachedCurveSamples::Polylines { polylines, evals },
                        },
                    );
                } else if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { evals, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    debit_curve_evals(*evals, remaining_curve_evals)?;
                }
                if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { polylines, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    self.emit_sampled_branches(
                        node,
                        polylines,
                        style,
                        true,
                        tf,
                        params,
                        Some(&|t| WorldPoint::new(bx.eval(t), by.eval(t))),
                        measurer,
                        items,
                        obstacles,
                        pending_labels,
                        hit_index,
                    )?;
                }
            }
            (
                NodeKind::PolarPlot { style, .. },
                EvaluatedNode::Polar {
                    r_expr,
                    var,
                    domain,
                },
            ) => {
                let br = r_expr.bind_1(params, var);
                let cache_hit = matches!(
                    curve_cache.get(&node.id),
                    Some(entry)
                        if entry.key == sample_key
                            && matches!(entry.samples, CachedCurveSamples::Polylines { .. })
                );
                if !cache_hit {
                    let out = sample_polar_counted(
                        &|th| br.eval(th),
                        *domain,
                        &sampler_cfg,
                        remaining_curve_evals.saturating_add(1),
                    );
                    let (polylines, evals) = consume_sample_output(out, remaining_curve_evals)?;
                    #[cfg(test)]
                    {
                        *curve_misses += 1;
                    }
                    curve_cache.insert(
                        node.id.clone(),
                        CachedCurveEntry {
                            key: sample_key,
                            samples: CachedCurveSamples::Polylines { polylines, evals },
                        },
                    );
                } else if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { evals, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    debit_curve_evals(*evals, remaining_curve_evals)?;
                }
                if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { polylines, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    self.emit_sampled_branches(
                        node,
                        polylines,
                        style,
                        true,
                        tf,
                        params,
                        Some(&|th| {
                            let r = br.eval(th);
                            WorldPoint::new(r * th.cos(), r * th.sin())
                        }),
                        measurer,
                        items,
                        obstacles,
                        pending_labels,
                        hit_index,
                    )?;
                }
            }
            (NodeKind::ImplicitPlot { style, .. }, EvaluatedNode::Implicit(expr)) => {
                let cache_hit = matches!(
                    curve_cache.get(&node.id),
                    Some(entry)
                        if entry.key == sample_key
                            && matches!(entry.samples, CachedCurveSamples::Polylines { .. })
                );
                if !cache_hit {
                    let bound = expr.bind_2(params, "x", "y");
                    let polylines = sample_implicit_with_grad(
                        &|x, y| bound.eval(x, y),
                        &|x, y| bound.eval_grad(x, y),
                        tf.world_x_range,
                        tf.world_y_range,
                        96,
                        72,
                    );
                    #[cfg(test)]
                    {
                        *curve_misses += 1;
                    }
                    curve_cache.insert(
                        node.id.clone(),
                        CachedCurveEntry {
                            key: sample_key,
                            samples: CachedCurveSamples::Polylines {
                                polylines,
                                evals: 0,
                            },
                        },
                    );
                }
                if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { polylines, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    self.emit_sampled_branches(
                        node,
                        polylines,
                        style,
                        true,
                        tf,
                        params,
                        None,
                        measurer,
                        items,
                        obstacles,
                        pending_labels,
                        hit_index,
                    )?;
                }
            }
            (
                NodeKind::ContourPlot {
                    grid_x,
                    grid_y,
                    style,
                    ..
                },
                EvaluatedNode::Contour { expr, levels },
            ) => {
                let cache_hit = matches!(
                    curve_cache.get(&node.id),
                    Some(entry)
                        if entry.key == sample_key
                            && matches!(entry.samples, CachedCurveSamples::Polylines { .. })
                );
                if !cache_hit {
                    let bound = expr.bind_2(params, "x", "y");
                    let contoured = sample_contours_with_grad(
                        &|x, y| bound.eval(x, y),
                        &|x, y| bound.eval_grad(x, y),
                        levels,
                        tf.world_x_range,
                        tf.world_y_range,
                        *grid_x,
                        *grid_y,
                    );
                    let mut polylines: Vec<Vec<SamplePoint>> = Vec::new();
                    for (_level, branches) in contoured {
                        polylines.extend(branches);
                    }
                    #[cfg(test)]
                    {
                        *curve_misses += 1;
                    }
                    curve_cache.insert(
                        node.id.clone(),
                        CachedCurveEntry {
                            key: sample_key,
                            samples: CachedCurveSamples::Polylines {
                                polylines,
                                evals: 0,
                            },
                        },
                    );
                }
                if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Polylines { polylines, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    self.emit_sampled_branches(
                        node,
                        polylines,
                        style,
                        true,
                        tf,
                        params,
                        None,
                        measurer,
                        items,
                        obstacles,
                        pending_labels,
                        hit_index,
                    )?;
                }
            }
            (
                NodeKind::OdeCurve {
                    arrow_end,
                    arrow_size_px,
                    style,
                    ..
                },
                EvaluatedNode::OdeCurve { points },
            ) => {
                let branch: Vec<SamplePoint> = points
                    .iter()
                    .filter(|p| p.x.is_finite() && p.y.is_finite())
                    .map(|p| SamplePoint { x: p.x, y: p.y })
                    .collect();
                if branch.len() >= 2 {
                    self.emit_sampled_branches(
                        node,
                        std::slice::from_ref(&branch),
                        style,
                        true,
                        tf,
                        params,
                        None,
                        measurer,
                        items,
                        obstacles,
                        pending_labels,
                        hit_index,
                    )?;
                    if *arrow_end {
                        let n = branch.len();
                        let sb =
                            tf.world_to_screen(WorldPoint::new(branch[n - 1].x, branch[n - 1].y));
                        let sa =
                            tf.world_to_screen(WorldPoint::new(branch[n - 2].x, branch[n - 2].y));
                        let pr = tf.plot_rect;
                        if sa.x.is_finite()
                            && sa.y.is_finite()
                            && sb.x.is_finite()
                            && sb.y.is_finite()
                            && sb.x >= pr.x - 0.5
                            && sb.x <= pr.right() + 0.5
                            && sb.y >= pr.y - 0.5
                            && sb.y <= pr.bottom() + 0.5
                        {
                            let dx = sb.x - sa.x;
                            let dy = sb.y - sa.y;
                            let len = dx.hypot(dy);
                            if len > 1e-4 {
                                items.push(DisplayItem::ArrowHead {
                                    source: Some(node.id.clone()),
                                    tip: sb,
                                    dir: [dx / len, dy / len],
                                    size_px: *arrow_size_px,
                                    color: style.color.clone(),
                                    opacity: style.opacity,
                                    label_bound: false,
                                });
                            }
                        }
                    }
                }
            }
            (
                NodeKind::Band {
                    border: Some(style),
                    ..
                },
                EvaluatedNode::Band { horizontal, lo, hi },
            ) => {
                for bound in [*lo, *hi] {
                    let (pa, pb) = if *horizontal {
                        (
                            WorldPoint::new(tf.world_x_range[0], bound),
                            WorldPoint::new(tf.world_x_range[1], bound),
                        )
                    } else {
                        (
                            WorldPoint::new(bound, tf.world_y_range[0]),
                            WorldPoint::new(bound, tf.world_y_range[1]),
                        )
                    };
                    let sa = tf.world_to_screen(pa);
                    let sb = tf.world_to_screen(pb);
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: vec![
                            PathCommand::MoveTo { x: sa.x, y: sa.y },
                            PathCommand::LineTo { x: sb.x, y: sb.y },
                        ],
                        stroke: StrokePaint::from(style),
                        clipped: true,
                        label_bound: false,
                    });
                }
            }
            (
                NodeKind::TangentLine { style, .. }
                | NodeKind::Asymptote { style, .. }
                | NodeKind::Line { style, .. }
                | NodeKind::Segment { style, .. },
                eval_line,
            ) => {
                let clipped = matches!(
                    node.kind,
                    NodeKind::TangentLine { .. }
                        | NodeKind::Asymptote { .. }
                        | NodeKind::Line { .. }
                );
                let seg = match eval_line {
                    EvaluatedNode::Segment(a, b) => Some([*a, *b]),
                    EvaluatedNode::Asymptote(line) => clip_line_to_rect(
                        *line,
                        tf.world_x_range[0],
                        tf.world_x_range[1],
                        tf.world_y_range[0],
                        tf.world_y_range[1],
                    ),
                    EvaluatedNode::Line { line, ray_origin } => match ray_origin {
                        Some(orig) => clip_ray_to_rect(
                            *orig,
                            line.dir,
                            tf.world_x_range[0],
                            tf.world_x_range[1],
                            tf.world_y_range[0],
                            tf.world_y_range[1],
                        ),
                        None => clip_line_to_rect(
                            *line,
                            tf.world_x_range[0],
                            tf.world_x_range[1],
                            tf.world_y_range[0],
                            tf.world_y_range[1],
                        ),
                    },
                    _ => None,
                };
                if let Some([pa, pb]) = seg {
                    let sa = tf.world_to_screen(pa);
                    let sb = tf.world_to_screen(pb);
                    if !sa.x.is_finite()
                        || !sa.y.is_finite()
                        || !sb.x.is_finite()
                        || !sb.y.is_finite()
                    {
                        return Ok(());
                    }
                    obstacles.add_polyline(&[sa, sb]);
                    hit_index.polylines.push((
                        node.id.clone(),
                        HitKind::Segment,
                        vec![(sa, pa), (sb, pb)],
                    ));
                    let (sa_draw, sb_draw) = if let NodeKind::Segment {
                        arrow_start,
                        arrow_end,
                        arrow_size_px,
                        ..
                    } = &node.kind
                    {
                        trim_segment_screen(
                            sa,
                            sb,
                            if *arrow_start {
                                *arrow_size_px * 0.62
                            } else {
                                0.0
                            },
                            if *arrow_end {
                                *arrow_size_px * 0.62
                            } else {
                                0.0
                            },
                        )
                    } else {
                        (sa, sb)
                    };
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: vec![
                            PathCommand::MoveTo {
                                x: sa_draw.x,
                                y: sa_draw.y,
                            },
                            PathCommand::LineTo {
                                x: sb_draw.x,
                                y: sb_draw.y,
                            },
                        ],
                        stroke: StrokePaint::from(style),
                        clipped,
                        label_bound: false,
                    });
                    if let NodeKind::Segment {
                        arrow_start,
                        arrow_end,
                        arrow_size_px,
                        ticks,
                        parallel_marks,
                        ..
                    } = &node.kind
                    {
                        let dx = sb.x - sa.x;
                        let dy = sb.y - sa.y;
                        let len = dx.hypot(dy);
                        if len > 1e-4 {
                            let dir = [dx / len, dy / len];
                            if *arrow_end {
                                items.push(DisplayItem::ArrowHead {
                                    source: Some(node.id.clone()),
                                    tip: sb,
                                    dir,
                                    size_px: *arrow_size_px,
                                    color: style.color.clone(),
                                    opacity: style.opacity,
                                    label_bound: false,
                                });
                            }
                            if *arrow_start {
                                items.push(DisplayItem::ArrowHead {
                                    source: Some(node.id.clone()),
                                    tip: sa,
                                    dir: [-dir[0], -dir[1]],
                                    size_px: *arrow_size_px,
                                    color: style.color.clone(),
                                    opacity: style.opacity,
                                    label_bound: false,
                                });
                            }
                            if (*ticks > 0 || *parallel_marks > 0) && len > 12.0 {
                                let ux = dir[0];
                                let uy = dir[1];
                                let nx = -uy;
                                let ny = ux;
                                let mid_x = 0.5 * (sa.x + sb.x);
                                let mid_y = 0.5 * (sa.y + sb.y);
                                let mark_stroke = StrokePaint {
                                    color: style.color.clone(),
                                    width: (style.width * 0.9).clamp(1.2, 2.0),
                                    dash: DashPattern::Solid,
                                    opacity: style.opacity,
                                };
                                let t_count = (*ticks).min(3) as usize;
                                let p_count = (*parallel_marks).min(2) as usize;
                                let t_spacing_base = 4.5;
                                let p_spacing_base = 5.0;
                                let t_half_span = if t_count > 1 {
                                    0.5 * (t_count - 1) as f64 * t_spacing_base
                                } else {
                                    0.0
                                };
                                let p_half_span = if p_count > 1 {
                                    0.5 * (p_count - 1) as f64 * p_spacing_base
                                } else {
                                    0.0
                                };
                                let raw_reach = if t_count > 0 && p_count > 0 {
                                    (6.0 + t_half_span).max(9.0 + p_half_span)
                                } else if t_count > 0 {
                                    t_half_span + 1.5
                                } else {
                                    p_half_span + 2.5
                                };
                                let avail_half = (0.5 * len - 3.5).max(1.0);
                                let fit = if raw_reach > avail_half {
                                    (avail_half / raw_reach).clamp(0.35, 1.0)
                                } else {
                                    1.0
                                };
                                if t_count > 0 {
                                    let shift = if p_count > 0 { -6.0 * fit } else { 0.0 };
                                    let spacing = t_spacing_base * fit;
                                    let half_h = 5.0 * fit.max(0.65);
                                    for i in 0..t_count {
                                        let off = shift
                                            + (i as f64 - 0.5 * (t_count - 1) as f64) * spacing;
                                        let cx = mid_x + ux * off;
                                        let cy = mid_y + uy * off;
                                        items.push(DisplayItem::Path {
                                            source: Some(node.id.clone()),
                                            commands: vec![
                                                PathCommand::MoveTo {
                                                    x: cx - nx * half_h,
                                                    y: cy - ny * half_h,
                                                },
                                                PathCommand::LineTo {
                                                    x: cx + nx * half_h,
                                                    y: cy + ny * half_h,
                                                },
                                            ],
                                            stroke: mark_stroke.clone(),
                                            clipped,
                                            label_bound: false,
                                        });
                                    }
                                }
                                if p_count > 0 {
                                    let shift = if t_count > 0 { 7.0 * fit } else { 0.0 };
                                    let spacing = p_spacing_base * fit;
                                    let wing_back = 4.8 * fit.max(0.65);
                                    let wing_side = 3.8 * fit.max(0.65);
                                    for i in 0..p_count {
                                        let off = shift
                                            + (i as f64 - 0.5 * (p_count - 1) as f64) * spacing
                                            + 2.0 * fit;
                                        let tip_x = mid_x + ux * off;
                                        let tip_y = mid_y + uy * off;
                                        let lx = tip_x - ux * wing_back + nx * wing_side;
                                        let ly = tip_y - uy * wing_back + ny * wing_side;
                                        let rx = tip_x - ux * wing_back - nx * wing_side;
                                        let ry = tip_y - uy * wing_back - ny * wing_side;
                                        items.push(DisplayItem::Path {
                                            source: Some(node.id.clone()),
                                            commands: vec![
                                                PathCommand::MoveTo { x: lx, y: ly },
                                                PathCommand::LineTo { x: tip_x, y: tip_y },
                                                PathCommand::LineTo { x: rx, y: ry },
                                            ],
                                            stroke: mark_stroke.clone(),
                                            clipped,
                                            label_bound: false,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if let Some(lbl) = &node.label {
                        let (t, alt_ts) = if let Some(p_expr) = &lbl.param {
                            (
                                self.eval_expr_or_num(node.id.as_str(), p_expr, params)?
                                    .clamp(0.0, 1.0),
                                Vec::new(),
                            )
                        } else {
                            match node.kind {
                                NodeKind::Asymptote { .. } => (0.84, vec![0.16, 0.5]),
                                _ => (0.5, vec![0.35, 0.65]),
                            }
                        };
                        let anchor =
                            ScreenPoint::new(sa.x + t * (sb.x - sa.x), sa.y + t * (sb.y - sa.y));
                        let alt_anchors: Vec<ScreenPoint> = alt_ts
                            .into_iter()
                            .map(|at| {
                                ScreenPoint::new(
                                    sa.x + at * (sb.x - sa.x),
                                    sa.y + at * (sb.y - sa.y),
                                )
                            })
                            .collect();
                        let mut resolved_lbl = lbl.clone();
                        let dx = sb.x - sa.x;
                        let dy = sb.y - sa.y;
                        let seg_len = dx.hypot(dy);
                        if seg_len > 1e-4
                            && let LabelPlacement::Auto { prefer, .. } = &mut resolved_lbl.placement
                            && prefer.is_none()
                        {
                            let mut nx = -dy / seg_len;
                            let mut ny = dx / seg_len;
                            if ny > 1e-6 || (ny.abs() <= 1e-6 && nx < 0.0) {
                                nx = -nx;
                                ny = -ny;
                            }
                            *prefer = Some(direction_from_vec(nx, ny));
                        }
                        self.queue_node_label_with_alts(
                            &node.id,
                            &resolved_lbl,
                            anchor,
                            alt_anchors,
                            LabelPriority::CurveOrRegion,
                            false,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
            }
            (NodeKind::Polygon { stroke, .. }, EvaluatedNode::Polygon(pts_w)) => {
                let pts: Vec<ScreenPoint> = pts_w.iter().map(|p| tf.world_to_screen(*p)).collect();
                if let Some(style) = stroke {
                    obstacles.add_polyline(&pts);
                    if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
                        obstacles.add_polyline(&[*last, *first]);
                    }
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: polyline_to_closed_path(&pts),
                        stroke: StrokePaint::from(style),
                        clipped: false,
                        label_bound: false,
                    });
                }
                if let Some(lbl) = &node.label
                    && !pts.is_empty()
                {
                    let n = pts.len() as f64;
                    let cx = pts.iter().map(|p| p.x).sum::<f64>() / n;
                    let cy = pts.iter().map(|p| p.y).sum::<f64>() / n;
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        ScreenPoint::new(cx, cy),
                        LabelPriority::CurveOrRegion,
                        true,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (NodeKind::Circle { style, .. }, EvaluatedNode::Circle(c)) => {
                let pts = sample_circle_screen(c, tf);
                obstacles.add_polyline(&pts);
                items.push(DisplayItem::Path {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&pts),
                    stroke: StrokePaint::from(style),
                    clipped: false,
                    label_bound: false,
                });
                if let Some(lbl) = &node.label {
                    let p_w = WorldPoint::new(
                        c.center.x + c.radius * std::f64::consts::FRAC_PI_4.cos(),
                        c.center.y + c.radius * std::f64::consts::FRAC_PI_4.sin(),
                    );
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        tf.world_to_screen(p_w),
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::Arc {
                    arrow_start,
                    arrow_end,
                    arrow_size_px,
                    style,
                    ..
                },
                EvaluatedNode::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                },
            ) => {
                let steps = 48usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    let ang = start_angle + t * (end_angle - start_angle);
                    pts.push(tf.world_to_screen(WorldPoint::new(
                        center.x + radius * ang.cos(),
                        center.y + radius * ang.sin(),
                    )));
                }
                obstacles.add_polyline(&pts);
                let mut draw_pts = pts.clone();
                let n = draw_pts.len();
                if n >= 2 {
                    let s_start = pts[0];
                    let s_next = pts[1];
                    let ds_len = (s_start.x - s_next.x).hypot(s_start.y - s_next.y);
                    let e_prev = pts[n - 2];
                    let e_end = pts[n - 1];
                    let de_len = (e_end.x - e_prev.x).hypot(e_end.y - e_prev.y);
                    if *arrow_start && ds_len > 1e-4 {
                        let dir = [
                            (s_start.x - s_next.x) / ds_len,
                            (s_start.y - s_next.y) / ds_len,
                        ];
                        let (trimmed_a, _) = trim_segment_screen(
                            draw_pts[0],
                            draw_pts[1],
                            *arrow_size_px * 0.55,
                            0.0,
                        );
                        draw_pts[0] = trimmed_a;
                        items.push(DisplayItem::ArrowHead {
                            source: Some(node.id.clone()),
                            tip: s_start,
                            dir,
                            size_px: *arrow_size_px,
                            color: style.color.clone(),
                            opacity: style.opacity,
                            label_bound: false,
                        });
                    }
                    if *arrow_end && de_len > 1e-4 {
                        let dir = [(e_end.x - e_prev.x) / de_len, (e_end.y - e_prev.y) / de_len];
                        let (_, trimmed_b) = trim_segment_screen(
                            draw_pts[n - 2],
                            draw_pts[n - 1],
                            0.0,
                            *arrow_size_px * 0.55,
                        );
                        draw_pts[n - 1] = trimmed_b;
                        items.push(DisplayItem::ArrowHead {
                            source: Some(node.id.clone()),
                            tip: e_end,
                            dir,
                            size_px: *arrow_size_px,
                            color: style.color.clone(),
                            opacity: style.opacity,
                            label_bound: false,
                        });
                    }
                }
                items.push(DisplayItem::Path {
                    source: Some(node.id.clone()),
                    commands: polyline_to_open_path(&draw_pts),
                    stroke: StrokePaint::from(style),
                    clipped: false,
                    label_bound: false,
                });
                if let Some(lbl) = &node.label {
                    let frac = if let Some(p_expr) = &lbl.param {
                        self.eval_expr_or_num(node.id.as_str(), p_expr, params)?
                            .clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let pt_at = |u: f64| {
                        let ang = start_angle + u * (end_angle - start_angle);
                        tf.world_to_screen(WorldPoint::new(
                            center.x + radius * ang.cos(),
                            center.y + radius * ang.sin(),
                        ))
                    };
                    let anchor = pt_at(frac);
                    let alts = if lbl.param.is_some() {
                        Vec::new()
                    } else {
                        vec![pt_at(0.35), pt_at(0.65)]
                    };
                    let mut resolved_lbl = lbl.clone();
                    let s_center = tf.world_to_screen(*center);
                    let rdx = anchor.x - s_center.x;
                    let rdy = anchor.y - s_center.y;
                    if rdx.hypot(rdy) > 1e-4
                        && let LabelPlacement::Auto { prefer, .. } = &mut resolved_lbl.placement
                        && prefer.is_none()
                    {
                        *prefer = Some(direction_from_vec(rdx, rdy));
                    }
                    self.queue_node_label_with_alts(
                        &node.id,
                        &resolved_lbl,
                        anchor,
                        alts,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::Ellipse { style, .. },
                EvaluatedNode::Ellipse {
                    center,
                    rx,
                    ry,
                    rotation,
                },
            ) => {
                let pts = sample_ellipse_screen(*center, *rx, *ry, *rotation, tf);
                obstacles.add_polyline(&pts);
                items.push(DisplayItem::Path {
                    source: Some(node.id.clone()),
                    commands: polyline_to_closed_path(&pts),
                    stroke: StrokePaint::from(style),
                    clipped: false,
                    label_bound: false,
                });
                if let Some(lbl) = &node.label {
                    let pt_at = |t: f64| {
                        let lx = rx * t.cos();
                        let ly = ry * t.sin();
                        let (s, c) = rotation.sin_cos();
                        tf.world_to_screen(WorldPoint::new(
                            center.x + lx * c - ly * s,
                            center.y + lx * s + ly * c,
                        ))
                    };
                    let (anchor, alts) = if let Some(p_expr) = &lbl.param {
                        let t = self.eval_expr_or_num(node.id.as_str(), p_expr, params)?;
                        (pt_at(t), Vec::new())
                    } else {
                        let frac = std::f64::consts::FRAC_PI_4;
                        (
                            pt_at(frac),
                            vec![
                                pt_at(3.0 * std::f64::consts::FRAC_PI_4),
                                pt_at(5.0 * std::f64::consts::FRAC_PI_4),
                                pt_at(7.0 * std::f64::consts::FRAC_PI_4),
                            ],
                        )
                    };
                    let mut resolved_lbl = lbl.clone();
                    let s_center = tf.world_to_screen(*center);
                    let rdx = anchor.x - s_center.x;
                    let rdy = anchor.y - s_center.y;
                    if rdx.hypot(rdy) > 1e-4
                        && let LabelPlacement::Auto { prefer, .. } = &mut resolved_lbl.placement
                        && prefer.is_none()
                    {
                        *prefer = Some(direction_from_vec(rdx, rdy));
                    }
                    self.queue_node_label_with_alts(
                        &node.id,
                        &resolved_lbl,
                        anchor,
                        alts,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::AngleMark {
                    a,
                    vertex,
                    b,
                    mark,
                    style,
                    fill,
                },
                _,
            ) => {
                let sa = tf.world_to_screen(self.require_point(node.id.as_str(), a)?);
                let sv = tf.world_to_screen(self.require_point(node.id.as_str(), vertex)?);
                let sb = tf.world_to_screen(self.require_point(node.id.as_str(), b)?);
                match mark {
                    AngleMarkKind::RightAngle { size_px } => {
                        if let Some(pts) = right_angle_square_screen(sa, sv, sb, *size_px) {
                            if let Some(f) = fill {
                                let sector = vec![sv, pts[0], pts[1], pts[2]];
                                items.push(DisplayItem::Fill {
                                    source: Some(node.id.clone()),
                                    commands: polyline_to_closed_path(&sector),
                                    fill: FillPaint::from(f),
                                    clipped: false,
                                });
                            }
                            obstacles.add_polyline(&pts);
                            items.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: polyline_to_open_path(&pts),
                                stroke: StrokePaint::from(style),
                                clipped: false,
                                label_bound: false,
                            });
                        }
                    }
                    AngleMarkKind::Arc { radius_px, count } => {
                        for k in 0..(*count).max(1) {
                            let r = radius_px + k as f64 * 4.5;
                            if let Some((pts, bisector)) = angle_arc_screen(sa, sv, sb, r) {
                                if k == 0
                                    && let Some(f) = fill
                                {
                                    let mut sector = vec![sv];
                                    sector.extend_from_slice(&pts);
                                    items.push(DisplayItem::Fill {
                                        source: Some(node.id.clone()),
                                        commands: polyline_to_closed_path(&sector),
                                        fill: FillPaint::from(f),
                                        clipped: false,
                                    });
                                }
                                obstacles.add_polyline(&pts);
                                items.push(DisplayItem::Path {
                                    source: Some(node.id.clone()),
                                    commands: polyline_to_open_path(&pts),
                                    stroke: StrokePaint::from(style),
                                    clipped: false,
                                    label_bound: false,
                                });
                                if k == 0
                                    && let Some(lbl) = &node.label
                                {
                                    let anchor = ScreenPoint::new(
                                        sv.x + bisector[0] * (radius_px + 13.0),
                                        sv.y + bisector[1] * (radius_px + 13.0),
                                    );
                                    self.queue_node_label(
                                        &node.id,
                                        lbl,
                                        anchor,
                                        LabelPriority::Angle,
                                        true,
                                        measurer,
                                        pending_labels,
                                    )?;
                                }
                            }
                        }
                    }
                }
            }
            (
                NodeKind::Brace {
                    side,
                    amplitude_px,
                    offset_px,
                    style,
                    ..
                },
                EvaluatedNode::Brace { a, b },
            ) => {
                let sa = tf.world_to_screen(*a);
                let sb = tf.world_to_screen(*b);
                let dx = sb.x - sa.x;
                let dy = sb.y - sa.y;
                let len = dx.hypot(dy);
                if len >= 2.0 {
                    let ux = dx / len;
                    let uy = dy / len;
                    let (nx, ny) = match side {
                        BraceSide::Left => (uy, -ux),
                        BraceSide::Right => (-uy, ux),
                    };
                    let off = *offset_px;
                    let amp = *amplitude_px;
                    let h = amp * 0.55;
                    let shoulder_span = len * 0.12;

                    let pt = |t_len: f64, n_off: f64| -> ScreenPoint {
                        ScreenPoint::new(
                            sa.x + ux * t_len + nx * n_off,
                            sa.y + uy * t_len + ny * n_off,
                        )
                    };

                    let p0 = pt(0.0, off);
                    let p1 = pt(len * 0.25, off + amp * 0.5);
                    let p2 = pt(len * 0.5, off + amp);
                    let p3 = pt(len * 0.75, off + amp * 0.5);
                    let p4 = pt(len, off);

                    let commands = vec![
                        PathCommand::MoveTo { x: p0.x, y: p0.y },
                        PathCommand::CubicTo {
                            c1x: p0.x + nx * h,
                            c1y: p0.y + ny * h,
                            c2x: p1.x - ux * shoulder_span,
                            c2y: p1.y - uy * shoulder_span,
                            x: p1.x,
                            y: p1.y,
                        },
                        PathCommand::CubicTo {
                            c1x: p1.x + ux * shoulder_span,
                            c1y: p1.y + uy * shoulder_span,
                            c2x: p2.x - nx * h,
                            c2y: p2.y - ny * h,
                            x: p2.x,
                            y: p2.y,
                        },
                        PathCommand::CubicTo {
                            c1x: p2.x - nx * h,
                            c1y: p2.y - ny * h,
                            c2x: p3.x - ux * shoulder_span,
                            c2y: p3.y - uy * shoulder_span,
                            x: p3.x,
                            y: p3.y,
                        },
                        PathCommand::CubicTo {
                            c1x: p3.x + ux * shoulder_span,
                            c1y: p3.y + uy * shoulder_span,
                            c2x: p4.x + nx * h,
                            c2y: p4.y + ny * h,
                            x: p4.x,
                            y: p4.y,
                        },
                    ];
                    obstacles.add_polyline(&[p0, p1, p2, p3, p4]);
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands,
                        stroke: StrokePaint::from(style),
                        clipped: false,
                        label_bound: false,
                    });
                    if let Some(lbl) = &node.label {
                        let prefer = direction_from_vec(nx, ny);
                        let mut lbl_adj = lbl.clone();
                        if let LabelPlacement::Auto {
                            prefer: None,
                            offset_px: loff,
                        } = lbl_adj.placement
                        {
                            lbl_adj.placement = LabelPlacement::Auto {
                                prefer: Some(prefer),
                                offset_px: loff,
                            };
                        }
                        self.queue_node_label(
                            &node.id,
                            &lbl_adj,
                            p2,
                            LabelPriority::CurveOrRegion,
                            false,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
            }
            (
                NodeKind::PiecewisePlot {
                    show_endpoints,
                    style,
                    ..
                },
                EvaluatedNode::Piecewise { var, branches },
            ) => {
                let cache_hit = matches!(
                    curve_cache.get(&node.id),
                    Some(entry)
                        if entry.key == sample_key
                            && matches!(entry.samples, CachedCurveSamples::Piecewise { .. })
                );
                if !cache_hit {
                    let mut branch_polylines = Vec::with_capacity(branches.len());
                    let mut total_evals = 0usize;
                    for br in branches {
                        let x0 = br.domain[0].max(tf.world_x_range[0]);
                        let x1 = br.domain[1].min(tf.world_x_range[1]);
                        if x1 > x0 + 1e-12 {
                            let bound = br.expr.bind_1(params, var);
                            let out = sample_cartesian_branch(
                                &|x| bound.eval(x),
                                [x0, x1],
                                tf,
                                &sampler_cfg,
                                remaining_curve_evals.saturating_add(1),
                            );
                            let (sampled, evals) =
                                consume_sample_output(out, remaining_curve_evals)?;
                            total_evals = total_evals.saturating_add(evals);
                            branch_polylines.push(sampled);
                        } else {
                            branch_polylines.push(Vec::new());
                        }
                    }
                    #[cfg(test)]
                    {
                        *curve_misses += 1;
                    }
                    curve_cache.insert(
                        node.id.clone(),
                        CachedCurveEntry {
                            key: sample_key,
                            samples: CachedCurveSamples::Piecewise {
                                branch_polylines,
                                evals: total_evals,
                            },
                        },
                    );
                } else if let Some(CachedCurveEntry {
                    samples: CachedCurveSamples::Piecewise { evals, .. },
                    ..
                }) = curve_cache.get(&node.id)
                {
                    debit_curve_evals(*evals, remaining_curve_evals)?;
                }

                let cached_branches = match curve_cache.get(&node.id) {
                    Some(CachedCurveEntry {
                        samples:
                            CachedCurveSamples::Piecewise {
                                branch_polylines, ..
                            },
                        ..
                    }) => branch_polylines.as_slice(),
                    _ => &[],
                };

                let mut longest_screen: Option<Vec<ScreenPoint>> = None;
                for (idx, br) in branches.iter().enumerate() {
                    if let Some(sampled) = cached_branches.get(idx) {
                        for sub in sampled {
                            if sub.len() < 2 {
                                continue;
                            }
                            let pts_s: Vec<ScreenPoint> = sub
                                .iter()
                                .map(|p| tf.world_to_screen(WorldPoint::new(p.x, p.y)))
                                .collect();
                            let hit_pts: Vec<(ScreenPoint, WorldPoint)> = sub
                                .iter()
                                .zip(pts_s.iter())
                                .map(|(w, s)| (*s, WorldPoint::new(w.x, w.y)))
                                .collect();
                            obstacles.add_polyline(&pts_s);
                            hit_index
                                .polylines
                                .push((node.id.clone(), HitKind::Curve, hit_pts));
                            items.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: polyline_to_open_path(&pts_s),
                                stroke: StrokePaint::from(style),
                                clipped: true,
                                label_bound: false,
                            });
                            if longest_screen
                                .as_ref()
                                .is_none_or(|best| pts_s.len() > best.len())
                            {
                                longest_screen = Some(pts_s);
                            }
                        }
                    }

                    if *show_endpoints {
                        let d0 = br.domain[0];
                        let d1 = br.domain[1];
                        let y0 = br.expr.eval_with_var(params, var, d0);
                        let y1 = br.expr.eval_with_var(params, var, d1);

                        if d0 >= tf.world_x_range[0] - 1e-9
                            && d0 <= tf.world_x_range[1] + 1e-9
                            && y0.is_finite()
                            && y0 >= tf.world_y_range[0] - 1e-9
                            && y0 <= tf.world_y_range[1] + 1e-9
                        {
                            let suppress_left = idx > 0 && {
                                let prev = &branches[idx - 1];
                                let prev_y1 = prev.expr.eval_with_var(params, var, prev.domain[1]);
                                (prev.domain[1] - d0).abs() < 1e-6
                                    && prev_y1.is_finite()
                                    && (prev_y1 - y0).abs() < 1e-4
                            };
                            if !suppress_left {
                                emit_piecewise_dot(
                                    &node.id,
                                    tf.world_to_screen(WorldPoint::new(d0, y0)),
                                    br.left_closed,
                                    style,
                                    items,
                                    obstacles,
                                );
                            }
                        }

                        if d1 >= tf.world_x_range[0] - 1e-9
                            && d1 <= tf.world_x_range[1] + 1e-9
                            && y1.is_finite()
                            && y1 >= tf.world_y_range[0] - 1e-9
                            && y1 <= tf.world_y_range[1] + 1e-9
                        {
                            let (skip_right, force_hollow) = if idx + 1 < branches.len() {
                                let next = &branches[idx + 1];
                                let next_y0 = next.expr.eval_with_var(params, var, next.domain[0]);
                                if (d1 - next.domain[0]).abs() < 1e-6
                                    && next_y0.is_finite()
                                    && (y1 - next_y0).abs() < 1e-4
                                {
                                    (
                                        br.right_closed || next.left_closed,
                                        !br.right_closed && !next.left_closed,
                                    )
                                } else {
                                    (false, false)
                                }
                            } else {
                                (false, false)
                            };
                            if !skip_right {
                                emit_piecewise_dot(
                                    &node.id,
                                    tf.world_to_screen(WorldPoint::new(d1, y1)),
                                    if force_hollow { false } else { br.right_closed },
                                    style,
                                    items,
                                    obstacles,
                                );
                            }
                        }
                    }
                }

                if let Some(lbl) = &node.label
                    && let Some(pts) = longest_screen
                {
                    let (anchor, alt_anchors) = pick_visible_anchor_candidates(&pts, tf);
                    self.queue_node_label_with_alts(
                        &node.id,
                        lbl,
                        anchor,
                        alt_anchors,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::Interval { style, .. },
                EvaluatedNode::Interval {
                    lo,
                    hi,
                    left_closed,
                    right_closed,
                    level,
                },
            ) => {
                let axis_y = 0.0_f64.clamp(tf.world_y_range[0], tf.world_y_range[1]);
                let x0 = lo.unwrap_or(tf.world_x_range[0]).max(tf.world_x_range[0]);
                let x1 = hi.unwrap_or(tf.world_x_range[1]).min(tf.world_x_range[1]);
                let p_bl = tf.world_to_screen(WorldPoint::new(x0, axis_y));
                let p_br = tf.world_to_screen(WorldPoint::new(x1, axis_y));
                let p_tl = tf.world_to_screen(WorldPoint::new(x0, axis_y + level));
                let p_tr = tf.world_to_screen(WorldPoint::new(x1, axis_y + level));

                let tl_draw = if lo.is_none() && p_tr.x - p_tl.x > 8.0 {
                    ScreenPoint::new(p_tl.x + 6.5 * 0.62, p_tl.y)
                } else {
                    p_tl
                };
                let tr_draw = if hi.is_none() && p_tr.x - p_tl.x > 8.0 {
                    ScreenPoint::new(p_tr.x - 6.5 * 0.62, p_tr.y)
                } else {
                    p_tr
                };

                let mut cmds = Vec::new();
                if lo.is_some() {
                    cmds.push(PathCommand::MoveTo {
                        x: p_bl.x,
                        y: p_bl.y,
                    });
                    cmds.push(PathCommand::LineTo {
                        x: tl_draw.x,
                        y: tl_draw.y,
                    });
                } else {
                    cmds.push(PathCommand::MoveTo {
                        x: tl_draw.x,
                        y: tl_draw.y,
                    });
                    items.push(DisplayItem::ArrowHead {
                        source: Some(node.id.clone()),
                        tip: p_tl,
                        dir: [-1.0, 0.0],
                        size_px: 6.5,
                        color: style.color.clone(),
                        opacity: style.opacity,
                        label_bound: false,
                    });
                }
                cmds.push(PathCommand::LineTo {
                    x: tr_draw.x,
                    y: tr_draw.y,
                });
                if hi.is_some() {
                    cmds.push(PathCommand::LineTo {
                        x: p_br.x,
                        y: p_br.y,
                    });
                } else {
                    items.push(DisplayItem::ArrowHead {
                        source: Some(node.id.clone()),
                        tip: p_tr,
                        dir: [1.0, 0.0],
                        size_px: 6.5,
                        color: style.color.clone(),
                        opacity: style.opacity,
                        label_bound: false,
                    });
                }

                obstacles.add_polyline(&[p_tl, p_tr]);
                items.push(DisplayItem::Path {
                    source: Some(node.id.clone()),
                    commands: cmds,
                    stroke: StrokePaint::from(style),
                    clipped: true,
                    label_bound: false,
                });

                if lo.is_some() {
                    emit_piecewise_dot(&node.id, p_bl, *left_closed, style, items, obstacles);
                }
                if hi.is_some() {
                    emit_piecewise_dot(&node.id, p_br, *right_closed, style, items, obstacles);
                }

                if let Some(lbl) = &node.label {
                    let mid = ScreenPoint::new(0.5 * (p_tl.x + p_tr.x), p_tl.y);
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        mid,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::InequalityRegion { border, .. },
                EvaluatedNode::InequalityRegion { polygons, centroid },
            ) => {
                if let Some(b_style) = border {
                    for poly in polygons {
                        if poly.len() >= 3 {
                            let pts: Vec<ScreenPoint> =
                                poly.iter().map(|p| tf.world_to_screen(*p)).collect();
                            obstacles.add_polyline(&pts);
                            items.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: polyline_to_closed_path(&pts),
                                stroke: StrokePaint::from(b_style),
                                clipped: true,
                                label_bound: false,
                            });
                        }
                    }
                }
                if let Some(lbl) = &node.label
                    && !polygons.is_empty()
                {
                    let sp = tf.world_to_screen(*centroid);
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        sp,
                        LabelPriority::CurveOrRegion,
                        true,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::SlopeField { style, .. },
                EvaluatedNode::SlopeField {
                    dy_dx_expr,
                    grid_x,
                    grid_y,
                    length_factor,
                },
            ) => {
                let [x0, x1] = tf.world_x_range;
                let [y0, y1] = tf.world_y_range;
                let cell_w_w = (x1 - x0) / *grid_x as f64;
                let cell_h_w = (y1 - y0) / *grid_y as f64;
                let cell_px = (cell_w_w * tf.scale_x).min(cell_h_w * tf.scale_y);
                let half = 0.5 * cell_px * length_factor;
                let bound = dy_dx_expr.bind_2(params, "x", "y");
                let mut cmds = Vec::new();
                for j in 0..*grid_y {
                    let y = y0 + (j as f64 + 0.5) * cell_h_w;
                    for i in 0..*grid_x {
                        let x = x0 + (i as f64 + 0.5) * cell_w_w;
                        let m = bound.eval(x, y);
                        if !m.is_finite() {
                            continue;
                        }
                        let sx = tf.scale_x;
                        let sy = -m * tf.scale_y;
                        let l = sx.hypot(sy);
                        if l < 1e-9 {
                            continue;
                        }
                        let ux = sx / l;
                        let uy = sy / l;
                        let c = tf.world_to_screen(WorldPoint::new(x, y));
                        cmds.push(PathCommand::MoveTo {
                            x: c.x - ux * half,
                            y: c.y - uy * half,
                        });
                        cmds.push(PathCommand::LineTo {
                            x: c.x + ux * half,
                            y: c.y + uy * half,
                        });
                    }
                }
                if !cmds.is_empty() {
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: cmds,
                        stroke: StrokePaint::from(style),
                        clipped: true,
                        label_bound: false,
                    });
                }
            }
            (
                NodeKind::RiemannSum { stroke, .. },
                EvaluatedNode::RiemannSum { quads, centroid },
            ) => {
                if let Some(style) = stroke {
                    let mut cmds = Vec::new();
                    for q in quads {
                        let spts: Vec<ScreenPoint> =
                            q.iter().map(|p| tf.world_to_screen(*p)).collect();
                        obstacles.add_polyline(&spts);
                        cmds.extend(polyline_to_closed_path(&spts));
                    }
                    if !cmds.is_empty() {
                        items.push(DisplayItem::Path {
                            source: Some(node.id.clone()),
                            commands: cmds,
                            stroke: StrokePaint::from(style),
                            clipped: true,
                            label_bound: false,
                        });
                    }
                }
                if let Some(lbl) = &node.label {
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        tf.world_to_screen(*centroid),
                        LabelPriority::CurveOrRegion,
                        true,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::VectorField {
                    arrow_size_px,
                    style,
                    ..
                },
                EvaluatedNode::VectorField {
                    fx_expr,
                    fy_expr,
                    grid_x,
                    grid_y,
                    normalize,
                    scale,
                },
            ) => {
                let [x0, x1] = tf.world_x_range;
                let [y0, y1] = tf.world_y_range;
                let cell_w = (x1 - x0) / *grid_x as f64;
                let cell_h = (y1 - y0) / *grid_y as f64;
                let cell_px = (cell_w * tf.scale_x).min(cell_h * tf.scale_y);
                let max_px = cell_px * scale;
                let bfx = fx_expr.bind_2(params, "x", "y");
                let bfy = fy_expr.bind_2(params, "x", "y");
                let mut samples = Vec::with_capacity(grid_x * grid_y);
                let mut mags = Vec::with_capacity(grid_x * grid_y);
                for j in 0..*grid_y {
                    let y = y0 + (j as f64 + 0.5) * cell_h;
                    for i in 0..*grid_x {
                        let x = x0 + (i as f64 + 0.5) * cell_w;
                        let vx = bfx.eval(x, y);
                        let vy = bfy.eval(x, y);
                        if !vx.is_finite() || !vy.is_finite() {
                            continue;
                        }
                        let sx = vx * tf.scale_x;
                        let sy = -vy * tf.scale_y;
                        let mag = sx.hypot(sy);
                        if mag > 1e-9 {
                            samples.push((tf.world_to_screen(WorldPoint::new(x, y)), sx, sy, mag));
                            mags.push(mag);
                        }
                    }
                }
                if !samples.is_empty() {
                    let ref_mag = if *normalize {
                        1.0
                    } else {
                        mags.sort_by(|a, b| a.total_cmp(b));
                        let idx = ((mags.len() - 1) * 9) / 10;
                        mags[idx].max(1e-9)
                    };
                    let paint = StrokePaint::from(style);
                    for (c, sx, sy, mag) in samples {
                        let ux = sx / mag;
                        let uy = sy / mag;
                        let len_px = if *normalize {
                            max_px
                        } else {
                            let frac = (mag / ref_mag).clamp(0.0, 1.0);
                            max_px * (0.22 + 0.78 * frac)
                        };
                        if len_px < 0.75 {
                            continue;
                        }
                        let head_px = (*arrow_size_px).min((len_px * 0.65).max(2.0));
                        let start =
                            ScreenPoint::new(c.x - 0.5 * len_px * ux, c.y - 0.5 * len_px * uy);
                        let tip =
                            ScreenPoint::new(c.x + 0.5 * len_px * ux, c.y + 0.5 * len_px * uy);
                        let trim_px = (head_px * 0.62).min((len_px - 0.5).max(0.0));
                        let (_, end) = trim_segment_screen(start, tip, 0.0, trim_px);
                        items.push(DisplayItem::Path {
                            source: Some(node.id.clone()),
                            commands: vec![
                                PathCommand::MoveTo {
                                    x: start.x,
                                    y: start.y,
                                },
                                PathCommand::LineTo { x: end.x, y: end.y },
                            ],
                            stroke: paint.clone(),
                            clipped: true,
                            label_bound: false,
                        });
                        items.push(DisplayItem::ArrowHead {
                            source: Some(node.id.clone()),
                            tip,
                            dir: [ux, uy],
                            size_px: head_px,
                            color: style.color.clone(),
                            opacity: style.opacity,
                            label_bound: false,
                        });
                    }
                }
            }
            (
                NodeKind::ScanArrow {
                    arrow_size_px,
                    show_endpoints,
                    style,
                    ..
                },
                EvaluatedNode::ScanArrow { segments },
            ) => {
                for (wa, wb) in segments {
                    let sa = tf.world_to_screen(*wa);
                    let sb = tf.world_to_screen(*wb);
                    let (_, sb_draw) = trim_segment_screen(sa, sb, 0.0, *arrow_size_px * 0.62);
                    obstacles.add_polyline(&[sa, sb]);
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: vec![
                            PathCommand::MoveTo { x: sa.x, y: sa.y },
                            PathCommand::LineTo {
                                x: sb_draw.x,
                                y: sb_draw.y,
                            },
                        ],
                        stroke: StrokePaint::from(style),
                        clipped: true,
                        label_bound: false,
                    });
                    let dx = sb.x - sa.x;
                    let dy = sb.y - sa.y;
                    let len = dx.hypot(dy);
                    if len > 1e-4 {
                        items.push(DisplayItem::ArrowHead {
                            source: Some(node.id.clone()),
                            tip: sb,
                            dir: [dx / len, dy / len],
                            size_px: *arrow_size_px,
                            color: style.color.clone(),
                            opacity: style.opacity,
                            label_bound: false,
                        });
                    }
                    if *show_endpoints {
                        for sp in [sa, sb] {
                            items.push(DisplayItem::PointMarker {
                                source: Some(node.id.clone()),
                                center: sp,
                                radius_px: 2.6,
                                shape: PointMarker::Solid,
                                fill: style.color.clone(),
                                stroke: None,
                                opacity: 1.0,
                            });
                        }
                    }
                }
                if let Some(lbl) = &node.label
                    && let Some(&(wa, wb)) = segments.first()
                {
                    let mid = tf
                        .world_to_screen(WorldPoint::new(0.5 * (wa.x + wb.x), 0.5 * (wa.y + wb.y)));
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        mid,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::AreaBetween { stroke, .. } | NodeKind::PolarArea { stroke, .. },
                EvaluatedNode::Area {
                    polygon_world,
                    centroid,
                },
            ) => {
                if let Some(s) = stroke
                    && polygon_world.len() >= 3
                {
                    let pts: Vec<ScreenPoint> = polygon_world
                        .iter()
                        .map(|p| tf.world_to_screen(*p))
                        .collect();
                    obstacles.add_polyline(&pts);
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: polyline_to_closed_path(&pts),
                        stroke: StrokePaint::from(s),
                        clipped: true,
                        label_bound: false,
                    });
                }
                if let Some(lbl) = &node.label {
                    let sp = tf.world_to_screen(*centroid);
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        sp,
                        LabelPriority::CurveOrRegion,
                        true,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::StemPlot {
                    dot_radius_px,
                    style,
                    ..
                },
                EvaluatedNode::StemPlot { points },
            ) => {
                let mut cmds = Vec::new();
                let mut max_y_pt: Option<ScreenPoint> = None;
                let mut max_y_val = f64::NEG_INFINITY;
                for wp in points {
                    let s0 = tf.world_to_screen(WorldPoint::new(wp.x, 0.0));
                    let s1 = tf.world_to_screen(*wp);
                    obstacles.add_polyline(&[s0, s1]);
                    obstacles.add_point(s1, *dot_radius_px);
                    cmds.push(PathCommand::MoveTo { x: s0.x, y: s0.y });
                    cmds.push(PathCommand::LineTo { x: s1.x, y: s1.y });
                    items.push(DisplayItem::PointMarker {
                        source: Some(node.id.clone()),
                        center: s1,
                        radius_px: *dot_radius_px,
                        shape: PointMarker::Solid,
                        fill: style.color.clone(),
                        stroke: None,
                        opacity: 1.0,
                    });
                    if wp.y > max_y_val {
                        max_y_val = wp.y;
                        max_y_pt = Some(s1);
                    }
                }
                if !cmds.is_empty() {
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: cmds,
                        stroke: StrokePaint::from(style),
                        clipped: true,
                        label_bound: false,
                    });
                }
                if let Some(lbl) = &node.label
                    && let Some(anchor) = max_y_pt
                {
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        anchor,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::StepPlot {
                    show_jumps, style, ..
                },
                EvaluatedNode::StepPlot { points, domain },
            ) if domain[1] > domain[0] + 1e-9 && !points.is_empty() => {
                let mut cmds = Vec::new();
                let mut jump_cmds = Vec::new();
                let mut prev_y = 0.0_f64;
                let mut prev_x = domain[0];
                let mut in_domain_anchor: Option<WorldPoint> = None;

                for wp in points {
                    if wp.x < domain[0] - 1e-9 {
                        prev_y = wp.y;
                        continue;
                    }
                    if wp.x > domain[1] + 1e-9 {
                        break;
                    }
                    if wp.x > prev_x + 1e-9 {
                        let s0 = tf.world_to_screen(WorldPoint::new(prev_x, prev_y));
                        let s1 = tf.world_to_screen(WorldPoint::new(wp.x, prev_y));
                        obstacles.add_polyline(&[s0, s1]);
                        cmds.push(PathCommand::MoveTo { x: s0.x, y: s0.y });
                        cmds.push(PathCommand::LineTo { x: s1.x, y: s1.y });
                    }
                    if (wp.y - prev_y).abs() > 1e-9 {
                        let s_open = tf.world_to_screen(WorldPoint::new(wp.x, prev_y));
                        let s_closed = tf.world_to_screen(*wp);
                        if *show_jumps {
                            jump_cmds.push(PathCommand::MoveTo {
                                x: s_open.x,
                                y: s_open.y,
                            });
                            jump_cmds.push(PathCommand::LineTo {
                                x: s_closed.x,
                                y: s_closed.y,
                            });
                        }
                        items.push(DisplayItem::PointMarker {
                            source: Some(node.id.clone()),
                            center: s_open,
                            radius_px: 3.0,
                            shape: PointMarker::Hollow,
                            fill: ColorSpec::Role(ColorRole::CanvasBg),
                            stroke: Some(StrokePaint::from(style)),
                            opacity: 1.0,
                        });
                        items.push(DisplayItem::PointMarker {
                            source: Some(node.id.clone()),
                            center: s_closed,
                            radius_px: 3.2,
                            shape: PointMarker::Solid,
                            fill: style.color.clone(),
                            stroke: None,
                            opacity: 1.0,
                        });
                    }
                    if in_domain_anchor.is_none() {
                        in_domain_anchor = Some(*wp);
                    }
                    prev_x = wp.x;
                    prev_y = wp.y;
                }
                if domain[1] > prev_x + 1e-9 {
                    let s0 = tf.world_to_screen(WorldPoint::new(prev_x, prev_y));
                    let s1 = tf.world_to_screen(WorldPoint::new(domain[1], prev_y));
                    obstacles.add_polyline(&[s0, s1]);
                    cmds.push(PathCommand::MoveTo { x: s0.x, y: s0.y });
                    cmds.push(PathCommand::LineTo { x: s1.x, y: s1.y });
                }
                if !jump_cmds.is_empty() {
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: jump_cmds,
                        stroke: StrokePaint {
                            color: style.color.clone(),
                            width: (style.width * 0.7).max(1.0),
                            dash: DashPattern::Dotted,
                            opacity: 0.55,
                        },
                        clipped: true,
                        label_bound: false,
                    });
                }
                if !cmds.is_empty() {
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: cmds,
                        stroke: StrokePaint::from(style),
                        clipped: true,
                        label_bound: false,
                    });
                }
                if let Some(lbl) = &node.label {
                    let mid_wp = in_domain_anchor
                        .unwrap_or_else(|| WorldPoint::new(0.5 * (domain[0] + domain[1]), prev_y));
                    let sp = tf.world_to_screen(mid_wp);
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        sp,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::DataSeries {
                    connect,
                    marker,
                    point_style,
                    style,
                    interpolation,
                    closed,
                    ..
                },
                EvaluatedNode::DataSeries { points },
            ) => {
                let mut valid_pts: Vec<(WorldPoint, ScreenPoint, Option<f64>)> = Vec::new();
                let mut err_cmds: Vec<PathCommand> = Vec::new();

                for &(wp, y_err) in points {
                    let sp = tf.world_to_screen(wp);
                    if !sp.x.is_finite() || !sp.y.is_finite() {
                        continue;
                    }
                    if let Some(err) = y_err
                        && err > 0.0
                    {
                        let lo_y = if tf.y_scale == AxisScale::Log10 {
                            (wp.y - err).max(tf.world_y_range[0] * 0.5)
                        } else {
                            wp.y - err
                        };
                        let s_lo = tf.world_to_screen(WorldPoint::new(wp.x, lo_y));
                        let s_hi = tf.world_to_screen(WorldPoint::new(wp.x, wp.y + err));
                        if s_lo.y.is_finite() && s_hi.y.is_finite() {
                            err_cmds.push(PathCommand::MoveTo {
                                x: s_lo.x,
                                y: s_lo.y,
                            });
                            err_cmds.push(PathCommand::LineTo {
                                x: s_hi.x,
                                y: s_hi.y,
                            });
                            err_cmds.push(PathCommand::MoveTo {
                                x: s_lo.x - 3.5,
                                y: s_lo.y,
                            });
                            err_cmds.push(PathCommand::LineTo {
                                x: s_lo.x + 3.5,
                                y: s_lo.y,
                            });
                            err_cmds.push(PathCommand::MoveTo {
                                x: s_hi.x - 3.5,
                                y: s_hi.y,
                            });
                            err_cmds.push(PathCommand::LineTo {
                                x: s_hi.x + 3.5,
                                y: s_hi.y,
                            });
                        }
                    }
                    valid_pts.push((wp, sp, y_err));
                }

                if *connect {
                    for run in build_data_series_runs(points, *interpolation, *closed, tf) {
                        let pts_s: Vec<ScreenPoint> = run.iter().map(|(s, _)| *s).collect();
                        obstacles.add_polyline(&pts_s);
                        hit_index
                            .polylines
                            .push((node.id.clone(), HitKind::Curve, run));
                        items.push(DisplayItem::Path {
                            source: Some(node.id.clone()),
                            commands: polyline_to_open_path(&pts_s),
                            stroke: StrokePaint::from(style),
                            clipped: true,
                            label_bound: false,
                        });
                    }
                }
                if !err_cmds.is_empty() {
                    items.push(DisplayItem::Path {
                        source: Some(node.id.clone()),
                        commands: err_cmds,
                        stroke: StrokePaint {
                            color: point_style.color.clone(),
                            width: (style.width * 0.72).max(1.1),
                            dash: DashPattern::Solid,
                            opacity: 0.85,
                        },
                        clipped: true,
                        label_bound: false,
                    });
                }
                if *marker != PointMarker::None {
                    let marker_stroke = point_marker_stroke(*marker, point_style);
                    let pr = tf.plot_rect;
                    for (wp, sp, _) in &valid_pts {
                        if sp.x < pr.x - 0.5
                            || sp.x > pr.right() + 0.5
                            || sp.y < pr.y - 0.5
                            || sp.y > pr.bottom() + 0.5
                        {
                            continue;
                        }
                        obstacles.add_point(*sp, point_style.radius_px);
                        hit_index.points.push((
                            node.id.clone(),
                            *sp,
                            *wp,
                            point_style.radius_px,
                            false,
                        ));
                        items.push(DisplayItem::PointMarker {
                            source: Some(node.id.clone()),
                            center: *sp,
                            radius_px: point_style.radius_px,
                            shape: *marker,
                            fill: point_style.color.clone(),
                            stroke: marker_stroke.clone(),
                            opacity: 1.0,
                        });
                    }
                }
                if let Some(lbl) = &node.label
                    && !valid_pts.is_empty()
                {
                    let idx = match &lbl.param {
                        Some(p) => self
                            .eval_expr_or_num(&node.id.0, p, params)
                            .ok()
                            .map(|v| v.round().clamp(0.0, (valid_pts.len() - 1) as f64) as usize)
                            .unwrap_or(valid_pts.len() / 2),
                        None => valid_pts.len() / 2,
                    };
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        valid_pts[idx].1,
                        LabelPriority::CurveOrRegion,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_sampled_branches(
        &self,
        node: &SceneNode,
        branches: &[Vec<SamplePoint>],
        style: &StrokeStyle,
        clipped: bool,
        tf: &ViewportTransform,
        params: &HashMap<String, f64>,
        eval_at_param: Option<&dyn Fn(f64) -> WorldPoint>,
        measurer: &dyn LabelMeasurer,
        items: &mut Vec<DisplayItem>,
        obstacles: &mut ObstacleField,
        pending_labels: &mut Vec<PendingLabel>,
        hit_index: &mut HitIndex,
    ) -> Result<(), CoreError> {
        let mut longest_screen: Option<Vec<ScreenPoint>> = None;
        for branch in branches {
            if branch.len() < 2 {
                continue;
            }
            let pts_s: Vec<ScreenPoint> = branch
                .iter()
                .map(|p| tf.world_to_screen(WorldPoint::new(p.x, p.y)))
                .collect();
            let hit_pts: Vec<(ScreenPoint, WorldPoint)> = branch
                .iter()
                .zip(pts_s.iter())
                .map(|(w, s)| (*s, WorldPoint::new(w.x, w.y)))
                .collect();
            obstacles.add_polyline(&pts_s);
            hit_index
                .polylines
                .push((node.id.clone(), HitKind::Curve, hit_pts));
            items.push(DisplayItem::Path {
                source: Some(node.id.clone()),
                commands: polyline_to_open_path(&pts_s),
                stroke: StrokePaint::from(style),
                clipped,
                label_bound: false,
            });
            if longest_screen
                .as_ref()
                .is_none_or(|best| pts_s.len() > best.len())
            {
                longest_screen = Some(pts_s);
            }
        }

        if let Some(lbl) = &node.label {
            let (anchor, alt_anchors) = if let Some(p_expr) = &lbl.param
                && let Some(eval_fn) = eval_at_param
            {
                let t = self.eval_expr_or_num(node.id.as_str(), p_expr, params)?;
                (tf.world_to_screen(eval_fn(t)), Vec::new())
            } else if let Some(pts) = longest_screen {
                pick_visible_anchor_candidates(&pts, tf)
            } else {
                return Ok(());
            };
            self.queue_node_label_with_alts(
                &node.id,
                lbl,
                anchor,
                alt_anchors,
                LabelPriority::CurveOrRegion,
                false,
                measurer,
                pending_labels,
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_node_points_and_labels(
        &self,
        node: &SceneNode,
        tf: &ViewportTransform,
        measurer: &dyn LabelMeasurer,
        items: &mut Vec<DisplayItem>,
        obstacles: &mut ObstacleField,
        pending_labels: &mut Vec<PendingLabel>,
        hit_index: &mut HitIndex,
    ) -> Result<(), CoreError> {
        let Some(eval) = self.geo_cache.get(&node.id) else {
            return Ok(());
        };
        match (&node.kind, eval) {
            (NodeKind::Point { marker, style, .. }, EvaluatedNode::Point(wp)) => {
                let sp = tf.world_to_screen(*wp);
                if !sp.x.is_finite() || !sp.y.is_finite() {
                    return Ok(());
                }
                if *marker != PointMarker::None {
                    obstacles.add_point(sp, style.radius_px);
                    hit_index.points.push((
                        node.id.clone(),
                        sp,
                        *wp,
                        style.radius_px,
                        node.interactive,
                    ));
                    items.push(DisplayItem::PointMarker {
                        source: Some(node.id.clone()),
                        center: sp,
                        radius_px: style.radius_px,
                        shape: *marker,
                        fill: style.color.clone(),
                        stroke: point_marker_stroke(*marker, style),
                        opacity: 1.0,
                    });
                }
                if let Some(lbl) = &node.label {
                    self.queue_node_label(
                        &node.id,
                        lbl,
                        sp,
                        LabelPriority::Point,
                        false,
                        measurer,
                        pending_labels,
                    )?;
                }
            }
            (
                NodeKind::Label {
                    anchor: anchor_spec,
                    latex,
                    font_size,
                    color,
                    placement,
                    callout,
                },
                EvaluatedNode::Label { pos, .. },
            ) => {
                let fs = font_size.unwrap_or(14.0);
                let metrics = measurer.measure(latex, fs).map_err(|e| CoreError::Eval {
                    node: node.id.0.clone(),
                    reason: e.to_string(),
                })?;
                let sp = tf.world_to_screen(*pos);
                let centered = callout.is_none()
                    && matches!(
                        anchor_spec,
                        LabelAnchor::RegionCentroid(_) | LabelAnchor::World { .. }
                    );
                let priority = if callout.is_some() {
                    LabelPriority::Point
                } else {
                    LabelPriority::CurveOrRegion
                };
                pending_labels.push(PendingLabel {
                    source: Some(node.id.clone()),
                    anchor: sp,
                    alt_anchors: Vec::new(),
                    latex: latex.clone(),
                    font_size: fs,
                    color: color
                        .clone()
                        .unwrap_or(ColorSpec::Role(ColorRole::LabelText)),
                    placement: placement.clone(),
                    centered_preferred: centered,
                    priority,
                    metrics,
                });
            }
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn trim_segment_screen(
    a: ScreenPoint,
    b: ScreenPoint,
    trim_start: f64,
    trim_end: f64,
) -> (ScreenPoint, ScreenPoint) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len <= trim_start + trim_end + 1.0 || len < 1e-6 {
        return (a, b);
    }
    let ux = dx / len;
    let uy = dy / len;
    (
        ScreenPoint::new(a.x + ux * trim_start, a.y + uy * trim_start),
        ScreenPoint::new(b.x - ux * trim_end, b.y - uy * trim_end),
    )
}

pub(super) fn pick_visible_anchor_candidates(
    pts: &[ScreenPoint],
    tf: &ViewportTransform,
) -> (ScreenPoint, Vec<ScreenPoint>) {
    let r = tf.plot_rect;
    let inside: Vec<ScreenPoint> = pts
        .iter()
        .copied()
        .filter(|p| {
            p.x >= r.x + 14.0
                && p.x <= r.right() - 14.0
                && p.y >= r.y + 14.0
                && p.y <= r.bottom() - 14.0
        })
        .collect();
    if inside.is_empty() {
        return (pts[pts.len() / 2], Vec::new());
    }
    let primary = inside[(inside.len() * 7) / 10];
    let mut alts = Vec::new();
    for (num, den) in [(3usize, 10usize), (52, 100), (84, 100), (18, 100)] {
        let candidate = inside[(inside.len() * num) / den];
        let near_primary = (candidate.x - primary.x).hypot(candidate.y - primary.y) < 12.0;
        let near_prev = alts
            .iter()
            .any(|p: &ScreenPoint| (candidate.x - p.x).hypot(candidate.y - p.y) < 12.0);
        if !near_primary && !near_prev {
            alts.push(candidate);
        }
    }
    (primary, alts)
}

pub(super) fn sample_circle_screen(c: &CircleGeom, tf: &ViewportTransform) -> Vec<ScreenPoint> {
    let steps = 96usize;
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * std::f64::consts::TAU;
        pts.push(tf.world_to_screen(WorldPoint::new(
            c.center.x + c.radius * ang.cos(),
            c.center.y + c.radius * ang.sin(),
        )));
    }
    pts
}

pub(super) fn sample_ellipse_screen(
    center: WorldPoint,
    rx: f64,
    ry: f64,
    rotation: f64,
    tf: &ViewportTransform,
) -> Vec<ScreenPoint> {
    let steps = 96usize;
    let mut pts = Vec::with_capacity(steps);
    let (s, c) = rotation.sin_cos();
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * std::f64::consts::TAU;
        let lx = rx * ang.cos();
        let ly = ry * ang.sin();
        pts.push(tf.world_to_screen(WorldPoint::new(
            center.x + lx * c - ly * s,
            center.y + lx * s + ly * c,
        )));
    }
    pts
}

pub(super) fn polyline_to_open_path(pts: &[ScreenPoint]) -> Vec<PathCommand> {
    let mut cmds = Vec::with_capacity(pts.len());
    if let Some((first, rest)) = pts.split_first() {
        cmds.push(PathCommand::MoveTo {
            x: first.x,
            y: first.y,
        });
        for p in rest {
            cmds.push(PathCommand::LineTo { x: p.x, y: p.y });
        }
    }
    cmds
}

pub(super) fn polyline_to_closed_path(pts: &[ScreenPoint]) -> Vec<PathCommand> {
    let mut cmds = polyline_to_open_path(pts);
    if !cmds.is_empty() {
        cmds.push(PathCommand::Close);
    }
    cmds
}

pub(super) fn emit_piecewise_dot(
    id: &NodeId,
    center: ScreenPoint,
    closed: bool,
    style: &StrokeStyle,
    items: &mut Vec<DisplayItem>,
    obstacles: &mut ObstacleField,
) {
    let radius_px = (style.width * 1.65).clamp(3.2, 4.5);
    obstacles.add_point(center, radius_px);
    items.push(DisplayItem::PointMarker {
        source: Some(id.clone()),
        center,
        radius_px,
        shape: if closed {
            PointMarker::Solid
        } else {
            PointMarker::Hollow
        },
        fill: style.color.clone(),
        stroke: Some(StrokePaint {
            color: style.color.clone(),
            width: 1.8,
            dash: DashPattern::Solid,
            opacity: style.opacity,
        }),
        opacity: 1.0,
    });
}

pub(crate) fn direction_from_vec(dx: f64, dy: f64) -> Direction8 {
    let ang = dy.atan2(dx).to_degrees();
    if (-22.5..22.5).contains(&ang) {
        Direction8::E
    } else if (22.5..67.5).contains(&ang) {
        Direction8::Se
    } else if (67.5..112.5).contains(&ang) {
        Direction8::S
    } else if (112.5..157.5).contains(&ang) {
        Direction8::Sw
    } else if !(-157.5..157.5).contains(&ang) {
        Direction8::W
    } else if (-157.5..-112.5).contains(&ang) {
        Direction8::Nw
    } else if (-112.5..-67.5).contains(&ang) {
        Direction8::N
    } else {
        Direction8::Ne
    }
}
