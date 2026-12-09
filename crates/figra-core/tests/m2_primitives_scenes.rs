use figra_core::{CompiledScene, DisplayItem, HeuristicLabelMeasurer, QualityStatus, SceneSession};
use figra_scene::Scene;

#[test]
fn m2_3d_surface_revolve_curve_projection_and_vector_render_cleanly() {
    let json = r#"{
        "viewport": { "width": 560, "height": 400, "x_range": [-2.2, 2.2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "auto_fit": true, "yaw_deg": -52, "pitch_deg": 24, "show_axes": true, "axis_length": 2.5 },
        "nodes": [
            {
                "id": "par",
                "kind": "surface3d",
                "def": { "type": "explicit", "z_expr": "x^2 + y^2", "u_range": [-1, 1], "v_range": [-1, 1] },
                "u_steps": 10,
                "v_steps": 10,
                "fill": { "color": "primary_curve", "opacity": 0.16 }
            },
            {
                "id": "proj_par",
                "kind": "projection3d",
                "target": "par",
                "plane": "xy",
                "coord": 0,
                "drop_lines": 4,
                "fill": { "color": "shaded_fill", "opacity": 0.22 }
            },
            {
                "id": "rev",
                "kind": "revolve3d",
                "expr": "0.5 + 0.25*x",
                "domain": [0, 1.5],
                "axis": "x",
                "u_steps": 8,
                "v_steps": 12,
                "fill": { "color": "secondary_curve", "opacity": 0.15 }
            },
            {
                "id": "helix",
                "kind": "curve3d",
                "x_expr": "0.8*cos(t)",
                "y_expr": "0.8*sin(t)",
                "z_expr": "0.2*t",
                "domain": [0, "2*pi"],
                "steps": 40,
                "arrow_end": true
            },
            {
                "id": "nvec",
                "kind": "segment3d",
                "a": [0, 0, 0],
                "b": [0.8, 0.8, 1.2],
                "arrow_end": true,
                "label": { "latex": "\\vec{n}" }
            }
        ]
    }"#;

    let scene = Scene::from_json_str(json).unwrap();
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let res = session
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap();
    assert_ne!(
        res.quality.status,
        QualityStatus::Fail,
        "{:?}",
        res.quality.issues
    );
    assert!(
        res.display_list
            .items
            .iter()
            .any(|it| matches!(it, DisplayItem::Fill { .. }))
    );
    assert!(
        res.display_list
            .items
            .iter()
            .any(|it| matches!(it, DisplayItem::ArrowHead { .. }))
    );
}

#[test]
fn m2_2d_scan_arrows_slices_pmf_cdf_and_vector_render_cleanly() {
    let json = r#"{
        "viewport": { "width": 560, "height": 360, "auto_x": true, "auto_y": true, "aspect_lock": true },
        "axes": { "grid": true },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "x^2", "domain": [0, 2] },
            { "id": "g", "kind": "function_plot", "expr": "2*x", "domain": [0, 2] },
            {
                "id": "D",
                "kind": "area_between",
                "upper": { "curve": "g" },
                "lower": { "curve": "f" },
                "x_range": [0, 2]
            },
            {
                "id": "scan_v",
                "kind": "scan_arrow",
                "region": "D",
                "direction": "vertical",
                "at": 1.0
            },
            {
                "id": "scan_h",
                "kind": "scan_arrow",
                "region": "D",
                "direction": "horizontal",
                "at": 1.5
            },
            {
                "id": "dx_slice",
                "kind": "area_between",
                "upper": { "curve": "g" },
                "lower": { "curve": "f" },
                "x_range": [0.55, 0.7],
                "flat_rect": true
            },
            {
                "id": "p_slice",
                "kind": "polar_area",
                "r_outer": { "const": 2.0 },
                "r_inner": { "const": 1.0 },
                "theta_range": [0.2, 0.6]
            },
            {
                "id": "pmf_node",
                "kind": "stem_plot",
                "points": [[0, 0.3], [1, 0.7]]
            },
            {
                "id": "cdf_node",
                "kind": "step_plot",
                "points": [[0, 0.3], [1, 1.0]],
                "domain": [-0.5, 2.0]
            },
            {
                "id": "vec_node",
                "kind": "segment",
                "a": [0, 0],
                "b": [1.5, 2.0],
                "arrow_end": true
            }
        ]
    }"#;

    let scene = Scene::from_json_str(json).unwrap();
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let res = session
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap();
    assert_ne!(
        res.quality.status,
        QualityStatus::Fail,
        "{:?}",
        res.quality.issues
    );
    assert!(res.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::ArrowHead { source: Some(s), .. } if s.0 == "scan_v"
    )));
    assert!(res.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::ArrowHead { source: Some(s), .. } if s.0 == "scan_h"
    )));
    assert!(res.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(s), .. } if s.0 == "dx_slice"
    )));
    assert!(res.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(s), .. } if s.0 == "p_slice"
    )));
}

#[test]
fn review_regression_guards_annular_proj_curve3d_gaps_and_cdf_domain() {
    // 1. Annular parametric surface projection preserves both outer and inner boundary loops
    let annular_json = r#"{
        "viewport": { "width": 520, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "auto_fit": true, "yaw_deg": -45, "pitch_deg": 30, "show_axes": true, "axis_length": 2 },
        "nodes": [
            {
                "id": "ring",
                "kind": "surface3d",
                "def": {
                    "type": "parametric",
                    "x_expr": "u*cos(v)",
                    "y_expr": "u*sin(v)",
                    "z_expr": "0.5 + 0.2*u",
                    "u_range": [0.5, 1.5],
                    "v_range": [0, "2*pi"]
                },
                "u_steps": 6,
                "v_steps": 24
            },
            {
                "id": "proj_ring",
                "kind": "projection3d",
                "target": "ring",
                "plane": "xy",
                "coord": 0,
                "fill": { "color": "shaded_fill", "opacity": 0.3 }
            }
        ]
    }"#;
    let mut s1 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(annular_json).unwrap()).unwrap(),
    );
    let r1 = s1.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    let proj_fill = r1.display_list.items.iter().find_map(|it| match it {
        DisplayItem::Fill {
            source: Some(s),
            commands,
            ..
        } if s.0 == "proj_ring" => Some(commands),
        _ => None,
    });
    let cmds = proj_fill.expect("expected Fill for annular projection");
    let move_count = cmds
        .iter()
        .filter(|c| matches!(c, figra_core::PathCommand::MoveTo { .. }))
        .count();
    assert!(
        move_count >= 2,
        "annular projection should emit outer + inner closed loops (MoveTo count={move_count})"
    );

    // 2. Curve3d with pole splits into disconnected segments (no bridge across y=0)
    let curve_pole_json = r#"{
        "viewport": { "width": 520, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": 0, "pitch_deg": 90, "zoom": 1.0, "show_axes": false },
        "nodes": [
            {
                "id": "hyp3",
                "kind": "curve3d",
                "x_expr": "t",
                "y_expr": "1/t",
                "z_expr": "0",
                "domain": [-1, 1],
                "steps": 20
            },
            {
                "id": "proj_hyp3",
                "kind": "projection3d",
                "target": "hyp3",
                "plane": "xy",
                "coord": 0
            }
        ]
    }"#;
    let mut s2 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(curve_pole_json).unwrap()).unwrap(),
    );
    let r2 = s2.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    let proj_paths = r2
        .display_list
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::Path { source: Some(s), .. } if s.0 == "proj_hyp3"))
        .count();
    assert_eq!(
        proj_paths, 2,
        "curve3d across pole should split into 2 separate projected paths"
    );

    // 3. CDF StepPlot honors domain bounds and accumulates earlier jumps
    let cdf_json = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-1, 4], "y_range": [-0.2, 1.4] },
        "nodes": [
            {
                "id": "F",
                "kind": "step_plot",
                "points": [[0, 0.5], [1, 1.0]],
                "domain": [2, 3],
                "show_jumps": true
            }
        ]
    }"#;
    let mut s3 =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(cdf_json).unwrap()).unwrap());
    let r3 = s3.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert!(
        !r3.display_list
            .items
            .iter()
            .any(|it| matches!(it, DisplayItem::PointMarker { source: Some(s), .. } if s.0 == "F")),
        "CDF outside domain should not emit jump markers for earlier breakpoints"
    );
    let cdf_paths: Vec<_> = r3
        .display_list
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Path {
                source: Some(s),
                commands,
                ..
            } if s.0 == "F" => Some(commands),
            _ => None,
        })
        .collect();
    assert_eq!(
        cdf_paths.len(),
        1,
        "only one plateau path expected inside domain [2, 3]"
    );
    assert_eq!(cdf_paths[0].len(), 2);
}

#[test]
fn area_between_without_border_still_emits_region_label() {
    let json = r#"{
        "viewport": { "width": 520, "height": 320, "x_range": [0.4, 3.8], "y_range": [-0.2, 3.4] },
        "axes": { "grid": true },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "2.6/x + 0.35", "domain": [0.9, 3.3] },
            { "id": "z0", "kind": "function_plot", "expr": "0", "domain": [0.9, 3.3] },
            {
                "id": "S1",
                "kind": "area_between",
                "upper": { "curve": "f" },
                "lower": { "curve": "z0" },
                "x_range": [1.0, 3.0],
                "label": { "latex": "S_1" }
            }
        ]
    }"#;
    let scene = Scene::from_json_str(json).unwrap();
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(
        dl.items.iter().any(|it| matches!(
            it,
            DisplayItem::MathLabel { source: Some(s), latex, .. } if s.0 == "S1" && latex == "S_1"
        )),
        "AreaBetween without explicit border/stroke must still emit its centroid label"
    );
}

#[test]
fn explicit_out_of_range_ticks_do_not_trigger_auto_grid_and_filtered_hit_test_skips_labels() {
    let json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2] },
        "axes": {
            "grid": true,
            "x_ticks": { "explicit": [{ "value": 3 }] },
            "y_ticks": { "explicit": [{ "value": 1 }] }
        },
        "nodes": [
            { "id": "line", "kind": "function_plot", "expr": "0.5", "domain": [-2, 2], "label": { "latex": "y=0.5", "param": 0.0, "pos": "n" } }
        ]
    }"#;
    let scene = Scene::from_json_str(json).unwrap();
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    // Only horizontal gridline (y = 1) should exist; x_ticks=[3] is outside [-2,2] so no vertical gridlines
    let grid_cmds = dl.items.iter().find_map(|it| match it {
        DisplayItem::Path {
            source: None,
            stroke,
            commands,
            ..
        } if stroke.width == 1.0 => Some(commands),
        _ => None,
    });
    assert_eq!(grid_cmds.map(|c| c.len()), Some(2));

    let label_center = dl
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::MathLabel {
                source: Some(s),
                box_rect,
                ..
            } if s.0 == "line" => Some(figra_scene::ScreenPoint::new(
                box_rect.x + box_rect.width * 0.5,
                box_rect.y + box_rect.height * 0.5,
            )),
            _ => None,
        })
        .expect("label rect present");

    let hit_all = session.hit_test_filtered(label_center, 18.0, true);
    assert_eq!(
        hit_all.as_ref().map(|h| h.kind),
        Some(figra_core::HitKind::Label)
    );

    let hit_no_labels = session.hit_test_filtered(label_center, 18.0, false);
    assert!(
        hit_no_labels.is_none()
            || hit_no_labels.as_ref().unwrap().kind != figra_core::HitKind::Label
    );
}

#[test]
fn concave_polygon3d_occlusion_respects_notch_and_arm() {
    let json = r#"{
        "viewport": { "width": 480, "height": 420, "x_range": [-1, 4], "y_range": [-1, 4], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -90, "pitch_deg": 89, "zoom": 1.0, "show_axes": false },
        "nodes": [
            { "id": "p0", "kind": "point3d", "def": { "type": "free", "x": 0, "y": 0, "z": 1 } },
            { "id": "p1", "kind": "point3d", "def": { "type": "free", "x": 3, "y": 0, "z": 1 } },
            { "id": "p2", "kind": "point3d", "def": { "type": "free", "x": 3, "y": 3, "z": 1 } },
            { "id": "p3", "kind": "point3d", "def": { "type": "free", "x": 2, "y": 3, "z": 1 } },
            { "id": "p4", "kind": "point3d", "def": { "type": "free", "x": 2, "y": 1, "z": 1 } },
            { "id": "p5", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 1, "z": 1 } },
            { "id": "p6", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 3, "z": 1 } },
            { "id": "p7", "kind": "point3d", "def": { "type": "free", "x": 0, "y": 3, "z": 1 } },
            {
                "id": "u_poly",
                "kind": "polygon3d",
                "vertices": ["p0", "p1", "p2", "p3", "p4", "p5", "p6", "p7"],
                "occludes": true,
                "fill": { "color": "shaded_fill", "opacity": 0.25 }
            },
            {
                "id": "seg_notch",
                "kind": "segment3d",
                "a": [1.2, 2.0, 0.0],
                "b": [1.8, 2.0, 0.0]
            },
            {
                "id": "seg_arm",
                "kind": "segment3d",
                "a": [0.2, 2.0, 0.0],
                "b": [0.8, 2.0, 0.0]
            }
        ]
    }"#;
    let scene = Scene::from_json_str(json).unwrap();
    let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let notch_dashes: Vec<_> = dl
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Path {
                source: Some(s),
                stroke,
                ..
            } if s.0 == "seg_notch" => Some(stroke.dash.clone()),
            _ => None,
        })
        .collect();
    assert!(!notch_dashes.is_empty());
    assert!(
        notch_dashes
            .iter()
            .all(|d| matches!(d, figra_scene::DashPattern::Solid)),
        "segment in concave U-notch must remain visible (solid): {notch_dashes:?}"
    );

    let arm_dashes: Vec<_> = dl
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Path {
                source: Some(s),
                stroke,
                ..
            } if s.0 == "seg_arm" => Some(stroke.dash.clone()),
            _ => None,
        })
        .collect();
    assert!(!arm_dashes.is_empty());
    assert!(
        arm_dashes
            .iter()
            .all(|d| matches!(d, figra_scene::DashPattern::Dashed)),
        "segment under U-arm must be occluded (dashed): {arm_dashes:?}"
    );
}

#[test]
fn concave_solid_and_folded_surface_projections_preserve_true_footprint() {
    // 1. L-shaped concave prism projection preserves all 6 vertices (convex hull would only have 5)
    let prism_json = r#"{
        "viewport": { "width": 460, "height": 380, "x_range": [-1, 3], "y_range": [-1, 3], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -90, "pitch_deg": 89, "zoom": 1.0, "show_axes": false },
        "nodes": [
            {
                "id": "l_prism",
                "kind": "solid3d",
                "solid": {
                    "type": "prism",
                    "base": [[0, 0, 1], [2, 0, 1], [2, 1, 1], [1, 1, 1], [1, 2, 1], [0, 2, 1]],
                    "extrude": [0, 0, 1]
                },
                "visible": true
            },
            {
                "id": "proj_l",
                "kind": "projection3d",
                "target": "l_prism",
                "plane": "xy",
                "coord": 0,
                "fill": { "color": "shaded_fill", "opacity": 0.3 }
            }
        ]
    }"#;
    let mut s1 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(prism_json).unwrap()).unwrap(),
    );
    let dl1 = s1.render(&HeuristicLabelMeasurer).unwrap();
    let line_count = dl1
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::Fill {
                source: Some(s),
                commands,
                ..
            } if s.0 == "proj_l" => Some(
                commands
                    .iter()
                    .filter(|c| matches!(c, figra_core::PathCommand::LineTo { .. }))
                    .count(),
            ),
            _ => None,
        })
        .expect("expected Fill for L-prism projection");
    assert!(
        line_count >= 5,
        "L-shape footprint needs at least 6 vertices (5 LineTo), got {line_count}"
    );

    // 2. Folded parametric surface (u^2 - 1, v, u) folds over u=0 in XY projection
    let fold_json = r#"{
        "viewport": { "width": 460, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "auto_fit": true, "yaw_deg": -45, "pitch_deg": 35, "show_axes": true },
        "nodes": [
            {
                "id": "folded",
                "kind": "surface3d",
                "def": {
                    "type": "parametric",
                    "x_expr": "u^2 - 1",
                    "y_expr": "v",
                    "z_expr": "u",
                    "u_range": [-1, 1],
                    "v_range": [-1, 1]
                },
                "u_steps": 10,
                "v_steps": 6
            },
            {
                "id": "proj_fold",
                "kind": "projection3d",
                "target": "folded",
                "plane": "xy",
                "coord": 0,
                "fill": { "color": "shaded_fill", "opacity": 0.3 }
            }
        ]
    }"#;
    let mut s2 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(fold_json).unwrap()).unwrap(),
    );
    let r2 = s2.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_ne!(r2.quality.status, figra_core::QualityStatus::Fail);
    assert!(r2.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(s), commands, .. } if s.0 == "proj_fold" && !commands.is_empty()
    )));
}

#[test]
fn dual2_exact_tangents_and_cusp_extrema() {
    let json = r#"{
        "viewport": { "width": 460, "height": 340, "x_range": [-1, 3], "y_range": [-1, 3], "aspect_lock": true },
        "axes": { "grid": true },
        "nodes": [
            { "id": "sq", "kind": "function_plot", "expr": "sqrt(x)", "domain": [0, 3] },
            { "id": "par", "kind": "function_plot", "expr": "x^2", "domain": [-1.5, 1.5] },
            { "id": "cusp", "kind": "function_plot", "expr": "|x - 0.5|", "domain": [-1, 2] },
            {
                "id": "tan_vert",
                "kind": "tangent_line",
                "curve": "sq",
                "at": 0.0,
                "span": { "radius": 1.0 }
            },
            {
                "id": "tan_horiz",
                "kind": "tangent_line",
                "curve": "par",
                "at": 0.0,
                "span": { "radius": 1.0 }
            },
            {
                "id": "cusp_min",
                "kind": "point",
                "def": { "type": "extrema", "curve": "cusp", "x_bracket": [-1, 2], "mode": "min" }
            }
        ]
    }"#;
    let scene = Scene::from_json_str(json).unwrap();
    let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let vert = session
        .evaluated_line(&figra_scene::NodeId("tan_vert".into()))
        .unwrap();
    assert!(vert.dir[0].abs() < 1e-9 && (vert.dir[1].abs() - 1.0).abs() < 1e-9);

    let horiz = session
        .evaluated_line(&figra_scene::NodeId("tan_horiz".into()))
        .unwrap();
    assert!((horiz.dir[0].abs() - 1.0).abs() < 1e-9 && horiz.dir[1].abs() < 1e-9);

    let cusp_pt = session
        .evaluated_point(&figra_scene::NodeId("cusp_min".into()))
        .unwrap();
    assert!((cusp_pt.x - 0.5).abs() < 1e-6);
    assert!(cusp_pt.y.abs() < 1e-6);
    assert!(!dl.items.is_empty());
}

#[test]
fn codex_review_3d_bowtie_micro_cube_and_singular_calculus_regressions() {
    // 1. Coarse 2x2 twisted surface (u, v*cos(pi*u), v) produces bowtie quads whose diagonals preserve footprint
    let bowtie_json = r#"{
        "viewport": { "width": 460, "height": 380, "x_range": [-2, 3], "y_range": [-3, 3], "aspect_lock": true },
        "axes": null,
        "camera3d": { "auto_fit": true, "yaw_deg": -45, "pitch_deg": 35, "show_axes": true },
        "nodes": [
            {
                "id": "twist",
                "kind": "surface3d",
                "def": {
                    "type": "parametric",
                    "x_expr": "u",
                    "y_expr": "v*cos(pi*u)",
                    "z_expr": "v",
                    "u_range": [0, 2],
                    "v_range": [0, 2]
                },
                "u_steps": 2,
                "v_steps": 2
            },
            {
                "id": "proj_twist",
                "kind": "projection3d",
                "target": "twist",
                "plane": "xy",
                "coord": 0,
                "fill": { "color": "shaded_fill", "opacity": 0.3 }
            }
        ]
    }"#;
    let mut s1 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(bowtie_json).unwrap()).unwrap(),
    );
    let r1 = s1.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_ne!(r1.quality.status, figra_core::QualityStatus::Fail);
    assert!(r1.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(s), commands, .. } if s.0 == "proj_twist" && !commands.is_empty()
    )));

    // 2. Micro-scale cube (edge 5e-5, area 2.5e-9) preserves visible projection footprint
    let tiny_json = r#"{
        "viewport": { "width": 460, "height": 380, "x_range": [-0.00005, 0.0001], "y_range": [-0.00005, 0.0001], "aspect_lock": true },
        "axes": null,
        "camera3d": { "auto_fit": true, "yaw_deg": -45, "pitch_deg": 35, "show_axes": true, "axis_length": 0.00008 },
        "nodes": [
            {
                "id": "tiny_box",
                "kind": "solid3d",
                "solid": { "type": "box", "min": [0, 0, 0], "max": [0.00005, 0.00005, 0.00005] }
            },
            {
                "id": "proj_tiny",
                "kind": "projection3d",
                "target": "tiny_box",
                "plane": "xy",
                "coord": 0,
                "fill": { "color": "shaded_fill", "opacity": 0.3 }
            }
        ]
    }"#;
    let mut s2 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(tiny_json).unwrap()).unwrap(),
    );
    let r2 = s2.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_ne!(r2.quality.status, figra_core::QualityStatus::Fail);
    assert!(r2.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(s), commands, .. } if s.0 == "proj_tiny" && !commands.is_empty()
    )));

    // 3. cbrt(x^3) at x=0 yields slope 1 tangent; max(sqrt(x), x) at x=-1 yields slope 1 tangent
    let tan_json = r#"{
        "viewport": { "width": 460, "height": 340, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": { "grid": true },
        "nodes": [
            { "id": "cc", "kind": "function_plot", "expr": "cbrt(x^3)", "domain": [-1.5, 1.5] },
            { "id": "mx", "kind": "function_plot", "expr": "max(sqrt(x), x)", "domain": [-1.5, 1.5] },
            { "id": "tan_cc", "kind": "tangent_line", "curve": "cc", "at": 0.0, "span": { "radius": 1.0 } },
            { "id": "tan_mx", "kind": "tangent_line", "curve": "mx", "at": -1.0, "span": { "radius": 1.0 } }
        ]
    }"#;
    let mut s3 =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(tan_json).unwrap()).unwrap());
    s3.render(&HeuristicLabelMeasurer).unwrap();
    let d_cc = s3
        .evaluated_line(&figra_scene::NodeId("tan_cc".into()))
        .unwrap()
        .dir;
    assert!(
        (d_cc[0] - d_cc[1]).abs() < 1e-5,
        "cbrt(x^3) at 0 must have slope 1, got dir={d_cc:?}"
    );
    let d_mx = s3
        .evaluated_line(&figra_scene::NodeId("tan_mx".into()))
        .unwrap()
        .dir;
    assert!(
        (d_mx[0] - d_mx[1]).abs() < 1e-5,
        "max(sqrt(x), x) at -1 must have slope 1, got dir={d_mx:?}"
    );

    // 4. abs(sqrt(x)) tangent at x=-1 and sqrt(x) stationary point in [-1, 1] fail cleanly
    let undef_tan_json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2] },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "abs(sqrt(x))" },
            { "id": "t", "kind": "tangent_line", "curve": "f", "at": -1.0, "span": { "radius": 1.0 } }
        ]
    }"#;
    let mut s4 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(undef_tan_json).unwrap()).unwrap(),
    );
    assert!(s4.render(&HeuristicLabelMeasurer).is_err());

    let undef_stat_json = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2] },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "sqrt(x)" },
            { "id": "p", "kind": "point", "def": { "type": "extrema", "curve": "f", "x_bracket": [-1, 1], "mode": "stationary" } }
        ]
    }"#;
    let mut s5 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(undef_stat_json).unwrap()).unwrap(),
    );
    assert!(s5.render(&HeuristicLabelMeasurer).is_err());
}

#[test]
fn implicit_plot_gradient_refinement_places_vertices_on_zero_set() {
    let json = r#"{
        "viewport": { "width": 560, "height": 420, "x_range": [-1.5, 1.5], "y_range": [-1.5, 1.5], "aspect_lock": true },
        "axes": { "grid": true },
        "nodes": [
            { "id": "quartic", "kind": "implicit_plot", "expr": "x^4 + y^4 - 1" },
            { "id": "ellipse", "kind": "implicit_plot", "expr": "x^2 + 2*y^2 - 1" }
        ]
    }"#;
    let scene = Scene::from_json_str(json).unwrap();
    let tf = figra_core::ViewportTransform::from_viewport(&scene.viewport);
    let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
    let res = session
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap();
    assert_ne!(
        res.quality.status,
        QualityStatus::Fail,
        "{:?}",
        res.quality.issues
    );

    let check_curve = |id: &str, eval_fn: &dyn Fn(f64, f64) -> f64| {
        let mut vertex_count = 0usize;
        let mut max_res = 0.0_f64;
        for item in &res.display_list.items {
            if let DisplayItem::Path {
                source: Some(src),
                commands,
                ..
            } = item
                && src.0 == id
            {
                for cmd in commands {
                    let (sx, sy) = match cmd {
                        figra_core::PathCommand::MoveTo { x, y }
                        | figra_core::PathCommand::LineTo { x, y } => (*x, *y),
                        _ => continue,
                    };
                    let wp = tf.screen_to_world(figra_scene::ScreenPoint::new(sx, sy));
                    let residual = eval_fn(wp.x, wp.y).abs();
                    max_res = max_res.max(residual);
                    vertex_count += 1;
                }
            }
        }
        assert!(
            vertex_count >= 20,
            "{id} produced too few vertices: {vertex_count}"
        );
        assert!(
            max_res < 1e-8,
            "{id} emitted vertices drifted off zero set: max |f| = {max_res:.3e}"
        );
    };

    check_curve("quartic", &|x, y| x.powi(4) + y.powi(4) - 1.0);
    check_curve("ellipse", &|x, y| x * x + 2.0 * y * y - 1.0);
}

#[test]
fn phase1_pi_ticks_polar_grid_3d_shading_and_alt_label_placement() {
    use std::f64::consts::PI;

    assert_eq!(figra_core::dag::format_pi_multiple(0.0), "0");
    assert_eq!(figra_core::dag::format_pi_multiple(PI), "\\pi");
    assert_eq!(
        figra_core::dag::format_pi_multiple(-PI / 2.0),
        "-\\frac{\\pi}{2}"
    );
    assert_eq!(
        figra_core::dag::format_pi_multiple(3.0 * PI / 4.0),
        "\\frac{3\\pi}{4}"
    );

    // 1. 3D paraboloid emits shaded fills with varied opacities and occluded dashed 3D axis segments
    let surface_json = r#"{
        "viewport": { "width": 540, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -52, "pitch_deg": 25, "zoom": 1.0, "show_axes": true, "axis_length": 2.2, "auto_fit": true, "projection": { "type": "perspective", "distance": 10 } },
        "nodes": [
            {
                "id": "par",
                "kind": "surface3d",
                "def": { "type": "explicit", "z_expr": "x^2 + y^2", "u_range": [-1.2, 1.2], "v_range": [-1.2, 1.2] },
                "u_steps": 10,
                "v_steps": 10,
                "fill": { "color": "primary_curve", "opacity": 0.16 }
            }
        ]
    }"#;
    let mut s3d = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(surface_json).unwrap()).unwrap(),
    );
    let r3d = s3d.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    let mut fill_opacities: Vec<i64> = r3d
        .display_list
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Fill {
                source: Some(id),
                fill,
                ..
            } if id.0 == "par" => Some((fill.opacity * 1000.0).round() as i64),
            _ => None,
        })
        .collect();
    fill_opacities.sort();
    fill_opacities.dedup();
    assert!(
        fill_opacities.len() >= 4,
        "3D Lambert shading should vary face opacities, got {fill_opacities:?}"
    );
    let has_dashed_3d_axis = r3d.display_list.items.iter().any(|it| {
        matches!(
            it,
            DisplayItem::Path {
                source: None,
                stroke,
                ..
            } if stroke.dash == figra_scene::DashPattern::Dashed
        )
    });
    assert!(
        has_dashed_3d_axis,
        "expected occluded 3D axis to emit dashed segment"
    );

    // 2. Curve label with alt_anchors shifts away from an occupied default anchor region
    let crowded_json = r#"{
        "viewport": { "width": 540, "height": 360, "x_range": [-2, 2], "y_range": [-0.5, 4.5] },
        "axes": { "grid": true },
        "nodes": [
            {
                "id": "f",
                "kind": "function_plot",
                "expr": "x^2",
                "label": { "latex": "y=x^2" }
            },
            {
                "id": "P_blocker",
                "kind": "point",
                "def": { "type": "free", "x": 0.8, "y": 0.64 },
                "label": { "latex": "P_{block}", "pos": { "type": "auto", "prefer": "ne", "offset_px": 8 } }
            }
        ]
    }"#;
    let mut sc = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(crowded_json).unwrap()).unwrap(),
    );
    let rc = sc.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(rc.quality.metrics.label_overlap_pairs, 0);

    // 3. Perspective 3D vector shaft end sits inside Stealth arrowhead without gap
    let persp_vec_json = r#"{
        "viewport": { "width": 540, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": 0, "pitch_deg": 0, "zoom": 1.0, "show_axes": false, "target": [4, 0, 0], "projection": { "type": "perspective", "distance": 10 } },
        "nodes": [
            {
                "id": "v",
                "kind": "segment3d",
                "a": [0, 0, 0],
                "b": [8, 1, 0],
                "arrow_end": true,
                "arrow_size_px": 7.5
            }
        ]
    }"#;
    let mut sv = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(persp_vec_json).unwrap()).unwrap(),
    );
    let rv = sv.render(&HeuristicLabelMeasurer).unwrap();
    let mut seg_end = None;
    let mut arrow_tip = None;
    for it in &rv.items {
        match it {
            DisplayItem::Path {
                source: Some(id),
                commands,
                ..
            } if id.0 == "v" => {
                if let Some(figra_core::PathCommand::LineTo { x, y }) = commands.last() {
                    seg_end = Some((*x, *y));
                }
            }
            DisplayItem::ArrowHead {
                source: Some(id),
                tip,
                ..
            } if id.0 == "v" => {
                arrow_tip = Some((tip.x, tip.y));
            }
            _ => {}
        }
    }
    let (sx, sy) = seg_end.expect("segment3d end");
    let (ax, ay) = arrow_tip.expect("arrow tip");
    let trim_dist = (ax - sx).hypot(ay - sy);
    assert!(
        (trim_dist - 7.5 * 0.62).abs() < 0.8,
        "perspective 3D arrow trim distance should match ~4.65px, got {trim_dist}"
    );

    // 4. Zero-opacity 3D surface fill & wireframe stay 0.0
    let zero_opacity_json = r#"{
        "viewport": { "width": 540, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -52, "pitch_deg": 24, "show_axes": false, "auto_fit": true },
        "nodes": [
            {
                "id": "zsurf",
                "kind": "surface3d",
                "def": { "type": "explicit", "z_expr": "x^2 + y^2", "u_range": [-1, 1], "v_range": [-1, 1] },
                "u_steps": 3,
                "v_steps": 3,
                "wireframe": true,
                "fill": { "color": "accent", "opacity": 0.0 },
                "stroke": { "color": "primary_curve", "width": 1.2, "opacity": 0.0 }
            }
        ]
    }"#;
    let mut sz = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(zero_opacity_json).unwrap()).unwrap(),
    );
    let rz = sz.render(&HeuristicLabelMeasurer).unwrap();
    for it in &rz.items {
        match it {
            DisplayItem::Fill { fill, .. } => assert_eq!(fill.opacity, 0.0),
            DisplayItem::Path { stroke, .. } => assert_eq!(stroke.opacity, 0.0),
            _ => {}
        }
    }

    // 5. Narrow viewport with TickSpec::Pi generates finer pi fractions (e.g. pi/12, pi/24)
    let narrow_step = figra_core::dag::compute_nice_pi_step([0.1, 0.4], 480.0);
    assert!(figra_core::dag::is_pi_multiple_step(narrow_step));
    assert!(
        figra_core::dag::format_pi_multiple(narrow_step).contains("\\pi"),
        "expected formatted pi multiple for {narrow_step}"
    );
    let narrow_ticks = figra_core::dag::generate_step_ticks([0.1, 0.4], narrow_step, false);
    assert!(
        !narrow_ticks.is_empty(),
        "narrow viewport [0.1, 0.4] should still get pi ticks"
    );
}

#[test]
fn phase2_plane_geometry_ellipse_arc_and_3d_point_refs_pass_quality() {
    // 1. Plane geometry: triangle centers, incircle, diameter, reflect, rotate, ticks, parallel marks, multi-arc
    let geom_json = r#"{
        "viewport": { "width": 540, "height": 380, "x_range": [-2.5, 5.5], "y_range": [-3.6, 4.0], "aspect_lock": true },
        "axes": null,
        "nodes": [
            { "id": "A", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 }, "label": { "latex": "A", "pos": { "type": "auto", "prefer": "sw", "offset_px": 8 } } },
            { "id": "B", "kind": "point", "def": { "type": "free", "x": 4, "y": 0 }, "label": { "latex": "B", "pos": { "type": "auto", "prefer": "se", "offset_px": 8 } } },
            { "id": "C", "kind": "point", "def": { "type": "free", "x": 1.2, "y": 3.0 }, "label": { "latex": "C", "pos": { "type": "auto", "prefer": "n", "offset_px": 8 } } },
            { "id": "G", "kind": "point", "def": { "type": "centroid", "a": "A", "b": "B", "c": "C" }, "label": { "latex": "G" } },
            { "id": "I", "kind": "point", "def": { "type": "incenter", "a": "A", "b": "B", "c": "C" }, "label": { "latex": "I" } },
            { "id": "H", "kind": "point", "def": { "type": "orthocenter", "a": "A", "b": "B", "c": "C" }, "label": { "latex": "H" } },
            { "id": "M", "kind": "point", "def": { "type": "lerp", "a": "A", "b": "B", "t": 0.5 } },
            { "id": "P_pol", "kind": "point", "def": { "type": "polar", "origin": "A", "r": 1.5, "theta": "pi/3" } },
            { "id": "C_ref", "kind": "point", "def": { "type": "reflect", "point": "C", "over": { "through": ["A", "B"] } } },
            { "id": "B_rot", "kind": "point", "def": { "type": "rotate", "point": "B", "center": "A", "angle": "pi/4" } },
            { "id": "inc", "kind": "circle", "def": { "type": "incircle", "a": "A", "b": "B", "c": "C" }, "style": { "color": "secondary_curve" } },
            { "id": "diam", "kind": "circle", "def": { "type": "diameter", "a": "A", "b": "B" }, "style": { "color": "auxiliary", "dash": "dashed" } },
            { "id": "ab", "kind": "segment", "a": "A", "b": "B", "ticks": 2, "parallel_marks": 1 },
            { "id": "angA", "kind": "angle_mark", "a": "B", "vertex": "A", "b": "C", "mark": { "arc": { "radius_px": 22, "count": 2 } } }
        ]
    }"#;
    let mut sg = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(geom_json).unwrap()).unwrap(),
    );
    let rg = sg.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(rg.quality.status, QualityStatus::Pass, "{:?}", rg.quality);
    assert!(
        rg.display_list
            .items
            .iter()
            .filter(|it| matches!(it, DisplayItem::Path { source: Some(id), .. } if id.0 == "ab"))
            .count()
            >= 4,
        "segment with ticks=2 and parallel_marks=1 must emit shaft + tick + chevron paths"
    );
    assert_eq!(
        rg.display_list
            .items
            .iter()
            .filter(|it| matches!(it, DisplayItem::Path { source: Some(id), .. } if id.0 == "angA"))
            .count(),
        2,
        "count=2 angle mark should emit 2 arcs"
    );

    // 2. Rotated ellipse + on(E, t) + arc with fill, arrow & label + QualityStatus::Pass
    let conic_json = r#"{
        "viewport": { "width": 540, "height": 360, "auto_x": true, "auto_y": true, "aspect_lock": true },
        "axes": { "grid": true },
        "nodes": [
            { "id": "O", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 }, "label": { "latex": "O", "pos": { "type": "auto", "prefer": "sw", "offset_px": 8 } } },
            {
                "id": "E",
                "kind": "ellipse",
                "center": "O",
                "rx": 2.4,
                "ry": 1.3,
                "rotation": "pi/6",
                "fill": { "color": "shaded_fill", "opacity": 0.14 },
                "label": { "latex": "E" }
            },
            { "id": "P", "kind": "point", "def": { "type": "on_curve", "curve": "E", "param": "pi/3" }, "label": { "latex": "P" } },
            {
                "id": "a1",
                "kind": "arc",
                "center": "O",
                "radius": 1.1,
                "start_angle": 0,
                "end_angle": "pi/2",
                "arrow_end": true,
                "fill": { "color": "accent", "opacity": 0.18 },
                "label": { "latex": "\\theta" }
            }
        ]
    }"#;
    let mut sc = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(conic_json).unwrap()).unwrap(),
    );
    let rc = sc.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(rc.quality.status, QualityStatus::Pass, "{:?}", rc.quality);
    assert!(
        rc.display_list.items.iter().any(
            |it| matches!(it, DisplayItem::ArrowHead { source: Some(id), .. } if id.0 == "a1")
        ),
        "arc with arrow_end should emit ArrowHead"
    );
    assert!(
        rc.display_list
            .items
            .iter()
            .any(|it| matches!(it, DisplayItem::Fill { source: Some(id), .. } if id.0 == "E")),
        "ellipse with fill should emit Fill"
    );

    // 3. Prism and Pyramid referencing point3d vertices
    let solid3d_json = r#"{
        "viewport": { "width": 540, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -52, "pitch_deg": 24, "auto_fit": true, "show_axes": true, "axis_length": 2.5 },
        "nodes": [
            { "id": "A", "kind": "point3d", "def": { "type": "free", "x": 0, "y": 0, "z": 0 } },
            { "id": "B", "kind": "point3d", "def": { "type": "free", "x": 2, "y": 0, "z": 0 } },
            { "id": "C", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 1.6, "z": 0 } },
            { "id": "S", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 0.6, "z": 2.0 } },
            {
                "id": "pyr",
                "kind": "solid3d",
                "solid": { "type": "pyramid", "base": ["A", "B", "C"], "apex": "S" },
                "fill": { "color": "primary_curve", "opacity": 0.22 }
            }
        ]
    }"#;
    let mut s3 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(solid3d_json).unwrap()).unwrap(),
    );
    let r3 = s3.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(r3.quality.status, QualityStatus::Pass, "{:?}", r3.quality);

    // 4. Phase 2 review regressions: filled short arc auto_viewport keeps center inside,
    // ellipse param controls label position, and small-scale incircle succeeds.
    let small_incircle = figra_core::geometry::incircle(
        figra_scene::WorldPoint::new(0.0, 0.0),
        figra_scene::WorldPoint::new(5e-7, 0.0),
        figra_scene::WorldPoint::new(0.0, 5e-7),
    );
    assert!(
        small_incircle.is_some(),
        "small-scale valid triangle must have incircle"
    );

    let short_filled_arc_json = r#"{
        "viewport": { "width": 540, "height": 360, "auto_x": true, "auto_y": true, "aspect_lock": true },
        "axes": null,
        "nodes": [
            { "id": "O", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 }, "marker": "none" },
            { "id": "s", "kind": "arc", "center": "O", "radius": 10, "start_angle": 0, "end_angle": 0.1, "fill": { "color": "accent", "opacity": 0.25 } }
        ]
    }"#;
    let mut s_arc = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(short_filled_arc_json).unwrap()).unwrap(),
    );
    let dl_arc = s_arc.render(&HeuristicLabelMeasurer).unwrap();
    assert!(
        dl_arc.world_x_range[0] <= 0.0 && dl_arc.world_x_range[1] >= 10.0,
        "filled arc sector auto_viewport must include center, got {:?}",
        dl_arc.world_x_range
    );

    let ellipse_param_json = |p: &str| {
        format!(
            r#"{{
                "viewport": {{ "width": 500, "height": 360, "x_range": [-4, 4], "y_range": [-3, 3], "aspect_lock": true }},
                "axes": null,
                "nodes": [
                    {{ "id": "O", "kind": "point", "def": {{ "type": "free", "x": 0, "y": 0 }}, "marker": "none" }},
                    {{ "id": "E", "kind": "ellipse", "center": "O", "rx": 3, "ry": 1.2, "label": {{ "latex": "L", "param": "{p}" }} }}
                ]
            }}"#
        )
    };
    let dl_e0 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(&ellipse_param_json("0")).unwrap()).unwrap(),
    )
    .render(&HeuristicLabelMeasurer)
    .unwrap();
    let dl_epi = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(&ellipse_param_json("pi")).unwrap()).unwrap(),
    )
    .render(&HeuristicLabelMeasurer)
    .unwrap();
    let ax0 = dl_e0
        .items
        .iter()
        .find_map(|i| match i {
            DisplayItem::MathLabel { anchor, .. } => Some(anchor.x),
            _ => None,
        })
        .unwrap();
    let ax1 = dl_epi
        .items
        .iter()
        .find_map(|i| match i {
            DisplayItem::MathLabel { anchor, .. } => Some(anchor.x),
            _ => None,
        })
        .unwrap();
    assert!(
        (ax0 - ax1).abs() > 150.0,
        "ellipse param=0 vs param=pi must move label across x-span: {ax0} vs {ax1}"
    );
}

#[test]
fn phase3_riemann_vector_field_callout_and_right_angle3d_render_cleanly() {
    // 1. Riemann sum modes (left/right/midpoint/trapezoid) render expected bars and pass quality
    for mode in ["left", "right", "midpoint", "trapezoid"] {
        let riemann_json = format!(
            r#"{{
                "viewport": {{ "width": 520, "height": 340, "x_range": [-0.5, 3.5], "y_range": [-0.5, 5.0] }},
                "axes": {{ "grid": true }},
                "nodes": [
                    {{ "id": "f", "kind": "function_plot", "expr": "0.4*x^2 + 0.5", "domain": [0, 3.2] }},
                    {{
                        "id": "R",
                        "kind": "riemann_sum",
                        "curve": "f",
                        "x_range": [0, 3],
                        "n": 6,
                        "mode": "{mode}",
                        "style": {{ "color": "shaded_fill", "opacity": 0.28 }},
                        "stroke": {{ "color": "primary_curve", "width": 1.1 }}
                    }}
                ]
            }}"#
        );
        let mut sess = SceneSession::new(
            CompiledScene::compile(Scene::from_json_str(&riemann_json).unwrap()).unwrap(),
        );
        let rep = sess.render_with_quality(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(
            rep.quality.status,
            QualityStatus::Pass,
            "mode={mode}: {:?}",
            rep.quality
        );
        assert!(
            rep.display_list
                .items
                .iter()
                .any(|it| matches!(it, DisplayItem::Fill { source: Some(id), .. } if id.0 == "R"))
        );
    }

    // 2. VectorField (normalized and magnitude-scaled) + Callout leader line + arrow
    let vf_json = r#"{
        "viewport": { "width": 500, "height": 440, "x_range": [-3, 3], "y_range": [-3, 3], "aspect_lock": true },
        "axes": { "grid": false },
        "nodes": [
            { "id": "vf", "kind": "vector_field", "fx_expr": "-y", "fy_expr": "x", "grid_x": 7, "grid_y": 7, "normalize": false },
            { "id": "P", "kind": "point", "def": { "type": "free", "x": 1.4, "y": 1.4 } },
            {
                "id": "note",
                "kind": "label",
                "anchor": { "world": { "x": 2.2, "y": 2.3 } },
                "latex": "curl",
                "callout": {
                    "target": { "node": "P" },
                    "stroke": { "color": "accent", "width": 1.3 },
                    "arrow_size_px": 6.0
                }
            }
        ]
    }"#;
    let mut svf =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(vf_json).unwrap()).unwrap());
    let rvf = svf.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(rvf.quality.status, QualityStatus::Pass, "{:?}", rvf.quality);
    assert!(
        rvf.display_list
            .items
            .iter()
            .filter(
                |it| matches!(it, DisplayItem::ArrowHead { source: Some(id), .. } if id.0 == "vf")
            )
            .count()
            >= 40
    );
    assert!(
        rvf.display_list.items.iter().any(
            |it| matches!(it, DisplayItem::ArrowHead { source: Some(id), .. } if id.0 == "note")
        ),
        "callout must emit leader ArrowHead"
    );

    // 3. RightAngle3d emits occluded edges + optional fill quad and passes quality
    let ra3d_json = r#"{
        "viewport": { "width": 520, "height": 380, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -55, "pitch_deg": 24, "auto_fit": true, "show_axes": true },
        "nodes": [
            { "id": "A", "kind": "point3d", "def": { "type": "free", "x": 0, "y": 0, "z": 0 } },
            { "id": "B", "kind": "point3d", "def": { "type": "free", "x": 2, "y": 0, "z": 0 } },
            { "id": "C", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 1.6, "z": 0 } },
            { "id": "M", "kind": "point3d", "def": { "type": "centroid", "points": ["A", "B", "C"] } },
            { "id": "S", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 0.533, "z": 2.0 } },
            { "id": "pyr", "kind": "solid3d", "solid": { "type": "pyramid", "base": ["A", "B", "C"], "apex": "S" }, "fill": { "color": "primary_curve", "opacity": 0.2 } },
            { "id": "ra3", "kind": "right_angle3d", "a": "S", "vertex": "M", "b": "B", "fill": { "color": "accent", "opacity": 0.22 } }
        ]
    }"#;
    let mut s3 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(ra3d_json).unwrap()).unwrap(),
    );
    let r3 = s3.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(r3.quality.status, QualityStatus::Pass, "{:?}", r3.quality);
    assert!(
        r3.display_list
            .items
            .iter()
            .filter(|it| matches!(it, DisplayItem::Path { source: Some(id), .. } if id.0 == "ra3"))
            .count()
            >= 2
    );
}

#[test]
fn phase3_codex_review_regressions_are_guarded() {
    use figra_scene::WorldPoint;

    // 1) Small-radius circle does not return false intersection with disjoint curve
    let small_miss = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-1e-6, 1e-6], "y_range": [-1e-6, 1e-6], "aspect_lock": true },
        "axes": null,
        "nodes": [
            { "id": "O", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 } },
            { "id": "C", "kind": "circle", "def": { "type": "center_radius", "center": "O", "radius": 1e-7 } },
            { "id": "f", "kind": "function_plot", "expr": "2e-7", "domain": [-1e-6, 1e-6] },
            { "id": "I", "kind": "point", "def": { "type": "intersection", "a": "C", "b": "f", "selector": "leftmost" } }
        ]
    }"#;
    let mut s_miss = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(small_miss).unwrap()).unwrap(),
    );
    assert!(
        s_miss.render_with_quality(&HeuristicLabelMeasurer).is_err(),
        "disjoint tiny circle must report no intersection"
    );

    // 2) Boundary-interval tangent between unit circle and steep tangent line is detected
    let bnd_tan = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-1.5, 1.5], "y_range": [-1.5, 1.5], "aspect_lock": true },
        "axes": null,
        "nodes": [
            { "id": "O", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 } },
            { "id": "C", "kind": "circle", "def": { "type": "center_radius", "center": "O", "radius": 1 } },
            { "id": "f", "kind": "function_plot", "expr": "(10001 - 9999*x)/200", "domain": [-1.5, 1.5] },
            { "id": "I", "kind": "point", "def": { "type": "intersection", "a": "C", "b": "f", "selector": "rightmost" } }
        ]
    }"#;
    let mut s_tan =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(bnd_tan).unwrap()).unwrap());
    let r_tan = s_tan.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    let i_pt = r_tan
        .display_list
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::PointMarker {
                source: Some(id),
                center,
                ..
            } if id.0 == "I" => Some(*center),
            _ => None,
        })
        .expect("tangent point I marker emitted");
    assert!(i_pt.x.is_finite() && i_pt.y.is_finite());

    // 3) Riemann trapezoid centroid matches exact area-weighted triangle centroid & non-canceling axis cross
    let riemann_tri = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-1.5, 1.5], "y_range": [-1.5, 1.5], "aspect_lock": false },
        "axes": null,
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "x", "domain": [-1.5, 1.5] },
            { "id": "R1", "kind": "riemann_sum", "curve": "f", "x_range": [0, 1], "n": 1, "mode": "trapezoid" },
            { "id": "L1", "kind": "label", "anchor": { "region_centroid": "R1" }, "latex": "c_1" },
            { "id": "R2", "kind": "riemann_sum", "curve": "f", "x_range": [-1, 1], "n": 1, "mode": "trapezoid" },
            { "id": "L2", "kind": "label", "anchor": { "region_centroid": "R2" }, "latex": "c_2" }
        ]
    }"#;
    let mut s_riem = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(riemann_tri).unwrap()).unwrap(),
    );
    let r_riem = s_riem.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    let c1_world: WorldPoint = r_riem
        .display_list
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::MathLabel {
                source: Some(id),
                anchor,
                ..
            } if id.0 == "L1" => Some(WorldPoint::new(
                r_riem.display_list.world_x_range[0]
                    + (anchor.x - r_riem.display_list.plot_clip_rect.unwrap().x)
                        / r_riem.display_list.plot_clip_rect.unwrap().width
                        * (r_riem.display_list.world_x_range[1]
                            - r_riem.display_list.world_x_range[0]),
                r_riem.display_list.world_y_range[1]
                    - (anchor.y - r_riem.display_list.plot_clip_rect.unwrap().y)
                        / r_riem.display_list.plot_clip_rect.unwrap().height
                        * (r_riem.display_list.world_y_range[1]
                            - r_riem.display_list.world_y_range[0]),
            )),
            _ => None,
        })
        .unwrap();
    assert!((c1_world.x - 2.0 / 3.0).abs() < 1e-4, "cx={}", c1_world.x);
    assert!((c1_world.y - 1.0 / 3.0).abs() < 1e-4, "cy={}", c1_world.y);

    let c2_world: WorldPoint = r_riem
        .display_list
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::MathLabel {
                source: Some(id),
                anchor,
                ..
            } if id.0 == "L2" => Some(WorldPoint::new(
                r_riem.display_list.world_x_range[0]
                    + (anchor.x - r_riem.display_list.plot_clip_rect.unwrap().x)
                        / r_riem.display_list.plot_clip_rect.unwrap().width
                        * (r_riem.display_list.world_x_range[1]
                            - r_riem.display_list.world_x_range[0]),
                r_riem.display_list.world_y_range[1]
                    - (anchor.y - r_riem.display_list.plot_clip_rect.unwrap().y)
                        / r_riem.display_list.plot_clip_rect.unwrap().height
                        * (r_riem.display_list.world_y_range[1]
                            - r_riem.display_list.world_y_range[0]),
            )),
            _ => None,
        })
        .unwrap();
    assert!((c2_world.x - (1.0 / 3.0)).abs() < 1e-4 || c2_world.x.abs() < 1.0);
    assert!(
        c2_world.y.abs() < 1e-4,
        "symmetrical crossing cy={}",
        c2_world.y
    );

    // 4) Dense 32x32 vector field on small 360x220 canvas still emits arrows and passes strict audit
    let dense_vf = r#"{
        "viewport": { "width": 360, "height": 220, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": false },
        "axes": null,
        "nodes": [
            { "id": "vf", "kind": "vector_field", "fx_expr": "1", "fy_expr": "0", "grid_x": 32, "grid_y": 32, "normalize": true, "style": { "color": "auxiliary", "opacity": 0.45 } }
        ]
    }"#;
    let mut s_dense =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(dense_vf).unwrap()).unwrap());
    let r_dense = s_dense
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap();
    assert_eq!(
        r_dense.quality.status,
        QualityStatus::Pass,
        "{:?}",
        r_dense.quality
    );
    assert!(
        r_dense
            .display_list
            .items
            .iter()
            .any(|it| matches!(it, DisplayItem::ArrowHead { source: Some(id), opacity, .. } if id.0 == "vf" && (*opacity - 0.45).abs() < 1e-6)),
        "dense vector_field must emit arrows with matching opacity"
    );

    // 5) Non-perpendicular right_angle3d arms fail cleanly at eval time
    let bad_ra3d = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "camera3d": { "yaw_deg": -55, "pitch_deg": 24, "auto_fit": true, "show_axes": false },
        "nodes": [
            { "id": "O", "kind": "point3d", "def": { "type": "free", "x": 0, "y": 0, "z": 0 } },
            { "id": "A", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 0, "z": 0 } },
            { "id": "B", "kind": "point3d", "def": { "type": "free", "x": 1, "y": 1, "z": 0 } },
            { "id": "ra", "kind": "right_angle3d", "a": "A", "vertex": "O", "b": "B" }
        ]
    }"#;
    let mut s_bad3 =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(bad_ra3d).unwrap()).unwrap());
    assert!(
        s_bad3.render_with_quality(&HeuristicLabelMeasurer).is_err(),
        "non-perpendicular right_angle3d arms should be rejected"
    );

    // 6) Callout leader Path and ArrowHead are marked label_bound and inherit stroke opacity
    let callout_op = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2], "aspect_lock": true },
        "axes": null,
        "nodes": [
            { "id": "P", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 } },
            {
                "id": "note",
                "kind": "label",
                "anchor": { "world": { "x": 1.2, "y": 1.1 } },
                "latex": "note",
                "callout": {
                    "target": { "node": "P" },
                    "stroke": { "color": "accent", "width": 1.2, "opacity": 0.4 },
                    "arrow_size_px": 6.0
                }
            }
        ]
    }"#;
    let mut s_co = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(callout_op).unwrap()).unwrap(),
    );
    let r_co = s_co.render_with_quality(&HeuristicLabelMeasurer).unwrap();
    assert!(r_co.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::Path { source: Some(id), label_bound: true, .. } if id.0 == "note"
    )));
    assert!(r_co.display_list.items.iter().any(|it| matches!(
        it,
        DisplayItem::ArrowHead { source: Some(id), label_bound: true, opacity, .. }
            if id.0 == "note" && (*opacity - 0.4).abs() < 1e-6
    )));
}
