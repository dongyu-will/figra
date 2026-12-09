use figra_core::{CompiledScene, DisplayItem, HeuristicLabelMeasurer, PathCommand, SceneSession};
use figra_scene::{NodeId, Scene, ScreenRect, WorldPoint};

fn load_golden(name: &str) -> Scene {
    let path = format!(
        "{}/../../fixtures/golden/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let json = std::fs::read_to_string(&path).expect("read golden fixture");
    Scene::from_json_str(&json).expect("parse golden fixture")
}

fn assert_labels_valid_and_non_overlapping(items: &[DisplayItem], width: f64, height: f64) {
    let labels: Vec<&ScreenRect> = items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::MathLabel { box_rect, .. } => Some(box_rect),
            _ => None,
        })
        .collect();

    assert!(!labels.is_empty(), "expected at least one placed label");
    for (i, r) in labels.iter().enumerate() {
        assert!(
            r.x >= 0.0 && r.y >= 0.0 && r.right() <= width + 0.5 && r.bottom() <= height + 0.5,
            "label {i} out of bounds: {r:?} in {width}x{height}"
        );
        for (j, other) in labels.iter().enumerate().skip(i + 1) {
            assert!(
                !r.intersects(other, 0.0),
                "label {i} ({r:?}) overlaps label {j} ({other:?})"
            );
        }
    }
}

#[test]
fn golden_01_extrema_and_tangent() {
    let scene = load_golden("01_extrema_tangent.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let a = session.evaluated_point(&NodeId::from("A")).unwrap();
    let b = session.evaluated_point(&NodeId::from("B")).unwrap();
    let p = session.evaluated_point(&NodeId::from("P")).unwrap();

    assert!((a.x - (-1.0)).abs() < 1e-6);
    assert!((a.y - 4.0 / 3.0).abs() < 1e-6);
    assert!((b.x - 1.0).abs() < 1e-6);
    assert!(b.y.abs() < 1e-6);
    assert!((p.x - 1.5).abs() < 1e-12);

    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn golden_02_integral_area() {
    let scene = load_golden("02_integral_area.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let a = session.evaluated_point(&NodeId::from("A")).unwrap();
    let b = session.evaluated_point(&NodeId::from("B")).unwrap();
    assert!((a.x - (-1.0)).abs() < 1e-7 && (a.y - 1.0).abs() < 1e-7);
    assert!((b.x - 2.0).abs() < 1e-7 && (b.y - 4.0).abs() < 1e-7);

    let has_fill = dl
        .items
        .iter()
        .any(|it| matches!(it, DisplayItem::Fill { .. }));
    assert!(has_fill, "expected shaded area fill item");
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn golden_03_asymptote_break() {
    let scene = load_golden("03_asymptote_break.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let f_paths: Vec<&Vec<PathCommand>> = dl
        .items
        .iter()
        .filter_map(|it| match it {
            DisplayItem::Path {
                source: Some(id),
                commands,
                ..
            } if id.as_str() == "f" => Some(commands),
            _ => None,
        })
        .collect();

    assert_eq!(f_paths.len(), 2, "x/(x-1) must split into 2 disjoint paths");
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn golden_04_polar_cardioid() {
    let scene = load_golden("04_polar_cardioid.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let p = session.evaluated_point(&NodeId::from("P")).unwrap();
    // At theta = pi/3: r = 1 + 0.5 = 1.5 -> (0.75, 0.75 * sqrt(3))
    assert!((p.x - 0.75).abs() < 1e-9);
    assert!((p.y - 0.75 * 3.0_f64.sqrt()).abs() < 1e-9);
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn golden_05_triangle_circumcircle() {
    let scene = load_golden("05_triangle_circumcircle.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let a = session.evaluated_point(&NodeId::from("A")).unwrap();
    let b = session.evaluated_point(&NodeId::from("B")).unwrap();
    let c = session.evaluated_point(&NodeId::from("C")).unwrap();
    let h = session.evaluated_point(&NodeId::from("H")).unwrap();
    let o = session.evaluated_point(&NodeId::from("O")).unwrap();

    let dist = |u: WorldPoint, v: WorldPoint| (u.x - v.x).hypot(u.y - v.y);
    let ra = dist(o, a);
    let rb = dist(o, b);
    let rc = dist(o, c);
    assert!((ra - rb).abs() < 1e-9 && (rb - rc).abs() < 1e-9);

    // AH perpendicular to BC
    let dot = (a.x - h.x) * (c.x - b.x) + (a.y - h.y) * (c.y - b.y);
    assert!(dot.abs() < 1e-9);

    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn golden_06_normal_distribution_and_param_update() {
    let scene = load_golden("06_normal_distribution.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);

    // Verify Phase 2 incremental parameter override works
    session.set_param(&NodeId::from("mu"), 1.0).unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl2.items, dl2.width, dl2.height);
}
