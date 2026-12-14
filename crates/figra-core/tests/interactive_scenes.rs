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

#[test]
fn teaching_step_playback_visibility_and_highlight_invariants() {
    let json = r#"{
        "viewport": { "width": 520, "height": 360, "x_range": [-3, 3], "y_range": [-2, 5], "auto_x": true, "auto_y": true },
        "axes": { "grid": true, "x_label": "x", "y_label": "y" },
        "steps": [
            { "step": 1, "title": "Base curve", "focus": ["f"] },
            { "step": 2, "title": "Tangent point", "focus": ["P"] },
            { "step": 3, "title": "Tangent line", "focus": ["P", "T"] }
        ],
        "nodes": [
            { "id": "f", "kind": "function_plot", "expr": "0.5*x^2", "reveal_step": 1, "label": { "latex": "f" } },
            { "id": "P", "kind": "point", "def": { "type": "on_curve", "curve": "f", "param": 2.0 }, "reveal_step": 2, "label": { "latex": "P" } },
            { "id": "T", "kind": "tangent_line", "curve": "f", "at": "P", "reveal_step": 3, "label": { "latex": "T" } }
        ]
    }"#;
    let scene = Scene::from_json_str(json).unwrap();
    let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
    let base_dl = session.render(&HeuristicLabelMeasurer).unwrap();
    let base_xr = base_dl.world_x_range;
    let base_yr = base_dl.world_y_range;

    let has_source = |items: &[DisplayItem], id: &str| {
        items.iter().any(|it| match it {
            DisplayItem::Path { source, .. }
            | DisplayItem::Fill { source, .. }
            | DisplayItem::PointMarker { source, .. }
            | DisplayItem::ArrowHead { source, .. }
            | DisplayItem::MathLabel { source, .. } => source.as_ref().is_some_and(|s| s.0 == id),
        })
    };

    // Step 0 hides all stepped nodes while preserving viewport framing
    session.set_active_step(Some(0), true).unwrap();
    let dl0 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(dl0.world_x_range, base_xr);
    assert_eq!(dl0.world_y_range, base_yr);
    assert!(!has_source(&dl0.items, "f"));
    assert!(!has_source(&dl0.items, "P"));
    assert!(!has_source(&dl0.items, "T"));

    // Step 1 shows f highlighted
    session.set_active_step(Some(1), true).unwrap();
    let dl1 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(has_source(&dl1.items, "f"));
    assert!(!has_source(&dl1.items, "P"));

    // Step 2 reveals P highlighted & dims f; axis items (source=None) stay opaque
    session.set_active_step(Some(2), true).unwrap();
    let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(dl2.world_x_range, base_xr);
    assert_eq!(dl2.world_y_range, base_yr);
    assert!(has_source(&dl2.items, "P") && !has_source(&dl2.items, "T"));
    assert!(dl2.items.iter().any(|it| matches!(
        it,
        DisplayItem::Path { source: Some(s), stroke, .. } if s.0 == "f" && stroke.opacity < 0.35
    )));
    assert!(dl2.items.iter().any(|it| matches!(
        it,
        DisplayItem::MathLabel { source: Some(s), opacity, .. } if s.0 == "f" && *opacity < 0.4
    )));
    assert!(dl2.items.iter().any(|it| matches!(
        it,
        DisplayItem::PointMarker { source: Some(s), opacity, stroke: None, .. } if s.0 == "P" && (*opacity - 0.24).abs() < 1e-6
    )));
    assert!(dl2.items.iter().any(|it| matches!(
        it,
        DisplayItem::Path { source: None, stroke, .. } if stroke.opacity >= 0.99
    )));

    // Step 3 adds T
    session.set_active_step(Some(3), true).unwrap();
    let dl3 = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(has_source(&dl3.items, "T"));

    // None clears step gating & highlights
    session.set_active_step(None, true).unwrap();
    let dl_all = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(
        has_source(&dl_all.items, "f")
            && has_source(&dl_all.items, "P")
            && has_source(&dl_all.items, "T")
    );
    assert_eq!(session.teaching_state().highlighted_nodes.len(), 0);

    // Visibility toggling removes node from DisplayList and HitIndex, then reset restores
    let p_screen = dl_all
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::PointMarker {
                source: Some(s),
                center,
                ..
            } if s.0 == "P" => Some(*center),
            _ => None,
        })
        .unwrap();
    assert!(session.hit_test(p_screen, 10.0).is_some());
    session
        .set_node_visible(&NodeId("P".into()), false)
        .unwrap();
    let dl_hide = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(!has_source(&dl_hide.items, "P"));
    let hit_after_hide = session.hit_test(p_screen, 10.0);
    assert!(hit_after_hide.as_ref().is_none_or(|h| h.node_id.0 != "P"));
    session.reset_visibility();
    let dl_restored = session.render(&HeuristicLabelMeasurer).unwrap();
    assert!(has_source(&dl_restored.items, "P"));

    // Out-of-range step rejected
    assert!(session.set_active_step(Some(4), true).is_err());

    // Hidden 3D occluder does not occlude segment behind it
    let json_3d = r#"{
        "viewport": { "width": 440, "height": 340, "x_range": [-2, 2], "y_range": [-2, 2] },
        "camera3d": { "yaw_deg": -50, "pitch_deg": 24, "show_axes": false },
        "nodes": [
            { "id": "box1", "kind": "solid3d", "solid": { "type": "box", "min": [-1, -1, -1], "max": [1, 1, 1] }, "occludes": true },
            { "id": "seg", "kind": "segment3d", "a": [-2, -2, -2], "b": [2, 2, 2], "hidden_style": { "color": "auxiliary", "dash": "dashed" } }
        ]
    }"#;
    let mut s3d =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(json_3d).unwrap()).unwrap());
    let dl_3d_occ = s3d.render(&HeuristicLabelMeasurer).unwrap();
    let has_hidden_dash_when_box_visible = dl_3d_occ.items.iter().any(|it| matches!(
        it,
        DisplayItem::Path { source: Some(id), stroke, .. } if id.0 == "seg" && stroke.dash == figra_scene::DashPattern::Dashed
    ));
    assert!(has_hidden_dash_when_box_visible);
    s3d.set_node_visible(&NodeId("box1".into()), false).unwrap();
    let dl_3d_clear = s3d.render(&HeuristicLabelMeasurer).unwrap();
    assert!(!has_source(&dl_3d_clear.items, "box1"));
    let has_hidden_dash_when_box_hidden = dl_3d_clear.items.iter().any(|it| matches!(
        it,
        DisplayItem::Path { source: Some(id), stroke, .. } if id.0 == "seg" && stroke.dash == figra_scene::DashPattern::Dashed
    ));
    assert!(!has_hidden_dash_when_box_hidden);

    // Regression tests for drops=xy visibility delegation, dynamic auto-framing on hidden reveal,
    // and non-dimming when highlighted target is currently hidden
    let drop_json = r#"{
        "viewport": { "width": 480, "height": 340, "auto_x": true, "auto_y": true },
        "axes": { "grid": true },
        "nodes": [
            { "id": "A", "kind": "point", "def": { "type": "free", "x": 1.0, "y": 2.0 }, "label": { "latex": "A" } },
            { "id": "_drop_f1", "kind": "point", "visible": true, "interactive": false, "def": { "type": "foot_of_perpendicular", "point": "A", "to": "x_axis" }, "marker": "none" },
            { "id": "_drop_s1", "kind": "segment", "visible": true, "interactive": false, "a": "A", "b": "_drop_f1" },
            { "id": "Far", "kind": "point", "visible": false, "def": { "type": "free", "x": 100.0, "y": 100.0 }, "label": { "latex": "Far" } }
        ]
    }"#;
    let mut s_drop = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(drop_json).unwrap()).unwrap(),
    );
    let dl_init = s_drop.render(&HeuristicLabelMeasurer).unwrap();
    assert!(dl_init.world_x_range[1] < 20.0);
    assert!(has_source(&dl_init.items, "_drop_s1"));

    // Highlighting hidden Far does not dim A
    s_drop
        .set_highlighted_nodes(vec![NodeId("Far".into())])
        .unwrap();
    let dl_hi_hidden = s_drop.render(&HeuristicLabelMeasurer).unwrap();
    assert!(dl_hi_hidden.items.iter().all(|it| match it {
        DisplayItem::PointMarker {
            source: Some(s),
            opacity,
            ..
        } if s.0 == "A" => *opacity >= 0.99,
        _ => true,
    }));
    s_drop.clear_highlights();

    // Hiding A also hides its `_drop_s1`
    s_drop.set_node_visible(&NodeId("A".into()), false).unwrap();
    let dl_hide_a = s_drop.render(&HeuristicLabelMeasurer).unwrap();
    assert!(!has_source(&dl_hide_a.items, "A"));
    assert!(!has_source(&dl_hide_a.items, "_drop_s1"));

    // Revealing Far expands auto-framing to include (100, 100)
    s_drop
        .set_node_visible(&NodeId("Far".into()), true)
        .unwrap();
    let dl_reveal_far = s_drop.render(&HeuristicLabelMeasurer).unwrap();
    assert!(dl_reveal_far.world_x_range[1] >= 100.0);
    assert!(dl_reveal_far.world_y_range[1] >= 100.0);
}

#[test]
fn multiframe_step_lifetime_overrides_union_framing_and_render_frames() {
    let json = r#"{
        "viewport": { "width": 480, "height": 340, "auto_x": true, "auto_y": true },
        "axes": { "grid": true },
        "steps": [
            {
                "step": 1,
                "title": "Left branch",
                "params": [{ "param": "a", "value": -2.0 }],
                "focus": ["f"]
            },
            {
                "step": 2,
                "title": "Right zoom",
                "params": [{ "param": "a", "value": 5.0 }],
                "range": { "x_range": [3.0, 7.0], "y_range": [-2.0, 2.0] },
                "focus": ["P"]
            },
            {
                "step": 3,
                "title": "Final state",
                "params": [{ "param": "a", "value": 1.0 }],
                "focus": ["Q"]
            }
        ],
        "nodes": [
            { "id": "a", "kind": "param", "value": 0.0 },
            { "id": "f", "kind": "function_plot", "expr": "(x - a)^2 - 1", "domain": [-4, 8] },
            { "id": "Aux", "kind": "point", "def": { "type": "free", "x": -2.0, "y": 4.0 }, "reveal_step": 1, "step_end": 2 },
            { "id": "P", "kind": "point", "def": { "type": "free", "x": 5.0, "y": -1.0 }, "reveal_step": 2, "step_end": 2 },
            { "id": "Q", "kind": "point", "def": { "type": "free", "x": 1.0, "y": 6.0 }, "reveal_step": 3 }
        ]
    }"#;
    let mut session =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(json).unwrap()).unwrap());
    assert!(session.has_multi_frame_state());
    assert_eq!(session.max_step(), 3);

    let has_source = |items: &[DisplayItem], id: &str| {
        items.iter().any(|it| match it {
            DisplayItem::Path { source, .. }
            | DisplayItem::Fill { source, .. }
            | DisplayItem::PointMarker { source, .. }
            | DisplayItem::ArrowHead { source, .. }
            | DisplayItem::MathLabel { source, .. } => source.as_ref().is_some_and(|s| s.0 == id),
        })
    };

    // Union auto framing includes P(5,-1), Aux(-2,4), and Q(1,6)
    let dl_base = session.render(&HeuristicLabelMeasurer).unwrap();
    let base_xr = dl_base.world_x_range;
    let base_yr = dl_base.world_y_range;
    assert!(base_xr[0] <= -2.0 && base_xr[1] >= 5.0);
    assert!(base_yr[1] >= 6.0);

    // render_step_frames produces 3 frames and restores initial session state
    let frames = session
        .render_step_frames(&HeuristicLabelMeasurer, None, true, true)
        .unwrap();
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].step, 1);
    assert_eq!(frames[0].display_list.world_x_range, base_xr);
    assert!(has_source(&frames[0].display_list.items, "Aux"));
    assert!(!has_source(&frames[0].display_list.items, "P"));
    assert!(!has_source(&frames[0].display_list.items, "Q"));

    // Step 2 has range override [3, 7] and only P is active alongside Aux
    assert_eq!(frames[1].step, 2);
    assert_eq!(frames[1].display_list.world_x_range, [3.0, 7.0]);
    assert_eq!(frames[1].display_list.world_y_range, [-2.0, 2.0]);
    assert!(has_source(&frames[1].display_list.items, "Aux"));
    assert!(has_source(&frames[1].display_list.items, "P"));
    assert!(!has_source(&frames[1].display_list.items, "Q"));

    // Step 3 restores base viewport, retires Aux (step_end=2) & P (only=2), shows Q
    assert_eq!(frames[2].step, 3);
    assert_eq!(frames[2].display_list.world_x_range, base_xr);
    assert!(!has_source(&frames[2].display_list.items, "Aux"));
    assert!(!has_source(&frames[2].display_list.items, "P"));
    assert!(has_source(&frames[2].display_list.items, "Q"));

    // Session state was restored to active_step=None, a=0.0, base viewport
    assert_eq!(session.teaching_state().active_step, None);
    assert_eq!(session.param_values()["a"], 0.0);
    assert_eq!(session.viewport().x_range, base_xr);

    // Check camera override in 3D scene
    let json_3d = r#"{
        "viewport": { "width": 440, "height": 340, "x_range": [-2, 2], "y_range": [-2, 2] },
        "camera3d": { "yaw_deg": -50, "pitch_deg": 24, "auto_fit": true },
        "steps": [
            { "step": 1, "title": "Default" },
            { "step": 2, "title": "Top view", "camera": { "yaw_deg": -15, "pitch_deg": 60, "zoom": 1.5 } }
        ],
        "nodes": [
            { "id": "box1", "kind": "solid3d", "solid": { "type": "box", "min": [-1, -1, -1], "max": [1, 1, 1] } }
        ]
    }"#;
    let mut s3d =
        SceneSession::new(CompiledScene::compile(Scene::from_json_str(json_3d).unwrap()).unwrap());
    let base_yaw = s3d.camera3d().unwrap().yaw_deg;
    s3d.set_active_step(Some(2), true).unwrap();
    assert_eq!(s3d.camera3d().unwrap().yaw_deg, -15.0);
    assert_eq!(s3d.camera3d().unwrap().pitch_deg, 60.0);
    assert_eq!(s3d.camera3d().unwrap().zoom, 1.5);
    s3d.set_active_step(None, true).unwrap();
    assert_eq!(s3d.camera3d().unwrap().yaw_deg, base_yaw);

    // Inactive node with domain error (sqrt(a) when a=-1) does not abort step 1,
    // resize preserves active step range, render_step_frames preserves hit_index & bounds count.
    let guard_json = r#"{
        "viewport": { "width": 440, "height": 320, "x_range": [-2, 2], "y_range": [-2, 2] },
        "steps": [
            { "step": 1, "params": [{ "param": "a", "value": -1.0 }], "range": { "x_range": [0.0, 2.0] } },
            { "step": 2, "params": [{ "param": "a", "value": 4.0 }] }
        ],
        "nodes": [
            { "id": "a", "kind": "param", "value": 1.0 },
            { "id": "P", "kind": "point", "def": { "type": "free", "x": 1.0, "y": "sqrt(a)" }, "reveal_step": 2 },
            { "id": "Q", "kind": "point", "def": { "type": "free", "x": 1.0, "y": 1.0 }, "reveal_step": 1 }
        ]
    }"#;
    let mut s_guard = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(guard_json).unwrap()).unwrap(),
    );
    s_guard.set_active_step(Some(1), true).unwrap();
    let dl_g1 = s_guard.render(&HeuristicLabelMeasurer).unwrap();
    assert_eq!(dl_g1.world_x_range, [0.0, 2.0]);
    let q_pt = dl_g1
        .items
        .iter()
        .find_map(|it| match it {
            DisplayItem::PointMarker {
                source: Some(s),
                center,
                ..
            } if s.0 == "Q" => Some(*center),
            _ => None,
        })
        .unwrap();

    // Resizing viewport while step 1 is active preserves step 1's x_range [0, 2]
    let mut resized = s_guard.viewport().clone();
    resized.width = 500.0;
    resized.x_range = [-2.0, 2.0];
    s_guard.set_viewport(resized);
    assert_eq!(s_guard.viewport().x_range, [0.0, 2.0]);

    // render_step_frames preserves hit_index from step 1 and enforces MAX_STEPS cap
    let frames_g = s_guard
        .render_step_frames(&HeuristicLabelMeasurer, None, true, true)
        .unwrap();
    assert_eq!(frames_g.len(), 2);
    assert_eq!(s_guard.hit_test(q_pt, 12.0).unwrap().node_id.0, "Q");
    let too_many: Vec<u32> = vec![1; figra_scene::MAX_STEPS + 1];
    assert!(
        s_guard
            .render_step_frames(&HeuristicLabelMeasurer, Some(&too_many), true, true)
            .is_err()
    );
}

#[test]
fn data_series_fills_emit_before_strokes_and_visibility_keeps_step_framing() {
    // 1. Filled DataSeries after an earlier curve must emit Fill before that curve's Path.
    let z_order_json = r#"{
        "viewport": { "width": 440, "height": 320, "x_range": [-2, 2], "y_range": [-2, 2] },
        "nodes": [
            { "id": "early_line", "kind": "segment", "a": [-1.5, 0.0], "b": [1.5, 0.0] },
            {
                "id": "late_fill",
                "kind": "data_series",
                "points": [[-1, -1], [1, -1], [1, 1], [-1, 1]],
                "connect": true,
                "closed": true,
                "fill": { "color": "primary_curve", "opacity": 0.4 }
            }
        ]
    }"#;
    let mut s_z = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(z_order_json).unwrap()).unwrap(),
    );
    let dl_z = s_z.render(&HeuristicLabelMeasurer).unwrap();
    let fill_pos = dl_z
        .items
        .iter()
        .position(
            |it| matches!(it, DisplayItem::Fill { source: Some(s), .. } if s.0 == "late_fill"),
        )
        .expect("late_fill emits DisplayItem::Fill");
    let path_pos = dl_z
        .items
        .iter()
        .position(
            |it| matches!(it, DisplayItem::Path { source: Some(s), .. } if s.0 == "early_line"),
        )
        .expect("early_line emits DisplayItem::Path");
    assert!(
        fill_pos < path_pos,
        "DataSeries fill ({fill_pos}) must emit in fill pass before earlier path ({path_pos})"
    );

    // 2. Fixed framing + step range override + visibility toggle preserves both step and base ranges.
    let fixed_json = r#"{
        "viewport": { "width": 440, "height": 320, "x_range": [-4, 4], "y_range": [-3, 3] },
        "steps": [
            { "step": 1, "range": { "x_range": [-1, 1], "y_range": [-1, 1] } }
        ],
        "nodes": [
            { "id": "P", "kind": "point", "def": { "type": "free", "x": 0.5, "y": 0.5 }, "reveal_step": 1 }
        ]
    }"#;
    let mut s_fixed = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(fixed_json).unwrap()).unwrap(),
    );
    s_fixed.set_active_step(Some(1), true).unwrap();
    assert_eq!(s_fixed.viewport().x_range, [-1.0, 1.0]);
    s_fixed.set_node_visible(&NodeId::new("P"), false).unwrap();
    assert_eq!(s_fixed.viewport().x_range, [-1.0, 1.0]);
    s_fixed.set_active_step(None, true).unwrap();
    assert_eq!(s_fixed.viewport().x_range, [-4.0, 4.0]);
    assert_eq!(s_fixed.viewport().y_range, [-3.0, 3.0]);

    // 3. Auto framing + step range override + visibility toggle preserves explicit step override
    //    while refreshing the base auto-framed viewport.
    let auto_json = r#"{
        "viewport": { "width": 440, "height": 320, "x_range": [-4, 4], "y_range": [-3, 3], "auto_x": true, "auto_y": true },
        "steps": [
            { "step": 1, "range": { "x_range": [0, 2], "y_range": [0, 2] } }
        ],
        "nodes": [
            { "id": "A", "kind": "point", "def": { "type": "free", "x": 0.0, "y": 0.0 } },
            { "id": "B", "kind": "point", "def": { "type": "free", "x": 10.0, "y": 10.0 } }
        ]
    }"#;
    let mut s_auto = SceneSession::new(
        CompiledScene::compile(Scene::from_json_str(auto_json).unwrap()).unwrap(),
    );
    let base_auto_hi_x = s_auto.viewport().x_range[1];
    assert!(base_auto_hi_x >= 10.0);
    s_auto.set_active_step(Some(1), true).unwrap();
    assert_eq!(s_auto.viewport().x_range, [0.0, 2.0]);
    s_auto.set_node_visible(&NodeId::new("B"), false).unwrap();
    assert_eq!(s_auto.viewport().x_range, [0.0, 2.0]);
    s_auto.set_active_step(None, true).unwrap();
    assert!(
        s_auto.viewport().x_range[1] < base_auto_hi_x,
        "hiding B should shrink base auto x_range ({:?} vs {base_auto_hi_x})",
        s_auto.viewport().x_range
    );
}
