use figra_core::{EvaluatedNode, SceneSession};
use figra_scene::{
    AngleMarkKind, AxesMode, AxisScale, DashPattern, NodeKind, Plane3d, PointMarker, RiemannMode,
    ScanDirection, SceneNode, TickSpec, WorldPoint,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

fn default_min_count() -> usize {
    1
}

fn default_tol() -> f64 {
    1e-2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SemanticCheck {
    HasPrimitive {
        kind: String,
        #[serde(default = "default_min_count")]
        min_count: usize,
    },
    HasPointNear {
        x: f64,
        y: f64,
        #[serde(default)]
        marker: Option<String>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    HasPoint3dNear {
        x: f64,
        y: f64,
        z: f64,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    FunctionMatches {
        samples: Vec<[f64; 2]>,
        #[serde(default)]
        undefined_at: Vec<f64>,
        #[serde(default)]
        param_sensitive_at: Option<f64>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    PolarMatches {
        samples: Vec<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    AsymptoteMatches {
        orientation: String,
        #[serde(default)]
        value: Option<f64>,
        #[serde(default)]
        k: Option<f64>,
        #[serde(default)]
        b: Option<f64>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    TangentMatches {
        at_x: f64,
        at_y: f64,
        slope: f64,
        #[serde(default)]
        normal: Option<bool>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    AreaValue {
        #[serde(default)]
        expected: Option<f64>,
        #[serde(default)]
        min_area: Option<f64>,
        #[serde(default)]
        max_area: Option<f64>,
        #[serde(default)]
        flat_rect: Option<bool>,
        #[serde(default)]
        x_range: Option<[f64; 2]>,
        #[serde(default)]
        boundary_samples: Vec<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
        #[serde(default)]
        kind: Option<String>,
    },
    RiemannMatches {
        expected_n: usize,
        expected_area: f64,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        x_range: Option<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    ParamExists {
        value: f64,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    SlopeFieldMatches {
        samples: Vec<[f64; 3]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    VectorFieldMatches {
        samples: Vec<[f64; 4]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    IntervalMatches {
        #[serde(default)]
        lo: Option<f64>,
        #[serde(default)]
        hi: Option<f64>,
        left_closed: bool,
        right_closed: bool,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    StemPointsMatch {
        points: Vec<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    StepPointsMatch {
        points: Vec<[f64; 2]>,
        #[serde(default)]
        domain: Option<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    SegmentMatches {
        a: [f64; 2],
        b: [f64; 2],
        #[serde(default)]
        arrow_end: Option<bool>,
        #[serde(default)]
        undirected: bool,
        #[serde(default)]
        ticks: Option<u8>,
        #[serde(default)]
        parallel_marks: Option<u8>,
        #[serde(default)]
        dash: Option<String>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    Segment3dMatches {
        a: [f64; 3],
        b: [f64; 3],
        #[serde(default)]
        arrow_end: Option<bool>,
        #[serde(default)]
        undirected: bool,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    Polygon3dVerticesMatch {
        vertices: Vec<[f64; 3]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    Surface3dMatches {
        bbox_min: [f64; 3],
        bbox_max: [f64; 3],
        #[serde(default)]
        min_vertices: Option<usize>,
        #[serde(default)]
        samples: Vec<[f64; 3]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    Solid3dMatches {
        bbox_min: [f64; 3],
        bbox_max: [f64; 3],
        #[serde(default)]
        min_vertices: Option<usize>,
        #[serde(default)]
        min_faces: Option<usize>,
        #[serde(default)]
        vertices: Option<Vec<[f64; 3]>>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    Curve3dMatches {
        samples: Vec<[f64; 3]>,
        #[serde(default)]
        arrow_end: Option<bool>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    Projection3dMatches {
        plane: String,
        coord: f64,
        #[serde(default)]
        min_drops: Option<usize>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    AngleMarkMatches {
        kind: String,
        vertex: [f64; 2],
        #[serde(default)]
        count: Option<u8>,
        #[serde(default)]
        arms: Option<[[f64; 2]; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    RightAngle3dMatches {
        vertex: [f64; 3],
        #[serde(default)]
        arms: Option<[[f64; 3]; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    CircleMatches {
        center: [f64; 2],
        radius: f64,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    EllipseMatches {
        center: [f64; 2],
        rx: f64,
        ry: f64,
        rotation: f64,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    ArcMatches {
        center: [f64; 2],
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        #[serde(default)]
        arrow_end: Option<bool>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    BraceMatches {
        a: [f64; 2],
        b: [f64; 2],
        #[serde(default = "default_tol")]
        tol: f64,
    },
    ScanArrowMatches {
        direction: String,
    },
    CalloutExists {
        #[serde(default)]
        target: Option<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    AxesCheck {
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        aspect_lock: Option<bool>,
        #[serde(default)]
        pi_xticks: Option<bool>,
        #[serde(default)]
        x_scale: Option<String>,
        #[serde(default)]
        y_scale: Option<String>,
    },
    ParametricMatches {
        samples: Vec<[f64; 3]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    PolygonMatches {
        vertices: Vec<[f64; 2]>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
    DataSeriesMatches {
        #[serde(default)]
        points: Vec<[f64; 2]>,
        #[serde(default)]
        y_errs: Vec<[f64; 3]>,
        #[serde(default)]
        endpoints: Option<[[f64; 2]; 2]>,
        #[serde(default)]
        connect: Option<bool>,
        #[serde(default)]
        marker: Option<String>,
        #[serde(default)]
        min_points: Option<usize>,
        #[serde(default = "default_tol")]
        tol: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticCheckFailure {
    pub check_index: usize,
    pub check_type: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticReport {
    pub passed: bool,
    pub total: usize,
    pub passed_count: usize,
    pub failures: Vec<SemanticCheckFailure>,
}

pub fn evaluate_semantic_checks(
    session: &SceneSession,
    checks: &[SemanticCheck],
) -> SemanticReport {
    let params = session.param_values();
    let nodes = &session.scene().nodes;
    let mut failures = Vec::new();
    let mut passed_count = 0usize;

    for (idx, check) in checks.iter().enumerate() {
        match run_single_check(session, nodes, &params, check) {
            Ok(()) => passed_count += 1,
            Err(message) => failures.push(SemanticCheckFailure {
                check_index: idx,
                check_type: check_type_name(check).to_owned(),
                message,
            }),
        }
    }

    SemanticReport {
        passed: failures.is_empty(),
        total: checks.len(),
        passed_count,
        failures,
    }
}

pub fn format_semantic_correction_prompt(report: &SemanticReport) -> String {
    let mut lines = vec!["Fix the following mathematical semantic mismatches:".to_owned()];
    for f in &report.failures {
        lines.push(format!("- [{}] {}", f.check_type, f.message));
    }
    lines.join("\n")
}

fn check_type_name(check: &SemanticCheck) -> &'static str {
    match check {
        SemanticCheck::HasPrimitive { .. } => "has_primitive",
        SemanticCheck::HasPointNear { .. } => "has_point_near",
        SemanticCheck::HasPoint3dNear { .. } => "has_point3d_near",
        SemanticCheck::FunctionMatches { .. } => "function_matches",
        SemanticCheck::PolarMatches { .. } => "polar_matches",
        SemanticCheck::AsymptoteMatches { .. } => "asymptote_matches",
        SemanticCheck::TangentMatches { .. } => "tangent_matches",
        SemanticCheck::AreaValue { .. } => "area_value",
        SemanticCheck::RiemannMatches { .. } => "riemann_matches",
        SemanticCheck::ParamExists { .. } => "param_exists",
        SemanticCheck::SlopeFieldMatches { .. } => "slope_field_matches",
        SemanticCheck::VectorFieldMatches { .. } => "vector_field_matches",
        SemanticCheck::IntervalMatches { .. } => "interval_matches",
        SemanticCheck::StemPointsMatch { .. } => "stem_points_match",
        SemanticCheck::StepPointsMatch { .. } => "step_points_match",
        SemanticCheck::SegmentMatches { .. } => "segment_matches",
        SemanticCheck::Segment3dMatches { .. } => "segment3d_matches",
        SemanticCheck::Polygon3dVerticesMatch { .. } => "polygon3d_vertices_match",
        SemanticCheck::Surface3dMatches { .. } => "surface3d_matches",
        SemanticCheck::Solid3dMatches { .. } => "solid3d_matches",
        SemanticCheck::Curve3dMatches { .. } => "curve3d_matches",
        SemanticCheck::Projection3dMatches { .. } => "projection3d_matches",
        SemanticCheck::AngleMarkMatches { .. } => "angle_mark_matches",
        SemanticCheck::RightAngle3dMatches { .. } => "right_angle3d_matches",
        SemanticCheck::CircleMatches { .. } => "circle_matches",
        SemanticCheck::EllipseMatches { .. } => "ellipse_matches",
        SemanticCheck::ArcMatches { .. } => "arc_matches",
        SemanticCheck::BraceMatches { .. } => "brace_matches",
        SemanticCheck::ScanArrowMatches { .. } => "scan_arrow_matches",
        SemanticCheck::CalloutExists { .. } => "callout_exists",
        SemanticCheck::AxesCheck { .. } => "axes_check",
        SemanticCheck::ParametricMatches { .. } => "parametric_matches",
        SemanticCheck::PolygonMatches { .. } => "polygon_matches",
        SemanticCheck::DataSeriesMatches { .. } => "data_series_matches",
    }
}

fn point_marker_name(marker: PointMarker) -> &'static str {
    match marker {
        PointMarker::Solid => "solid",
        PointMarker::Hollow => "hollow",
        PointMarker::None => "none",
        PointMarker::Cross => "cross",
        PointMarker::Plus => "plus",
        PointMarker::Square => "square",
        PointMarker::CircleCross => "circle_cross",
        PointMarker::CircleDot => "circle_dot",
    }
}

fn axis_scale_name(scale: AxisScale) -> &'static str {
    match scale {
        AxisScale::Linear => "linear",
        AxisScale::Log10 => "log10",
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
        NodeKind::RightAngle3d { .. } => "right_angle_3d",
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

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn unit2(v: [f64; 2]) -> Option<[f64; 2]> {
    let len = v[0].hypot(v[1]);
    (len > 1e-12).then_some([v[0] / len, v[1] / len])
}

fn unit3(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (len > 1e-12).then_some([v[0] / len, v[1] / len, v[2] / len])
}

fn point_to_segment2_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    if len2 < 1e-18 {
        return dist2(p, a);
    }
    let ap = [p[0] - a[0], p[1] - a[1]];
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0);
    dist2(p, [a[0] + t * ab[0], a[1] + t * ab[1]])
}

fn point_to_segment3_closest(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> (f64, f64) {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if len2 < 1e-18 {
        return (dist3(p, a), 0.0);
    }
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let t = ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / len2).clamp(0.0, 1.0);
    let proj = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
    (dist3(p, proj), t)
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn point_to_triangle3_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let ab = sub3(b, a);
    let ac = sub3(c, a);
    let ap = sub3(p, a);

    let d1 = dot3(ab, ap);
    let d2 = dot3(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return dist3(p, a);
    }

    let bp = sub3(p, b);
    let d3 = dot3(ab, bp);
    let d4 = dot3(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return dist3(p, b);
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return dist3(p, [a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]]);
    }

    let cp = sub3(p, c);
    let d5 = dot3(ab, cp);
    let d6 = dot3(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return dist3(p, c);
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return dist3(p, [a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]]);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let bc = sub3(c, b);
        return dist3(p, [b[0] + w * bc[0], b[1] + w * bc[1], b[2] + w * bc[2]]);
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    let closest = [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ];
    dist3(p, closest)
}

fn polygon_area(pts: &[WorldPoint]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    0.5 * sum.abs()
}

fn mesh_bbox<'a>(
    verts: impl IntoIterator<Item = &'a figra_core::scene3d::Vec3>,
) -> Option<([f64; 3], [f64; 3], usize)> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut count = 0usize;
    for v in verts {
        if !(v.x.is_finite() && v.y.is_finite() && v.z.is_finite()) {
            continue;
        }
        min[0] = min[0].min(v.x);
        min[1] = min[1].min(v.y);
        min[2] = min[2].min(v.z);
        max[0] = max[0].max(v.x);
        max[1] = max[1].max(v.y);
        max[2] = max[2].max(v.z);
        count += 1;
    }
    (count > 0).then_some((min, max, count))
}

fn bbox_matches(
    actual_min: [f64; 3],
    actual_max: [f64; 3],
    exp_min: [f64; 3],
    exp_max: [f64; 3],
    tol: f64,
) -> bool {
    (0..3).all(|i| {
        (actual_min[i] - exp_min[i]).abs() <= tol && (actual_max[i] - exp_max[i]).abs() <= tol
    })
}

fn angle_diff_mod(a: f64, b: f64, period: f64) -> f64 {
    let d = (a - b).rem_euclid(period);
    d.min(period - d)
}

fn has_perfect_bipartite_match(n: usize, adj: &[Vec<usize>]) -> bool {
    fn dfs(
        u: usize,
        adj: &[Vec<usize>],
        seen: &mut [bool],
        match_to_left: &mut [Option<usize>],
    ) -> bool {
        for &v in &adj[u] {
            if seen[v] {
                continue;
            }
            seen[v] = true;
            if match_to_left[v].is_none()
                || dfs(match_to_left[v].unwrap(), adj, seen, match_to_left)
            {
                match_to_left[v] = Some(u);
                return true;
            }
        }
        false
    }
    let mut match_to_left = vec![None; n];
    for u in 0..n {
        let mut seen = vec![false; n];
        if !dfs(u, adj, &mut seen, &mut match_to_left) {
            return false;
        }
    }
    true
}

pub(crate) fn point_set_matches_2d(actual: &[WorldPoint], expected: &[[f64; 2]], tol: f64) -> bool {
    if actual.len() != expected.len() {
        return false;
    }
    let adj: Vec<Vec<usize>> = expected
        .iter()
        .map(|&exp| {
            actual
                .iter()
                .enumerate()
                .filter_map(|(j, p)| (dist2([p.x, p.y], exp) <= tol).then_some(j))
                .collect()
        })
        .collect();
    has_perfect_bipartite_match(expected.len(), &adj)
}

pub(crate) fn point_set_matches_3d(actual: &[[f64; 3]], expected: &[[f64; 3]], tol: f64) -> bool {
    if actual.len() != expected.len() {
        return false;
    }
    let adj: Vec<Vec<usize>> = expected
        .iter()
        .map(|&exp| {
            actual
                .iter()
                .enumerate()
                .filter_map(|(j, p)| (dist3(*p, exp) <= tol).then_some(j))
                .collect()
        })
        .collect();
    has_perfect_bipartite_match(expected.len(), &adj)
}

fn eval_function_or_piecewise(
    node: &EvaluatedNode,
    params: &HashMap<String, f64>,
    x: f64,
) -> Option<f64> {
    match node {
        EvaluatedNode::Function { expr, var, domain } => {
            if let Some([d0, d1]) = domain {
                let (lo, hi) = if d0 <= d1 { (*d0, *d1) } else { (*d1, *d0) };
                if x < lo - 1e-9 || x > hi + 1e-9 {
                    return None;
                }
            }
            let y = expr.eval_with_var(params, var, x);
            y.is_finite().then_some(y)
        }
        EvaluatedNode::Piecewise { var, branches } => {
            for br in branches {
                let [lo, hi] = br.domain;
                let left_ok = if br.left_closed {
                    x >= lo - 1e-9
                } else {
                    x > lo + 1e-9
                };
                let right_ok = if br.right_closed {
                    x <= hi + 1e-9
                } else {
                    x < hi - 1e-9
                };
                if left_ok && right_ok {
                    let y = br.expr.eval_with_var(params, var, x);
                    return y.is_finite().then_some(y);
                }
            }
            None
        }
        _ => None,
    }
}

fn run_single_check(
    session: &SceneSession,
    nodes: &[SceneNode],
    params: &HashMap<String, f64>,
    check: &SemanticCheck,
) -> Result<(), String> {
    match check {
        SemanticCheck::HasPrimitive { kind, min_count } => {
            let count = nodes
                .iter()
                .filter(|n| n.visible && node_kind_name(&n.kind) == kind)
                .count();
            if count >= *min_count {
                Ok(())
            } else {
                Err(format!(
                    "expected at least {min_count} visible `{kind}` node(s), found {count}"
                ))
            }
        }
        SemanticCheck::HasPointNear { x, y, marker, tol } => {
            let found = nodes.iter().any(|n| {
                let marker_ok = match marker {
                    Some(req_marker) => matches!(
                        &n.kind,
                        NodeKind::Point {
                            marker: actual_marker,
                            ..
                        } if point_marker_name(*actual_marker) == req_marker
                    ),
                    None => true,
                };
                marker_ok
                    && matches!(
                        session.evaluated_node(&n.id),
                        Some(EvaluatedNode::Point(p)) if dist2([p.x, p.y], [*x, *y]) <= *tol
                    )
            });
            if found {
                Ok(())
            } else {
                Err(format!(
                    "no evaluated 2D point (marker={marker:?}) within {tol} of ({x}, {y})"
                ))
            }
        }
        SemanticCheck::HasPoint3dNear { x, y, z, tol } => {
            let found = nodes.iter().any(|n| match session.evaluated_node(&n.id) {
                Some(EvaluatedNode::Point3d(p)) => dist3([p.x, p.y, p.z], [*x, *y, *z]) <= *tol,
                Some(EvaluatedNode::Polygon3d { vertices }) => vertices
                    .iter()
                    .any(|p| dist3([p.x, p.y, p.z], [*x, *y, *z]) <= *tol),
                _ => false,
            });
            if found {
                Ok(())
            } else {
                Err(format!(
                    "no evaluated 3D point within {tol} of ({x}, {y}, {z})"
                ))
            }
        }
        SemanticCheck::FunctionMatches {
            samples,
            undefined_at,
            param_sensitive_at,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(ev) = session.evaluated_node(&n.id) else {
                    return false;
                };
                if !matches!(
                    ev,
                    EvaluatedNode::Function { .. } | EvaluatedNode::Piecewise { .. }
                ) {
                    return false;
                }
                let samples_ok = samples.iter().all(|&[x, expected_y]| {
                    eval_function_or_piecewise(ev, params, x)
                        .is_some_and(|y| (y - expected_y).abs() <= *tol)
                });
                let undefined_ok = undefined_at
                    .iter()
                    .all(|&x| eval_function_or_piecewise(ev, params, x).is_none());
                let param_ok = match param_sensitive_at {
                    Some(px) => {
                        !params.is_empty()
                            && eval_function_or_piecewise(ev, params, *px).is_some_and(|base_y| {
                                params.iter().any(|(k, v)| {
                                    let mut perturbed = params.clone();
                                    perturbed.insert(k.clone(), v + 1.0);
                                    eval_function_or_piecewise(ev, &perturbed, *px)
                                        .is_some_and(|new_y| (new_y - base_y).abs() > 1e-4)
                                })
                            })
                    }
                    None => true,
                };
                samples_ok && undefined_ok && param_ok
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no function_plot or piecewise_plot matches all {} sample(s) (undefined_at={undefined_at:?}, param_sensitive_at={param_sensitive_at:?}) within tol={tol}",
                    samples.len()
                ))
            }
        }
        SemanticCheck::PolarMatches { samples, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Polar {
                    r_expr,
                    var,
                    domain: [d0, d1],
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let (lo, hi) = if d0 <= d1 { (*d0, *d1) } else { (*d1, *d0) };
                samples.iter().all(|&[th, expected_r]| {
                    if th < lo - 1e-9 || th > hi + 1e-9 {
                        return false;
                    }
                    let r = r_expr.eval_with_var(params, var, th);
                    r.is_finite() && (r - expected_r).abs() <= *tol
                })
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no polar_plot matches all {} sample(s) within tol={tol}",
                    samples.len()
                ))
            }
        }
        SemanticCheck::AsymptoteMatches {
            orientation,
            value,
            k,
            b,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Asymptote(line)) = session.evaluated_node(&n.id) else {
                    return false;
                };
                match orientation.as_str() {
                    "vertical" => {
                        let Some(v) = value else { return false };
                        line.dir[0].abs() <= *tol && (line.p.x - v).abs() <= *tol
                    }
                    "horizontal" => {
                        let Some(v) = value else { return false };
                        line.dir[1].abs() <= *tol && (line.p.y - v).abs() <= *tol
                    }
                    "oblique" => {
                        let (Some(kv), Some(bv)) = (k, b) else {
                            return false;
                        };
                        let len = 1.0_f64.hypot(*kv);
                        let exp_dir = [1.0 / len, kv / len];
                        let cross = (line.dir[0] * exp_dir[1] - line.dir[1] * exp_dir[0]).abs();
                        // Distance from (0, bv) to infinite line (p, dir)
                        let dist =
                            ((0.0 - line.p.x) * line.dir[1] - (bv - line.p.y) * line.dir[0]).abs();
                        cross <= *tol && dist <= *tol
                    }
                    _ => false,
                }
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no asymptote matches orientation={orientation} value={value:?} k={k:?} b={b:?}"
                ))
            }
        }
        SemanticCheck::TangentMatches {
            at_x,
            at_y,
            slope,
            normal,
            tol,
        } => {
            let exp_len = 1.0_f64.hypot(*slope);
            let exp_dir = [1.0 / exp_len, slope / exp_len];
            let matched = nodes.iter().any(|n| {
                let NodeKind::TangentLine {
                    normal: is_norm, ..
                } = &n.kind
                else {
                    return false;
                };
                if let Some(req_norm) = normal
                    && is_norm != req_norm
                {
                    return false;
                }
                let (p, dir) = match session.evaluated_node(&n.id) {
                    Some(EvaluatedNode::Line { line, .. }) => (line.p, line.dir),
                    Some(EvaluatedNode::Segment(a, b)) => {
                        let dx = b.x - a.x;
                        let dy = b.y - a.y;
                        let len = dx.hypot(dy);
                        if len < 1e-12 {
                            return false;
                        }
                        (*a, [dx / len, dy / len])
                    }
                    _ => return false,
                };
                let cross = (dir[0] * exp_dir[1] - dir[1] * exp_dir[0]).abs();
                let dist = ((*at_x - p.x) * dir[1] - (*at_y - p.y) * dir[0]).abs();
                cross <= *tol && dist <= *tol
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no tangent_line (normal={normal:?}) passes through ({at_x}, {at_y}) with slope {slope} (tol={tol})"
                ))
            }
        }
        SemanticCheck::AreaValue {
            expected,
            min_area,
            max_area,
            flat_rect,
            x_range,
            boundary_samples,
            tol,
            kind,
        } => {
            let matched = nodes.iter().any(|n| {
                if let Some(req_kind) = kind
                    && node_kind_name(&n.kind) != req_kind
                {
                    return false;
                }
                if let Some(req_fr) = flat_rect {
                    let NodeKind::AreaBetween { flat_rect: fr, .. } = &n.kind else {
                        return false;
                    };
                    if *fr != *req_fr {
                        return false;
                    }
                }
                let polys: Vec<&[WorldPoint]> = match session.evaluated_node(&n.id) {
                    Some(EvaluatedNode::Area { polygon_world, .. }) => {
                        vec![polygon_world.as_slice()]
                    }
                    Some(EvaluatedNode::InequalityRegion { polygons, .. }) => {
                        polygons.iter().map(|p| p.as_slice()).collect()
                    }
                    Some(EvaluatedNode::RiemannSum { quads, .. }) => {
                        quads.iter().map(|q| q.as_slice()).collect()
                    }
                    _ => return false,
                };
                if polys.is_empty() {
                    return false;
                }
                let area: f64 = polys.iter().map(|p| polygon_area(p)).sum();
                if let Some(exp) = expected
                    && (area - exp).abs() > *tol
                {
                    return false;
                }
                if let Some(min_a) = min_area
                    && area < *min_a
                {
                    return false;
                }
                if let Some(max_a) = max_area
                    && area > *max_a
                {
                    return false;
                }
                if let Some([rx0, rx1]) = x_range {
                    let mut min_x = f64::INFINITY;
                    let mut max_x = f64::NEG_INFINITY;
                    for poly in &polys {
                        for pt in *poly {
                            min_x = min_x.min(pt.x);
                            max_x = max_x.max(pt.x);
                        }
                    }
                    if (min_x - rx0).abs() > *tol || (max_x - rx1).abs() > *tol {
                        return false;
                    }
                }
                if !boundary_samples.is_empty() {
                    let all_on_boundary = boundary_samples.iter().all(|&bs| {
                        polys.iter().any(|poly| {
                            poly.len() >= 2
                                && (0..poly.len()).any(|i| {
                                    let a = poly[i];
                                    let b = poly[(i + 1) % poly.len()];
                                    point_to_segment2_dist(bs, [a.x, a.y], [b.x, b.y]) <= *tol
                                })
                        })
                    });
                    if !all_on_boundary {
                        return false;
                    }
                }
                true
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no shaded region (kind={kind:?}, flat_rect={flat_rect:?}, x_range={x_range:?}) matches expected area={expected:?} range=({min_area:?}, {max_area:?}) and {} boundary sample(s)",
                    boundary_samples.len()
                ))
            }
        }
        SemanticCheck::RiemannMatches {
            expected_n,
            expected_area,
            mode,
            x_range,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::RiemannSum {
                    mode: actual_mode, ..
                } = &n.kind
                else {
                    return false;
                };
                if let Some(req_mode) = mode {
                    let mode_str = match actual_mode {
                        RiemannMode::Left => "left",
                        RiemannMode::Right => "right",
                        RiemannMode::Midpoint => "midpoint",
                        RiemannMode::Trapezoid => "trapezoid",
                    };
                    if mode_str != req_mode {
                        return false;
                    }
                }
                let Some(EvaluatedNode::RiemannSum { quads, .. }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                if quads.len() != *expected_n || quads.is_empty() {
                    return false;
                }
                if let Some([rx0, rx1]) = x_range {
                    let mut min_x = f64::INFINITY;
                    let mut max_x = f64::NEG_INFINITY;
                    for q in quads {
                        for pt in q {
                            min_x = min_x.min(pt.x);
                            max_x = max_x.max(pt.x);
                        }
                    }
                    if (min_x - rx0).abs() > *tol || (max_x - rx1).abs() > *tol {
                        return false;
                    }
                }
                let area: f64 = quads.iter().map(|q| polygon_area(q)).sum();
                (area - expected_area).abs() <= *tol
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no riemann_sum with n={expected_n} mode={mode:?} x_range={x_range:?} has area within {tol} of {expected_area}"
                ))
            }
        }
        SemanticCheck::ParamExists { value, tol } => {
            let matched = params.values().any(|v| (v - value).abs() <= *tol);
            if matched {
                Ok(())
            } else {
                Err(format!("no param has value within {tol} of {value}"))
            }
        }
        SemanticCheck::SlopeFieldMatches { samples, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::SlopeField { dy_dx_expr, .. }) =
                    session.evaluated_node(&n.id)
                else {
                    return false;
                };
                samples.iter().all(|&[x, y, exp]| {
                    let v = dy_dx_expr.eval_with_xy(params, x, y);
                    v.is_finite() && (v - exp).abs() <= *tol
                })
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no slope_field matches all {} (x, y, dy/dx) sample(s)",
                    samples.len()
                ))
            }
        }
        SemanticCheck::VectorFieldMatches { samples, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::VectorField {
                    fx_expr, fy_expr, ..
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                samples.iter().all(|&[x, y, ex, ey]| {
                    let vx = fx_expr.eval_with_xy(params, x, y);
                    let vy = fy_expr.eval_with_xy(params, x, y);
                    vx.is_finite()
                        && vy.is_finite()
                        && (vx - ex).abs() <= *tol
                        && (vy - ey).abs() <= *tol
                })
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no vector_field matches all {} (x, y, fx, fy) sample(s)",
                    samples.len()
                ))
            }
        }
        SemanticCheck::IntervalMatches {
            lo,
            hi,
            left_closed,
            right_closed,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Interval {
                    lo: alo,
                    hi: ahi,
                    left_closed: alc,
                    right_closed: arc,
                    ..
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let lo_ok = match (alo, lo) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() <= *tol,
                    _ => false,
                };
                let hi_ok = match (ahi, hi) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() <= *tol,
                    _ => false,
                };
                lo_ok && hi_ok && *alc == *left_closed && *arc == *right_closed
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no interval matches bounds ({lo:?}, {hi:?}) closed=({left_closed}, {right_closed})"
                ))
            }
        }
        SemanticCheck::StemPointsMatch { points, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::StemPlot { points: actual }) =
                    session.evaluated_node(&n.id)
                else {
                    return false;
                };
                point_set_matches_2d(actual, points, *tol)
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no stem_plot matches {} expected (x, y) point(s)",
                    points.len()
                ))
            }
        }
        SemanticCheck::StepPointsMatch {
            points,
            domain,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::StepPlot {
                    points: actual,
                    domain: actual_dom,
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let dom_ok = match domain {
                    Some([d0, d1]) => {
                        (actual_dom[0] - d0).abs() <= *tol && (actual_dom[1] - d1).abs() <= *tol
                    }
                    None => true,
                };
                dom_ok && point_set_matches_2d(actual, points, *tol)
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no step_plot matches {} expected (x, y) point(s) and domain={domain:?}",
                    points.len()
                ))
            }
        }
        SemanticCheck::SegmentMatches {
            a,
            b,
            arrow_end,
            undirected,
            ticks,
            parallel_marks,
            dash,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::Segment {
                    arrow_end: ae,
                    ticks: tk,
                    parallel_marks: pm,
                    style,
                    ..
                } = &n.kind
                else {
                    return false;
                };
                if let Some(req_ae) = arrow_end
                    && ae != req_ae
                {
                    return false;
                }
                if let Some(req_tk) = ticks
                    && tk != req_tk
                {
                    return false;
                }
                if let Some(req_pm) = parallel_marks
                    && pm != req_pm
                {
                    return false;
                }
                if let Some(req_dash) = dash {
                    let dash_str = match &style.dash {
                        DashPattern::Solid => "solid",
                        DashPattern::Dashed => "dashed",
                        DashPattern::Dotted => "dotted",
                        DashPattern::Custom(_) => "custom",
                    };
                    if dash_str != req_dash {
                        return false;
                    }
                }
                let Some(EvaluatedNode::Segment(pa, pb)) = session.evaluated_node(&n.id) else {
                    return false;
                };
                let direct = dist2([pa.x, pa.y], *a) <= *tol && dist2([pb.x, pb.y], *b) <= *tol;
                let reversed = *undirected
                    && dist2([pa.x, pa.y], *b) <= *tol
                    && dist2([pb.x, pb.y], *a) <= *tol;
                direct || reversed
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no segment matches endpoints {a:?} -- {b:?} (arrow_end={arrow_end:?}, ticks={ticks:?}, parallel_marks={parallel_marks:?}, dash={dash:?})"
                ))
            }
        }
        SemanticCheck::Segment3dMatches {
            a,
            b,
            arrow_end,
            undirected,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::Segment3d { arrow_end: ae, .. } = &n.kind else {
                    return false;
                };
                if let Some(req_ae) = arrow_end
                    && ae != req_ae
                {
                    return false;
                }
                let Some(EvaluatedNode::Segment3d { a: pa, b: pb }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let direct =
                    dist3([pa.x, pa.y, pa.z], *a) <= *tol && dist3([pb.x, pb.y, pb.z], *b) <= *tol;
                let reversed = *undirected
                    && dist3([pa.x, pa.y, pa.z], *b) <= *tol
                    && dist3([pb.x, pb.y, pb.z], *a) <= *tol;
                direct || reversed
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no segment3d matches endpoints {a:?} -> {b:?} (arrow_end={arrow_end:?})"
                ))
            }
        }
        SemanticCheck::Polygon3dVerticesMatch { vertices, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Polygon3d { vertices: actual }) =
                    session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let pts: Vec<[f64; 3]> = actual.iter().map(|v| [v.x, v.y, v.z]).collect();
                point_set_matches_3d(&pts, vertices, *tol)
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no polygon3d matches expected {} vertices",
                    vertices.len()
                ))
            }
        }
        SemanticCheck::Surface3dMatches {
            bbox_min,
            bbox_max,
            min_vertices,
            samples,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Surface3d(mesh)) = session.evaluated_node(&n.id) else {
                    return false;
                };
                let Some((amin, amax, count)) = mesh_bbox(&mesh.vertices) else {
                    return false;
                };
                if !min_vertices.is_none_or(|m| count >= m)
                    || !bbox_matches(amin, amax, *bbox_min, *bbox_max, *tol)
                {
                    return false;
                }
                samples.iter().all(|&s| {
                    if !mesh.quads.is_empty() {
                        mesh.quads.iter().any(|q| {
                            let (Some(v0), Some(v1), Some(v2), Some(v3)) = (
                                mesh.vertices.get(q[0]),
                                mesh.vertices.get(q[1]),
                                mesh.vertices.get(q[2]),
                                mesh.vertices.get(q[3]),
                            ) else {
                                return false;
                            };
                            let p0 = [v0.x, v0.y, v0.z];
                            let p1 = [v1.x, v1.y, v1.z];
                            let p2 = [v2.x, v2.y, v2.z];
                            let p3 = [v3.x, v3.y, v3.z];
                            point_to_triangle3_dist(s, p0, p1, p2) <= *tol
                                || point_to_triangle3_dist(s, p0, p2, p3) <= *tol
                        })
                    } else {
                        mesh.vertices
                            .iter()
                            .any(|v| dist3([v.x, v.y, v.z], s) <= *tol)
                    }
                })
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no surface3d/revolve3d matches bbox {bbox_min:?}..{bbox_max:?} (min_vertices={min_vertices:?}) and {} surface sample(s)",
                    samples.len()
                ))
            }
        }
        SemanticCheck::Solid3dMatches {
            bbox_min,
            bbox_max,
            min_vertices,
            min_faces,
            vertices,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Solid3d(mesh)) = session.evaluated_node(&n.id) else {
                    return false;
                };
                let Some((amin, amax, count)) = mesh_bbox(&mesh.vertices) else {
                    return false;
                };
                let count_ok = min_vertices.is_none_or(|m| count >= m);
                let faces_ok = min_faces.is_none_or(|mf| mesh.faces.len() >= mf);
                let verts_ok = vertices.as_ref().is_none_or(|exp_verts| {
                    let actual: Vec<[f64; 3]> =
                        mesh.vertices.iter().map(|v| [v.x, v.y, v.z]).collect();
                    point_set_matches_3d(&actual, exp_verts, *tol)
                });
                count_ok
                    && faces_ok
                    && verts_ok
                    && bbox_matches(amin, amax, *bbox_min, *bbox_max, *tol)
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no solid3d matches bbox {bbox_min:?}..{bbox_max:?} (min_vertices={min_vertices:?}, min_faces={min_faces:?})"
                ))
            }
        }
        SemanticCheck::Curve3dMatches {
            samples,
            arrow_end,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::Curve3d { arrow_end: ae, .. } = &n.kind else {
                    return false;
                };
                if let Some(req_ae) = arrow_end
                    && ae != req_ae
                {
                    return false;
                }
                let Some(EvaluatedNode::Curve3d { segments }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let mut ordered_segs: Vec<([f64; 3], [f64; 3])> = Vec::new();
                for seg in segments {
                    if seg.len() == 1 {
                        let p = [seg[0].x, seg[0].y, seg[0].z];
                        ordered_segs.push((p, p));
                    } else {
                        for w in seg.windows(2) {
                            ordered_segs.push(([w[0].x, w[0].y, w[0].z], [w[1].x, w[1].y, w[1].z]));
                        }
                    }
                }
                if ordered_segs.is_empty() {
                    return false;
                }
                let mut prev_pos = -1.0_f64;
                for &s in samples {
                    let next_pos = ordered_segs
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, &(a, b))| {
                            let (d, t) = point_to_segment3_closest(s, a, b);
                            let pos = idx as f64 + t;
                            (d <= *tol && pos >= prev_pos - 1e-6).then_some(pos)
                        })
                        .min_by(|a, b| a.total_cmp(b));
                    let Some(pos) = next_pos else {
                        return false;
                    };
                    prev_pos = pos;
                }
                true
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no curve3d matches {} ordered sample point(s) (arrow_end={arrow_end:?})",
                    samples.len()
                ))
            }
        }
        SemanticCheck::Projection3dMatches {
            plane,
            coord,
            min_drops,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::Projection3d { plane: pl, .. } = &n.kind else {
                    return false;
                };
                let pl_str = match pl {
                    Plane3d::Xy => "xy",
                    Plane3d::Xz => "xz",
                    Plane3d::Yz => "yz",
                };
                if pl_str != plane {
                    return false;
                }
                let Some(EvaluatedNode::Projection3d {
                    polygons,
                    polylines,
                    point,
                    drops,
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                if let Some(md) = min_drops
                    && drops.len() < *md
                {
                    return false;
                }
                let coord_idx = match pl {
                    Plane3d::Xy => 2,
                    Plane3d::Xz => 1,
                    Plane3d::Yz => 0,
                };
                let mut any_geom = false;
                let mut all_on_plane = true;
                let mut check_v = |v: &figra_core::scene3d::Vec3| {
                    any_geom = true;
                    let c = [v.x, v.y, v.z][coord_idx];
                    if (c - coord).abs() > *tol {
                        all_on_plane = false;
                    }
                };
                for poly in polygons {
                    for v in poly {
                        check_v(v);
                    }
                }
                for line in polylines {
                    for v in line {
                        check_v(v);
                    }
                }
                if let Some(v) = point {
                    check_v(v);
                }
                any_geom && all_on_plane
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no projection3d onto {plane}={coord} with min_drops={min_drops:?}"
                ))
            }
        }
        SemanticCheck::AngleMarkMatches {
            kind,
            vertex,
            count,
            arms,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::AngleMark {
                    a,
                    vertex: vid,
                    b,
                    mark,
                    ..
                } = &n.kind
                else {
                    return false;
                };
                let kind_ok = match (kind.as_str(), mark) {
                    ("right_angle", AngleMarkKind::RightAngle { .. }) => count.is_none(),
                    ("arc", AngleMarkKind::Arc { count: c, .. }) => {
                        count.is_none_or(|req| *c == req)
                    }
                    _ => false,
                };
                if !kind_ok {
                    return false;
                }
                let Some(pv) = session.evaluated_point(vid) else {
                    return false;
                };
                if dist2([pv.x, pv.y], *vertex) > *tol {
                    return false;
                }
                if let Some([arm0, arm1]) = arms {
                    let (Some(pa), Some(pb)) =
                        (session.evaluated_point(a), session.evaluated_point(b))
                    else {
                        return false;
                    };
                    let (Some(ua), Some(ub), Some(e0), Some(e1)) = (
                        unit2([pa.x - pv.x, pa.y - pv.y]),
                        unit2([pb.x - pv.x, pb.y - pv.y]),
                        unit2([arm0[0] - pv.x, arm0[1] - pv.y]),
                        unit2([arm1[0] - pv.x, arm1[1] - pv.y]),
                    ) else {
                        return false;
                    };
                    let direct = dist2(ua, e0) <= *tol && dist2(ub, e1) <= *tol;
                    let swapped = dist2(ua, e1) <= *tol && dist2(ub, e0) <= *tol;
                    if !(direct || swapped) {
                        return false;
                    }
                }
                true
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no angle_mark kind={kind} count={count:?} arms={arms:?} at vertex {vertex:?}"
                ))
            }
        }
        SemanticCheck::RightAngle3dMatches { vertex, arms, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::RightAngle3d {
                    vertex: pv, p1, p2, ..
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                if dist3([pv.x, pv.y, pv.z], *vertex) > *tol {
                    return false;
                }
                if let Some([arm0, arm1]) = arms {
                    let (Some(u1), Some(u2), Some(e0), Some(e1)) = (
                        unit3([p1.x - pv.x, p1.y - pv.y, p1.z - pv.z]),
                        unit3([p2.x - pv.x, p2.y - pv.y, p2.z - pv.z]),
                        unit3([arm0[0] - pv.x, arm0[1] - pv.y, arm0[2] - pv.z]),
                        unit3([arm1[0] - pv.x, arm1[1] - pv.y, arm1[2] - pv.z]),
                    ) else {
                        return false;
                    };
                    let direct = dist3(u1, e0) <= *tol && dist3(u2, e1) <= *tol;
                    let swapped = dist3(u1, e1) <= *tol && dist3(u2, e0) <= *tol;
                    if !(direct || swapped) {
                        return false;
                    }
                }
                true
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no right_angle3d at vertex {vertex:?} with arms={arms:?}"
                ))
            }
        }
        SemanticCheck::CircleMatches {
            center,
            radius,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                matches!(
                    session.evaluated_node(&n.id),
                    Some(EvaluatedNode::Circle(c))
                        if dist2([c.center.x, c.center.y], *center) <= *tol
                            && (c.radius - radius).abs() <= *tol
                )
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no circle matches center={center:?} radius={radius}"
                ))
            }
        }
        SemanticCheck::EllipseMatches {
            center,
            rx,
            ry,
            rotation,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Ellipse {
                    center: ec,
                    rx: erx,
                    ry: ery,
                    rotation: erot,
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                if dist2([ec.x, ec.y], *center) > *tol {
                    return false;
                }
                let direct = (erx - rx).abs() <= *tol
                    && (ery - ry).abs() <= *tol
                    && angle_diff_mod(*erot, *rotation, PI) <= *tol;
                let swapped = (erx - ry).abs() <= *tol
                    && (ery - rx).abs() <= *tol
                    && angle_diff_mod(*erot, *rotation + 0.5 * PI, PI) <= *tol;
                direct || swapped
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no ellipse matches center={center:?} rx={rx} ry={ry} rotation={rotation}"
                ))
            }
        }
        SemanticCheck::ArcMatches {
            center,
            radius,
            start_angle,
            end_angle,
            arrow_end,
            tol,
        } => {
            let exp_sweep = *end_angle - *start_angle;
            let matched = nodes.iter().any(|n| {
                let NodeKind::Arc { arrow_end: ae, .. } = &n.kind else {
                    return false;
                };
                if let Some(req_ae) = arrow_end
                    && ae != req_ae
                {
                    return false;
                }
                let Some(EvaluatedNode::Arc {
                    center: ac,
                    radius: ar,
                    start_angle: asa,
                    end_angle: aea,
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let actual_sweep = *aea - *asa;
                dist2([ac.x, ac.y], *center) <= *tol
                    && (ar - radius).abs() <= *tol
                    && angle_diff_mod(*asa, *start_angle, TAU) <= *tol
                    && (actual_sweep - exp_sweep).abs() <= *tol
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no arc matches center={center:?} radius={radius} angles=({start_angle}, {end_angle}) arrow_end={arrow_end:?}"
                ))
            }
        }
        SemanticCheck::BraceMatches { a, b, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Brace { a: pa, b: pb }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let direct = dist2([pa.x, pa.y], *a) <= *tol && dist2([pb.x, pb.y], *b) <= *tol;
                let reversed = dist2([pa.x, pa.y], *b) <= *tol && dist2([pb.x, pb.y], *a) <= *tol;
                direct || reversed
            });
            if matched {
                Ok(())
            } else {
                Err(format!("no brace matches endpoints {a:?} and {b:?}"))
            }
        }
        SemanticCheck::ScanArrowMatches { direction } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::ScanArrow { direction: dir, .. } = &n.kind else {
                    return false;
                };
                let dir_str = match dir {
                    ScanDirection::Vertical => "vertical",
                    ScanDirection::Horizontal => "horizontal",
                    ScanDirection::Polar => "polar",
                };
                if dir_str != direction {
                    return false;
                }
                matches!(
                    session.evaluated_node(&n.id),
                    Some(EvaluatedNode::ScanArrow { segments }) if !segments.is_empty()
                )
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no non-empty scan_arrow with direction={direction}"
                ))
            }
        }
        SemanticCheck::CalloutExists { target, tol } => {
            let matched = nodes.iter().any(|n| {
                if !matches!(
                    n.kind,
                    NodeKind::Label {
                        callout: Some(_),
                        ..
                    }
                ) {
                    return false;
                }
                let Some(EvaluatedNode::Label {
                    pos,
                    callout_target,
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                match target {
                    Some(t) => {
                        let actual = callout_target.unwrap_or(*pos);
                        dist2([actual.x, actual.y], *t) <= *tol
                    }
                    None => true,
                }
            });
            if matched {
                Ok(())
            } else {
                Err(format!("no callout label matches target={target:?}"))
            }
        }
        SemanticCheck::AxesCheck {
            mode,
            aspect_lock,
            pi_xticks,
            x_scale,
            y_scale,
        } => {
            if let Some(req_aspect) = aspect_lock
                && session.viewport().aspect_lock != *req_aspect
            {
                return Err(format!(
                    "expected viewport aspect_lock={req_aspect}, got {}",
                    session.viewport().aspect_lock
                ));
            }
            if let Some(req_mode) = mode {
                let actual_mode = match session.scene().axes.as_ref().map(|a| a.mode) {
                    Some(AxesMode::Cartesian2d) => "cartesian",
                    Some(AxesMode::NumberLine) => "numberline",
                    Some(AxesMode::Polar) => "polar",
                    None => "off",
                };
                if actual_mode != req_mode {
                    return Err(format!("expected axes mode={req_mode}, got {actual_mode}"));
                }
            }
            if let Some(req_pi) = pi_xticks {
                let is_pi = session
                    .scene()
                    .axes
                    .as_ref()
                    .is_some_and(|a| matches!(a.x_ticks, TickSpec::Pi));
                if is_pi != *req_pi {
                    return Err(format!("expected pi_xticks={req_pi}, got {is_pi}"));
                }
            }
            if let Some(req_xs) = x_scale {
                let actual_xs = axis_scale_name(
                    session
                        .scene()
                        .axes
                        .as_ref()
                        .map(|a| a.x_scale)
                        .unwrap_or_default(),
                );
                if actual_xs != req_xs {
                    return Err(format!("expected axes x_scale={req_xs}, got {actual_xs}"));
                }
            }
            if let Some(req_ys) = y_scale {
                let actual_ys = axis_scale_name(
                    session
                        .scene()
                        .axes
                        .as_ref()
                        .map(|a| a.y_scale)
                        .unwrap_or_default(),
                );
                if actual_ys != req_ys {
                    return Err(format!("expected axes y_scale={req_ys}, got {actual_ys}"));
                }
            }
            Ok(())
        }
        SemanticCheck::ParametricMatches { samples, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Parametric {
                    x_expr,
                    y_expr,
                    var,
                    domain: [d0, d1],
                }) = session.evaluated_node(&n.id)
                else {
                    return false;
                };
                let (lo, hi) = if d0 <= d1 { (*d0, *d1) } else { (*d1, *d0) };
                samples.iter().all(|&[t, ex, ey]| {
                    if t < lo - 1e-9 || t > hi + 1e-9 {
                        return false;
                    }
                    let ax = x_expr.eval_with_var(params, var, t);
                    let ay = y_expr.eval_with_var(params, var, t);
                    ax.is_finite() && ay.is_finite() && dist2([ax, ay], [ex, ey]) <= *tol
                })
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no parametric_plot matches all {} (t, x, y) sample(s) within tol={tol}",
                    samples.len()
                ))
            }
        }
        SemanticCheck::PolygonMatches { vertices, tol } => {
            let matched = nodes.iter().any(|n| {
                let Some(EvaluatedNode::Polygon(actual)) = session.evaluated_node(&n.id) else {
                    return false;
                };
                point_set_matches_2d(actual, vertices, *tol)
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no polygon matches expected {} 2D vertices within tol={tol}",
                    vertices.len()
                ))
            }
        }
        SemanticCheck::DataSeriesMatches {
            points,
            y_errs,
            endpoints,
            connect,
            marker,
            min_points,
            tol,
        } => {
            let matched = nodes.iter().any(|n| {
                let NodeKind::DataSeries {
                    connect: actual_connect,
                    marker: actual_marker,
                    ..
                } = &n.kind
                else {
                    return false;
                };
                if let Some(req_conn) = connect
                    && actual_connect != req_conn
                {
                    return false;
                }
                if let Some(req_m) = marker
                    && point_marker_name(*actual_marker) != req_m
                {
                    return false;
                }
                let Some(EvaluatedNode::DataSeries { points: actual }) =
                    session.evaluated_node(&n.id)
                else {
                    return false;
                };
                if let Some(mp) = min_points
                    && actual.len() < *mp
                {
                    return false;
                }
                if !points.is_empty() {
                    let actual_xy: Vec<WorldPoint> = actual.iter().map(|(p, _)| *p).collect();
                    if !point_set_matches_2d(&actual_xy, points, *tol) {
                        return false;
                    }
                }
                if !y_errs.is_empty() {
                    let all_errs_match = y_errs.iter().all(|&[ex, ey, e_err]| {
                        actual.iter().any(|(p, err)| {
                            dist2([p.x, p.y], [ex, ey]) <= *tol
                                && err.is_some_and(|ae| (ae - e_err).abs() <= *tol)
                        })
                    });
                    if !all_errs_match {
                        return false;
                    }
                }
                if let Some([e0, e1]) = endpoints {
                    let (Some((first, _)), Some((last, _))) = (actual.first(), actual.last())
                    else {
                        return false;
                    };
                    let direct = dist2([first.x, first.y], *e0) <= *tol
                        && dist2([last.x, last.y], *e1) <= *tol;
                    let reversed = dist2([first.x, first.y], *e1) <= *tol
                        && dist2([last.x, last.y], *e0) <= *tol;
                    if !(direct || reversed) {
                        return false;
                    }
                }
                true
            });
            if matched {
                Ok(())
            } else {
                Err(format!(
                    "no data_series matches connect={connect:?} marker={marker:?} min_points={min_points:?} points={} y_errs={} endpoints={endpoints:?}",
                    points.len(),
                    y_errs.len()
                ))
            }
        }
    }
}
