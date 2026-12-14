#![forbid(unsafe_code)]

pub mod axes;
pub mod camera3d;
pub mod expr_ref;
pub mod geom;
pub mod id;
pub mod label;
pub mod limits;
pub mod node;
pub mod style;
pub mod validate;
pub mod visit;

pub use axes::{AxesConfig, AxesMode, AxisScale, TickMark, TickSpec};
pub use camera3d::{Camera3D, Projection3D};
pub use expr_ref::{ExprOrNum, PointCoordRef, ScalarRef};
pub use geom::{Padding, ScreenPoint, ScreenRect, Viewport, WorldPoint};
pub use id::NodeId;
pub use label::{Direction8, LabelAnchor, LabelPlacement, NodeLabel};
pub use limits::{
    MAX_3D_MESH_TRIANGLES, MAX_CENTROID_POINTS, MAX_CUSTOM_DASH_LEN, MAX_DISCRETE_POINTS,
    MAX_EXPLICIT_TICKS, MAX_INEQUALITY_CONSTRAINTS, MAX_LABEL_BYTES, MAX_NODES,
    MAX_PIECEWISE_BRANCHES, MAX_POLYGON_VERTICES, MAX_POLYGON3D_VERTICES,
    MAX_POLYHEDRON_FACE_VERTICES, MAX_POLYHEDRON_FACES, MAX_POLYHEDRON_VERTICES,
    MAX_PROJECTION_DROP_LINES, MAX_SCENE_JSON_BYTES, MAX_SCENE_WORK_UNITS,
    MAX_SOLID3D_BASE_VERTICES, MAX_STEP_TITLE_BYTES, MAX_STEPS, MAX_VIEWPORT_HEIGHT,
    MAX_VIEWPORT_PIXELS, MAX_VIEWPORT_WIDTH, SceneLimits, estimate_node_3d_triangles,
    estimate_node_work_units,
};
pub use node::{
    AngleMarkKind, AsymptoteKind, BandSpan, BraceEndpoint, BraceSide, CalloutStyle, CircleDef,
    CurveBound, DataPoint, ExtremaMode, InequalityConstraint, InequalityOp, InfBound,
    IntersectionSelector, IntervalBound, LineDef, LineRef, LineSpan, LineSpanKeyword, NodeKind,
    PiecewiseBranch, Plane3d, Point3dDef, PointDef, PolarBound, RevolveAxis, RiemannMode,
    ScanDirection, SceneNode, SeriesInterpolation, Solid3dDef, StepCameraOverride,
    StepParamOverride, StepRangeOverride, StepSpec, Surface3dDef, TangentAt, TangentAtTagged,
    VecEndpoint2d, VecEndpoint3d,
};
use serde::{Deserialize, Serialize};
pub use style::{
    ColorRole, ColorSpec, DashPattern, FillPattern, FillStyle, PointMarker, PointStyle,
    StrokeStyle, ThemeMode, is_valid_hex_color,
};
pub use validate::{SceneError, validate_scene, validate_scene_all, validate_viewport};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub viewport: Viewport,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub axes: Option<AxesConfig>,
    #[serde(default)]
    pub camera3d: Option<Camera3D>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepSpec>,
    pub nodes: Vec<SceneNode>,
}

fn default_schema_version() -> u32 {
    1
}

impl Scene {
    pub fn validate(&self) -> Result<(), SceneError> {
        validate_scene(self)
    }

    pub fn validate_all(&self) -> Vec<SceneError> {
        validate_scene_all(self)
    }

    pub fn from_json_str(json: &str) -> Result<Self, serde_json::Error> {
        if json.len() > MAX_SCENE_JSON_BYTES {
            return Err(serde::de::Error::custom(format!(
                "resource limit exceeded: scene JSON size {} bytes exceeds limit ({MAX_SCENE_JSON_BYTES})",
                json.len()
            )));
        }
        serde_json::from_str(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_scene_json() -> &'static str {
        r##"{
            "viewport": { "width": 640, "height": 420, "x_range": [-3, 3], "y_range": [-2, 2] },
            "axes": { "grid": true, "x_label": "x", "y_label": "y" },
            "nodes": [
                { "id": "f", "kind": "function_plot", "expr": "x^2", "style": { "color": "primary_curve" } },
                { "id": "P", "kind": "point", "def": { "type": "on_curve", "curve": "f", "param": 1.0 } },
                { "id": "L", "kind": "tangent_line", "curve": "f", "at": "P", "style": { "color": "#e11d48" } }
            ]
        }"##
    }

    #[test]
    fn round_trip_valid_scene() {
        let scene = Scene::from_json_str(minimal_scene_json()).expect("valid json");
        assert_eq!(scene.schema_version, 1);
        scene.validate().expect("valid scene");
        let serialized = serde_json::to_string(&scene).expect("serialize");
        let reparsed = Scene::from_json_str(&serialized).expect("reparse");
        assert_eq!(scene, reparsed);
    }

    #[test]
    fn rejects_color_role_typo() {
        let bad = minimal_scene_json().replace("primary_curve", "primry_curve");
        let scene = Scene::from_json_str(&bad).expect("parses as ColorSpec::Hex");
        let err = scene.validate().expect_err("must reject typo");
        assert!(matches!(err, SceneError::InvalidColor(_)));
    }

    #[test]
    fn rejects_dangling_node_ref() {
        let bad = minimal_scene_json().replace(r#""at": "P""#, r#""at": "Missing""#);
        let scene = Scene::from_json_str(&bad).expect("parses");
        let err = scene.validate().expect_err("must reject missing node");
        assert!(matches!(err, SceneError::UnknownNodeRef { .. }));
    }

    #[test]
    fn rejects_reserved_param_name() {
        let bad = r#"{
            "viewport": { "width": 400, "height": 300, "x_range": [-1, 1], "y_range": [-1, 1] },
            "nodes": [{ "id": "pi", "kind": "param", "value": 3.14 }]
        }"#;
        let scene = Scene::from_json_str(bad).expect("parses");
        let err = scene.validate().expect_err("must reject reserved param");
        assert!(matches!(err, SceneError::ReservedParamName(_)));
    }

    #[test]
    fn polar_area_and_segment_arrow_defaults_round_trip() {
        let json = r#"{
            "viewport": { "width": 500, "height": 400, "x_range": [-1, 3], "y_range": [-1, 3], "aspect_lock": true },
            "nodes": [
                { "id": "A", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 } },
                { "id": "B", "kind": "point", "def": { "type": "free", "x": 1, "y": 1 } },
                { "id": "ray", "kind": "segment", "a": "A", "b": "B", "arrow_end": true },
                {
                    "id": "reg",
                    "kind": "polar_area",
                    "r_outer": { "const": 2 },
                    "r_inner": { "expr": "2 * cos(theta)" },
                    "theta_range": [0, "pi / 2"]
                }
            ]
        }"#;
        let scene = Scene::from_json_str(json).expect("parses polar_area and arrow segment");
        scene.validate().expect("validates cleanly");
        match &scene.nodes[2].kind {
            NodeKind::Segment {
                arrow_start,
                arrow_end,
                arrow_size_px,
                ..
            } => {
                assert!(!arrow_start);
                assert!(*arrow_end);
                assert!((*arrow_size_px - 7.5).abs() < 1e-12);
            }
            _ => panic!("expected segment"),
        }
        assert!(matches!(scene.nodes[3].kind, NodeKind::PolarArea { .. }));
    }

    #[test]
    fn implicit_plot_and_band_round_trip() {
        let json = r#"{
            "viewport": { "width": 500, "height": 400, "x_range": [-3, 3], "y_range": [-3, 3] },
            "nodes": [
                { "id": "eps", "kind": "param", "value": 0.3 },
                { "id": "band", "kind": "band", "span": { "horizontal": ["1 - eps", "1 + eps"] }, "border": { "color": "primary_curve", "dash": "dashed" } },
                { "id": "curve", "kind": "implicit_plot", "expr": "x^3 + y^3 - 3*x*y" }
            ]
        }"#;
        let scene = Scene::from_json_str(json).expect("parses implicit_plot and band");
        scene.validate().expect("validates cleanly");
        assert!(matches!(scene.nodes[1].kind, NodeKind::Band { .. }));
        assert!(matches!(scene.nodes[2].kind, NodeKind::ImplicitPlot { .. }));
    }

    #[test]
    fn new_2d_and_3d_nodes_round_trip_and_validate() {
        let json = r#"{
            "viewport": { "width": 560, "height": 360, "x_range": [-3, 3], "y_range": [-2, 2] },
            "axes": { "mode": "number_line", "grid": false },
            "camera3d": { "projection": { "type": "perspective", "distance": 12 }, "yaw_deg": -50, "pitch_deg": 25, "show_axes": true },
            "nodes": [
                {
                    "id": "reg",
                    "kind": "inequality_region",
                    "constraints": [
                        { "expr": "x + y - 2", "op": "le" },
                        { "expr": "x", "op": "ge" }
                    ],
                    "style": { "color": "shaded_fill", "opacity": 0.6, "pattern": { "hatch": { "angle_deg": 45, "spacing_px": 7 } } }
                },
                {
                    "id": "pw",
                    "kind": "piecewise_plot",
                    "branches": [
                        { "expr": "x + 1", "domain": [-2, 0], "left_closed": true, "right_closed": false },
                        { "expr": "x^2", "domain": [0, 2], "left_closed": true, "right_closed": true }
                    ]
                },
                {
                    "id": "iv",
                    "kind": "interval",
                    "range": ["-inf", 1.5],
                    "left_closed": false,
                    "right_closed": true
                },
                {
                    "id": "br",
                    "kind": "brace",
                    "a": { "x": 0, "y": 0 },
                    "b": { "x": 2, "y": 0 }
                },
                {
                    "id": "sf",
                    "kind": "slope_field",
                    "dy_dx_expr": "y - x",
                    "grid_x": 12,
                    "grid_y": 10
                },
                {
                    "id": "p0",
                    "kind": "point3d",
                    "def": { "type": "free", "x": 0, "y": 0, "z": 0 }
                },
                {
                    "id": "p1",
                    "kind": "point3d",
                    "def": { "type": "free", "x": 1, "y": 1, "z": 1 }
                },
                {
                    "id": "seg3",
                    "kind": "segment3d",
                    "a": "p0",
                    "b": "p1"
                },
                {
                    "id": "cube",
                    "kind": "solid3d",
                    "solid": { "type": "box", "min": [0, 0, 0], "max": [1, 1, 1] }
                }
            ]
        }"#;
        let scene = Scene::from_json_str(json).expect("parses new 2D/3D nodes");
        scene.validate().expect("validates cleanly");
        assert!(matches!(scene.nodes[2].kind, NodeKind::Interval { .. }));
        let serialized = serde_json::to_string(&scene).unwrap();
        let reparsed = Scene::from_json_str(&serialized).unwrap();
        assert_eq!(scene, reparsed);
    }

    #[test]
    fn rejects_invalid_new_node_fields() {
        let bad_pw = r#"{
            "viewport": { "width": 400, "height": 300, "x_range": [-1, 1], "y_range": [-1, 1] },
            "nodes": [{ "id": "pw", "kind": "piecewise_plot", "branches": [] }]
        }"#;
        assert!(matches!(
            Scene::from_json_str(bad_pw).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        let bad_seg3 = r#"{
            "viewport": { "width": 400, "height": 300, "x_range": [-1, 1], "y_range": [-1, 1] },
            "nodes": [{ "id": "s", "kind": "segment3d", "a": "missing1", "b": "missing2" }]
        }"#;
        assert!(matches!(
            Scene::from_json_str(bad_seg3).unwrap().validate(),
            Err(SceneError::UnknownNodeRef { .. })
        ));
    }

    #[test]
    fn rejects_non_finite_segment_endpoints() {
        let base_vp = Viewport {
            width: 400.0,
            height: 300.0,
            x_range: [-2.0, 2.0],
            y_range: [-2.0, 2.0],
            auto_x: false,
            auto_y: false,
            aspect_lock: false,
            padding: Padding::default(),
        };
        let seg2d = Scene {
            schema_version: 1,
            viewport: base_vp.clone(),
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![SceneNode {
                id: NodeId::new("v2"),
                label: None,
                visible: true,
                interactive: false,
                z_index: 0,
                step: None,
                step_end: None,
                kind: NodeKind::Segment {
                    a: VecEndpoint2d::World([ExprOrNum::Num(f64::NAN), ExprOrNum::Num(0.0)]),
                    b: VecEndpoint2d::World([ExprOrNum::Num(1.0), ExprOrNum::Num(1.0)]),
                    arrow_start: false,
                    arrow_end: true,
                    arrow_size_px: 7.5,
                    ticks: 0,
                    parallel_marks: 0,
                    style: StrokeStyle::default(),
                },
            }],
        };
        assert!(matches!(
            seg2d.validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        let seg3d = Scene {
            schema_version: 1,
            viewport: base_vp.clone(),
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![SceneNode {
                id: NodeId::new("v3"),
                label: None,
                visible: true,
                interactive: false,
                z_index: 0,
                step: None,
                step_end: None,
                kind: NodeKind::Segment3d {
                    a: VecEndpoint3d::World([
                        ExprOrNum::Num(0.0),
                        ExprOrNum::Num(f64::INFINITY),
                        ExprOrNum::Num(0.0),
                    ]),
                    b: VecEndpoint3d::World([
                        ExprOrNum::Num(1.0),
                        ExprOrNum::Num(1.0),
                        ExprOrNum::Num(1.0),
                    ]),
                    arrow_end: true,
                    arrow_size_px: 7.5,
                    style: StrokeStyle::default(),
                    hidden_style: None,
                },
            }],
        };
        assert!(matches!(
            seg3d.validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        let bad_riemann = Scene {
            schema_version: 1,
            viewport: base_vp,
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![
                SceneNode {
                    id: NodeId::new("P"),
                    label: None,
                    visible: true,
                    interactive: false,
                    z_index: 0,
                    step: None,
                    step_end: None,
                    kind: NodeKind::Point {
                        def: PointDef::Free {
                            x: ExprOrNum::Num(0.0),
                            y: ExprOrNum::Num(0.0),
                        },
                        style: PointStyle::default(),
                        marker: PointMarker::Solid,
                    },
                },
                SceneNode {
                    id: NodeId::new("R"),
                    label: None,
                    visible: true,
                    interactive: false,
                    z_index: 0,
                    step: None,
                    step_end: None,
                    kind: NodeKind::RiemannSum {
                        curve: NodeId::new("P"),
                        x_range: [ScalarRef::Num(0.0), ScalarRef::Num(1.0)],
                        n: 4,
                        mode: RiemannMode::Midpoint,
                        style: FillStyle::default(),
                        stroke: None,
                    },
                },
            ],
        };
        assert!(matches!(
            bad_riemann.validate(),
            Err(SceneError::InvalidNode { .. })
        ));
    }

    #[test]
    fn resource_limits_reject_oversized_scenes_and_collections() {
        let base_vp = Viewport {
            width: 500.0,
            height: 360.0,
            x_range: [-2.0, 2.0],
            y_range: [-2.0, 2.0],
            auto_x: false,
            auto_y: false,
            aspect_lock: false,
            padding: Padding::default(),
        };

        // 1. Oversized viewport
        let mut big_vp = base_vp.clone();
        big_vp.width = 10_000.0;
        let scene_vp = Scene {
            schema_version: 1,
            viewport: big_vp,
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![],
        };
        assert!(matches!(
            scene_vp.validate(),
            Err(SceneError::LimitExceeded(_))
        ));

        // 2. Too many nodes
        let many_nodes: Vec<SceneNode> = (0..=MAX_NODES)
            .map(|i| SceneNode {
                id: NodeId::new(format!("p{i}")),
                label: None,
                visible: true,
                interactive: false,
                z_index: 0,
                step: None,
                step_end: None,
                kind: NodeKind::Point {
                    def: PointDef::Free {
                        x: ExprOrNum::Num(0.0),
                        y: ExprOrNum::Num(0.0),
                    },
                    style: PointStyle::default(),
                    marker: PointMarker::Solid,
                },
            })
            .collect();
        let scene_many = Scene {
            schema_version: 1,
            viewport: base_vp.clone(),
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: many_nodes,
        };
        assert!(matches!(
            scene_many.validate(),
            Err(SceneError::LimitExceeded(_))
        ));

        // 3. Oversized label, custom dash, and piecewise branches
        let long_lbl = "x".repeat(MAX_LABEL_BYTES + 1);
        let scene_lbl = Scene {
            schema_version: 1,
            viewport: base_vp.clone(),
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![SceneNode {
                id: NodeId::new("f"),
                label: Some(NodeLabel {
                    latex: long_lbl,
                    font_size: None,
                    color: None,
                    placement: LabelPlacement::default(),
                    param: None,
                }),
                visible: true,
                interactive: false,
                z_index: 0,
                step: None,
                step_end: None,
                kind: NodeKind::FunctionPlot {
                    expr: "x".to_owned(),
                    var: None,
                    domain: None,
                    style: StrokeStyle {
                        dash: DashPattern::Custom(vec![2.0; MAX_CUSTOM_DASH_LEN + 1]),
                        ..Default::default()
                    },
                },
            }],
        };
        assert!(matches!(
            scene_lbl.validate(),
            Err(SceneError::LimitExceeded(_))
        ));

        let branches = (0..=MAX_PIECEWISE_BRANCHES)
            .map(|i| PiecewiseBranch {
                expr: "x".to_owned(),
                domain: [ExprOrNum::Num(i as f64), ExprOrNum::Num((i + 1) as f64)],
                left_closed: true,
                right_closed: true,
            })
            .collect();
        let scene_pw = Scene {
            schema_version: 1,
            viewport: base_vp.clone(),
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![SceneNode {
                id: NodeId::new("pw"),
                label: None,
                visible: true,
                interactive: false,
                z_index: 0,
                step: None,
                step_end: None,
                kind: NodeKind::PiecewisePlot {
                    var: None,
                    branches,
                    show_endpoints: true,
                    style: StrokeStyle::default(),
                },
            }],
        };
        assert!(matches!(
            scene_pw.validate(),
            Err(SceneError::LimitExceeded(_))
        ));

        // 4. Cumulative 3D mesh triangle overload (two 64x64 surfaces clamp to 48x48 = 9,216 tris <= 12,000,
        //    while three 64x64 surfaces = 13,824 tris > 12,000)
        let make_surf = |name: &str| SceneNode {
            id: NodeId::new(name),
            label: None,
            visible: true,
            interactive: false,
            z_index: 0,
            step: None,
            step_end: None,
            kind: NodeKind::Surface3d {
                def: Surface3dDef::Explicit {
                    z_expr: "x^2 + y^2".to_owned(),
                    u_var: None,
                    v_var: None,
                    u_range: [ExprOrNum::Num(-1.0), ExprOrNum::Num(1.0)],
                    v_range: [ExprOrNum::Num(-1.0), ExprOrNum::Num(1.0)],
                },
                u_steps: 64,
                v_steps: 64,
                wireframe: true,
                fill: None,
                stroke: StrokeStyle::default(),
                occludes: true,
            },
        };
        let scene_3d_ok = Scene {
            schema_version: 1,
            viewport: base_vp.clone(),
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![make_surf("s1"), make_surf("s2")],
        };
        assert!(
            scene_3d_ok.validate().is_ok(),
            "two 64x64 surfaces clamp to 48x48 (9216 tris <= 12000) and must pass"
        );

        let scene_3d_heavy = Scene {
            schema_version: 1,
            viewport: base_vp,
            theme: ThemeMode::Light,
            axes: None,
            camera3d: None,
            steps: vec![],
            nodes: vec![make_surf("s1"), make_surf("s2"), make_surf("s3")],
        };
        assert!(matches!(
            scene_3d_heavy.validate(),
            Err(SceneError::LimitExceeded(_))
        ));
    }

    #[test]
    fn log_scale_validation_extended_markers_and_data_series() {
        let ok_json = r#"{
            "viewport": { "width": 540, "height": 360, "x_range": [0.01, 1000], "y_range": [-60, 5] },
            "axes": { "x_scale": "log10", "y_scale": "linear", "grid": true },
            "nodes": [
                {
                    "id": "ds",
                    "kind": "data_series",
                    "points": [{ "x": 1, "y": -3, "y_err": 0.5 }, { "x": 10, "y": -20 }],
                    "connect": true,
                    "marker": "circle_cross"
                },
                {
                    "id": "p",
                    "kind": "point",
                    "def": { "type": "free", "x": 1, "y": -3 },
                    "marker": "cross"
                }
            ]
        }"#;
        let scene = Scene::from_json_str(ok_json).expect("parses log10 and data_series");
        scene.validate().expect("validates cleanly");

        let bad_neg_log = ok_json.replace("[0.01, 1000]", "[-1, 100]");
        assert!(matches!(
            Scene::from_json_str(&bad_neg_log).unwrap().validate(),
            Err(SceneError::InvalidAxes(_))
        ));

        let bad_lock = ok_json.replace(
            r#""y_range": [-60, 5]"#,
            r#""y_range": [-60, 5], "aspect_lock": true"#,
        );
        assert!(matches!(
            Scene::from_json_str(&bad_lock).unwrap().validate(),
            Err(SceneError::InvalidAxes(_))
        ));
    }

    #[test]
    fn step_schema_round_trips_and_validates() {
        let json = r#"{
            "viewport": { "width": 500, "height": 360, "x_range": [-2, 2], "y_range": [-2, 2] },
            "steps": [
                { "step": 1, "title": "Base curve", "focus": ["f"] },
                { "step": 2, "title": "Point and tangent", "focus": ["P", "L"] }
            ],
            "nodes": [
                { "id": "f", "kind": "function_plot", "expr": "x^2", "reveal_step": 1 },
                { "id": "P", "kind": "point", "def": { "type": "on_curve", "curve": "f", "param": 1.0 }, "reveal_step": 2 },
                { "id": "L", "kind": "tangent_line", "curve": "f", "at": "P", "reveal_step": 2 }
            ]
        }"#;
        let scene = Scene::from_json_str(json).expect("valid step json");
        scene.validate().expect("validates cleanly");
        let ser = serde_json::to_string(&scene).unwrap();
        assert_eq!(Scene::from_json_str(&ser).unwrap(), scene);

        // Zero node step is rejected
        let bad_zero = json.replace(r#""reveal_step": 1"#, r#""reveal_step": 0"#);
        assert!(matches!(
            Scene::from_json_str(&bad_zero).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        // Duplicate StepSpec is rejected
        let bad_dup = json.replace(
            r#""step": 2, "title": "Point"#,
            r#""step": 1, "title": "Dup"#,
        );
        assert!(matches!(
            Scene::from_json_str(&bad_dup).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        // Unknown focus node ref is rejected
        let bad_focus = json.replace(r#""focus": ["P", "L"]"#, r#""focus": ["Missing"]"#);
        assert!(matches!(
            Scene::from_json_str(&bad_focus).unwrap().validate(),
            Err(SceneError::UnknownNodeRef { .. })
        ));

        // Oversized step title is rejected
        let big_title = "a".repeat(MAX_STEP_TITLE_BYTES + 1);
        let bad_title = json.replace("Base curve", &big_title);
        assert!(matches!(
            Scene::from_json_str(&bad_title).unwrap().validate(),
            Err(SceneError::LimitExceeded(_))
        ));

        // step_end < step is rejected
        let mut bad_lifetime = scene.clone();
        bad_lifetime.nodes[0].step = Some(3);
        bad_lifetime.nodes[0].step_end = Some(1);
        assert!(matches!(
            bad_lifetime.validate(),
            Err(SceneError::InvalidNode { .. })
        ));
        assert!(!bad_lifetime.nodes[0].is_active_at_step(2));

        // NodeKind::is_active_at_step checks
        let mut bounded = scene.nodes[0].clone();
        bounded.step = Some(1);
        bounded.step_end = Some(2);
        assert!(bounded.is_active_at_step(1));
        assert!(bounded.is_active_at_step(2));
        assert!(!bounded.is_active_at_step(3));
        assert_eq!(bounded.max_step_ref(), Some(2));
    }

    #[test]
    fn step_frame_overrides_validate_and_round_trip() {
        let json = r#"{
            "viewport": { "width": 500, "height": 360, "x_range": [0.1, 10], "y_range": [-3, 3] },
            "axes": { "x_scale": "log10", "y_scale": "linear" },
            "steps": [
                {
                    "step": 1,
                    "title": "Negative a",
                    "params": [{ "param": "a", "value": -1.0 }],
                    "range": { "x_range": [0.2, 20.0], "y_range": [-2.0, 4.0] },
                    "camera": { "yaw_deg": -35.0, "pitch_deg": 20.0, "zoom": 1.25 }
                }
            ],
            "nodes": [
                { "id": "a", "kind": "param", "value": 1.0 },
                { "id": "f", "kind": "function_plot", "expr": "a*x" }
            ]
        }"#;
        let scene = Scene::from_json_str(json).expect("valid overrides json");
        scene.validate().expect("overrides validate");
        let ser = serde_json::to_string(&scene).unwrap();
        assert_eq!(Scene::from_json_str(&ser).unwrap(), scene);

        // Non-param node in step.params is rejected
        let bad_non_param = json.replace(r#""param": "a""#, r#""param": "f""#);
        assert!(matches!(
            Scene::from_json_str(&bad_non_param).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        // Unknown param node in step.params is rejected
        let bad_missing = json.replace(r#""param": "a""#, r#""param": "missing""#);
        assert!(matches!(
            Scene::from_json_str(&bad_missing).unwrap().validate(),
            Err(SceneError::UnknownNodeRef { .. })
        ));

        // Duplicate param in same step is rejected
        let bad_dup_param = json.replace(
            r#"[{ "param": "a", "value": -1.0 }]"#,
            r#"[{ "param": "a", "value": -1.0 }, { "param": "a", "value": 2.0 }]"#,
        );
        assert!(matches!(
            Scene::from_json_str(&bad_dup_param).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        // Non-positive x_range on log10 axis is rejected
        let bad_log_range = json.replace(r#"[0.2, 20.0]"#, r#"[-1.0, 20.0]"#);
        assert!(matches!(
            Scene::from_json_str(&bad_log_range).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));

        // Non-positive zoom is rejected
        let bad_zoom = json.replace(r#""zoom": 1.25"#, r#""zoom": 0.0"#);
        assert!(matches!(
            Scene::from_json_str(&bad_zoom).unwrap().validate(),
            Err(SceneError::InvalidNode { .. })
        ));
    }

    #[test]
    fn rejects_oversized_scene_json_before_parsing() {
        let oversized = format!("{{\"pad\":\"{}\"}}", "x".repeat(MAX_SCENE_JSON_BYTES));
        assert!(oversized.len() > MAX_SCENE_JSON_BYTES);
        let err = Scene::from_json_str(&oversized).expect_err("must reject oversized scene JSON");
        let msg = err.to_string();
        assert!(
            msg.contains("resource limit exceeded"),
            "unexpected err: {msg}"
        );
        assert!(
            msg.contains(&MAX_SCENE_JSON_BYTES.to_string()),
            "unexpected err: {msg}"
        );

        let base = minimal_scene_json();
        let padded_ok = format!("{base}{}", " ".repeat(MAX_SCENE_JSON_BYTES - base.len()));
        assert_eq!(padded_ok.len(), MAX_SCENE_JSON_BYTES);
        Scene::from_json_str(&padded_ok).expect("scene JSON at exact limit parses");
    }
}
