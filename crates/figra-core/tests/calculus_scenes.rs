use figra_core::{CompiledScene, DisplayItem, HeuristicLabelMeasurer, SceneSession};
use figra_scene::{NodeId, Scene, ScreenRect};

fn load_calculus(name: &str) -> Scene {
    let path = format!(
        "{}/../../fixtures/calculus/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let json = std::fs::read_to_string(&path).expect("read calculus fixture");
    Scene::from_json_str(&json).expect("parse calculus fixture")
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
fn calculus_01_double_integral_order_swap() {
    let scene = load_calculus("01_double_integral_order_swap.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    assert!(dl.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(id), .. } if id.as_str() == "area"
    )));
    assert!(dl.items.iter().any(|it| matches!(
        it,
        DisplayItem::ArrowHead { source: Some(id), .. } if id.as_str() == "sweep"
    )));
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn calculus_02_polar_lune() {
    let scene = load_calculus("02_polar_lune.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    assert!(dl.items.iter().any(|it| matches!(
        it,
        DisplayItem::Fill { source: Some(id), .. } if id.as_str() == "lune"
    )));
    assert!(dl.items.iter().any(|it| matches!(
        it,
        DisplayItem::ArrowHead { source: Some(id), .. } if id.as_str() == "ray_sweep"
    )));
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn calculus_03_two_circles_lens() {
    let scene = load_calculus("03_two_circles_lens.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let a = session.evaluated_point(&NodeId::from("A")).unwrap();
    assert!((a.x - 1.0).abs() < 1e-9 && (a.y - 1.0).abs() < 1e-9);

    let polar_fills = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::Fill { .. }))
        .count();
    assert_eq!(polar_fills, 2);
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn calculus_04_quarter_circle_triangle() {
    let scene = load_calculus("04_quarter_circle_triangle.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let fills = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::Fill { .. }))
        .count();
    assert_eq!(fills, 2);
    assert!(dl.items.iter().any(|it| matches!(
        it,
        DisplayItem::ArrowHead { source: Some(id), .. } if id.as_str() == "sweep"
    )));
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}

#[test]
fn calculus_05_damped_sine_area() {
    let scene = load_calculus("05_damped_sine_area.json");
    let compiled = CompiledScene::compile(scene).unwrap();
    let mut session = SceneSession::new(compiled);
    let dl = session.render(&HeuristicLabelMeasurer).unwrap();

    let fills = dl
        .items
        .iter()
        .filter(|it| matches!(it, DisplayItem::Fill { .. }))
        .count();
    assert_eq!(fills, 3);
    assert_labels_valid_and_non_overlapping(&dl.items, dl.width, dl.height);
}
