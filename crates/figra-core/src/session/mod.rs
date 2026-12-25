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
    TeachingNodeInfo, TeachingState, TeachingStepInfo,
};
use crate::geometry::{
    CircleGeom, InfiniteLine, angle_arc_screen, angle_bisector_foot, centroid,
    circle_circle_intersections, circle_tangent_point, circumcircle, clip_line_to_rect,
    clip_ray_to_rect, foot_of_perpendicular, incircle, line_circle_intersections,
    line_line_intersection, midpoint, orthocenter, reflect_point, right_angle_square_screen,
    rotate_point,
};
use crate::label::{LabelMeasurer, LabelRequest};
use crate::placement::{LabelPriority, ObstacleField, PendingLabel};
use crate::quality::{QualityReport, RenderWithQuality, audit_render};
use crate::scene3d::{
    Camera3DTransform, OccluderIndex, OccluderTri3d, SolidMesh3d, SurfaceQuadMesh3d, Vec3,
    build_box_mesh, build_cone_mesh, build_cylinder_mesh, build_grid_surface_mesh,
    build_polyhedron_mesh, build_prism_mesh, build_pyramid_mesh, build_sphere_mesh,
    emit_3d_axes_with_index, face_normal_newell, foot_on_line_3d, foot_on_plane_3d,
    project_faces_footprint, project_point_to_plane, push_occluder_face, solid_silhouette_segments,
    trim_edge_end_3d,
};
use crate::viewport::{ViewportTransform, map_axis, unmap_axis};
use figra_expr::{
    CompiledExpr, SampleOutput, SamplePoint, SamplerConfig, clip_polygon_half_plane,
    find_extremum_jet, find_roots, integrate_ode_2d, minimize_1d, sample_contours_with_grad,
    sample_function_counted, sample_implicit_with_grad, sample_inequality_regions,
    sample_parametric_counted, sample_polar_counted, sample_smooth_curve,
};
use figra_scene::{
    AngleMarkKind, AsymptoteKind, AxesConfig, AxesMode, AxisScale, BandSpan, BraceEndpoint,
    BraceSide, Camera3D, CircleDef, ColorRole, ColorSpec, CurveBound, DashPattern, Direction8,
    ExprOrNum, ExtremaMode, InequalityOp, InfBound, IntersectionSelector, IntervalBound,
    LabelAnchor, LabelPlacement, LineDef, LineRef, LineSpan, LineSpanKeyword, NodeId, NodeKind,
    NodeLabel, Point3dDef, PointDef, PointMarker, PointStyle, PolarBound, RevolveAxis, RiemannMode,
    ScalarRef, ScanDirection, SceneNode, ScreenPoint, SeriesInterpolation, Solid3dDef, StrokeStyle,
    Surface3dDef, TangentAt, TangentAtTagged, ThemeMode, TickSpec, VecEndpoint2d, VecEndpoint3d,
    Viewport, WorldPoint,
};
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_DISPLAY_ITEMS: usize = 16_384;
pub const MAX_PATH_COMMANDS: usize = 120_000;
pub const MAX_PENDING_LABELS: usize = 256;
pub const MAX_SCENE_CURVE_EVALS: usize = 200_000;

#[derive(Default)]
struct RenderBudgetTracker {
    checked_items: usize,
    path_cmds: usize,
}

impl RenderBudgetTracker {
    fn check(&mut self, items: &[DisplayItem]) -> Result<(), CoreError> {
        if items.len() > MAX_DISPLAY_ITEMS {
            return Err(CoreError::ResourceLimitExceeded(format!(
                "display item count {} exceeds limit ({MAX_DISPLAY_ITEMS})",
                items.len()
            )));
        }
        for it in &items[self.checked_items..] {
            match it {
                DisplayItem::Path { commands, .. } | DisplayItem::Fill { commands, .. } => {
                    self.path_cmds = self.path_cmds.saturating_add(commands.len());
                }
                _ => {}
            }
        }
        self.checked_items = items.len();
        if self.path_cmds > MAX_PATH_COMMANDS {
            return Err(CoreError::ResourceLimitExceeded(format!(
                "path command count {} exceeds limit ({MAX_PATH_COMMANDS})",
                self.path_cmds
            )));
        }
        Ok(())
    }
}

fn check_render_budget(items: &[DisplayItem]) -> Result<(), CoreError> {
    let mut tracker = RenderBudgetTracker::default();
    tracker.check(items)
}

#[inline]
fn f64_key(v: f64) -> u64 {
    if v == 0.0 {
        0.0_f64.to_bits()
    } else {
        v.to_bits()
    }
}

#[inline]
fn axis_scale_key(scale: AxisScale) -> u8 {
    match scale {
        AxisScale::Linear => 0,
        AxisScale::Log10 => 1,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CurveSampleKey {
    world_x_range: [u64; 2],
    world_y_range: [u64; 2],
    mapped_y_range: [u64; 2],
    scale_x: u64,
    scale_y: u64,
    x_scale: u8,
    y_scale: u8,
}

impl CurveSampleKey {
    pub(super) fn from_transform(tf: &ViewportTransform) -> Self {
        Self {
            world_x_range: [f64_key(tf.world_x_range[0]), f64_key(tf.world_x_range[1])],
            world_y_range: [f64_key(tf.world_y_range[0]), f64_key(tf.world_y_range[1])],
            mapped_y_range: [f64_key(tf.mapped_y_range[0]), f64_key(tf.mapped_y_range[1])],
            scale_x: f64_key(tf.scale_x),
            scale_y: f64_key(tf.scale_y),
            x_scale: axis_scale_key(tf.x_scale),
            y_scale: axis_scale_key(tf.y_scale),
        }
    }
}

pub(super) enum CachedCurveSamples {
    Polylines {
        polylines: Vec<Vec<SamplePoint>>,
        evals: usize,
    },
    Piecewise {
        branch_polylines: Vec<Vec<Vec<SamplePoint>>>,
        evals: usize,
    },
}

pub(super) struct CachedCurveEntry {
    pub(super) key: CurveSampleKey,
    pub(super) samples: CachedCurveSamples,
}

struct RenderCoreOutput {
    display_list: DisplayList,
    tf: ViewportTransform,
    obstacles: ObstacleField,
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
    OdeCurve {
        points: Vec<WorldPoint>,
    },
    Contour {
        expr: CompiledExpr,
        levels: Vec<f64>,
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

#[derive(Debug, Clone)]
pub struct StepFrameRender {
    pub step: u32,
    pub title: Option<String>,
    pub display_list: DisplayList,
    pub quality: QualityReport,
}

pub struct SceneSession {
    pub(crate) compiled: CompiledScene,
    pub(crate) viewport: Viewport,
    pub(crate) base_viewport: Viewport,
    pub(super) auto_x_eligible: bool,
    pub(super) auto_y_eligible: bool,
    pub(super) auto_fit_3d_eligible: bool,
    pub(super) theme: ThemeMode,
    pub(crate) camera3d: Option<Camera3D>,
    pub(crate) base_camera3d: Option<Camera3D>,
    pub(super) param_overrides: HashMap<NodeId, f64>,
    pub(super) step_param_overrides: HashMap<NodeId, f64>,
    pub(super) free_point_overrides: HashMap<NodeId, WorldPoint>,
    pub(super) on_curve_overrides: HashMap<NodeId, f64>,
    pub(super) visibility_overrides: HashMap<NodeId, bool>,
    pub(super) highlighted_nodes: HashSet<NodeId>,
    pub(super) active_step: Option<u32>,
    pub(crate) geo_cache: HashMap<NodeId, EvaluatedNode>,
    pub(super) dirty_nodes: HashSet<NodeId>,
    pub(super) curve_sample_cache: HashMap<NodeId, CachedCurveEntry>,
    #[cfg(test)]
    pub(super) curve_sample_misses: usize,
    pub(crate) hit_index: HitIndex,
}

impl SceneSession {
    pub fn new(compiled: CompiledScene) -> Self {
        let viewport = compiled.scene.viewport.clone();
        let base_viewport = viewport.clone();
        let auto_x_eligible = viewport.auto_x;
        let auto_y_eligible = viewport.auto_y;
        let theme = compiled.scene.theme;
        let camera3d = compiled.scene.camera3d.clone();
        let base_camera3d = camera3d.clone();
        let auto_fit_3d_eligible = camera3d.as_ref().is_some_and(|c| c.auto_fit);
        let dirty_nodes: HashSet<NodeId> = compiled.topo_order.iter().cloned().collect();
        let mut session = Self {
            compiled,
            viewport,
            base_viewport,
            auto_x_eligible,
            auto_y_eligible,
            auto_fit_3d_eligible,
            theme,
            camera3d,
            base_camera3d,
            param_overrides: HashMap::new(),
            step_param_overrides: HashMap::new(),
            free_point_overrides: HashMap::new(),
            on_curve_overrides: HashMap::new(),
            visibility_overrides: HashMap::new(),
            highlighted_nodes: HashSet::new(),
            active_step: None,
            geo_cache: HashMap::new(),
            dirty_nodes,
            curve_sample_cache: HashMap::new(),
            #[cfg(test)]
            curve_sample_misses: 0,
            hit_index: HitIndex::default(),
        };
        session.resolve_auto_framing();
        session.base_viewport = session.viewport.clone();
        session.base_camera3d = session.camera3d.clone();
        session
    }

    pub fn camera3d(&self) -> Option<&Camera3D> {
        self.camera3d.as_ref()
    }

    pub fn scene(&self) -> &figra_scene::Scene {
        &self.compiled.scene
    }

    pub fn into_scene(self) -> figra_scene::Scene {
        self.compiled.scene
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
        self.auto_x_eligible = viewport.auto_x;
        self.auto_y_eligible = viewport.auto_y;
        self.viewport = viewport.clone();
        self.base_viewport = viewport;
        self.mark_viewport_dependent_dirty();
        if self.viewport.auto_x || self.viewport.auto_y {
            self.resolve_auto_framing();
        }
        self.base_viewport = self.viewport.clone();
        self.apply_active_step_framing();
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
        self.auto_fit_3d_eligible = false;
        let mut cam = self.camera3d.clone().unwrap_or_default();
        cam.auto_fit = false;
        cam.yaw_deg = yaw_deg;
        cam.pitch_deg = pitch_deg.clamp(-89.0, 89.0);
        cam.zoom = zoom.clamp(0.1, 20.0);
        self.camera3d = Some(cam.clone());
        self.base_camera3d = Some(cam);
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

    pub(crate) fn refresh_auto_framing_if_eligible(&mut self) {
        let needs_auto_2d = self.auto_x_eligible || self.auto_y_eligible;
        let needs_auto_3d = self.auto_fit_3d_eligible && self.base_camera3d.is_some();
        if !needs_auto_2d && !needs_auto_3d {
            return;
        }
        if needs_auto_2d {
            let mut base_vp = self.base_viewport.clone();
            base_vp.width = self.viewport.width;
            base_vp.height = self.viewport.height;
            base_vp.padding = self.viewport.padding;
            base_vp.aspect_lock = self.viewport.aspect_lock;
            if self.auto_x_eligible {
                base_vp.auto_x = true;
            }
            if self.auto_y_eligible {
                base_vp.auto_y = true;
            }
            self.viewport = base_vp;
        }
        if needs_auto_3d && let Some(mut base_cam) = self.base_camera3d.clone() {
            base_cam.auto_fit = true;
            self.camera3d = Some(base_cam);
        }
        self.resolve_auto_framing();
        if needs_auto_2d {
            self.base_viewport = self.viewport.clone();
        }
        if needs_auto_3d {
            self.base_camera3d = self.camera3d.clone();
        }
        self.apply_active_step_framing();
    }

    fn apply_active_step_framing(&mut self) {
        let spec = self.active_step.and_then(|k| {
            self.compiled
                .scene
                .steps
                .iter()
                .find(|s| s.step == k)
                .cloned()
        });

        let mut target_vp = self.base_viewport.clone();
        target_vp.width = self.viewport.width;
        target_vp.height = self.viewport.height;
        target_vp.padding = self.viewport.padding;
        target_vp.aspect_lock = self.viewport.aspect_lock;
        if let Some(range_ov) = spec.as_ref().and_then(|s| s.range.as_ref()) {
            if let Some(xr) = range_ov.x_range {
                target_vp.x_range = xr;
                target_vp.auto_x = false;
            }
            if let Some(yr) = range_ov.y_range {
                target_vp.y_range = yr;
                target_vp.auto_y = false;
            }
        }
        if self.viewport.x_range != target_vp.x_range || self.viewport.y_range != target_vp.y_range
        {
            self.viewport = target_vp;
            self.mark_viewport_dependent_dirty();
        }

        if let Some(cam_ov) = spec.as_ref().and_then(|s| s.camera.as_ref()) {
            let mut cam = self.base_camera3d.clone().unwrap_or_default();
            cam.auto_fit = false;
            if let Some(yaw) = cam_ov.yaw_deg {
                cam.yaw_deg = yaw;
            }
            if let Some(pitch) = cam_ov.pitch_deg {
                cam.pitch_deg = pitch.clamp(-89.0, 89.0);
            }
            if let Some(zoom) = cam_ov.zoom {
                cam.zoom = zoom.clamp(0.1, 20.0);
            }
            self.camera3d = Some(cam);
        } else {
            self.camera3d = self.base_camera3d.clone();
        }
    }

    pub(crate) fn is_node_framable(&self, node: &SceneNode) -> bool {
        if node.id.0.starts_with("_drop_") {
            let owner = match &node.kind {
                NodeKind::Point {
                    def: PointDef::FootOfPerpendicular { point, .. },
                    ..
                } => Some(point),
                NodeKind::Segment {
                    a: VecEndpoint2d::Node(point),
                    ..
                } => Some(point),
                _ => None,
            };
            if let Some(owner_id) = owner
                && !owner_id.0.starts_with("_drop_")
                && let Some(owner_node) = self.compiled.nodes_by_id.get(owner_id)
            {
                return self.is_node_framable(owner_node);
            }
        }
        self.visibility_overrides
            .get(&node.id)
            .copied()
            .unwrap_or(node.visible)
            || node.step.is_some()
            || node.step_end.is_some()
    }

    pub fn is_node_visible(&self, node: &SceneNode) -> bool {
        if node.id.0.starts_with("_drop_") {
            let owner = match &node.kind {
                NodeKind::Point {
                    def: PointDef::FootOfPerpendicular { point, .. },
                    ..
                } => Some(point),
                NodeKind::Segment {
                    a: VecEndpoint2d::Node(point),
                    ..
                } => Some(point),
                _ => None,
            };
            if let Some(owner_id) = owner
                && !owner_id.0.starts_with("_drop_")
                && let Some(owner_node) = self.compiled.nodes_by_id.get(owner_id)
            {
                return self.is_node_visible(owner_node);
            }
        }
        if let Some(active) = self.active_step
            && !node.is_active_at_step(active)
        {
            return false;
        }
        self.visibility_overrides
            .get(&node.id)
            .copied()
            .unwrap_or(node.visible)
    }

    pub fn set_node_visible(&mut self, id: &NodeId, visible: bool) -> Result<(), CoreError> {
        let Some(node) = self.compiled.nodes_by_id.get(id) else {
            return Err(CoreError::Eval {
                node: id.0.clone(),
                reason: "unknown node".to_owned(),
            });
        };
        if visible == node.visible {
            self.visibility_overrides.remove(id);
        } else {
            self.visibility_overrides.insert(id.clone(), visible);
        }
        self.refresh_auto_framing_if_eligible();
        Ok(())
    }

    pub fn reset_visibility(&mut self) {
        self.visibility_overrides.clear();
        self.refresh_auto_framing_if_eligible();
    }

    pub fn set_highlighted_nodes(&mut self, ids: Vec<NodeId>) -> Result<(), CoreError> {
        let mut valid = HashSet::with_capacity(ids.len());
        for id in ids {
            if !self.compiled.nodes_by_id.contains_key(&id) {
                return Err(CoreError::Eval {
                    node: id.0,
                    reason: "unknown node".to_owned(),
                });
            }
            valid.insert(id);
        }
        self.highlighted_nodes = valid;
        Ok(())
    }

    pub fn clear_highlights(&mut self) {
        self.highlighted_nodes.clear();
    }

    pub fn max_step(&self) -> u32 {
        let node_max = self
            .compiled
            .scene
            .nodes
            .iter()
            .filter_map(|n| n.max_step_ref())
            .max()
            .unwrap_or(0);
        let spec_max = self
            .compiled
            .scene
            .steps
            .iter()
            .map(|s| s.step)
            .max()
            .unwrap_or(0);
        node_max.max(spec_max)
    }

    pub fn has_multi_frame_state(&self) -> bool {
        self.compiled
            .scene
            .nodes
            .iter()
            .any(|n| n.step_end.is_some())
            || self
                .compiled
                .scene
                .steps
                .iter()
                .any(|s| s.has_frame_overrides())
    }

    pub(crate) fn effective_param_value(&self, id: &NodeId, default_value: f64) -> f64 {
        self.param_overrides
            .get(id)
            .copied()
            .or_else(|| self.step_param_overrides.get(id).copied())
            .unwrap_or(default_value)
    }

    pub fn set_active_step(
        &mut self,
        step: Option<u32>,
        auto_highlight: bool,
    ) -> Result<(), CoreError> {
        let max_s = self.max_step();
        if let Some(s) = step
            && s > max_s
        {
            return Err(CoreError::Eval {
                node: format!("step {s}"),
                reason: format!("step {s} exceeds max_step {max_s}"),
            });
        }
        self.active_step = step;

        let spec = step.and_then(|k| {
            self.compiled
                .scene
                .steps
                .iter()
                .find(|s| s.step == k)
                .cloned()
        });

        // 1) Step-level parameter overrides
        let prev_step_params: Vec<NodeId> = self.step_param_overrides.keys().cloned().collect();
        let next_step_params: HashMap<NodeId, f64> = spec
            .as_ref()
            .map(|s| {
                s.params
                    .iter()
                    .map(|ov| (ov.param.clone(), ov.value))
                    .collect()
            })
            .unwrap_or_default();
        let mut touched_params: HashSet<NodeId> = prev_step_params.into_iter().collect();
        touched_params.extend(next_step_params.keys().cloned());

        let mut old_effective: HashMap<NodeId, f64> = HashMap::with_capacity(touched_params.len());
        for pid in &touched_params {
            if let Some(node) = self.compiled.nodes_by_id.get(pid)
                && let NodeKind::Param { value, .. } = node.kind
            {
                old_effective.insert(pid.clone(), self.effective_param_value(pid, value));
            }
            self.param_overrides.remove(pid);
        }
        self.step_param_overrides = next_step_params;
        for pid in &touched_params {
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

        // 2-3) Step-level viewport range and 3D camera overrides
        self.apply_active_step_framing();

        // 4) Auto-highlight for the active step
        if auto_highlight {
            match step {
                Some(k) if k >= 1 => {
                    let focus_from_spec = spec
                        .as_ref()
                        .filter(|s| !s.focus.is_empty())
                        .map(|s| s.focus.iter().cloned().collect::<HashSet<_>>());
                    self.highlighted_nodes = focus_from_spec.unwrap_or_else(|| {
                        self.compiled
                            .scene
                            .nodes
                            .iter()
                            .filter(|n| {
                                n.step == Some(k)
                                    && !matches!(n.kind, NodeKind::Param { .. })
                                    && self.is_node_visible(n)
                            })
                            .map(|n| n.id.clone())
                            .collect()
                    });
                }
                _ => {
                    self.highlighted_nodes.clear();
                }
            }
        }
        Ok(())
    }

    /// Evaluates and renders a sequence of step frames (default: `1..=max_step`) and
    /// restores the session's prior step, parameter, highlight, viewport, and camera state.
    pub fn render_step_frames(
        &mut self,
        measurer: &dyn LabelMeasurer,
        steps: Option<&[u32]>,
        include_axis_labels: bool,
        include_node_labels: bool,
    ) -> Result<Vec<StepFrameRender>, CoreError> {
        let max_s = self.max_step();
        if max_s == 0 {
            return Err(CoreError::Eval {
                node: "step".to_owned(),
                reason: "scene defines no steps".to_owned(),
            });
        }
        let target_steps: Vec<u32> = match steps {
            Some(list) => {
                if list.is_empty() {
                    return Err(CoreError::Eval {
                        node: "step".to_owned(),
                        reason: "step list must not be empty".to_owned(),
                    });
                }
                if list.len() > figra_scene::MAX_STEPS {
                    return Err(CoreError::ResourceLimitExceeded(format!(
                        "requested step count {} exceeds limit ({})",
                        list.len(),
                        figra_scene::MAX_STEPS
                    )));
                }
                for &k in list {
                    if k == 0 || k > max_s {
                        return Err(CoreError::Eval {
                            node: format!("step {k}"),
                            reason: format!("step {k} out of range (expected 1..={max_s})"),
                        });
                    }
                }
                list.to_vec()
            }
            None => (1..=max_s).collect(),
        };

        let saved_active_step = self.active_step;
        let saved_highlights = self.highlighted_nodes.clone();
        let saved_param_overrides = self.param_overrides.clone();
        let saved_step_param_overrides = self.step_param_overrides.clone();
        let saved_viewport = self.viewport.clone();
        let saved_camera3d = self.camera3d.clone();
        let saved_hit_index = std::mem::take(&mut self.hit_index);

        let result = (|| -> Result<Vec<StepFrameRender>, CoreError> {
            let mut frames = Vec::with_capacity(target_steps.len());
            for k in target_steps {
                self.set_active_step(Some(k), true)?;
                let rendered = self.render_with_quality_for_labels(
                    measurer,
                    include_axis_labels,
                    include_node_labels,
                )?;
                let title = self
                    .compiled
                    .scene
                    .steps
                    .iter()
                    .find(|s| s.step == k)
                    .and_then(|s| s.title.clone());
                frames.push(StepFrameRender {
                    step: k,
                    title,
                    display_list: rendered.display_list,
                    quality: rendered.quality,
                });
            }
            Ok(frames)
        })();

        // Restore full session state regardless of success or failure.
        let mut touched_params: HashSet<NodeId> =
            self.step_param_overrides.keys().cloned().collect();
        touched_params.extend(saved_step_param_overrides.keys().cloned());
        touched_params.extend(saved_param_overrides.keys().cloned());

        self.active_step = saved_active_step;
        self.highlighted_nodes = saved_highlights;
        self.param_overrides = saved_param_overrides;
        self.step_param_overrides = saved_step_param_overrides;
        if self.viewport.x_range != saved_viewport.x_range
            || self.viewport.y_range != saved_viewport.y_range
        {
            self.viewport = saved_viewport;
            self.mark_viewport_dependent_dirty();
        } else {
            self.viewport = saved_viewport;
        }
        self.camera3d = saved_camera3d;
        self.hit_index = saved_hit_index;
        for pid in touched_params {
            self.mark_dirty(&pid);
        }

        result
    }

    pub fn teaching_state(&self) -> TeachingState {
        let max_step = self.max_step();
        let is_listed_node = |n: &SceneNode| -> bool {
            if matches!(n.kind, NodeKind::Param { .. }) {
                return false;
            }
            let id = n.id.0.as_str();
            if id.starts_with("_pt_") || id.starts_with("_drop_") {
                return false;
            }
            if id.starts_with("_anon_") {
                return n.step.is_some() || n.label.is_some();
            }
            true
        };

        let mut nodes = Vec::new();
        for n in &self.compiled.scene.nodes {
            if !is_listed_node(n) {
                continue;
            }
            let base_visible = self
                .visibility_overrides
                .get(&n.id)
                .copied()
                .unwrap_or(n.visible);
            let hidden_by_step =
                matches!(self.active_step, Some(active) if !n.is_active_at_step(active));
            let visible = base_visible && !hidden_by_step;
            let label = n.label.as_ref().map(|l| l.latex.clone()).or_else(|| {
                if let NodeKind::Label { latex, .. } = &n.kind {
                    Some(latex.clone())
                } else {
                    None
                }
            });
            nodes.push(TeachingNodeInfo {
                id: n.id.0.clone(),
                kind: node_kind_name(&n.kind).to_owned(),
                label,
                visible,
                base_visible,
                hidden_by_step,
                interactive: n.interactive,
                step: n.step,
                step_end: n.step_end,
                highlighted: self.highlighted_nodes.contains(&n.id),
            });
        }

        let mut steps = Vec::new();
        for step_num in 1..=max_step {
            let spec = self
                .compiled
                .scene
                .steps
                .iter()
                .find(|s| s.step == step_num);
            let node_ids: Vec<String> = self
                .compiled
                .scene
                .nodes
                .iter()
                .filter(|n| is_listed_node(n) && n.is_active_at_step(step_num))
                .map(|n| n.id.0.clone())
                .collect();
            let params = spec
                .map(|s| {
                    s.params
                        .iter()
                        .map(|ov| (ov.param.0.clone(), ov.value))
                        .collect()
                })
                .unwrap_or_default();
            steps.push(TeachingStepInfo {
                step: step_num,
                title: spec.and_then(|s| s.title.clone()),
                focus: spec
                    .map(|s| s.focus.iter().map(|id| id.0.clone()).collect())
                    .unwrap_or_default(),
                node_ids,
                params,
            });
        }

        let mut highlighted_nodes: Vec<String> = self
            .compiled
            .scene
            .nodes
            .iter()
            .filter(|n| self.highlighted_nodes.contains(&n.id))
            .map(|n| n.id.0.clone())
            .collect();
        if highlighted_nodes.len() != self.highlighted_nodes.len() {
            let mut extra: Vec<String> = self
                .highlighted_nodes
                .iter()
                .map(|id| id.0.clone())
                .filter(|id| !highlighted_nodes.contains(id))
                .collect();
            extra.sort();
            highlighted_nodes.extend(extra);
        }

        let visibility_overrides = self
            .visibility_overrides
            .iter()
            .map(|(k, v)| (k.0.clone(), *v))
            .collect();

        TeachingState {
            active_step: self.active_step,
            max_step,
            steps,
            highlighted_nodes,
            visibility_overrides,
            nodes,
        }
    }

    fn apply_highlight_emphasis(&self, items: Vec<DisplayItem>) -> Vec<DisplayItem> {
        if self.highlighted_nodes.is_empty() {
            return items;
        }
        let has_rendered_highlight = items.iter().any(|item| match item {
            DisplayItem::Path { source, .. }
            | DisplayItem::Fill { source, .. }
            | DisplayItem::PointMarker { source, .. }
            | DisplayItem::ArrowHead { source, .. }
            | DisplayItem::MathLabel { source, .. } => source
                .as_ref()
                .is_some_and(|id| self.highlighted_nodes.contains(id)),
        });
        if !has_rendered_highlight {
            return items;
        }
        let mut base_geom: Vec<DisplayItem> = Vec::with_capacity(items.len());
        let mut hi_fills: Vec<DisplayItem> = Vec::new();
        let mut hi_paths: Vec<DisplayItem> = Vec::new();
        let mut hi_points: Vec<DisplayItem> = Vec::new();
        let mut hi_arrows: Vec<DisplayItem> = Vec::new();
        let mut base_labels: Vec<DisplayItem> = Vec::new();
        let mut hi_labels: Vec<DisplayItem> = Vec::new();

        for item in items {
            let is_highlighted = match &item {
                DisplayItem::Path { source, .. }
                | DisplayItem::Fill { source, .. }
                | DisplayItem::PointMarker { source, .. }
                | DisplayItem::ArrowHead { source, .. }
                | DisplayItem::MathLabel { source, .. } => source
                    .as_ref()
                    .is_some_and(|id| self.highlighted_nodes.contains(id)),
            };

            if is_highlighted {
                match item {
                    DisplayItem::Fill {
                        source,
                        commands,
                        mut fill,
                        clipped,
                    } => {
                        fill.opacity = (fill.opacity * 1.35).min(0.65);
                        hi_fills.push(DisplayItem::Fill {
                            source,
                            commands,
                            fill,
                            clipped,
                        });
                    }
                    DisplayItem::Path {
                        source,
                        commands,
                        mut stroke,
                        clipped,
                        label_bound,
                    } => {
                        let mut halo_stroke = stroke.clone();
                        halo_stroke.width = stroke.width + 5.0;
                        halo_stroke.dash = DashPattern::Solid;
                        halo_stroke.opacity = 0.22;
                        hi_paths.push(DisplayItem::Path {
                            source: source.clone(),
                            commands: commands.clone(),
                            stroke: halo_stroke,
                            clipped,
                            label_bound,
                        });
                        stroke.width = (stroke.width * 1.3).max(stroke.width + 0.6);
                        stroke.opacity = stroke.opacity.max(0.95);
                        hi_paths.push(DisplayItem::Path {
                            source,
                            commands,
                            stroke,
                            clipped,
                            label_bound,
                        });
                    }
                    DisplayItem::PointMarker {
                        source,
                        center,
                        radius_px,
                        shape,
                        fill,
                        stroke,
                        ..
                    } => {
                        if shape != PointMarker::None {
                            let halo_fill = if matches!(
                                shape,
                                PointMarker::Hollow
                                    | PointMarker::Cross
                                    | PointMarker::Plus
                                    | PointMarker::CircleCross
                                    | PointMarker::CircleDot
                            ) {
                                stroke
                                    .as_ref()
                                    .map(|s| s.color.clone())
                                    .unwrap_or_else(|| fill.clone())
                            } else {
                                fill.clone()
                            };
                            hi_points.push(DisplayItem::PointMarker {
                                source: source.clone(),
                                center,
                                radius_px: radius_px + 4.5,
                                shape: PointMarker::Solid,
                                fill: halo_fill,
                                stroke: None,
                                opacity: 0.24,
                            });
                            hi_points.push(DisplayItem::PointMarker {
                                source,
                                center,
                                radius_px: radius_px + 1.2,
                                shape,
                                fill,
                                stroke,
                                opacity: 1.0,
                            });
                        }
                    }
                    DisplayItem::ArrowHead {
                        source,
                        tip,
                        dir,
                        size_px,
                        color,
                        opacity,
                        label_bound,
                    } => {
                        hi_arrows.push(DisplayItem::ArrowHead {
                            source,
                            tip,
                            dir,
                            size_px: size_px * 1.15,
                            color,
                            opacity: opacity.max(0.95),
                            label_bound,
                        });
                    }
                    DisplayItem::MathLabel {
                        source,
                        box_rect,
                        baseline_y,
                        anchor,
                        latex,
                        font_size,
                        color,
                        ..
                    } => {
                        hi_labels.push(DisplayItem::MathLabel {
                            source,
                            box_rect,
                            baseline_y,
                            anchor,
                            latex,
                            font_size,
                            color,
                            opacity: 1.0,
                        });
                    }
                }
            } else {
                match item {
                    DisplayItem::MathLabel {
                        source,
                        box_rect,
                        baseline_y,
                        anchor,
                        latex,
                        font_size,
                        color,
                        opacity,
                    } => {
                        let next_op = if source.is_some() {
                            (opacity * 0.28).clamp(0.05, 1.0)
                        } else {
                            opacity
                        };
                        base_labels.push(DisplayItem::MathLabel {
                            source,
                            box_rect,
                            baseline_y,
                            anchor,
                            latex,
                            font_size,
                            color,
                            opacity: next_op,
                        });
                    }
                    DisplayItem::Path {
                        source,
                        commands,
                        mut stroke,
                        clipped,
                        label_bound,
                    } => {
                        if source.is_some() {
                            stroke.opacity = (stroke.opacity * 0.22).clamp(0.05, 1.0);
                        }
                        base_geom.push(DisplayItem::Path {
                            source,
                            commands,
                            stroke,
                            clipped,
                            label_bound,
                        });
                    }
                    DisplayItem::Fill {
                        source,
                        commands,
                        mut fill,
                        clipped,
                    } => {
                        if source.is_some() {
                            fill.opacity *= 0.22;
                            fill.background_opacity *= 0.22;
                        }
                        base_geom.push(DisplayItem::Fill {
                            source,
                            commands,
                            fill,
                            clipped,
                        });
                    }
                    DisplayItem::PointMarker {
                        source,
                        center,
                        radius_px,
                        shape,
                        fill,
                        mut stroke,
                        opacity,
                    } => {
                        let next_op = if source.is_some() {
                            if let Some(s) = &mut stroke {
                                s.opacity *= 0.25;
                            }
                            (opacity * 0.25).clamp(0.05, 1.0)
                        } else {
                            opacity
                        };
                        base_geom.push(DisplayItem::PointMarker {
                            source,
                            center,
                            radius_px,
                            shape,
                            fill,
                            stroke,
                            opacity: next_op,
                        });
                    }
                    DisplayItem::ArrowHead {
                        source,
                        tip,
                        dir,
                        size_px,
                        color,
                        opacity,
                        label_bound,
                    } => {
                        let next_op = if source.is_some() {
                            (opacity * 0.22).clamp(0.05, 1.0)
                        } else {
                            opacity
                        };
                        base_geom.push(DisplayItem::ArrowHead {
                            source,
                            tip,
                            dir,
                            size_px,
                            color,
                            opacity: next_op,
                            label_bound,
                        });
                    }
                }
            }
        }

        base_geom.extend(hi_fills);
        base_geom.extend(hi_paths);
        base_geom.extend(hi_points);
        base_geom.extend(hi_arrows);
        base_geom.extend(base_labels);
        base_geom.extend(hi_labels);
        base_geom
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
            if self.dirty_nodes.insert(id.clone()) {
                self.curve_sample_cache.remove(&id);
                if let Some(children) = self.compiled.dependents.get(&id) {
                    for c in children {
                        queue.push_back(c.clone());
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn curve_sample_misses(&self) -> usize {
        self.curve_sample_misses
    }

    #[cfg(test)]
    pub(crate) fn reset_curve_sample_misses(&mut self) {
        self.curve_sample_misses = 0;
    }

    pub fn render(&mut self, measurer: &dyn LabelMeasurer) -> Result<DisplayList, CoreError> {
        self.render_for_labels(measurer, true, true)
    }

    pub fn render_for_labels(
        &mut self,
        measurer: &dyn LabelMeasurer,
        include_axis_labels: bool,
        include_node_labels: bool,
    ) -> Result<DisplayList, CoreError> {
        self.render_core(measurer, include_axis_labels, include_node_labels)
            .map(|out| out.display_list)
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
        let out = self.render_core(measurer, include_axis_labels, include_node_labels)?;
        let quality = audit_render(self, &out.tf, &out.display_list, &out.obstacles);
        Ok(RenderWithQuality {
            display_list: out.display_list,
            quality,
        })
    }

    fn render_core(
        &mut self,
        measurer: &dyn LabelMeasurer,
        include_axis_labels: bool,
        include_node_labels: bool,
    ) -> Result<RenderCoreOutput, CoreError> {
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
        let mut budget = RenderBudgetTracker::default();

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
            budget.check(&items)?;
        }

        let mut ordered_nodes: Vec<(usize, &SceneNode)> =
            self.compiled.scene.nodes.iter().enumerate().collect();
        ordered_nodes.sort_by_key(|(idx, n)| (n.z_index, *idx));

        // Emit fills before strokes so curves and lines stay crisp on top.
        for (_, node) in &ordered_nodes {
            if !self.is_node_visible(node) {
                continue;
            }
            self.emit_node_fills(node, &tf, &mut items);
            budget.check(&items)?;
        }

        let mut curve_cache = std::mem::take(&mut self.curve_sample_cache);
        #[cfg(test)]
        let mut curve_misses = 0usize;
        let stroke_res: Result<(), CoreError> = (|| {
            for (_, node) in &ordered_nodes {
                if !self.is_node_visible(node) {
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
                    &mut curve_cache,
                    #[cfg(test)]
                    &mut curve_misses,
                )?;
                budget.check(&items)?;
            }
            Ok(())
        })();
        self.curve_sample_cache = curve_cache;
        #[cfg(test)]
        {
            self.curve_sample_misses += curve_misses;
        }
        stroke_res?;

        for (_, node) in &ordered_nodes {
            if !self.is_node_visible(node) {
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
            budget.check(&items)?;
        }

        self.emit_3d_scene(
            &ordered_nodes,
            &tf,
            measurer,
            &mut items,
            &mut obstacles,
            &mut pending_labels,
        )?;
        budget.check(&items)?;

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
                opacity: 1.0,
            });
        }
        items = self.apply_highlight_emphasis(items);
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

        Ok(RenderCoreOutput {
            display_list,
            tf,
            obstacles,
        })
    }

    pub(crate) fn collect_param_map(&self) -> HashMap<String, f64> {
        let mut map = HashMap::new();
        for node in &self.compiled.scene.nodes {
            if let NodeKind::Param { value, .. } = node.kind {
                let v = self.effective_param_value(&node.id, value);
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

fn node_kind_name(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Param { .. } => "param",
        NodeKind::FunctionPlot { .. } => "function_plot",
        NodeKind::ParametricPlot { .. } => "parametric_plot",
        NodeKind::PolarPlot { .. } => "polar_plot",
        NodeKind::AreaBetween { .. } => "area_between",
        NodeKind::PolarArea { .. } => "polar_area",
        NodeKind::TangentLine { .. } => "tangent_line",
        NodeKind::ImplicitPlot { .. } => "implicit_plot",
        NodeKind::Band { .. } => "band",
        NodeKind::Asymptote { .. } => "asymptote",
        NodeKind::Point { .. } => "point",
        NodeKind::Segment { .. } => "segment",
        NodeKind::Line { .. } => "line",
        NodeKind::Polygon { .. } => "polygon",
        NodeKind::Circle { .. } => "circle",
        NodeKind::Arc { .. } => "arc",
        NodeKind::Ellipse { .. } => "ellipse",
        NodeKind::AngleMark { .. } => "angle_mark",
        NodeKind::Label { .. } => "label",
        NodeKind::Brace { .. } => "brace",
        NodeKind::PiecewisePlot { .. } => "piecewise_plot",
        NodeKind::Interval { .. } => "interval",
        NodeKind::InequalityRegion { .. } => "inequality_region",
        NodeKind::SlopeField { .. } => "slope_field",
        NodeKind::RiemannSum { .. } => "riemann_sum",
        NodeKind::VectorField { .. } => "vector_field",
        NodeKind::RightAngle3d { .. } => "right_angle3d",
        NodeKind::Point3d { .. } => "point3d",
        NodeKind::Segment3d { .. } => "segment3d",
        NodeKind::Polygon3d { .. } => "polygon3d",
        NodeKind::Solid3d { .. } => "solid3d",
        NodeKind::Surface3d { .. } => "surface3d",
        NodeKind::Revolve3d { .. } => "revolve3d",
        NodeKind::Curve3d { .. } => "curve3d",
        NodeKind::Projection3d { .. } => "projection3d",
        NodeKind::ScanArrow { .. } => "scan_arrow",
        NodeKind::StemPlot { .. } => "stem_plot",
        NodeKind::StepPlot { .. } => "step_plot",
        NodeKind::DataSeries { .. } => "data_series",
        NodeKind::OdeCurve { .. } => "ode_curve",
        NodeKind::ContourPlot { .. } => "contour_plot",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::label::HeuristicLabelMeasurer;
    use crate::quality::{audit_render_count, reset_audit_render_count};
    use figra_scene::Scene;

    #[test]
    fn render_and_render_for_labels_skip_audit_with_exact_parity() {
        let scenes = [
            r#"{
                "viewport": { "width": 460, "height": 320, "x_range": [-3, 3], "y_range": [-2, 4] },
                "nodes": [
                    { "id": "f", "kind": "function_plot", "expr": "0.5*x^2 - 1", "label": { "latex": "f(x)" } },
                    { "id": "P", "kind": "point", "def": { "type": "free", "x": 1.0, "y": 1.0 }, "interactive": true, "label": { "latex": "P" } },
                    { "id": "Q", "kind": "label", "anchor": { "world": { "x": -1.5, "y": 2.0 } }, "latex": "Q" }
                ]
            }"#,
            r#"{
                "viewport": { "width": 460, "height": 320, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
                "camera3d": { "yaw_deg": -45, "pitch_deg": 28, "show_axes": true, "auto_fit": true },
                "nodes": [
                    { "id": "cube", "kind": "solid3d", "solid": { "type": "box", "min": [-1, -1, -1], "max": [1, 1, 1] }, "label": { "latex": "B" } },
                    { "id": "A", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 1, "z": 1 }, "label": { "latex": "A" } }
                ]
            }"#,
        ];

        for json in scenes {
            let scene = Scene::from_json_str(json).unwrap();
            let mut s_fast = SceneSession::new(CompiledScene::compile(scene.clone()).unwrap());
            let mut s_qual = SceneSession::new(CompiledScene::compile(scene).unwrap());

            reset_audit_render_count();
            let dl_fast = s_fast.render(&HeuristicLabelMeasurer).unwrap();
            assert_eq!(audit_render_count(), 0, "render() must skip audit_render");

            let dl_no_node = s_fast
                .render_for_labels(&HeuristicLabelMeasurer, true, false)
                .unwrap();
            assert_eq!(
                audit_render_count(),
                0,
                "render_for_labels() must skip audit_render"
            );

            let res_qual = s_qual.render_with_quality(&HeuristicLabelMeasurer).unwrap();
            assert_eq!(
                audit_render_count(),
                1,
                "render_with_quality() must run audit_render once"
            );
            assert_eq!(dl_fast, res_qual.display_list);

            let res_no_node = s_qual
                .render_with_quality_for_labels(&HeuristicLabelMeasurer, true, false)
                .unwrap();
            assert_eq!(dl_no_node, res_no_node.display_list);

            for (x, y) in [(230.0, 160.0), (260.0, 140.0), (180.0, 200.0)] {
                assert_eq!(
                    s_fast.hit_test_filtered(ScreenPoint::new(x, y), 24.0, true),
                    s_qual.hit_test_filtered(ScreenPoint::new(x, y), 24.0, true)
                );
            }
        }
    }

    fn all_six_plots_scene_json() -> &'static str {
        r#"{
            "viewport": { "width": 520, "height": 360, "x_range": [-4, 4], "y_range": [-3, 3] },
            "steps": [
                { "step": 1, "params": [{ "param": "a", "value": 1.0 }] },
                { "step": 2, "params": [{ "param": "a", "value": 1.8 }], "range": { "x_range": [-3, 3], "y_range": [-2, 2] } }
            ],
            "nodes": [
                { "id": "a", "kind": "param", "value": 1.0, "min": -2.0, "max": 3.0 },
                { "id": "P", "kind": "point", "def": { "type": "free", "x": 0.5, "y": 0.5 }, "interactive": true },
                { "id": "f", "kind": "function_plot", "expr": "a*sin(x)", "domain": [-4, 4] },
                { "id": "pm", "kind": "parametric_plot", "x_expr": "2*cos(t)", "y_expr": "a*sin(t)", "domain": [0, 6.28318] },
                { "id": "pl", "kind": "polar_plot", "r_expr": "1 + 0.4*a*cos(theta)", "domain": [0, 6.28318] },
                { "id": "im", "kind": "implicit_plot", "expr": "x^2 + y^2 - a*2.5" },
                { "id": "ct", "kind": "contour_plot", "expr": "x^2 - y^2", "levels": [-1, 0, 1], "grid_x": 36, "grid_y": 28 },
                { "id": "pw", "kind": "piecewise_plot", "branches": [
                    { "expr": "-a", "domain": [-4, 0], "left_closed": true, "right_closed": false },
                    { "expr": "0.5*x", "domain": [0, 4], "left_closed": true, "right_closed": true }
                ] }
            ]
        }"#
    }

    #[test]
    fn curve_sample_cache_reuses_and_invalidates_across_all_six_plot_types() {
        let scene = Scene::from_json_str(all_six_plots_scene_json()).unwrap();
        let mut session = SceneSession::new(CompiledScene::compile(scene.clone()).unwrap());

        session.reset_curve_sample_misses();
        let _dl0 = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(
            session.curve_sample_misses(),
            6,
            "initial render should sample all 6 plot types once"
        );

        // Unrelated point drag, highlight change, and theme change must hit cache for all 6 plots.
        session.reset_curve_sample_misses();
        session
            .set_free_point(&NodeId::from("P"), WorldPoint::new(1.5, -1.0))
            .unwrap();
        session
            .set_highlighted_nodes(vec![NodeId::from("P")])
            .unwrap();
        session.set_theme(ThemeMode::Dark);
        let dl_cached = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(
            session.curve_sample_misses(),
            0,
            "unrelated drag/highlight/theme must not resample any plot"
        );

        let mut fresh = SceneSession::new(CompiledScene::compile(scene.clone()).unwrap());
        fresh
            .set_free_point(&NodeId::from("P"), WorldPoint::new(1.5, -1.0))
            .unwrap();
        fresh
            .set_highlighted_nodes(vec![NodeId::from("P")])
            .unwrap();
        fresh.set_theme(ThemeMode::Dark);
        let dl_fresh = fresh.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(dl_cached, dl_fresh);

        // Parameter change invalidates dependent plots (f, pm, pl, im, pw) while keeping ct cached.
        session.reset_curve_sample_misses();
        session.set_param(&NodeId::from("a"), 2.0).unwrap();
        let dl_param = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(session.curve_sample_misses(), 5);
        fresh.set_param(&NodeId::from("a"), 2.0).unwrap();
        assert_eq!(dl_param, fresh.render(&HeuristicLabelMeasurer).unwrap());

        // Viewport range change invalidates all 6 plots.
        session.reset_curve_sample_misses();
        let mut vp = session.viewport().clone();
        vp.x_range = [-3.0, 3.0];
        session.set_viewport(vp.clone());
        let dl_vp = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(session.curve_sample_misses(), 6);
        fresh.set_viewport(vp.clone());
        assert_eq!(dl_vp, fresh.render(&HeuristicLabelMeasurer).unwrap());

        // Canvas size change changes scale_x/scale_y and invalidates all 6 plots.
        session.reset_curve_sample_misses();
        vp.width = 640.0;
        session.set_viewport(vp.clone());
        let dl_size = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(session.curve_sample_misses(), 6);
        fresh.set_viewport(vp);
        assert_eq!(dl_size, fresh.render(&HeuristicLabelMeasurer).unwrap());

        // Active step with param & range overrides invalidates and matches a fresh session.
        session.reset_curve_sample_misses();
        session.set_active_step(Some(2), true).unwrap();
        let dl_step = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(session.curve_sample_misses(), 6);
        fresh.set_active_step(Some(2), true).unwrap();
        assert_eq!(dl_step, fresh.render(&HeuristicLabelMeasurer).unwrap());
    }
}
