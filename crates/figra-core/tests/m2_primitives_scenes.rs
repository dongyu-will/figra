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
