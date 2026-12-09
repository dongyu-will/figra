use figra_core::{CompiledScene, DisplayItem, HeuristicLabelMeasurer, PathCommand, SceneSession};
use figra_scene::{DashPattern, FillPattern, PointMarker, Scene};

#[test]
fn subject_2d_hatch_brace_piecewise_numberline_region_fields_render_cleanly() {
    let json = r#"{
        "viewport": { "width": 560, "height": 380, "x_range": [-3, 4], "y_range": [-2, 4] },
        "axes": { "grid": true, "x_label": "x", "y_label": "y" },
        "nodes": [
            {
                "id": "poly_reg",
                "kind": "inequality_region",
                "constraints": [
                    { "expr": "x + y - 3", "op": "le" },
                    { "expr": "x", "op": "ge" },
                    { "expr": "y", "op": "ge" }
                ],
                "style": {
                    "color": "shaded_fill",
                    "opacity": 0.65,
                    "pattern": { "hatch": { "angle_deg": 45, "spacing_px": 7, "stroke_width": 1.2 } }
                },
                "border": { "color": "primary_curve", "width": 1.6 },
                "label": { "latex": "D" }
            },
            {
                "id": "disk_reg",
                "kind": "inequality_region",
                "constraints": [
                    { "expr": "x^2 + y^2 - 1.5", "op": "le" },
                    { "expr": "y - 0.3", "op": "ge" }
                ],
                "style": {
                    "color": "accent",
                    "opacity": 0.4,
                    "pattern": { "crosshatch": { "angle_deg": 35, "spacing_px": 8 } }
                }
            },
            {
                "id": "pw",
                "kind": "piecewise_plot",
                "branches": [
                    { "expr": "x + 1", "domain": [-2, 0], "left_closed": true, "right_closed": false },
                    { "expr": "x^2", "domain": [0, 2], "left_closed": true, "right_closed": true }
                ],
                "style": { "color": "secondary_curve", "width": 2.2 }
            },
            {
                "id": "br",
                "kind": "brace",
                "a": { "x": 0, "y": 0 },
                "b": { "x": 3, "y": 0 },
                "side": "right",
                "offset_px": 6,
                "amplitude_px": 10,
                "label": { "latex": "3" }
            },
            {
                "id": "sf",
                "kind": "slope_field",
                "dy_dx_expr": "0.3 * (y - x)",
                "grid_x": 10,
                "grid_y": 8
            }
        ]
    }"#;

    let scene = Scene::from_json_str(json).expect("valid 2D subject scene");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    // Check hatch & crosshatch patterns preserved in FillPaint
    let fills: Vec<_> = dl
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Fill { fill, .. } => Some(fill),
            _ => None,
        })
        .collect();
    assert_eq!(fills.len(), 2);
    assert!(matches!(fills[0].pattern, FillPattern::Hatch { .. }));
    assert!(matches!(fills[1].pattern, FillPattern::Crosshatch { .. }));

    // Check brace produced cubic curves
    let brace_has_cubic = dl.items.iter().any(|it| match it {
        DisplayItem::Path {
            source: Some(id),
            commands,
            ..
        } if id.as_str() == "br" => commands
            .iter()
            .any(|c| matches!(c, PathCommand::CubicTo { .. })),
        _ => false,
    });
    assert!(brace_has_cubic);

    // Check piecewise jump discontinuity emitted both hollow and solid endpoint markers
    let pw_markers: Vec<PointMarker> = dl
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::PointMarker {
                source: Some(id),
                shape,
                ..
            } if id.as_str() == "pw" => Some(*shape),
            _ => None,
        })
        .collect();
    assert!(pw_markers.contains(&PointMarker::Hollow));
    assert!(pw_markers.contains(&PointMarker::Solid));
}

#[test]
fn subject_number_line_and_intervals_render_without_y_axis() {
    let json = r#"{
        "viewport": { "width": 560, "height": 220, "x_range": [-4, 5], "y_range": [-0.8, 2.2] },
        "axes": { "mode": "number_line", "grid": false, "x_label": "x", "origin_label": "0" },
        "nodes": [
            {
                "id": "iv1",
                "kind": "interval",
                "range": ["-inf", -1],
                "left_closed": false,
                "right_closed": false,
                "level": 0.6,
                "style": { "color": "primary_curve", "width": 2.2 },
                "fill": { "color": "primary_curve", "opacity": 0.14 },
                "label": { "latex": "x < -1" }
            },
            {
                "id": "iv2",
                "kind": "interval",
                "range": [1, 3.5],
                "left_closed": true,
                "right_closed": false,
                "level": 0.9,
                "style": { "color": "secondary_curve", "width": 2.2 },
                "label": { "latex": "[1, 3.5)" }
            }
        ]
    }"#;

    let scene = Scene::from_json_str(json).expect("valid number line scene");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    // Number line should emit only 1 axis arrow (for x) plus 1 left-inf arrow on iv1
    let axis_arrows = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::ArrowHead { source: None, .. }))
        .count();
    assert_eq!(axis_arrows, 1);

    let iv1_arrows = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::ArrowHead { source: Some(id), .. } if id.as_str() == "iv1"))
        .count();
    assert_eq!(iv1_arrows, 1);
}

#[test]
fn subject_3d_solids_emit_hidden_dashed_edges_and_orbit_updates() {
    let json = r#"{
        "viewport": { "width": 520, "height": 380, "x_range": [-1.8, 1.8], "y_range": [-1.5, 1.5], "aspect_lock": true },
        "camera3d": {
            "projection": { "type": "perspective", "distance": 9.0 },
            "yaw_deg": -55,
            "pitch_deg": 24,
            "target": [0.5, 0.5, 0.5],
            "zoom": 1.1,
            "show_axes": true,
            "axis_length": 1.6
        },
        "nodes": [
            {
                "id": "cube",
                "kind": "solid3d",
                "solid": { "type": "box", "min": [0, 0, 0], "max": [1, 1, 1] },
                "fill": { "color": "primary_curve", "opacity": 0.08 },
                "style": { "color": "primary_curve", "width": 2.0 },
                "hidden_style": { "color": "auxiliary", "width": 1.4, "dash": "dashed", "opacity": 0.7 }
            },
            {
                "id": "M",
                "kind": "point3d",
                "def": { "type": "free", "x": 1, "y": 0.5, "z": 0 },
                "label": { "latex": "M" }
            },
            {
                "id": "N",
                "kind": "point3d",
                "def": { "type": "free", "x": 0.5, "y": 1, "z": 0 },
                "label": { "latex": "N" }
            },
            {
                "id": "P",
                "kind": "point3d",
                "def": { "type": "free", "x": 0, "y": 0, "z": 1 },
                "label": { "latex": "P" }
            },
            {
                "id": "sec",
                "kind": "polygon3d",
                "vertices": ["M", "N", "P"],
                "fill": { "color": "accent", "opacity": 0.25 },
                "stroke": { "color": "accent", "width": 2.0 }
            }
        ]
    }"#;

    let scene = Scene::from_json_str(json).expect("valid 3D scene");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl1 = session.render(&HeuristicLabelMeasurer).unwrap();

    let dashed_cube_edges = dl1
        .items
        .iter()
        .filter(|it| match it {
            DisplayItem::Path {
                source: Some(id),
                stroke,
                ..
            } if id.as_str() == "cube" => stroke.dash == DashPattern::Dashed,
            _ => false,
        })
        .count();
    let solid_cube_edges = dl1
        .items
        .iter()
        .filter(|it| match it {
            DisplayItem::Path {
                source: Some(id),
                stroke,
                ..
            } if id.as_str() == "cube" => stroke.dash == DashPattern::Solid,
            _ => false,
        })
        .count();
    assert!(
        dashed_cube_edges >= 3,
        "cube viewed from octant must have occluded dashed edges, got {dashed_cube_edges}"
    );
    assert!(
        solid_cube_edges >= 6,
        "cube must have visible solid edges, got {solid_cube_edges}"
    );

    // Orbit camera and ensure display list changes
    session.set_camera3d(35.0, 32.0, 1.3).unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_ne!(dl1.items, dl2.items);
}

#[test]
fn subject_3d_curved_solids_render_cleanly() {
    let json = r#"{
        "viewport": { "width": 520, "height": 360, "x_range": [-4, 4], "y_range": [-2.5, 2.5], "aspect_lock": true },
        "camera3d": { "yaw_deg": -50, "pitch_deg": 22, "zoom": 1.0 },
        "nodes": [
            {
                "id": "cyl",
                "kind": "solid3d",
                "solid": { "type": "cylinder", "center": [-2.2, 0, -0.8], "radius": 0.7, "height": 1.6, "segments": 24 },
                "fill": { "color": "primary_curve", "opacity": 0.1 }
            },
            {
                "id": "cone",
                "kind": "solid3d",
                "solid": { "type": "cone", "base_center": [0, 0, -0.8], "radius": 0.75, "height": 1.7, "segments": 24 },
                "fill": { "color": "secondary_curve", "opacity": 0.1 }
            },
            {
                "id": "sph",
                "kind": "solid3d",
                "solid": { "type": "sphere", "center": [2.2, 0, 0], "radius": 0.85, "segments": 24 },
                "fill": { "color": "accent", "opacity": 0.1 }
            }
        ]
    }"#;
    let scene = Scene::from_json_str(json).expect("valid curved 3D scene");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(dl.items.len() > 20);
}

#[test]
fn subject_fixtures_all_compile_and_render() {
    let files = [
        "01_inequality_hatch_brace.json",
        "02_piecewise_discontinuity.json",
        "03_numberline_intervals.json",
        "04_slope_and_vector_field.json",
        "05_3d_cube_section.json",
        "06_3d_pyramid_and_solids.json",
    ];
    for name in files {
        let path = format!(
            "{}/../../fixtures/subjects/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("read subject fixture");
        let scene = Scene::from_json_str(&raw).expect("parse subject fixture");
        let compiled = CompiledScene::compile(scene).expect("compile subject fixture");
        let mut session = SceneSession::new(compiled);
        let dl = session
            .render(&HeuristicLabelMeasurer)
            .expect("render subject fixture");
        assert!(!dl.items.is_empty(), "empty display list for {name}");
    }
}

#[test]
fn codex_review_regression_guards() {
    use figra_core::dag::generate_step_ticks;
    use figra_scene::{NodeId, Viewport, WorldPoint};

    // 1. Fixed step ticks bounded on huge ranges
    let ticks = generate_step_ticks([-1e6, 1e6], 0.5, true);
    assert!(ticks.len() <= 128, "too many ticks: {}", ticks.len());

    // 2. Disjoint function domains produce no phantom intersection
    let disjoint_json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-3, 3], "y_range": [-2, 2] },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "x", "domain": [-2, -1] },
            { "id": "g", "kind": "function_plot", "expr": "0", "domain": [1, 2] },
            { "id": "P", "kind": "point", "def": { "type": "intersection", "a": "f", "b": "g", "selector": "leftmost" } }
        ]
    }"#;
    let s_disjoint = Scene::from_json_str(disjoint_json).unwrap();
    let mut sess = SceneSession::new(CompiledScene::compile(s_disjoint).unwrap());
    assert!(sess.render(&HeuristicLabelMeasurer).is_err());

    // 3. Vertical tangent at sqrt(x) endpoint x = 0 emits finite vertical direction
    let sqrt_json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-1, 4], "y_range": [-1, 3] },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "sqrt(x)", "domain": [0, 4] },
            { "id": "T", "kind": "tangent_line", "curve": "f", "at": 0.0, "span": { "radius": 1.0 } }
        ]
    }"#;
    let s_sqrt = Scene::from_json_str(sqrt_json).unwrap();
    let mut sess_sqrt = SceneSession::new(CompiledScene::compile(s_sqrt).unwrap());
    let dl_sqrt = sess_sqrt.render(&HeuristicLabelMeasurer).unwrap();
    let tangent_cmds = dl_sqrt
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::Path {
                source: Some(id),
                commands,
                ..
            } if id.as_str() == "T" => Some(commands),
            _ => None,
        })
        .unwrap();
    assert!(tangent_cmds.iter().all(|c| match c {
        PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } =>
            x.is_finite() && y.is_finite(),
        _ => true,
    }));

    // 4. Annulus inequality region emits single Fill with >= 2 closed subpaths
    let annulus_json = r#"{
        "viewport": { "width": 400, "height": 400, "x_range": [-3, 3], "y_range": [-3, 3] },
        "nodes": [
            {
                "id": "ring",
                "kind": "inequality_region",
                "constraints": [
                    { "expr": "x^2 + y^2 - 4", "op": "le" },
                    { "expr": "x^2 + y^2 - 1", "op": "ge" }
                ]
            }
        ]
    }"#;
    let s_ann = Scene::from_json_str(annulus_json).unwrap();
    let mut sess_ann = SceneSession::new(CompiledScene::compile(s_ann).unwrap());
    let dl_ann = sess_ann.render(&HeuristicLabelMeasurer).unwrap();
    let ring_fills: Vec<_> = dl_ann
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Fill {
                source: Some(id),
                commands,
                ..
            } if id.as_str() == "ring" => Some(commands),
            _ => None,
        })
        .collect();
    assert_eq!(ring_fills.len(), 1);
    let close_count = ring_fills[0]
        .iter()
        .filter(|c| matches!(c, PathCommand::Close))
        .count();
    assert_eq!(close_count, 2);

    // 5. Parametric drag projects onto (0, t) vertically
    let param_json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 4] },
        "nodes": [
            { "id": "c", "kind": "parametric_plot", "x_expr": "0", "y_expr": "t", "domain": [0, 3] },
            { "id": "P", "kind": "point", "interactive": true, "def": { "type": "on_curve", "curve": "c", "param": 1.0 } }
        ]
    }"#;
    let s_param = Scene::from_json_str(param_json).unwrap();
    let mut sess_param = SceneSession::new(CompiledScene::compile(s_param).unwrap());
    sess_param.render(&HeuristicLabelMeasurer).unwrap();
    sess_param
        .set_point_drag(&NodeId::from("P"), WorldPoint::new(0.1, 2.2))
        .unwrap();
    sess_param.render(&HeuristicLabelMeasurer).unwrap();
    let p_eval = sess_param.evaluated_point(&NodeId::from("P")).unwrap();
    assert!((p_eval.y - 2.2).abs() < 1e-3);

    // 6. Reversed evaluated domain returns error cleanly
    let rev_json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2] },
        "nodes": [
            { "id": "lo", "kind": "param", "value": 2.0 },
            { "id": "f", "kind": "function_plot", "expr": "x", "domain": ["lo", 1.0] }
        ]
    }"#;
    let s_rev = Scene::from_json_str(rev_json).unwrap();
    let mut sess_rev = SceneSession::new(CompiledScene::compile(s_rev).unwrap());
    assert!(sess_rev.render(&HeuristicLabelMeasurer).is_err());

    // 7. Viewport change invalidates intersection points
    let vp_json = std::fs::read_to_string(format!(
        "{}/../../fixtures/golden/02_integral_area.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let s_vp = Scene::from_json_str(&vp_json).unwrap();
    let mut sess_vp = SceneSession::new(CompiledScene::compile(s_vp).unwrap());
    sess_vp.render(&HeuristicLabelMeasurer).unwrap();
    sess_vp.set_viewport(Viewport {
        width: 560.0,
        height: 360.0,
        x_range: [0.0, 3.2],
        y_range: [-1.0, 5.0],
        auto_x: false,
        auto_y: false,
        aspect_lock: false,
        padding: Default::default(),
    });
    sess_vp.render(&HeuristicLabelMeasurer).unwrap();
    let p1 = sess_vp.evaluated_point(&NodeId::from("A")).unwrap();
    assert!((p1.x - 2.0).abs() < 1e-6);
}
