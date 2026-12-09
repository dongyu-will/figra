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
