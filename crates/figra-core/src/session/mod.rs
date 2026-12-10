mod axes;
pub(crate) mod emit_2d;
mod emit_3d;
mod eval_2d;
mod eval_3d;

use crate::dag::{
    CompiledScene, CoreError, compute_nice_pi_step, compute_nice_step, format_clean_number,
    format_pi_multiple, generate_log10_major_ticks, generate_log10_minor_grid, generate_step_ticks,
    is_pi_multiple_step,
};
use crate::display::{
    DisplayItem, DisplayList, FillPaint, HitIndex, HitKind, HitResult, PathCommand, StrokePaint,
};
use crate::geometry::{
    CircleGeom, InfiniteLine, angle_arc_screen, centroid, circle_circle_intersections,
    circumcircle, clip_line_to_rect, clip_ray_to_rect, foot_of_perpendicular, incircle,
    line_circle_intersections, line_line_intersection, midpoint, orthocenter, reflect_point,
    right_angle_square_screen, rotate_point,
};
use crate::label::{LabelMeasurer, LabelRequest};
use crate::placement::{LabelPriority, ObstacleField, PendingLabel};
use crate::quality::{RenderWithQuality, audit_render};
use crate::scene3d::{
    Camera3DTransform, OccluderTri3d, SolidMesh3d, SurfaceQuadMesh3d, Vec3, build_box_mesh,
    build_cone_mesh, build_cylinder_mesh, build_grid_surface_mesh, build_polyhedron_mesh,
    build_prism_mesh, build_pyramid_mesh, build_sphere_mesh, emit_3d_axes, face_normal_newell,
    foot_on_line_3d, foot_on_plane_3d, project_faces_footprint, project_point_to_plane,
    push_occluder_face, solid_silhouette_segments, split_edge_visibility, trim_edge_end_3d,
};
use crate::viewport::{ViewportTransform, map_axis, unmap_axis};
use figra_expr::{
    CompiledExpr, SampleOutput, SamplePoint, SamplerConfig, clip_polygon_half_plane,
    find_extremum_jet, find_roots, minimize_1d, sample_function_counted, sample_implicit_with_grad,
    sample_inequality_regions, sample_parametric_counted, sample_polar_counted,
};
use figra_scene::{
    AngleMarkKind, AsymptoteKind, AxesConfig, AxesMode, AxisScale, BandSpan, BraceEndpoint,
    BraceSide, Camera3D, CircleDef, ColorRole, ColorSpec, CurveBound, DashPattern, Direction8,
    ExprOrNum, ExtremaMode, InequalityOp, InfBound, IntersectionSelector, IntervalBound,
    LabelAnchor, LabelPlacement, LineDef, LineRef, LineSpan, LineSpanKeyword, NodeId, NodeKind,
    NodeLabel, Point3dDef, PointDef, PointMarker, PointStyle, PolarBound, RevolveAxis, RiemannMode,
    ScalarRef, ScanDirection, SceneNode, ScreenPoint, Solid3dDef, StrokeStyle, Surface3dDef,
    TangentAt, TangentAtTagged, ThemeMode, TickSpec, VecEndpoint2d, VecEndpoint3d, Viewport,
    WorldPoint,
};
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_DISPLAY_ITEMS: usize = 16_384;
pub const MAX_PATH_COMMANDS: usize = 120_000;
pub const MAX_PENDING_LABELS: usize = 256;
pub const MAX_SCENE_CURVE_EVALS: usize = 200_000;

fn check_render_budget(items: &[DisplayItem]) -> Result<(), CoreError> {
    if items.len() > MAX_DISPLAY_ITEMS {
        return Err(CoreError::ResourceLimitExceeded(format!(
            "display item count {} exceeds limit ({MAX_DISPLAY_ITEMS})",
            items.len()
        )));
    }
    let path_cmds: usize = items
        .iter()
        .map(|it| match it {
            DisplayItem::Path { commands, .. } | DisplayItem::Fill { commands, .. } => {
                commands.len()
            }
            _ => 0,
        })
        .fold(0usize, usize::saturating_add);
    if path_cmds > MAX_PATH_COMMANDS {
        return Err(CoreError::ResourceLimitExceeded(format!(
            "path command count {path_cmds} exceeds limit ({MAX_PATH_COMMANDS})"
        )));
    }
    Ok(())
}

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
    Ellipse {
        center: WorldPoint,
        rx: f64,
        ry: f64,
        rotation: f64,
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
    Label {
        pos: WorldPoint,
        callout_target: Option<WorldPoint>,
    },
    RiemannSum {
        quads: Vec<[WorldPoint; 4]>,
        centroid: WorldPoint,
    },
    VectorField {
        fx_expr: CompiledExpr,
        fy_expr: CompiledExpr,
        grid_x: usize,
        grid_y: usize,
        normalize: bool,
        scale: f64,
    },
    RightAngle3d {
        vertex: Vec3,
        p1: Vec3,
        corner: Vec3,
        p2: Vec3,
    },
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
    DataSeries {
        points: Vec<(WorldPoint, Option<f64>)>,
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

    pub fn scene(&self) -> &figra_scene::Scene {
        &self.compiled.scene
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn evaluated_node(&self, id: &NodeId) -> Option<&EvaluatedNode> {
        self.geo_cache.get(id)
    }

    pub fn param_values(&self) -> HashMap<String, f64> {
        self.collect_param_map()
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
                            def: PointDef::Intersection { .. }
                                | PointDef::FootOfPerpendicular {
                                    to: LineRef::DrawnXAxis | LineRef::DrawnYAxis,
                                    ..
                                },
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
                            let tf = ViewportTransform::from_viewport_with_axes(
                                &self.viewport,
                                self.compiled.scene.axes.as_ref(),
                            );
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
                        let bx = x_expr.bind_1(&params, var);
                        let by = y_expr.bind_1(&params, var);
                        let dist2 = |t: f64| -> f64 {
                            let px = bx.eval(t);
                            let py = by.eval(t);
                            if px.is_finite() && py.is_finite() {
                                (px - pt.x).powi(2) + (py - pt.y).powi(2)
                            } else {
                                f64::INFINITY
                            }
                        };
                        let steps = 96usize;
                        let dt = (hi - lo) / steps as f64;
                        let mut best_t = lo;
                        let mut best_d2 = f64::INFINITY;
                        for i in 0..=steps {
                            let t = if i == steps { hi } else { lo + i as f64 * dt };
                            let d2 = dist2(t);
                            if d2 < best_d2 {
                                best_d2 = d2;
                                best_t = t;
                            }
                        }
                        let a = (best_t - dt).max(lo);
                        let b = (best_t + dt).min(hi);
                        minimize_1d(&dist2, a, b, 1e-10)
                    }
                    Some(EvaluatedNode::Circle(c)) => (pt.y - c.center.y).atan2(pt.x - c.center.x),
                    Some(EvaluatedNode::Ellipse {
                        center,
                        rx,
                        ry,
                        rotation,
                    }) => {
                        let dx = pt.x - center.x;
                        let dy = pt.y - center.y;
                        let (s, c) = rotation.sin_cos();
                        let lx = dx * c + dy * s;
                        let ly = -dx * s + dy * c;
                        (ly / ry.max(1e-9)).atan2(lx / rx.max(1e-9))
                    }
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
        figra_scene::validate_viewport(&self.viewport)?;
        if let Some(axes) = &self.compiled.scene.axes {
            if axes.x_scale == AxisScale::Log10 && self.viewport.x_range[0] <= 0.0 {
                return Err(CoreError::Scene(figra_scene::SceneError::InvalidAxes(
                    "log10 x_scale requires x_range[0] > 0".to_owned(),
                )));
            }
            if axes.y_scale == AxisScale::Log10 && self.viewport.y_range[0] <= 0.0 {
                return Err(CoreError::Scene(figra_scene::SceneError::InvalidAxes(
                    "log10 y_scale requires y_range[0] > 0".to_owned(),
                )));
            }
        }
        let tf = ViewportTransform::from_viewport_with_axes(
            &self.viewport,
            self.compiled.scene.axes.as_ref(),
        );
        self.evaluate_dirty_nodes(&tf)?;

        let param_map = self.collect_param_map();
        let mut items: Vec<DisplayItem> = Vec::new();
        let mut obstacles = ObstacleField::new(tf.canvas_width, tf.canvas_height);
        let mut pending_labels: Vec<PendingLabel> = Vec::new();
        let mut hit_index = HitIndex::default();
        let mut remaining_curve_evals = MAX_SCENE_CURVE_EVALS;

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
            check_render_budget(&items)?;
        }

        let mut ordered_nodes: Vec<(usize, &SceneNode)> =
            self.compiled.scene.nodes.iter().enumerate().collect();
        ordered_nodes.sort_by_key(|(idx, n)| (n.z_index, *idx));

        // Emit fills before strokes so curves and lines stay crisp on top.
        for (_, node) in &ordered_nodes {
            if !node.visible {
                continue;
            }
            self.emit_node_fills(node, &tf, &mut items);
            check_render_budget(&items)?;
        }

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
                &mut remaining_curve_evals,
            )?;
            check_render_budget(&items)?;
        }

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
            check_render_budget(&items)?;
        }

        self.emit_3d_scene(
            &ordered_nodes,
            &tf,
            measurer,
            &mut items,
            &mut obstacles,
            &mut pending_labels,
        )?;
        check_render_budget(&items)?;

        pending_labels.retain(|lbl| {
            if lbl.source.is_some() {
                include_node_labels
            } else {
                include_axis_labels
            }
        });
        if pending_labels.len() > MAX_PENDING_LABELS {
            return Err(CoreError::ResourceLimitExceeded(format!(
                "pending label count {} exceeds limit ({MAX_PENDING_LABELS})",
                pending_labels.len()
            )));
        }
        let placed = obstacles.place_all(pending_labels);
        for p in placed {
            if let Some(id) = &p.source
                && let Some(node) = self.compiled.nodes_by_id.get(id)
                && let NodeKind::Label {
                    callout: Some(cs), ..
                } = &node.kind
            {
                let target_sp = match self.geo_cache.get(id) {
                    Some(EvaluatedNode::Label {
                        pos,
                        callout_target,
                    }) => tf.world_to_screen(callout_target.unwrap_or(*pos)),
                    _ => p.anchor,
                };
                let cx = p.box_rect.x + 0.5 * p.box_rect.width;
                let cy = p.box_rect.y + 0.5 * p.box_rect.height;
                let dx = target_sp.x - cx;
                let dy = target_sp.y - cy;
                let half_w = 0.5 * p.box_rect.width + 3.5;
                let half_h = 0.5 * p.box_rect.height + 3.5;
                let tx = if dx.abs() > 1e-6 {
                    half_w / dx.abs()
                } else {
                    f64::INFINITY
                };
                let ty = if dy.abs() > 1e-6 {
                    half_h / dy.abs()
                } else {
                    f64::INFINITY
                };
                let t_exit = tx.min(ty).clamp(0.0, 1.0);
                let start_sp = ScreenPoint::new(cx + dx * t_exit, cy + dy * t_exit);
                let dist = (target_sp.x - start_sp.x).hypot(target_sp.y - start_sp.y);
                if dist > 10.0 {
                    let ux = (target_sp.x - start_sp.x) / dist;
                    let uy = (target_sp.y - start_sp.y) / dist;
                    let pull_back = 5.5_f64.min((dist - 4.0).max(0.0));
                    let tip = ScreenPoint::new(
                        target_sp.x - ux * pull_back,
                        target_sp.y - uy * pull_back,
                    );
                    let shaft_len = (tip.x - start_sp.x).hypot(tip.y - start_sp.y);
                    let trim_px = (cs.arrow_size_px * 0.62).min((shaft_len - 1.0).max(0.0));
                    let shaft_end = ScreenPoint::new(tip.x - ux * trim_px, tip.y - uy * trim_px);
                    items.push(DisplayItem::Path {
                        source: Some(id.clone()),
                        commands: vec![
                            PathCommand::MoveTo {
                                x: start_sp.x,
                                y: start_sp.y,
                            },
                            PathCommand::LineTo {
                                x: shaft_end.x,
                                y: shaft_end.y,
                            },
                        ],
                        stroke: StrokePaint::from(&cs.stroke),
                        clipped: false,
                        label_bound: true,
                    });
                    items.push(DisplayItem::ArrowHead {
                        source: Some(id.clone()),
                        tip,
                        dir: [ux, uy],
                        size_px: cs.arrow_size_px,
                        color: cs.stroke.color.clone(),
                        opacity: cs.stroke.opacity,
                        label_bound: true,
                    });
                }
            }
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
        check_render_budget(&items)?;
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
            LineRef::DrawnXAxis => {
                let y = if self
                    .compiled
                    .scene
                    .axes
                    .as_ref()
                    .is_some_and(|a| a.y_scale == AxisScale::Log10)
                {
                    self.viewport.y_range[0]
                } else {
                    0.0_f64.clamp(self.viewport.y_range[0], self.viewport.y_range[1])
                };
                Ok(InfiniteLine {
                    p: WorldPoint::new(0.0, y),
                    dir: [1.0, 0.0],
                })
            }
            LineRef::DrawnYAxis => {
                let x = if self
                    .compiled
                    .scene
                    .axes
                    .as_ref()
                    .is_some_and(|a| a.x_scale == AxisScale::Log10)
                {
                    self.viewport.x_range[0]
                } else {
                    0.0_f64.clamp(self.viewport.x_range[0], self.viewport.x_range[1])
                };
                Ok(InfiniteLine {
                    p: WorldPoint::new(x, 0.0),
                    dir: [0.0, 1.0],
                })
            }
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

    #[allow(clippy::too_many_arguments)]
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
        self.queue_node_label_with_alts(
            id,
            lbl,
            anchor,
            Vec::new(),
            priority,
            centered_preferred,
            measurer,
            pending_labels,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn queue_node_label_with_alts(
        &self,
        id: &NodeId,
        lbl: &NodeLabel,
        anchor: ScreenPoint,
        alt_anchors: Vec<ScreenPoint>,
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
            alt_anchors,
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
