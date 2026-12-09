mod axes;
mod emit_2d;
mod emit_3d;
mod eval_2d;
mod eval_3d;

use crate::dag::{
    CompiledScene, CoreError, compute_nice_step, format_clean_number, generate_step_ticks,
};
use crate::display::{
    DisplayItem, DisplayList, FillPaint, HitIndex, HitKind, HitResult, PathCommand, StrokePaint,
};
use crate::geometry::{
    CircleGeom, InfiniteLine, angle_arc_screen, circle_circle_intersections, circumcircle,
    clip_line_to_rect, clip_ray_to_rect, foot_of_perpendicular, line_circle_intersections,
    line_line_intersection, midpoint, right_angle_square_screen,
};
use crate::label::{LabelMeasurer, LabelRequest};
use crate::placement::{LabelPriority, ObstacleField, PendingLabel};
use crate::quality::{RenderWithQuality, audit_render};
use crate::scene3d::{
    Camera3DTransform, OccluderTri3d, SolidMesh3d, SurfaceQuadMesh3d, Vec3, build_box_mesh,
    build_cone_mesh, build_cylinder_mesh, build_grid_surface_mesh, build_polyhedron_mesh,
    build_prism_mesh, build_pyramid_mesh, build_sphere_mesh, convex_hull_2d, emit_3d_axes,
    foot_on_line_3d, foot_on_plane_3d, lift_plane_2d, plane_coords_2d, project_point_to_plane,
    solid_silhouette_segments, split_edge_visibility,
};
use crate::viewport::ViewportTransform;
use figra_expr::{
    CompiledExpr, SamplePoint, SamplerConfig, clip_polygon_half_plane, derivative_1, find_extremum,
    find_roots, sample_function, sample_implicit, sample_inequality_regions, sample_parametric,
    sample_polar,
};
use figra_scene::{
    AngleMarkKind, AsymptoteKind, AxesConfig, AxesMode, BandSpan, BraceEndpoint, BraceSide,
    Camera3D, CircleDef, ColorRole, ColorSpec, CurveBound, DashPattern, Direction8, ExprOrNum,
    ExtremaMode, InequalityOp, InfBound, IntersectionSelector, IntervalBound, LabelAnchor,
    LabelPlacement, LineDef, LineRef, LineSpan, LineSpanKeyword, NodeId, NodeKind, NodeLabel,
    Plane3d, Point3dDef, PointDef, PointMarker, PolarBound, RevolveAxis, ScalarRef, ScanDirection,
    SceneNode, ScreenPoint, Solid3dDef, StrokeStyle, Surface3dDef, TangentAt, TangentAtTagged,
    ThemeMode, TickSpec, VecEndpoint2d, VecEndpoint3d, Viewport, WorldPoint,
};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone)]
pub struct EvaluatedPiecewiseBranch {
    pub expr: CompiledExpr,
    pub domain: [f64; 2],
    pub left_closed: bool,
    pub right_closed: bool,
}

#[derive(Debug, Clone)]
pub enum EvaluatedNode {
    Param(f64),
    Point(WorldPoint),
    Segment(WorldPoint, WorldPoint),
    Line {
        line: InfiniteLine,
        ray_origin: Option<WorldPoint>,
    },
    Polygon(Vec<WorldPoint>),
    Circle(CircleGeom),
    Arc {
        center: WorldPoint,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
    },
    Function {
        expr: CompiledExpr,
        var: String,
        domain: Option<[f64; 2]>,
    },
    Parametric {
        x_expr: CompiledExpr,
        y_expr: CompiledExpr,
        var: String,
        domain: [f64; 2],
    },
    Polar {
        r_expr: CompiledExpr,
        var: String,
        domain: [f64; 2],
    },
    Area {
        polygon_world: Vec<WorldPoint>,
        centroid: WorldPoint,
    },
    Implicit(CompiledExpr),
    Band {
        horizontal: bool,
        lo: f64,
        hi: f64,
    },
    Asymptote(InfiniteLine),
    AngleMark,
    Label(WorldPoint),
    Brace {
        a: WorldPoint,
        b: WorldPoint,
    },
    Piecewise {
        var: String,
        branches: Vec<EvaluatedPiecewiseBranch>,
    },
    Interval {
        lo: Option<f64>,
        hi: Option<f64>,
        left_closed: bool,
        right_closed: bool,
        level: f64,
    },
    InequalityRegion {
        polygons: Vec<Vec<WorldPoint>>,
        centroid: WorldPoint,
    },
    SlopeField {
        dy_dx_expr: CompiledExpr,
        grid_x: usize,
        grid_y: usize,
        length_factor: f64,
    },
    Point3d(Vec3),
    Segment3d {
        a: Vec3,
        b: Vec3,
    },
    Polygon3d {
        vertices: Vec<Vec3>,
    },
    Solid3d(SolidMesh3d),
    Surface3d(SurfaceQuadMesh3d),
    Curve3d {
        segments: Vec<Vec<Vec3>>,
    },
    Projection3d {
        polygons: Vec<Vec<Vec3>>,
        polylines: Vec<Vec<Vec3>>,
        point: Option<Vec3>,
        drops: Vec<(Vec3, Vec3)>,
    },
    ScanArrow {
        segments: Vec<(WorldPoint, WorldPoint)>,
    },
    StemPlot {
        points: Vec<WorldPoint>,
    },
    StepPlot {
        points: Vec<WorldPoint>,
        domain: [f64; 2],
    },
}

pub struct SceneSession {
    pub(crate) compiled: CompiledScene,
    pub(crate) viewport: Viewport,
    pub(super) theme: ThemeMode,
    pub(crate) camera3d: Option<Camera3D>,
    pub(super) param_overrides: HashMap<NodeId, f64>,
    pub(super) free_point_overrides: HashMap<NodeId, WorldPoint>,
    pub(super) on_curve_overrides: HashMap<NodeId, f64>,
    pub(crate) geo_cache: HashMap<NodeId, EvaluatedNode>,
    pub(super) dirty_nodes: HashSet<NodeId>,
    pub(crate) hit_index: HitIndex,
}

impl SceneSession {
    pub fn new(compiled: CompiledScene) -> Self {
        let viewport = compiled.scene.viewport.clone();
        let theme = compiled.scene.theme;
        let camera3d = compiled.scene.camera3d.clone();
        let dirty_nodes: HashSet<NodeId> = compiled.topo_order.iter().cloned().collect();
        let mut session = Self {
            compiled,
            viewport,
            theme,
            camera3d,
            param_overrides: HashMap::new(),
            free_point_overrides: HashMap::new(),
            on_curve_overrides: HashMap::new(),
            geo_cache: HashMap::new(),
            dirty_nodes,
            hit_index: HitIndex::default(),
        };
        session.resolve_auto_framing();
        session
    }

    pub fn camera3d(&self) -> Option<&Camera3D> {
        self.camera3d.as_ref()
    }

    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.viewport = viewport;
        self.mark_viewport_dependent_dirty();
        if self.viewport.auto_x || self.viewport.auto_y {
            self.resolve_auto_framing();
        }
    }

    pub fn set_camera3d(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CoreError> {
        if !yaw_deg.is_finite() || !pitch_deg.is_finite() || !zoom.is_finite() || zoom <= 0.0 {
            return Err(CoreError::Eval {
                node: "__camera3d__".to_owned(),
                reason: "camera3d yaw, pitch must be finite and zoom > 0".to_owned(),
            });
        }
        let mut cam = self.camera3d.clone().unwrap_or_default();
        cam.auto_fit = false;
        cam.yaw_deg = yaw_deg;
        cam.pitch_deg = pitch_deg.clamp(-89.0, 89.0);
        cam.zoom = zoom.clamp(0.1, 20.0);
        self.camera3d = Some(cam);
        Ok(())
    }

    pub(crate) fn mark_viewport_dependent_dirty(&mut self) {
        let ids: Vec<NodeId> = self
            .compiled
            .scene
            .nodes
            .iter()
            .filter(|n| {
                matches!(
                    n.kind,
                    NodeKind::InequalityRegion { .. }
                        | NodeKind::ScanArrow { .. }
                        | NodeKind::Point {
                            def: PointDef::Intersection { .. },
                            ..
                        }
                )
            })
            .map(|n| n.id.clone())
            .collect();
        for id in ids {
            self.mark_dirty(&id);
        }
    }

    pub fn extract_labels(&self) -> Result<Vec<LabelRequest>, CoreError> {
        self.compiled.extract_labels(Some(&self.viewport))
    }

    pub fn set_theme(&mut self, theme: ThemeMode) {
        self.theme = theme;
    }

    pub fn set_param(&mut self, id: &NodeId, value: f64) -> Result<(), CoreError> {
        let Some(node) = self.compiled.nodes_by_id.get(id) else {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "unknown param node".to_owned(),
            });
        };
        if !matches!(node.kind, NodeKind::Param { .. }) {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "node is not a Param".to_owned(),
            });
        }
        self.param_overrides.insert(id.clone(), value);
        self.mark_dirty(id);
        Ok(())
    }

    pub fn set_free_point(&mut self, id: &NodeId, pt: WorldPoint) -> Result<(), CoreError> {
        let Some(node) = self.compiled.nodes_by_id.get(id) else {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "unknown point node".to_owned(),
            });
        };
        if !matches!(
            node.kind,
            NodeKind::Point {
                def: PointDef::Free { .. },
                ..
            }
        ) {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "node is not a Free point".to_owned(),
            });
        }
        self.free_point_overrides.insert(id.clone(), pt);
        self.mark_dirty(id);
        Ok(())
    }

    pub fn set_point_drag(&mut self, id: &NodeId, pt: WorldPoint) -> Result<(), CoreError> {
        let Some(node) = self.compiled.nodes_by_id.get(id).cloned() else {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "unknown point node".to_owned(),
            });
        };
        let NodeKind::Point { def, .. } = &node.kind else {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "node is not a Point".to_owned(),
            });
        };
        match def {
            PointDef::Free { .. } => {
                self.free_point_overrides.insert(id.clone(), pt);
                self.mark_dirty(id);
                Ok(())
            }
            PointDef::OnCurve { curve, .. } => {
                let param = match self.geo_cache.get(curve) {
                    Some(EvaluatedNode::Function { domain, .. }) => {
                        let [d0, d1] = domain.unwrap_or_else(|| {
                            let tf = ViewportTransform::from_viewport(&self.viewport);
                            tf.world_x_range
                        });
                        let (lo, hi) = if d0 <= d1 { (d0, d1) } else { (d1, d0) };
                        pt.x.clamp(lo, hi)
                    }
                    Some(EvaluatedNode::Parametric {
                        x_expr,
                        y_expr,
                        var,
                        domain: [d0, d1],
                    }) => {
                        let params = self.collect_param_map();
                        let (lo, hi) = if *d0 <= *d1 { (*d0, *d1) } else { (*d1, *d0) };
                        let steps = 96usize;
                        let dt = (hi - lo) / steps as f64;
                        let mut best_t = lo;
                        let mut best_d2 = f64::INFINITY;
                        for i in 0..=steps {
                            let t = if i == steps { hi } else { lo + i as f64 * dt };
                            let px = x_expr.eval_with_var(&params, var, t);
                            let py = y_expr.eval_with_var(&params, var, t);
                            if px.is_finite() && py.is_finite() {
                                let d2 = (px - pt.x).powi(2) + (py - pt.y).powi(2);
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    best_t = t;
                                }
                            }
                        }
                        let mut a = (best_t - dt).max(lo);
                        let mut b = (best_t + dt).min(hi);
                        const PHI: f64 = 0.618_033_988_749_894_9;
                        let dist2 = |t: f64| -> f64 {
                            let px = x_expr.eval_with_var(&params, var, t);
                            let py = y_expr.eval_with_var(&params, var, t);
                            if px.is_finite() && py.is_finite() {
                                (px - pt.x).powi(2) + (py - pt.y).powi(2)
                            } else {
                                f64::INFINITY
                            }
                        };
                        let mut x1 = b - PHI * (b - a);
                        let mut x2 = a + PHI * (b - a);
                        let mut f1 = dist2(x1);
                        let mut f2 = dist2(x2);
                        for _ in 0..28 {
                            if f1 < f2 {
                                b = x2;
                                x2 = x1;
                                f2 = f1;
                                x1 = b - PHI * (b - a);
                                f1 = dist2(x1);
                            } else {
                                a = x1;
                                x1 = x2;
                                f1 = f2;
                                x2 = a + PHI * (b - a);
                                f2 = dist2(x2);
                            }
                        }
                        0.5 * (a + b)
                    }
                    Some(EvaluatedNode::Circle(c)) => (pt.y - c.center.y).atan2(pt.x - c.center.x),
                    Some(EvaluatedNode::Polar { domain, .. }) => {
                        let (lo, hi) = if domain[0] <= domain[1] {
                            (domain[0], domain[1])
                        } else {
                            (domain[1], domain[0])
                        };
                        let mut th = pt.y.atan2(pt.x);
                        while th < lo {
                            th += std::f64::consts::TAU;
                        }
                        while th > hi {
                            th -= std::f64::consts::TAU;
                        }
                        th.clamp(lo, hi)
                    }
                    _ => pt.x,
                };
                self.on_curve_overrides.insert(id.clone(), param);
                self.mark_dirty(id);
                Ok(())
            }
            _ => Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "derived point cannot be dragged directly".to_owned(),
            }),
        }
    }

    pub fn evaluated_point(&self, id: &NodeId) -> Option<WorldPoint> {
        match self.geo_cache.get(id) {
            Some(EvaluatedNode::Point(p)) => Some(*p),
            _ => None,
        }
    }

    pub fn evaluated_line(&self, id: &NodeId) -> Option<InfiniteLine> {
        match self.geo_cache.get(id) {
            Some(EvaluatedNode::Line { line, .. }) | Some(EvaluatedNode::Asymptote(line)) => {
                Some(*line)
            }
            Some(EvaluatedNode::Segment(a, b)) => InfiniteLine::from_two_points(*a, *b),
            _ => None,
        }
    }

    pub fn hit_test(&self, screen_pt: ScreenPoint, radius_px: f64) -> Option<HitResult> {
        self.hit_index.hit_test(screen_pt, radius_px)
    }

    pub fn hit_test_filtered(
        &self,
        screen_pt: ScreenPoint,
        radius_px: f64,
        include_labels: bool,
    ) -> Option<HitResult> {
        self.hit_index
            .hit_test_filtered(screen_pt, radius_px, include_labels)
    }

    pub(super) fn mark_dirty(&mut self, root: &NodeId) {
        let mut queue = VecDeque::new();
        queue.push_back(root.clone());
        while let Some(id) = queue.pop_front() {
            if self.dirty_nodes.insert(id.clone())
                && let Some(children) = self.compiled.dependents.get(&id)
            {
                for c in children {
                    queue.push_back(c.clone());
                }
            }
        }
    }

    pub fn render(&mut self, measurer: &dyn LabelMeasurer) -> Result<DisplayList, CoreError> {
        self.render_with_quality(measurer)
            .map(|res| res.display_list)
    }

    pub fn render_with_quality(
        &mut self,
        measurer: &dyn LabelMeasurer,
    ) -> Result<RenderWithQuality, CoreError> {
        self.render_with_quality_for_labels(measurer, true, true)
    }

    pub fn render_with_quality_for_labels(
        &mut self,
        measurer: &dyn LabelMeasurer,
        include_axis_labels: bool,
        include_node_labels: bool,
    ) -> Result<RenderWithQuality, CoreError> {
        let tf = ViewportTransform::from_viewport(&self.viewport);
        self.evaluate_dirty_nodes(&tf)?;

        let param_map = self.collect_param_map();
        let mut items: Vec<DisplayItem> = Vec::new();
        let mut obstacles = ObstacleField::new(tf.canvas_width, tf.canvas_height);
        let mut pending_labels: Vec<PendingLabel> = Vec::new();
        let mut hit_index = HitIndex::default();

        // 1. Axes & Grid (drawn underneath data layers)
        if let Some(axes) = self.compiled.scene.axes.clone() {
            self.emit_axes(
                &axes,
                &tf,
                &param_map,
                measurer,
                &mut items,
                &mut obstacles,
                &mut pending_labels,
            )?;
        }

        // 2. Collect visible scene nodes ordered by (z_index, declaration_index)
        let mut ordered_nodes: Vec<(usize, &SceneNode)> =
            self.compiled.scene.nodes.iter().enumerate().collect();
        ordered_nodes.sort_by_key(|(idx, n)| (n.z_index, *idx));

        // 2a. Fills first (AreaBetween & polygon/circle fills) so curves/lines stay crisp on top
        for (_, node) in &ordered_nodes {
            if !node.visible {
                continue;
            }
            self.emit_node_fills(node, &tf, &mut items);
        }

        // 2b. Strokes (curves, segments, lines, polygons, circles, arcs, angle marks)
        for (_, node) in &ordered_nodes {
            if !node.visible {
                continue;
            }
            self.emit_node_strokes(
                node,
                &tf,
                &param_map,
                measurer,
                &mut items,
                &mut obstacles,
                &mut pending_labels,
                &mut hit_index,
            )?;
        }

        // 2c. Point markers & standalone/point labels
        for (_, node) in &ordered_nodes {
            if !node.visible {
                continue;
            }
            self.emit_node_points_and_labels(
                node,
                &tf,
                measurer,
                &mut items,
                &mut obstacles,
                &mut pending_labels,
                &mut hit_index,
            )?;
        }

        // 2d. 3D geometry & solids pass (when camera3d is active or 3D nodes exist)
        self.emit_3d_scene(
            &ordered_nodes,
            &tf,
            measurer,
            &mut items,
            &mut obstacles,
            &mut pending_labels,
        )?;

        // 3. Run deterministic 8-direction collision-avoiding label placement for visible labels
        pending_labels.retain(|lbl| {
            if lbl.source.is_some() {
                include_node_labels
            } else {
                include_axis_labels
            }
        });
        let placed = obstacles.place_all(pending_labels);
        for p in placed {
            if let Some(id) = &p.source {
                hit_index
                    .labels
                    .push((id.clone(), p.box_rect, tf.screen_to_world(p.anchor)));
            }
            items.push(DisplayItem::MathLabel {
                source: p.source,
                box_rect: p.box_rect,
                baseline_y: p.baseline_y,
                anchor: p.anchor,
                latex: p.latex,
                font_size: p.font_size,
                color: p.color,
            });
        }
        self.hit_index = hit_index;

        let display_list = DisplayList {
            width: tf.canvas_width,
            height: tf.canvas_height,
            theme: self.theme,
            background: ColorSpec::Role(ColorRole::CanvasBg),
            plot_clip_rect: Some(tf.plot_rect),
            world_x_range: tf.world_x_range,
            world_y_range: tf.world_y_range,
            resolved_camera3d: self.camera3d.clone(),
            items,
        };
        let quality = audit_render(self, &tf, &display_list, &obstacles);

        Ok(RenderWithQuality {
            display_list,
            quality,
        })
    }

    pub(crate) fn collect_param_map(&self) -> HashMap<String, f64> {
        let mut map = HashMap::new();
        for node in &self.compiled.scene.nodes {
            if let NodeKind::Param { value, .. } = node.kind {
                let v = self
                    .param_overrides
                    .get(&node.id)
                    .copied()
                    .or_else(|| match self.geo_cache.get(&node.id) {
                        Some(EvaluatedNode::Param(cached)) => Some(*cached),
                        _ => None,
                    })
                    .unwrap_or(value);
                map.insert(node.id.0.clone(), v);
            }
        }
        map
    }

    pub(super) fn eval_expr_or_num(
        &self,
        id: &str,
        v: &ExprOrNum,
        params: &HashMap<String, f64>,
    ) -> Result<f64, CoreError> {
        match v {
            ExprOrNum::Num(n) => Ok(*n),
            ExprOrNum::Expr(s) => {
                let compiled = self
                    .compiled
                    .expr_cache
                    .get(s)
                    .ok_or_else(|| CoreError::Eval {
                        node: id.to_owned(),
                        reason: format!("missing compiled expr `{s}`"),
                    })?;
                let val = compiled.eval_with_map(params);
                if !val.is_finite() {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: format!("expression `{s}` evaluated to non-finite value"),
                    });
                }
                Ok(val)
            }
        }
    }

    pub(super) fn eval_scalar_ref(
        &self,
        id: &str,
        s: &ScalarRef,
        params: &HashMap<String, f64>,
    ) -> Result<f64, CoreError> {
        match s {
            ScalarRef::Num(n) => Ok(*n),
            ScalarRef::Expr(e) => self.eval_expr_or_num(id, &ExprOrNum::Expr(e.clone()), params),
            ScalarRef::PointCoord(pc) => match pc {
                figra_scene::PointCoordRef::PointX(pid) => Ok(self.require_point(id, pid)?.x),
                figra_scene::PointCoordRef::PointY(pid) => Ok(self.require_point(id, pid)?.y),
            },
        }
    }

    pub(super) fn require_point(
        &self,
        caller: &str,
        pid: &NodeId,
    ) -> Result<WorldPoint, CoreError> {
        match self.geo_cache.get(pid) {
            Some(EvaluatedNode::Point(p)) => Ok(*p),
            _ => Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: format!("expected point `{}`", pid.0),
            }),
        }
    }

    pub(super) fn resolve_line_ref(
        &self,
        caller: &str,
        lref: &LineRef,
    ) -> Result<InfiniteLine, CoreError> {
        match lref {
            LineRef::XAxis => Ok(InfiniteLine {
                p: WorldPoint::new(0.0, 0.0),
                dir: [1.0, 0.0],
            }),
            LineRef::YAxis => Ok(InfiniteLine {
                p: WorldPoint::new(0.0, 0.0),
                dir: [0.0, 1.0],
            }),
            LineRef::Through([a, b]) => {
                let pa = self.require_point(caller, a)?;
                let pb = self.require_point(caller, b)?;
                InfiniteLine::from_two_points(pa, pb).ok_or_else(|| CoreError::Eval {
                    node: caller.to_owned(),
                    reason: format!("degenerate line through `{}` and `{}`", a.0, b.0),
                })
            }
            LineRef::Node(id) => match self.geo_cache.get(id) {
                Some(EvaluatedNode::Line { line, .. }) | Some(EvaluatedNode::Asymptote(line)) => {
                    Ok(*line)
                }
                Some(EvaluatedNode::Segment(a, b)) => InfiniteLine::from_two_points(*a, *b)
                    .ok_or_else(|| CoreError::Eval {
                        node: caller.to_owned(),
                        reason: format!("degenerate segment `{}`", id.0),
                    }),
                _ => Err(CoreError::Eval {
                    node: caller.to_owned(),
                    reason: format!("expected line-like node `{}`", id.0),
                }),
            },
        }
    }

    pub(super) fn queue_node_label(
        &self,
        id: &NodeId,
        lbl: &NodeLabel,
        anchor: ScreenPoint,
        priority: LabelPriority,
        centered_preferred: bool,
        measurer: &dyn LabelMeasurer,
        pending_labels: &mut Vec<PendingLabel>,
    ) -> Result<(), CoreError> {
        let fs = lbl.font_size.unwrap_or(14.0);
        let metrics = measurer
            .measure(&lbl.latex, fs)
            .map_err(|e| CoreError::Eval {
                node: id.0.clone(),
                reason: e.to_string(),
            })?;
        pending_labels.push(PendingLabel {
            source: Some(id.clone()),
            anchor,
            latex: lbl.latex.clone(),
            font_size: fs,
            color: lbl
                .color
                .clone()
                .unwrap_or(ColorSpec::Role(ColorRole::LabelText)),
            placement: lbl.placement.clone(),
            centered_preferred,
            priority,
            metrics,
        });
        Ok(())
    }
}
