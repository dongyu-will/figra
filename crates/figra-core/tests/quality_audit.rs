use figra_core::{CompiledScene, HeuristicLabelMeasurer, QualityStatus, SceneSession};
use figra_scene::Scene;
use std::path::PathBuf;

fn load_all_fixture_paths() -> Vec<PathBuf> {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut files = Vec::new();
    for dir in ["golden", "calculus", "interactive", "subjects"] {
        let sub = base.join(dir);
        for entry in std::fs::read_dir(&sub).expect("fixture dir exists") {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn all_21_existing_fixtures_pass_or_warn_without_failing() {
    let files = load_all_fixture_paths();
    assert_eq!(files.len(), 21, "expected 21 fixtures across 4 categories");

    for path in files {
        let json = std::fs::read_to_string(&path).unwrap();
        let scene = Scene::from_json_str(&json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);
        let res = session
            .render_with_quality(&HeuristicLabelMeasurer)
            .unwrap();
        assert_ne!(
            res.quality.status,
            QualityStatus::Fail,
            "fixture {:?} unexpectedly failed quality audit: {:?}",
            path.file_name(),
            res.quality.issues
        );
    }
}

#[test]
fn detects_empty_geometry_degenerate_area_overlap_aspect_and_clipped_anchor() {
    // 1. Out-of-viewport function -> Q_EMPTY_GEOMETRY (Fail)
    let out_of_view = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-3, 3], "y_range": [-3, 3] },
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "x^2 + 100" }
        ]
    }"#;
    let mut s1 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(out_of_view).unwrap()).unwrap(),
    );
    let q1 = s1
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q1.status, QualityStatus::Fail);
    assert!(q1.issues.iter().any(|i| i.code == "Q_EMPTY_GEOMETRY"));

    // 2. Contradictory inequality region -> Q_EMPTY_GEOMETRY / Q_DEGENERATE_AREA (Fail)
    let bad_region = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-3, 3], "y_range": [-3, 3] },
        "nodes": [
            {
                "id": "R",
                "kind": "inequality_region",
                "constraints": [
                    { "expr": "x - 5", "op": "ge" },
                    { "expr": "x + 5", "op": "le" }
                ]
            }
        ]
    }"#;
    let mut s2 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(bad_region).unwrap()).unwrap(),
    );
    let q2 = s2
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q2.status, QualityStatus::Fail);
    assert!(
        q2.issues
            .iter()
            .any(|i| i.code == "Q_DEGENERATE_AREA" || i.code == "Q_EMPTY_GEOMETRY")
    );

    // 3. Two fixed labels stacked at the same position -> Q_LABEL_OVERLAP (Fail)
    let overlap_labels = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-3, 3], "y_range": [-3, 3] },
        "nodes": [
            {
                "id": "L1",
                "kind": "label",
                "anchor": { "world": { "x": 0, "y": 0 } },
                "latex": "f(x)=x^2",
                "placement": { "fixed": { "dx_px": 0, "dy_px": 0 } }
            },
            {
                "id": "L2",
                "kind": "label",
                "anchor": { "world": { "x": 0, "y": 0 } },
                "latex": "g(x)=x+1",
                "placement": { "fixed": { "dx_px": 2, "dy_px": 2 } }
            }
        ]
    }"#;
    let mut s3 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(overlap_labels).unwrap()).unwrap(),
    );
    let q3 = s3
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q3.status, QualityStatus::Fail);
    assert!(q3.issues.iter().any(|i| i.code == "Q_LABEL_OVERLAP"));

    // 4. Circle on skewed viewport without aspect_lock -> Q_ASPECT_DISTORTION (Warn)
    let skewed_circle = r#"{
        "viewport": { "width": 600, "height": 200, "x_range": [-2, 2], "y_range": [-10, 10], "aspect_lock": false },
        "nodes": [
            { "id": "O", "kind": "point", "def": { "type": "free", "x": 0, "y": 0 } },
            { "id": "C", "kind": "circle", "def": { "type": "center_radius", "center": "O", "radius": 1.5 } }
        ]
    }"#;
    let mut s4 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(skewed_circle).unwrap()).unwrap(),
    );
    let q4 = s4
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q4.status, QualityStatus::Warn);
    assert!(q4.issues.iter().any(|i| i.code == "Q_ASPECT_DISTORTION"));

    // 5. All point anchors clipped outside viewport -> Q_CLIPPED_ANCHOR (Fail)
    let clipped_pts = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-2, 2], "y_range": [-2, 2] },
        "nodes": [
            { "id": "A", "kind": "point", "def": { "type": "free", "x": 10, "y": 10 } }
        ]
    }"#;
    let mut s5 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(clipped_pts).unwrap()).unwrap(),
    );
    let q5 = s5
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q5.status, QualityStatus::Fail);
    assert!(q5.issues.iter().any(|i| i.code == "Q_CLIPPED_ANCHOR"));

    // 6. Empty / axes-only scene -> Q_EMPTY_SCENE (Fail)
    let empty_scene = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-3, 3], "y_range": [-3, 3] },
        "nodes": []
    }"#;
    let mut s6 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(empty_scene).unwrap()).unwrap(),
    );
    let q6 = s6
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q6.status, QualityStatus::Fail);
    assert!(q6.issues.iter().any(|i| i.code == "Q_EMPTY_SCENE"));

    // 7. Clipped-out 3D surface -> Q_EMPTY_GEOMETRY / Q_EMPTY_SCENE (Fail)
    let clipped_3d = r#"{
        "viewport": { "width": 500, "height": 340, "x_range": [-2, 2], "y_range": [-2, 2] },
        "axes": null,
        "camera3d": { "yaw_deg": 0, "pitch_deg": 0, "zoom": 1.0, "show_axes": false },
        "nodes": [
            {
                "id": "far",
                "kind": "surface3d",
                "def": { "type": "explicit", "z_expr": "1000", "u_range": [0, 1], "v_range": [1000, 1001] },
                "u_steps": 4,
                "v_steps": 4
            }
        ]
    }"#;
    let mut s7 = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(clipped_3d).unwrap()).unwrap(),
    );
    let q7 = s7
        .render_with_quality(&HeuristicLabelMeasurer)
        .unwrap()
        .quality;
    assert_eq!(q7.status, QualityStatus::Fail);
    assert!(
        q7.issues
            .iter()
            .any(|i| i.code == "Q_EMPTY_GEOMETRY" || i.code == "Q_EMPTY_SCENE")
    );
}

#[test]
fn resource_limits_reject_runtime_display_and_viewport_blowup() {
    // 1. Dynamic set_viewport exceeding MAX_VIEWPORT_WIDTH/HEIGHT fails at render()
    let valid = r#"{
        "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2] },
        "nodes": [{ "id": "f", "kind": "function_plot", "expr": "x^2" }]
    }"#;
    let compiled = CompiledScene::compile(Scene::from_json_str(valid).unwrap()).unwrap();
    let mut sess = SceneSession::new(compiled);
    sess.set_viewport(figra_scene::Viewport {
        width: 9000.0,
        height: 9000.0,
        x_range: [-2.0, 2.0],
        y_range: [-2.0, 2.0],
        auto_x: false,
        auto_y: false,
        aspect_lock: false,
        padding: Default::default(),
    });
    let err = sess.render(&HeuristicLabelMeasurer).unwrap_err();
    assert!(matches!(
        err,
        figra_core::CoreError::Scene(figra_scene::SceneError::LimitExceeded(_))
    ));

    // 2. Runtime DisplayList budget rejects scenes emitting > MAX_DISPLAY_ITEMS
    //    (e.g., 17 vector_field nodes each 32x32 = 1024 vectors * 2 items = > 34k items)
    let nodes_json: Vec<String> = (0..17)
        .map(|i| {
            format!(
                r#"{{"id":"vf{i}","kind":"vector_field","fx_expr":"1","fy_expr":"1","grid_x":32,"grid_y":32}}"#
            )
        })
        .collect();
    let heavy_scene_json = format!(
        r#"{{"viewport":{{"width":500,"height":400,"x_range":[-2,2],"y_range":[-2,2]}},"nodes":[{}]}}"#,
        nodes_json.join(",")
    );
    let heavy_scene = Scene::from_json_str(&heavy_scene_json).unwrap();
    let mut heavy_sess = SceneSession::new(CompiledScene::compile(heavy_scene).unwrap());
    let budget_err = heavy_sess.render(&HeuristicLabelMeasurer).unwrap_err();
    assert!(
        matches!(budget_err, figra_core::CoreError::ResourceLimitExceeded(_)),
        "expected ResourceLimitExceeded, got {budget_err:?}"
    );

    // 3. Pending label limit is checked AFTER filtering disabled labels (--labels none/axes)
    let x_marks: Vec<String> = (0..128)
        .map(|i| format!(r#"{{"value":{i},"label":"x{i}"}}"#))
        .collect();
    let y_marks: Vec<String> = (0..128)
        .map(|i| format!(r#"{{"value":{i},"label":"y{i}"}}"#))
        .collect();
    let many_ticks_json = format!(
        r#"{{
            "viewport":{{"width":500,"height":400,"x_range":[0,128],"y_range":[0,128]}},
            "axes":{{"x_label":"x","y_label":"y","x_ticks":{{"explicit":[{}]}},"y_ticks":{{"explicit":[{}]}}}},
            "nodes":[{{"id":"p","kind":"point","def":{{"type":"free","x":1,"y":1}}}}]
        }}"#,
        x_marks.join(","),
        y_marks.join(",")
    );
    let mut tick_sess = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(&many_ticks_json).unwrap()).unwrap(),
    );
    let tick_err = tick_sess
        .render_with_quality_for_labels(&HeuristicLabelMeasurer, true, true)
        .unwrap_err();
    assert!(matches!(
        tick_err,
        figra_core::CoreError::ResourceLimitExceeded(_)
    ));
    let tick_hidden_ok = tick_sess
        .render_with_quality_for_labels(&HeuristicLabelMeasurer, false, false)
        .expect("disabling axis labels must succeed even when raw axis labels exceed 256");
    assert!(
        !tick_hidden_ok
            .display_list
            .items
            .iter()
            .any(|it| matches!(it, figra_core::DisplayItem::MathLabel { .. }))
    );

    // 4. Cumulative scene curve evaluation budget rejects many all-NaN curves producing 0 items
    let nan_nodes: Vec<String> = (0..120)
        .map(|i| {
            format!(
                r#"{{"id":"nan{i}","kind":"function_plot","expr":"sqrt(-1 - x^2)","domain":[-2,2]}}"#
            )
        })
        .collect();
    let nan_scene_json = format!(
        r#"{{"viewport":{{"width":500,"height":400,"x_range":[-2,2],"y_range":[-2,2]}},"nodes":[{}]}}"#,
        nan_nodes.join(",")
    );
    let mut nan_sess = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(&nan_scene_json).unwrap()).unwrap(),
    );
    let nan_err = nan_sess.render(&HeuristicLabelMeasurer).unwrap_err();
    assert!(
        matches!(nan_err, figra_core::CoreError::ResourceLimitExceeded(_)),
        "expected ResourceLimitExceeded for cumulative all-NaN curve evals, got {nan_err:?}"
    );

    // 5. Single-curve sampling truncation rejects high-frequency curve instead of silently cutting off
    let trunc_json = r#"{
        "viewport": {"width": 800, "height": 600, "x_range": [-2, 2], "y_range": [-2, 2]},
        "nodes": [{"id": "hf", "kind": "parametric_plot", "x_expr": "cos(t)", "y_expr": "sin(t)", "domain": [0, 1700]}]
    }"#;
    let mut trunc_sess = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(trunc_json).unwrap()).unwrap(),
    );
    let trunc_err = trunc_sess.render(&HeuristicLabelMeasurer).unwrap_err();
    assert!(
        matches!(trunc_err, figra_core::CoreError::ResourceLimitExceeded(_)),
        "expected ResourceLimitExceeded for truncated high-frequency curve, got {trunc_err:?}"
    );
}
