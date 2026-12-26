use crate::{
    ColorRole, ColorSpec, DashPattern, ExprOrNum, FillStyle, LabelAnchor, LabelPlacement, NodeId,
    NodeLabel, PointCoordRef, PointMarker, PointStyle, ScalarRef, StrokeStyle,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneNode {
    pub id: NodeId,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub z_index: i32,
    #[serde(
        default,
        rename = "reveal_step",
        skip_serializing_if = "Option::is_none"
    )]
    pub step: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_end: Option<u32>,
    #[serde(default)]
    pub label: Option<NodeLabel>,
    #[serde(flatten)]
    pub kind: NodeKind,
}

impl SceneNode {
    /// Returns `true` when this node should be active at `active_step`.
    pub fn is_active_at_step(&self, active_step: u32) -> bool {
        if let Some(start) = self.step
            && active_step < start
        {
            return false;
        }
        if let Some(end) = self.step_end
            && active_step > end
        {
            return false;
        }
        true
    }

    /// Returns the highest step index referenced by this node's step lifetime.
    pub fn max_step_ref(&self) -> Option<u32> {
        match (self.step, self.step_end) {
            (Some(s), Some(e)) => Some(s.max(e)),
            (Some(s), None) => Some(s),
            (None, Some(e)) => Some(e),
            (None, None) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepParamOverride {
    pub param: NodeId,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRangeOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_range: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepCameraOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSpec {
    pub step: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub focus: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<StepParamOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<StepRangeOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<StepCameraOverride>,
}

impl StepSpec {
    /// Returns `true` when this step overrides parameters, viewport range, or 3D camera.
    pub fn has_frame_overrides(&self) -> bool {
        !self.params.is_empty() || self.range.is_some() || self.camera.is_some()
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeKind {
    Param {
        value: f64,
        #[serde(default)]
        min: Option<f64>,
        #[serde(default)]
        max: Option<f64>,
        #[serde(default)]
        step: Option<f64>,
    },
    FunctionPlot {
        expr: String,
        #[serde(default)]
        var: Option<String>,
        #[serde(default)]
        domain: Option<[ExprOrNum; 2]>,
        #[serde(default)]
        style: StrokeStyle,
    },
    ParametricPlot {
        x_expr: String,
        y_expr: String,
        #[serde(default)]
        var: Option<String>,
        domain: [ExprOrNum; 2],
        #[serde(default)]
        style: StrokeStyle,
    },
    PolarPlot {
        r_expr: String,
        #[serde(default)]
        var: Option<String>,
        domain: [ExprOrNum; 2],
        #[serde(default)]
        style: StrokeStyle,
    },
    AreaBetween {
        upper: CurveBound,
        lower: CurveBound,
        x_range: [ScalarRef; 2],
        #[serde(default)]
        style: FillStyle,
        #[serde(default)]
        stroke: Option<StrokeStyle>,
        #[serde(default)]
        flat_rect: bool,
    },
    PolarArea {
        r_outer: PolarBound,
        r_inner: PolarBound,
        theta_range: [ExprOrNum; 2],
        #[serde(default)]
        style: FillStyle,
        #[serde(default)]
        stroke: Option<StrokeStyle>,
    },
    TangentLine {
        curve: NodeId,
        at: TangentAt,
        #[serde(default)]
        normal: bool,
        #[serde(default)]
        span: LineSpan,
        #[serde(default)]
        style: StrokeStyle,
    },
    ImplicitPlot {
        expr: String,
        #[serde(default)]
        style: StrokeStyle,
    },
    Band {
        span: BandSpan,
        #[serde(default)]
        fill: FillStyle,
        #[serde(default)]
        border: Option<StrokeStyle>,
    },
    Asymptote {
        orientation: AsymptoteKind,
        #[serde(default)]
        style: StrokeStyle,
    },
    Point {
        def: PointDef,
        #[serde(default)]
        marker: PointMarker,
        #[serde(default)]
        style: PointStyle,
    },
    Segment {
        a: VecEndpoint2d,
        b: VecEndpoint2d,
        #[serde(default)]
        arrow_start: bool,
        #[serde(default)]
        arrow_end: bool,
        #[serde(default = "default_arrow_size_px")]
        arrow_size_px: f64,
        #[serde(default)]
        ticks: u8,
        #[serde(default)]
        parallel_marks: u8,
        #[serde(default)]
        style: StrokeStyle,
    },
    Line {
        def: LineDef,
        #[serde(default)]
        style: StrokeStyle,
    },
    Polygon {
        vertices: Vec<NodeId>,
        #[serde(default)]
        stroke: Option<StrokeStyle>,
        #[serde(default)]
        fill: Option<FillStyle>,
    },
    Circle {
        def: CircleDef,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        fill: Option<FillStyle>,
    },
    Arc {
        center: NodeId,
        radius: ExprOrNum,
        start_angle: ExprOrNum,
        end_angle: ExprOrNum,
        #[serde(default)]
        arrow_start: bool,
        #[serde(default)]
        arrow_end: bool,
        #[serde(default = "default_arrow_size_px")]
        arrow_size_px: f64,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        fill: Option<FillStyle>,
    },
    Ellipse {
        center: NodeId,
        rx: ExprOrNum,
        ry: ExprOrNum,
        #[serde(default = "default_zero_eon")]
        rotation: ExprOrNum,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        fill: Option<FillStyle>,
    },
    AngleMark {
        a: NodeId,
        vertex: NodeId,
        b: NodeId,
        mark: AngleMarkKind,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        fill: Option<FillStyle>,
    },
    Label {
        anchor: LabelAnchor,
        latex: String,
        #[serde(default)]
        font_size: Option<f64>,
        #[serde(default)]
        color: Option<ColorSpec>,
        #[serde(default)]
        placement: LabelPlacement,
        #[serde(default)]
        callout: Option<CalloutStyle>,
    },
    Brace {
        a: BraceEndpoint,
        b: BraceEndpoint,
        #[serde(default)]
        side: BraceSide,
        #[serde(default = "default_brace_amp")]
        amplitude_px: f64,
        #[serde(default = "default_brace_offset")]
        offset_px: f64,
        #[serde(default)]
        style: StrokeStyle,
    },
    PiecewisePlot {
        #[serde(default)]
        var: Option<String>,
        branches: Vec<PiecewiseBranch>,
        #[serde(default = "default_true")]
        show_endpoints: bool,
        #[serde(default)]
        style: StrokeStyle,
    },
    Interval {
        range: [IntervalBound; 2],
        #[serde(default = "default_true")]
        left_closed: bool,
        #[serde(default = "default_true")]
        right_closed: bool,
        #[serde(default = "default_interval_level")]
        level: f64,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        fill: Option<FillStyle>,
    },
    InequalityRegion {
        constraints: Vec<InequalityConstraint>,
        #[serde(default)]
        style: FillStyle,
        #[serde(default)]
        border: Option<StrokeStyle>,
        #[serde(default = "default_ineq_resolution")]
        resolution: usize,
    },
    SlopeField {
        dy_dx_expr: String,
        #[serde(default = "default_sf_gx")]
        grid_x: usize,
        #[serde(default = "default_sf_gy")]
        grid_y: usize,
        #[serde(default = "default_sf_len")]
        length_factor: f64,
        #[serde(default)]
        style: StrokeStyle,
    },
    RiemannSum {
        curve: NodeId,
        x_range: [ScalarRef; 2],
        n: usize,
        #[serde(default)]
        mode: RiemannMode,
        #[serde(default)]
        style: FillStyle,
        #[serde(default)]
        stroke: Option<StrokeStyle>,
    },
    VectorField {
        fx_expr: String,
        fy_expr: String,
        #[serde(default = "default_vf_grid")]
        grid_x: usize,
        #[serde(default = "default_vf_grid")]
        grid_y: usize,
        #[serde(default)]
        normalize: bool,
        #[serde(default = "default_vf_scale")]
        scale: f64,
        #[serde(default = "default_vf_arrow")]
        arrow_size_px: f64,
        #[serde(default)]
        style: StrokeStyle,
    },
    RightAngle3d {
        a: NodeId,
        vertex: NodeId,
        b: NodeId,
        #[serde(default)]
        size: Option<ExprOrNum>,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        fill: Option<FillStyle>,
        #[serde(default)]
        hidden_style: Option<StrokeStyle>,
    },
    Point3d {
        def: Point3dDef,
        #[serde(default)]
        marker: PointMarker,
        #[serde(default)]
        style: PointStyle,
    },
    Segment3d {
        a: VecEndpoint3d,
        b: VecEndpoint3d,
        #[serde(default)]
        arrow_end: bool,
        #[serde(default = "default_arrow_size_px")]
        arrow_size_px: f64,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        hidden_style: Option<StrokeStyle>,
    },
    Polygon3d {
        vertices: Vec<NodeId>,
        #[serde(default)]
        fill: Option<FillStyle>,
        #[serde(default)]
        stroke: Option<StrokeStyle>,
        #[serde(default)]
        hidden_stroke: Option<StrokeStyle>,
        #[serde(default = "default_true")]
        occludes: bool,
    },
    Solid3d {
        solid: Solid3dDef,
        #[serde(default)]
        fill: Option<FillStyle>,
        #[serde(default)]
        stroke: StrokeStyle,
        #[serde(default)]
        hidden_style: Option<StrokeStyle>,
        #[serde(default = "default_true")]
        occludes: bool,
    },
    Surface3d {
        def: Surface3dDef,
        #[serde(default = "default_surface_steps")]
        u_steps: usize,
        #[serde(default = "default_surface_steps")]
        v_steps: usize,
        #[serde(default = "default_true")]
        wireframe: bool,
        #[serde(default)]
        fill: Option<FillStyle>,
        #[serde(default)]
        stroke: StrokeStyle,
        #[serde(default = "default_true")]
        occludes: bool,
    },
    Revolve3d {
        expr: String,
        #[serde(default)]
        var: Option<String>,
        domain: [ExprOrNum; 2],
        axis: RevolveAxis,
        #[serde(default = "default_revolve_theta")]
        theta_range: [ExprOrNum; 2],
        #[serde(default = "default_surface_steps")]
        u_steps: usize,
        #[serde(default = "default_revolve_v_steps")]
        v_steps: usize,
        #[serde(default = "default_true")]
        caps: bool,
        #[serde(default = "default_true")]
        wireframe: bool,
        #[serde(default)]
        fill: Option<FillStyle>,
        #[serde(default)]
        stroke: StrokeStyle,
        #[serde(default = "default_true")]
        occludes: bool,
    },
    Curve3d {
        x_expr: String,
        y_expr: String,
        z_expr: String,
        #[serde(default)]
        var: Option<String>,
        domain: [ExprOrNum; 2],
        #[serde(default = "default_curve3d_steps")]
        steps: usize,
        #[serde(default)]
        arrow_end: bool,
        #[serde(default = "default_arrow_size_px")]
        arrow_size_px: f64,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default)]
        hidden_style: Option<StrokeStyle>,
    },
    Projection3d {
        target: NodeId,
        #[serde(default)]
        plane: Plane3d,
        #[serde(default = "default_zero_eon")]
        coord: ExprOrNum,
        #[serde(default = "default_drop_lines")]
        drop_lines: usize,
        #[serde(default)]
        fill: Option<FillStyle>,
        #[serde(default)]
        stroke: StrokeStyle,
        #[serde(default)]
        drop_style: Option<StrokeStyle>,
    },
    ScanArrow {
        region: NodeId,
        direction: ScanDirection,
        at: ExprOrNum,
        #[serde(default = "default_arrow_size_px")]
        arrow_size_px: f64,
        #[serde(default = "default_true")]
        show_endpoints: bool,
        #[serde(default)]
        style: StrokeStyle,
    },
    StemPlot {
        points: Vec<[ExprOrNum; 2]>,
        #[serde(default = "default_stem_radius")]
        dot_radius_px: f64,
        #[serde(default)]
        style: StrokeStyle,
    },
    StepPlot {
        points: Vec<[ExprOrNum; 2]>,
        #[serde(default)]
        domain: Option<[ExprOrNum; 2]>,
        #[serde(default = "default_true")]
        show_jumps: bool,
        #[serde(default)]
        style: StrokeStyle,
    },
    DataSeries {
        points: Vec<DataPoint>,
        #[serde(default)]
        connect: bool,
        #[serde(default)]
        marker: PointMarker,
        #[serde(default)]
        point_style: PointStyle,
        #[serde(default)]
        style: StrokeStyle,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        basis: Option<[VecEndpoint2d; 2]>,
        #[serde(default)]
        interpolation: SeriesInterpolation,
        #[serde(default)]
        closed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<FillStyle>,
    },
    OdeCurve {
        dx_expr: String,
        dy_expr: String,
        start: VecEndpoint2d,
        t_range: [ExprOrNum; 2],
        #[serde(default = "default_ode_steps")]
        steps: usize,
        #[serde(default)]
        arrow_end: bool,
        #[serde(default = "default_arrow_size_px")]
        arrow_size_px: f64,
        #[serde(default)]
        style: StrokeStyle,
    },
    ContourPlot {
        expr: String,
        levels: Vec<ExprOrNum>,
        #[serde(default = "default_contour_grid_x")]
        grid_x: usize,
        #[serde(default = "default_contour_grid_y")]
        grid_y: usize,
        #[serde(default)]
        style: StrokeStyle,
    },
}

impl NodeKind {
    /// Returns the canonical `snake_case` `"kind"` tag matching serde serialization.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Param { .. } => "param",
            Self::FunctionPlot { .. } => "function_plot",
            Self::ParametricPlot { .. } => "parametric_plot",
            Self::PolarPlot { .. } => "polar_plot",
            Self::AreaBetween { .. } => "area_between",
            Self::PolarArea { .. } => "polar_area",
            Self::TangentLine { .. } => "tangent_line",
            Self::ImplicitPlot { .. } => "implicit_plot",
            Self::Band { .. } => "band",
            Self::Asymptote { .. } => "asymptote",
            Self::Point { .. } => "point",
            Self::Segment { .. } => "segment",
            Self::Line { .. } => "line",
            Self::Polygon { .. } => "polygon",
            Self::Circle { .. } => "circle",
            Self::Arc { .. } => "arc",
            Self::Ellipse { .. } => "ellipse",
            Self::AngleMark { .. } => "angle_mark",
            Self::Label { .. } => "label",
            Self::Brace { .. } => "brace",
            Self::PiecewisePlot { .. } => "piecewise_plot",
            Self::Interval { .. } => "interval",
            Self::InequalityRegion { .. } => "inequality_region",
            Self::SlopeField { .. } => "slope_field",
            Self::RiemannSum { .. } => "riemann_sum",
            Self::VectorField { .. } => "vector_field",
            Self::RightAngle3d { .. } => "right_angle3d",
            Self::Point3d { .. } => "point3d",
            Self::Segment3d { .. } => "segment3d",
            Self::Polygon3d { .. } => "polygon3d",
            Self::Solid3d { .. } => "solid3d",
            Self::Surface3d { .. } => "surface3d",
            Self::Revolve3d { .. } => "revolve3d",
            Self::Curve3d { .. } => "curve3d",
            Self::Projection3d { .. } => "projection3d",
            Self::ScanArrow { .. } => "scan_arrow",
            Self::StemPlot { .. } => "stem_plot",
            Self::StepPlot { .. } => "step_plot",
            Self::DataSeries { .. } => "data_series",
            Self::OdeCurve { .. } => "ode_curve",
            Self::ContourPlot { .. } => "contour_plot",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesInterpolation {
    #[default]
    Linear,
    Smooth,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataPoint {
    pub x: ExprOrNum,
    pub y: ExprOrNum,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_err: Option<ExprOrNum>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PointDef {
    Free {
        x: ExprOrNum,
        y: ExprOrNum,
    },
    OnCurve {
        curve: NodeId,
        param: ExprOrNum,
    },
    Midpoint {
        a: NodeId,
        b: NodeId,
    },
    FootOfPerpendicular {
        point: NodeId,
        to: LineRef,
    },
    Intersection {
        a: NodeId,
        b: NodeId,
        #[serde(default)]
        selector: IntersectionSelector,
    },
    Circumcenter {
        a: NodeId,
        b: NodeId,
        c: NodeId,
    },
    Extrema {
        curve: NodeId,
        x_bracket: [ExprOrNum; 2],
        mode: ExtremaMode,
    },
    Lerp {
        a: NodeId,
        b: NodeId,
        t: ExprOrNum,
    },
    Polar {
        #[serde(default)]
        origin: Option<NodeId>,
        r: ExprOrNum,
        theta: ExprOrNum,
    },
    Centroid {
        a: NodeId,
        b: NodeId,
        c: NodeId,
    },
    Incenter {
        a: NodeId,
        b: NodeId,
        c: NodeId,
    },
    Orthocenter {
        a: NodeId,
        b: NodeId,
        c: NodeId,
    },
    Reflect {
        point: NodeId,
        over: LineRef,
    },
    Rotate {
        point: NodeId,
        center: NodeId,
        angle: ExprOrNum,
    },
    AngleBisectorFoot {
        a: NodeId,
        vertex: NodeId,
        b: NodeId,
    },
    CircleTangent {
        point: NodeId,
        circle: NodeId,
        #[serde(default = "default_tangent_side")]
        side: i8,
    },
}

fn default_tangent_side() -> i8 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineRef {
    XAxis,
    YAxis,
    DrawnXAxis,
    DrawnYAxis,
    Node(NodeId),
    Through([NodeId; 2]),
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntersectionSelector {
    #[default]
    Unique,
    Index(usize),
    Leftmost,
    Rightmost,
    Topmost,
    Bottommost,
    NearestTo {
        x: ExprOrNum,
        y: ExprOrNum,
    },
    Bracket {
        x_range: [ExprOrNum; 2],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtremaMode {
    Min,
    Max,
    Stationary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveBound {
    Curve(NodeId),
    Const(ExprOrNum),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolarBound {
    Curve(NodeId),
    Const(ExprOrNum),
    Expr(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandSpan {
    Horizontal([ExprOrNum; 2]),
    Vertical([ExprOrNum; 2]),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TangentAtTagged {
    Point(NodeId),
    Param(ExprOrNum),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TangentAt {
    Num(f64),
    Tagged(TangentAtTagged),
    Point(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSpanKeyword {
    Infinite,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LineSpan {
    Keyword(LineSpanKeyword),
    Local { dx_neg: f64, dx_pos: f64 },
    Radius { radius: f64 },
}

impl Default for LineSpan {
    fn default() -> Self {
        Self::Keyword(LineSpanKeyword::Infinite)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsymptoteKind {
    Vertical(ExprOrNum),
    Horizontal(ExprOrNum),
    Oblique { k: ExprOrNum, b: ExprOrNum },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LineDef {
    Through { a: NodeId, b: NodeId },
    Ray { origin: NodeId, through: NodeId },
    Perpendicular { point: NodeId, to: LineRef },
    Parallel { point: NodeId, to: LineRef },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CircleDef {
    CenterRadius { center: NodeId, radius: ExprOrNum },
    CenterThrough { center: NodeId, through: NodeId },
    Circumcircle { a: NodeId, b: NodeId, c: NodeId },
    Diameter { a: NodeId, b: NodeId },
    Incircle { a: NodeId, b: NodeId, c: NodeId },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AngleMarkKind {
    Arc {
        #[serde(default = "default_arc_radius_px")]
        radius_px: f64,
        #[serde(default = "default_one")]
        count: u8,
    },
    RightAngle {
        #[serde(default = "default_right_angle_px")]
        size_px: f64,
    },
}

fn default_arc_radius_px() -> f64 {
    24.0
}

fn default_one() -> u8 {
    1
}

fn default_right_angle_px() -> f64 {
    11.0
}

fn default_arrow_size_px() -> f64 {
    7.5
}

fn default_brace_amp() -> f64 {
    10.0
}

fn default_brace_offset() -> f64 {
    4.0
}

fn default_interval_level() -> f64 {
    0.5
}

fn default_ineq_resolution() -> usize {
    80
}

fn default_sf_gx() -> usize {
    15
}

fn default_sf_gy() -> usize {
    13
}

fn default_sf_len() -> f64 {
    0.6
}

fn default_3d_segments() -> usize {
    24
}

fn default_surface_steps() -> usize {
    14
}

fn default_revolve_v_steps() -> usize {
    18
}

fn default_revolve_theta() -> [ExprOrNum; 2] {
    [ExprOrNum::Num(0.0), ExprOrNum::Expr("2*pi".to_owned())]
}

fn default_curve3d_steps() -> usize {
    80
}

fn default_ode_steps() -> usize {
    200
}

fn default_contour_grid_x() -> usize {
    80
}

fn default_contour_grid_y() -> usize {
    64
}

fn default_zero_eon() -> ExprOrNum {
    ExprOrNum::Num(0.0)
}

fn default_drop_lines() -> usize {
    4
}

fn default_stem_radius() -> f64 {
    4.0
}

fn default_vf_grid() -> usize {
    11
}

fn default_vf_scale() -> f64 {
    0.72
}

fn default_vf_arrow() -> f64 {
    5.5
}

fn default_callout_arrow() -> f64 {
    6.0
}

fn default_callout_stroke() -> StrokeStyle {
    StrokeStyle {
        color: ColorSpec::Role(ColorRole::Auxiliary),
        width: 1.25,
        dash: DashPattern::Solid,
        opacity: 0.9,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiemannMode {
    Left,
    Right,
    #[default]
    Midpoint,
    Trapezoid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalloutStyle {
    #[serde(default)]
    pub target: Option<LabelAnchor>,
    #[serde(default = "default_callout_stroke")]
    pub stroke: StrokeStyle,
    #[serde(default = "default_callout_arrow")]
    pub arrow_size_px: f64,
}

impl Default for CalloutStyle {
    fn default() -> Self {
        Self {
            target: None,
            stroke: default_callout_stroke(),
            arrow_size_px: default_callout_arrow(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BraceEndpoint {
    World { x: ExprOrNum, y: ExprOrNum },
    Node(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BraceSide {
    #[default]
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PiecewiseBranch {
    pub expr: String,
    pub domain: [ExprOrNum; 2],
    #[serde(default = "default_true")]
    pub left_closed: bool,
    #[serde(default = "default_true")]
    pub right_closed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InfBound {
    #[serde(rename = "-inf")]
    NegInf,
    #[serde(rename = "inf", alias = "+inf")]
    PosInf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IntervalBound {
    Inf(InfBound),
    Finite(ExprOrNum),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InequalityOp {
    Le,
    Lt,
    Ge,
    Gt,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InequalityConstraint {
    pub expr: String,
    pub op: InequalityOp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Point3dDef {
    Free {
        x: ExprOrNum,
        y: ExprOrNum,
        z: ExprOrNum,
    },
    Midpoint {
        a: NodeId,
        b: NodeId,
    },
    Lerp {
        a: NodeId,
        b: NodeId,
        t: ExprOrNum,
    },
    FootOnLine {
        point: NodeId,
        a: NodeId,
        b: NodeId,
    },
    FootOnPlane {
        point: NodeId,
        p0: NodeId,
        p1: NodeId,
        p2: NodeId,
    },
    Centroid {
        points: Vec<NodeId>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Solid3dDef {
    Box {
        min: [ExprOrNum; 3],
        max: [ExprOrNum; 3],
    },
    Prism {
        base: Vec<VecEndpoint3d>,
        extrude: [ExprOrNum; 3],
    },
    Pyramid {
        base: Vec<VecEndpoint3d>,
        apex: VecEndpoint3d,
    },
    Cylinder {
        center: [ExprOrNum; 3],
        radius: ExprOrNum,
        height: ExprOrNum,
        #[serde(default = "default_3d_segments")]
        segments: usize,
    },
    Cone {
        base_center: [ExprOrNum; 3],
        radius: ExprOrNum,
        height: ExprOrNum,
        #[serde(default = "default_3d_segments")]
        segments: usize,
    },
    Sphere {
        center: [ExprOrNum; 3],
        radius: ExprOrNum,
        #[serde(default = "default_3d_segments")]
        segments: usize,
    },
    Polyhedron {
        vertices: Vec<NodeId>,
        faces: Vec<Vec<usize>>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Surface3dDef {
    Explicit {
        z_expr: String,
        #[serde(default)]
        u_var: Option<String>,
        #[serde(default)]
        v_var: Option<String>,
        u_range: [ExprOrNum; 2],
        v_range: [ExprOrNum; 2],
    },
    Parametric {
        x_expr: String,
        y_expr: String,
        z_expr: String,
        #[serde(default)]
        u_var: Option<String>,
        #[serde(default)]
        v_var: Option<String>,
        u_range: [ExprOrNum; 2],
        v_range: [ExprOrNum; 2],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevolveAxis {
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plane3d {
    #[default]
    Xy,
    Xz,
    Yz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanDirection {
    Vertical,
    Horizontal,
    Polar,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VecEndpoint2d {
    World([ExprOrNum; 2]),
    FrameOffset {
        a: Box<VecEndpoint2d>,
        b: Box<VecEndpoint2d>,
        t: f64,
        #[serde(default)]
        along: f64,
        #[serde(default)]
        normal: f64,
    },
    Node(NodeId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VecEndpoint3d {
    World([ExprOrNum; 3]),
    Node(NodeId),
}

impl SceneNode {
    /// Single source of truth for all explicit `NodeId` references held by this node.
    pub fn explicit_node_refs(&self) -> Vec<&NodeId> {
        let mut refs = Vec::new();
        match &self.kind {
            NodeKind::Param { .. }
            | NodeKind::FunctionPlot { .. }
            | NodeKind::ParametricPlot { .. }
            | NodeKind::PolarPlot { .. }
            | NodeKind::ImplicitPlot { .. }
            | NodeKind::Band { .. }
            | NodeKind::Asymptote { .. } => {}
            NodeKind::AreaBetween {
                upper,
                lower,
                x_range,
                ..
            } => {
                if let CurveBound::Curve(id) = upper {
                    refs.push(id);
                }
                if let CurveBound::Curve(id) = lower {
                    refs.push(id);
                }
                for bound in x_range {
                    if let ScalarRef::PointCoord(
                        PointCoordRef::PointX(id) | PointCoordRef::PointY(id),
                    ) = bound
                    {
                        refs.push(id);
                    }
                }
            }
            NodeKind::PolarArea {
                r_outer, r_inner, ..
            } => {
                if let PolarBound::Curve(id) = r_outer {
                    refs.push(id);
                }
                if let PolarBound::Curve(id) = r_inner {
                    refs.push(id);
                }
            }
            NodeKind::TangentLine { curve, at, .. } => {
                refs.push(curve);
                match at {
                    TangentAt::Point(id) | TangentAt::Tagged(TangentAtTagged::Point(id)) => {
                        refs.push(id)
                    }
                    TangentAt::Num(_) | TangentAt::Tagged(TangentAtTagged::Param(_)) => {}
                }
            }
            NodeKind::Point { def, .. } => match def {
                PointDef::Free { .. } => {}
                PointDef::OnCurve { curve, .. } | PointDef::Extrema { curve, .. } => {
                    refs.push(curve);
                }
                PointDef::Midpoint { a, b }
                | PointDef::Intersection { a, b, .. }
                | PointDef::Lerp { a, b, .. } => {
                    refs.push(a);
                    refs.push(b);
                }
                PointDef::Polar { origin, .. } => {
                    if let Some(id) = origin {
                        refs.push(id);
                    }
                }
                PointDef::FootOfPerpendicular { point, to }
                | PointDef::Reflect { point, over: to } => {
                    refs.push(point);
                    push_line_ref(&mut refs, to);
                }
                PointDef::Rotate { point, center, .. } => {
                    refs.push(point);
                    refs.push(center);
                }
                PointDef::Circumcenter { a, b, c }
                | PointDef::Centroid { a, b, c }
                | PointDef::Incenter { a, b, c }
                | PointDef::Orthocenter { a, b, c }
                | PointDef::AngleBisectorFoot { a, vertex: b, b: c } => {
                    refs.push(a);
                    refs.push(b);
                    refs.push(c);
                }
                PointDef::CircleTangent { point, circle, .. } => {
                    refs.push(point);
                    refs.push(circle);
                }
            },
            NodeKind::Segment { a, b, .. } => {
                push_vec2_refs(&mut refs, a);
                push_vec2_refs(&mut refs, b);
            }
            NodeKind::Line { def, .. } => match def {
                LineDef::Through { a, b } => {
                    refs.push(a);
                    refs.push(b);
                }
                LineDef::Ray { origin, through } => {
                    refs.push(origin);
                    refs.push(through);
                }
                LineDef::Perpendicular { point, to } | LineDef::Parallel { point, to } => {
                    refs.push(point);
                    push_line_ref(&mut refs, to);
                }
            },
            NodeKind::Polygon { vertices, .. } => {
                refs.extend(vertices.iter());
            }
            NodeKind::Circle { def, .. } => match def {
                CircleDef::CenterRadius { center, .. } => refs.push(center),
                CircleDef::CenterThrough { center, through } => {
                    refs.push(center);
                    refs.push(through);
                }
                CircleDef::Diameter { a, b } => {
                    refs.push(a);
                    refs.push(b);
                }
                CircleDef::Circumcircle { a, b, c } | CircleDef::Incircle { a, b, c } => {
                    refs.push(a);
                    refs.push(b);
                    refs.push(c);
                }
            },
            NodeKind::Arc { center, .. } | NodeKind::Ellipse { center, .. } => {
                refs.push(center);
            }
            NodeKind::AngleMark { a, vertex, b, .. } => {
                refs.push(a);
                refs.push(vertex);
                refs.push(b);
            }
            NodeKind::Label {
                anchor, callout, ..
            } => {
                push_label_anchor_refs(&mut refs, anchor);
                if let Some(cs) = callout
                    && let Some(target) = &cs.target
                {
                    push_label_anchor_refs(&mut refs, target);
                }
            }
            NodeKind::RiemannSum { curve, x_range, .. } => {
                refs.push(curve);
                for bound in x_range {
                    if let ScalarRef::PointCoord(
                        PointCoordRef::PointX(id) | PointCoordRef::PointY(id),
                    ) = bound
                    {
                        refs.push(id);
                    }
                }
            }
            NodeKind::VectorField { .. } => {}
            NodeKind::RightAngle3d { a, vertex, b, .. } => {
                refs.push(a);
                refs.push(vertex);
                refs.push(b);
            }
            NodeKind::Brace { a, b, .. } => {
                if let BraceEndpoint::Node(id) = a {
                    refs.push(id);
                }
                if let BraceEndpoint::Node(id) = b {
                    refs.push(id);
                }
            }
            NodeKind::PiecewisePlot { .. }
            | NodeKind::Interval { .. }
            | NodeKind::InequalityRegion { .. }
            | NodeKind::SlopeField { .. } => {}
            NodeKind::Point3d { def, .. } => match def {
                Point3dDef::Free { .. } => {}
                Point3dDef::Midpoint { a, b } | Point3dDef::Lerp { a, b, .. } => {
                    refs.push(a);
                    refs.push(b);
                }
                Point3dDef::FootOnLine { point, a, b } => {
                    refs.push(point);
                    refs.push(a);
                    refs.push(b);
                }
                Point3dDef::FootOnPlane { point, p0, p1, p2 } => {
                    refs.push(point);
                    refs.push(p0);
                    refs.push(p1);
                    refs.push(p2);
                }
                Point3dDef::Centroid { points } => refs.extend(points.iter()),
            },
            NodeKind::Segment3d { a, b, .. } => {
                if let VecEndpoint3d::Node(id) = a {
                    refs.push(id);
                }
                if let VecEndpoint3d::Node(id) = b {
                    refs.push(id);
                }
            }
            NodeKind::Polygon3d { vertices, .. } => {
                refs.extend(vertices.iter());
            }
            NodeKind::Solid3d { solid, .. } => match solid {
                Solid3dDef::Polyhedron { vertices, .. } => refs.extend(vertices.iter()),
                Solid3dDef::Prism { base, .. } => {
                    for ep in base {
                        if let VecEndpoint3d::Node(id) = ep {
                            refs.push(id);
                        }
                    }
                }
                Solid3dDef::Pyramid { base, apex } => {
                    for ep in base {
                        if let VecEndpoint3d::Node(id) = ep {
                            refs.push(id);
                        }
                    }
                    if let VecEndpoint3d::Node(id) = apex {
                        refs.push(id);
                    }
                }
                _ => {}
            },
            NodeKind::Surface3d { .. }
            | NodeKind::Revolve3d { .. }
            | NodeKind::Curve3d { .. }
            | NodeKind::StemPlot { .. }
            | NodeKind::StepPlot { .. }
            | NodeKind::ContourPlot { .. } => {}
            NodeKind::OdeCurve { start, .. } => {
                push_vec2_refs(&mut refs, start);
            }
            NodeKind::DataSeries { basis, .. } => {
                if let Some([a, b]) = basis {
                    push_vec2_refs(&mut refs, a);
                    push_vec2_refs(&mut refs, b);
                }
            }
            NodeKind::Projection3d { target, .. } => refs.push(target),
            NodeKind::ScanArrow { region, .. } => refs.push(region),
        }
        refs
    }
}

fn push_vec2_refs<'a>(refs: &mut Vec<&'a NodeId>, ep: &'a VecEndpoint2d) {
    match ep {
        VecEndpoint2d::World(_) => {}
        VecEndpoint2d::Node(id) => refs.push(id),
        VecEndpoint2d::FrameOffset { a, b, .. } => {
            push_vec2_refs(refs, a);
            push_vec2_refs(refs, b);
        }
    }
}

fn push_line_ref<'a>(refs: &mut Vec<&'a NodeId>, line: &'a LineRef) {
    match line {
        LineRef::XAxis | LineRef::YAxis | LineRef::DrawnXAxis | LineRef::DrawnYAxis => {}
        LineRef::Node(id) => refs.push(id),
        LineRef::Through([a, b]) => {
            refs.push(a);
            refs.push(b);
        }
    }
}

fn push_label_anchor_refs<'a>(refs: &mut Vec<&'a NodeId>, anchor: &'a LabelAnchor) {
    match anchor {
        LabelAnchor::World { .. } => {}
        LabelAnchor::Node(id) | LabelAnchor::RegionCentroid(id) => refs.push(id),
        LabelAnchor::Midpoint([a, b]) => {
            refs.push(a);
            refs.push(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn kind_name_matches_serde_tag_for_all_variants() {
        let id = |s: &str| NodeId::new(s);
        let zero = || ExprOrNum::Num(0.0);
        let one = || ExprOrNum::Num(1.0);

        let variants: Vec<NodeKind> = vec![
            NodeKind::Param {
                value: 1.0,
                min: None,
                max: None,
                step: None,
            },
            NodeKind::FunctionPlot {
                expr: "x".to_owned(),
                var: None,
                domain: None,
                style: StrokeStyle::default(),
            },
            NodeKind::ParametricPlot {
                x_expr: "t".to_owned(),
                y_expr: "t".to_owned(),
                var: None,
                domain: [zero(), one()],
                style: StrokeStyle::default(),
            },
            NodeKind::PolarPlot {
                r_expr: "1".to_owned(),
                var: None,
                domain: [zero(), one()],
                style: StrokeStyle::default(),
            },
            NodeKind::AreaBetween {
                upper: CurveBound::Const(one()),
                lower: CurveBound::Const(zero()),
                x_range: [ScalarRef::Num(0.0), ScalarRef::Num(1.0)],
                style: FillStyle::default(),
                stroke: None,
                flat_rect: false,
            },
            NodeKind::PolarArea {
                r_outer: PolarBound::Const(one()),
                r_inner: PolarBound::Const(zero()),
                theta_range: [zero(), one()],
                style: FillStyle::default(),
                stroke: None,
            },
            NodeKind::TangentLine {
                curve: id("f"),
                at: TangentAt::Num(0.0),
                normal: false,
                span: LineSpan::default(),
                style: StrokeStyle::default(),
            },
            NodeKind::ImplicitPlot {
                expr: "x^2 + y^2 - 1".to_owned(),
                style: StrokeStyle::default(),
            },
            NodeKind::Band {
                span: BandSpan::Horizontal([zero(), one()]),
                fill: FillStyle::default(),
                border: None,
            },
            NodeKind::Asymptote {
                orientation: AsymptoteKind::Vertical(zero()),
                style: StrokeStyle::default(),
            },
            NodeKind::Point {
                def: PointDef::Free {
                    x: zero(),
                    y: zero(),
                },
                marker: PointMarker::default(),
                style: PointStyle::default(),
            },
            NodeKind::Segment {
                a: VecEndpoint2d::Node(id("a")),
                b: VecEndpoint2d::Node(id("b")),
                arrow_start: false,
                arrow_end: false,
                arrow_size_px: 7.5,
                ticks: 0,
                parallel_marks: 0,
                style: StrokeStyle::default(),
            },
            NodeKind::Line {
                def: LineDef::Through {
                    a: id("a"),
                    b: id("b"),
                },
                style: StrokeStyle::default(),
            },
            NodeKind::Polygon {
                vertices: vec![id("a"), id("b"), id("c")],
                stroke: None,
                fill: None,
            },
            NodeKind::Circle {
                def: CircleDef::CenterRadius {
                    center: id("c"),
                    radius: one(),
                },
                style: StrokeStyle::default(),
                fill: None,
            },
            NodeKind::Arc {
                center: id("c"),
                radius: one(),
                start_angle: zero(),
                end_angle: one(),
                arrow_start: false,
                arrow_end: false,
                arrow_size_px: 7.5,
                style: StrokeStyle::default(),
                fill: None,
            },
            NodeKind::Ellipse {
                center: id("c"),
                rx: one(),
                ry: one(),
                rotation: zero(),
                style: StrokeStyle::default(),
                fill: None,
            },
            NodeKind::AngleMark {
                a: id("a"),
                vertex: id("v"),
                b: id("b"),
                mark: AngleMarkKind::RightAngle { size_px: 11.0 },
                style: StrokeStyle::default(),
                fill: None,
            },
            NodeKind::Label {
                anchor: LabelAnchor::World {
                    x: zero(),
                    y: zero(),
                },
                latex: "x".to_owned(),
                font_size: None,
                color: None,
                placement: LabelPlacement::default(),
                callout: None,
            },
            NodeKind::Brace {
                a: BraceEndpoint::Node(id("a")),
                b: BraceEndpoint::Node(id("b")),
                side: BraceSide::default(),
                amplitude_px: 10.0,
                offset_px: 4.0,
                style: StrokeStyle::default(),
            },
            NodeKind::PiecewisePlot {
                var: None,
                branches: vec![PiecewiseBranch {
                    expr: "x".to_owned(),
                    domain: [zero(), one()],
                    left_closed: true,
                    right_closed: true,
                }],
                show_endpoints: true,
                style: StrokeStyle::default(),
            },
            NodeKind::Interval {
                range: [IntervalBound::Finite(zero()), IntervalBound::Finite(one())],
                left_closed: true,
                right_closed: true,
                level: 0.5,
                style: StrokeStyle::default(),
                fill: None,
            },
            NodeKind::InequalityRegion {
                constraints: vec![InequalityConstraint {
                    expr: "x".to_owned(),
                    op: InequalityOp::Ge,
                }],
                style: FillStyle::default(),
                border: None,
                resolution: 80,
            },
            NodeKind::SlopeField {
                dy_dx_expr: "x".to_owned(),
                grid_x: 10,
                grid_y: 10,
                length_factor: 0.6,
                style: StrokeStyle::default(),
            },
            NodeKind::RiemannSum {
                curve: id("f"),
                x_range: [ScalarRef::Num(0.0), ScalarRef::Num(1.0)],
                n: 4,
                mode: RiemannMode::default(),
                style: FillStyle::default(),
                stroke: None,
            },
            NodeKind::VectorField {
                fx_expr: "1".to_owned(),
                fy_expr: "0".to_owned(),
                grid_x: 11,
                grid_y: 11,
                normalize: false,
                scale: 0.72,
                arrow_size_px: 5.5,
                style: StrokeStyle::default(),
            },
            NodeKind::RightAngle3d {
                a: id("a"),
                vertex: id("v"),
                b: id("b"),
                size: None,
                style: StrokeStyle::default(),
                fill: None,
                hidden_style: None,
            },
            NodeKind::Point3d {
                def: Point3dDef::Free {
                    x: zero(),
                    y: zero(),
                    z: zero(),
                },
                marker: PointMarker::default(),
                style: PointStyle::default(),
            },
            NodeKind::Segment3d {
                a: VecEndpoint3d::Node(id("a")),
                b: VecEndpoint3d::Node(id("b")),
                arrow_end: false,
                arrow_size_px: 7.5,
                style: StrokeStyle::default(),
                hidden_style: None,
            },
            NodeKind::Polygon3d {
                vertices: vec![id("a"), id("b"), id("c")],
                fill: None,
                stroke: None,
                hidden_stroke: None,
                occludes: true,
            },
            NodeKind::Solid3d {
                solid: Solid3dDef::Box {
                    min: [zero(), zero(), zero()],
                    max: [one(), one(), one()],
                },
                fill: None,
                stroke: StrokeStyle::default(),
                hidden_style: None,
                occludes: true,
            },
            NodeKind::Surface3d {
                def: Surface3dDef::Explicit {
                    z_expr: "x + y".to_owned(),
                    u_var: None,
                    v_var: None,
                    u_range: [zero(), one()],
                    v_range: [zero(), one()],
                },
                u_steps: 14,
                v_steps: 14,
                wireframe: true,
                fill: None,
                stroke: StrokeStyle::default(),
                occludes: true,
            },
            NodeKind::Revolve3d {
                expr: "1".to_owned(),
                var: None,
                domain: [zero(), one()],
                axis: RevolveAxis::X,
                theta_range: [zero(), one()],
                u_steps: 14,
                v_steps: 18,
                caps: true,
                wireframe: true,
                fill: None,
                stroke: StrokeStyle::default(),
                occludes: true,
            },
            NodeKind::Curve3d {
                x_expr: "t".to_owned(),
                y_expr: "t".to_owned(),
                z_expr: "t".to_owned(),
                var: None,
                domain: [zero(), one()],
                steps: 80,
                arrow_end: false,
                arrow_size_px: 7.5,
                style: StrokeStyle::default(),
                hidden_style: None,
            },
            NodeKind::Projection3d {
                target: id("p"),
                plane: Plane3d::default(),
                coord: zero(),
                drop_lines: 4,
                fill: None,
                stroke: StrokeStyle::default(),
                drop_style: None,
            },
            NodeKind::ScanArrow {
                region: id("r"),
                direction: ScanDirection::Vertical,
                at: zero(),
                arrow_size_px: 7.5,
                show_endpoints: true,
                style: StrokeStyle::default(),
            },
            NodeKind::StemPlot {
                points: vec![[zero(), one()]],
                dot_radius_px: 4.0,
                style: StrokeStyle::default(),
            },
            NodeKind::StepPlot {
                points: vec![[zero(), one()]],
                domain: None,
                show_jumps: true,
                style: StrokeStyle::default(),
            },
            NodeKind::DataSeries {
                points: vec![DataPoint {
                    x: zero(),
                    y: one(),
                    y_err: None,
                }],
                connect: false,
                marker: PointMarker::default(),
                point_style: PointStyle::default(),
                style: StrokeStyle::default(),
                basis: None,
                interpolation: SeriesInterpolation::default(),
                closed: false,
                fill: None,
            },
            NodeKind::OdeCurve {
                dx_expr: "1".to_owned(),
                dy_expr: "0".to_owned(),
                start: VecEndpoint2d::World([zero(), zero()]),
                t_range: [zero(), one()],
                steps: 200,
                arrow_end: false,
                arrow_size_px: 7.5,
                style: StrokeStyle::default(),
            },
            NodeKind::ContourPlot {
                expr: "x^2 + y^2".to_owned(),
                levels: vec![one()],
                grid_x: 80,
                grid_y: 64,
                style: StrokeStyle::default(),
            },
        ];

        assert_eq!(variants.len(), 41);

        let mut seen = HashSet::new();
        for variant in &variants {
            let value = serde_json::to_value(variant).expect("NodeKind should serialize to JSON");
            let serde_kind = value
                .get("kind")
                .and_then(|v| v.as_str())
                .expect("serialized NodeKind must contain string \"kind\" field");
            assert_eq!(
                variant.kind_name(),
                serde_kind,
                "NodeKind::kind_name() drifted from serde tag for {variant:?}"
            );
            assert!(
                seen.insert(variant.kind_name()),
                "duplicate kind_name: {}",
                variant.kind_name()
            );
        }

        let right_angle_3d = NodeKind::RightAngle3d {
            a: id("a"),
            vertex: id("v"),
            b: id("b"),
            size: None,
            style: StrokeStyle::default(),
            fill: None,
            hidden_style: None,
        };
        assert_eq!(right_angle_3d.kind_name(), "right_angle3d");
    }
}
