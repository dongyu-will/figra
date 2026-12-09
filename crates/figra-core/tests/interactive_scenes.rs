use figra_core::{CompiledScene, DisplayItem, HeuristicLabelMeasurer, SceneSession};
use figra_scene::{NodeId, Scene, ScreenPoint, ScreenRect, WorldPoint};

fn load_interactive(name: &str) -> Scene {
    let path = format!(
        "{}/../../fixtures/interactive/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let json = std::fs::read_to_string(&path).expect("read interactive fixture");
    Scene::from_json_str(&json).expect("parse interactive fixture")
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
fn interactive_01_triangle_drag_preserves_geometric_invariants_and_hit_test() {
    let scene = load_interactive("01_draggable_triangle.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);

    // Hit-test point A at its screen position
    let a_screen = dl
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::PointMarker {
                source: Some(id),
                center,
                ..
            } if id.as_str() == "A" => Some(*center),
            _ => None,
        })
        .unwrap();
    let hit = session
        .hit_test(ScreenPoint::new(a_screen.x + 2.0, a_screen.y - 2.0), 14.0)
        .expect("should hit interactive point A");
    assert_eq!(hit.node_id.as_str(), "A");
    assert!(hit.interactive);

    // Drag A to new coordinates and check circumcenter + altitude invariants
    session
        .set_point_drag(&NodeId::from("A"), WorldPoint::new(1.5, 2.8))
        .unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl2.items, dl2.width, dl2.height);

    let a = session.evaluated_point(&NodeId::from("A")).unwrap();
    let b = session.evaluated_point(&NodeId::from("B")).unwrap();
    let c = session.evaluated_point(&NodeId::from("C")).unwrap();
    let h = session.evaluated_point(&NodeId::from("H")).unwrap();
    let o = session.evaluated_point(&NodeId::from("O")).unwrap();

    let dist = |u: WorldPoint, v: WorldPoint| (u.x - v.x).hypot(u.y - v.y);
    assert!((dist(o, a) - dist(o, b)).abs() < 1e-9);
    assert!((dist(o, b) - dist(o, c)).abs() < 1e-9);
    let dot = (a.x - h.x) * (c.x - b.x) + (a.y - h.y) * (c.y - b.y);
    assert!(dot.abs() < 1e-9);
}

#[test]
fn interactive_02_on_curve_tangent_drag_updates_point_and_tangent() {
    let scene = load_interactive("02_draggable_tangent.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);

    session
        .set_point_drag(&NodeId::from("P"), WorldPoint::new(-0.5, 0.0))
        .unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl2.items, dl2.width, dl2.height);

    let p = session.evaluated_point(&NodeId::from("P")).unwrap();
    let expected_y = (-0.5_f64).powi(3) / 3.0 - (-0.5) + 2.0 / 3.0;
    assert!((p.x - (-0.5)).abs() < 1e-12);
    assert!((p.y - expected_y).abs() < 1e-12);
}

#[test]
fn interactive_03_epsilon_delta_bands_update_with_param() {
    let scene = load_interactive("03_epsilon_delta_limit.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();
    let fills = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::Fill { .. }))
        .count();
    assert_eq!(
        fills, 2,
        "expected horizontal eps band and vertical delta band"
    );
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);

    session.set_param(&NodeId::from("eps"), 0.12).unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_labels_valid_and_non_overlapping(&dl2.items, dl2.width, dl2.height);
}

#[test]
fn interactive_04_implicit_folium_renders_and_updates_with_param() {
    let scene = load_interactive("04_implicit_folium.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let folium_paths = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::Path { source: Some(id), .. } if id.as_str() == "folium"))
        .count();
    assert!(folium_paths >= 1);
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);

    session.set_param(&NodeId::from("a"), 1.8).unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    let p_loop = session.evaluated_point(&NodeId::from("P_loop")).unwrap();
    assert!((p_loop.x - 2.7).abs() < 1e-9 && (p_loop.y - 2.7).abs() < 1e-9);
    assert_labels_valid_and_non_overlapping(&dl2.items, dl2.width, dl2.height);
}
