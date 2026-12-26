#![forbid(unsafe_code)]
#![allow(clippy::result_large_err)]

pub mod error;
pub mod parser;

pub use error::{DslCompileReport, DslError};
pub use figra_scene::Scene;
pub use parser::{MAX_DSL_BYTES, MAX_DSL_ERRORS, MAX_DSL_LINES, MAX_DSL_STATEMENTS};

pub fn compile_dsl(source: &str) -> Result<Scene, DslError> {
    parser::compile_dsl_source(source)
}

pub fn compile_dsl_with_diagnostics(source: &str) -> DslCompileReport {
    parser::compile_dsl_with_diagnostics(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use figra_core::{CompiledScene, HeuristicLabelMeasurer, SceneSession};

    #[test]
    fn compiles_2d_calculus_and_linear_programming_dsl_and_renders() {
        let dsl = r#"
            # 线性规划 + 斜线阴影 + 大括号
            size 560 360
            range x -1..5 y -1..5 aspect=lock
            axes grid=true x="x" y="y"
            param k = 1.5 in 0.5..3 step 0.1
            region feasible: x >= 0, y >= 0, x + y <= 4, 2*x + y <= 6, fill=shaded_fill, fill_opacity=0.65, pattern=hatch(45,7), border=primary_curve, label="D"
            f(x) = 4 - x on 0..4, color=primary_curve, label="x+y=4"
            g(x) = 6 - 2*x on 0..3, color=secondary_curve, dash=dashed
            point A = (0, 0), label="O"
            point B = (3, 0), label="B(3,0)"
            brace span_x = (A, B), side=right, offset=6, label="3"
        "#;

        let scene = compile_dsl(dsl).expect("DSL must compile");
        let compiled = CompiledScene::compile(scene).expect("Scene must compile");
        let mut session = SceneSession::new(compiled);
        let dl = session
            .render(&HeuristicLabelMeasurer)
            .expect("must render");
        assert!(dl.items.len() > 10);
    }

    #[test]
    fn compiles_piecewise_numberline_fields_and_3d_dsl() {
        let pw_dsl = r#"
            range x -3..3 y -2..4
            piecewise f(x) = {
                x + 1 on [-2..0);
                x^2 on [0..2]
            }, color=primary_curve, label="f(x)"
        "#;
        let s1 = compile_dsl(pw_dsl).unwrap();
        assert_eq!(s1.nodes.len(), 1);

        let nl_dsl = r#"
            size 560 200
            range x -4..5 y -1..2
            axes numberline x="x" origin="0"
            interval iv1: (-inf..-1), level=0.6, color=primary_curve, label="x < -1"
            interval iv2: [1..3], level=0.9, color=secondary_curve, fill=secondary_curve, fill_opacity=0.15
        "#;
        let s2 = compile_dsl(nl_dsl).unwrap();
        assert_eq!(s2.nodes.len(), 2);

        let d3_dsl = r#"
            size 520 380
            range x -1.8..1.8 y -1.5..1.5 aspect=lock
            axes off
            camera yaw=-55 pitch=24 zoom=1.1 proj=persp(9) axes=true
            solid cube = box((0,0,0), (1,1,1)), color=primary_curve, fill=primary_curve, fill_opacity=0.08, hidden_dash=dashed
            point3d M = (1, 0.5, 0), label="M"
            point3d N = (0.5, 1, 0), label="N"
            point3d P = (0, 0, 1), label="P"
            polygon3d sec = (M, N, P), color=accent, fill=accent, fill_opacity=0.25
        "#;
        let s3 = compile_dsl(d3_dsl).unwrap();
        let compiled = CompiledScene::compile(s3).unwrap();
        let mut session = SceneSession::new(compiled);
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl.items.len() > 15);
    }

    #[test]
    fn reports_accurate_line_and_hint_on_error() {
        let bad = "size 500 300\nsegment s = A -- B";
        let err = compile_dsl(bad).expect_err("must reject missing node ref");
        assert_eq!(err.line, 2);
        assert!(err.hint.is_some());
    }

    #[test]
    fn compiles_range_auto_const_expr_and_camera_auto() {
        let dsl = r#"
            size 540 360
            range x 0..3*pi y auto
            f(x) = exp(-x) * sin(x), color=primary_curve
        "#;
        let scene = compile_dsl(dsl).expect("range x 0..3*pi y auto must compile");
        assert!(!scene.viewport.auto_x);
        assert!(scene.viewport.auto_y);
        assert!((scene.viewport.x_range[1] - 3.0 * std::f64::consts::PI).abs() < 1e-9);

        let compiled = CompiledScene::compile(scene).unwrap();
        let mut session = SceneSession::new(compiled);
        let dl = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl.world_y_range[0] < -0.04 && dl.world_y_range[1] > 0.32);
        assert!(dl.world_y_range[1] < 1.5);

        let d3 = r#"
            axes off
            camera auto yaw=-45 pitch=20 axes=true
            solid c = box((2,3,4), (4,5,6))
        "#;
        let s3 = compile_dsl(d3).unwrap();
        assert!(s3.camera3d.as_ref().unwrap().auto_fit);
        let mut sess3 = SceneSession::new(CompiledScene::compile(s3).unwrap());
        let dl3 = sess3.render(&HeuristicLabelMeasurer).unwrap();
        assert!(!dl3.items.is_empty());
        let target = sess3.camera3d().unwrap().target;
        assert!((target[0] - 3.0).abs() < 1e-6);
    }

    #[test]
    fn collects_multiple_errors_with_codes_snippets_and_suggestions() {
        let bad_dsl = r#"
            size 540 360
            range x -3..3 y -2..2
            range x -4..4 y -3..3
            point Alpha = (0, 0), color=primry_curve
            f(x) = sin((x
            segmnt s1 = Alph -- Beta
        "#;
        let report = compile_dsl_with_diagnostics(bad_dsl);
        assert!(!report.ok);
        assert!(report.scene.is_none());
        assert_eq!(report.warnings.len(), 1);
        assert_eq!(report.warnings[0].code, "W_DUPLICATE_RANGE");
        assert!(
            report.errors.len() >= 3,
            "expected >= 3 collected errors, got {:?}",
            report.errors
        );

        let err_color = report
            .errors
            .iter()
            .find(|e| e.code == "E_INVALID_COLOR")
            .expect("expected E_INVALID_COLOR");
        assert_eq!(err_color.line, 5);
        assert!(err_color.snippet.is_some());
        assert!(err_color.suggestions.contains(&"primary_curve".to_owned()));

        let err_expr = report
            .errors
            .iter()
            .find(|e| e.code == "E_INVALID_EXPR")
            .expect("expected E_INVALID_EXPR");
        assert_eq!(err_expr.line, 6);

        let err_kw = report
            .errors
            .iter()
            .find(|e| e.code == "E_UNKNOWN_KEYWORD")
            .expect("expected E_UNKNOWN_KEYWORD");
        assert_eq!(err_kw.line, 7);
        assert!(err_kw.suggestions.contains(&"segment".to_owned()));
    }

    #[test]
    fn desugars_slice_polar_slice_and_vectors_into_unified_ir() {
        let dsl = r#"
            size 540 360
            range auto aspect=lock
            f(x) = x^2 on 0..2
            g(x) = 2*x on 0..2
            slice dx between g and f on 0.45..0.6, fill=accent, fill_opacity=0.4, label="dA"
            polar r(theta) = 1 + cos(theta) on 0..pi
            polar_slice dth of r on 0.3..0.6, fill=accent, fill_opacity=0.35
            vector v2 = (0, 0) -> (1.5, 2.0), color=accent
        "#;
        let scene = compile_dsl(dsl).expect("2D desugared DSL compiles");
        assert!(matches!(
            scene.nodes[2].kind,
            figra_scene::NodeKind::AreaBetween {
                flat_rect: true,
                stroke: Some(_),
                ..
            }
        ));
        assert!(matches!(
            scene.nodes[4].kind,
            figra_scene::NodeKind::PolarArea {
                stroke: Some(_),
                ..
            }
        ));
        assert!(matches!(
            scene.nodes[5].kind,
            figra_scene::NodeKind::Segment {
                arrow_end: true,
                ..
            }
        ));
        let mut s2 = SceneSession::new(CompiledScene::compile(scene).unwrap());
        let dl = s2.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            dl.items
                .iter()
                .any(|i| matches!(i, figra_core::DisplayItem::ArrowHead { .. }))
        );

        let dsl3 = r#"
            axes off
            camera auto yaw=-45 pitch=22
            vector3d n = (0, 0, 0) -> (1, 1, 1), color=accent, label="n"
        "#;
        let scene3 = compile_dsl(dsl3).expect("3D desugared DSL compiles");
        assert!(matches!(
            scene3.nodes[0].kind,
            figra_scene::NodeKind::Segment3d {
                arrow_end: true,
                ..
            }
        ));
        let mut s3 = SceneSession::new(CompiledScene::compile(scene3).unwrap());
        let dl3 = s3.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            dl3.items
                .iter()
                .any(|i| matches!(i, figra_core::DisplayItem::ArrowHead { .. }))
        );
    }

    #[test]
    fn axes_ticks_shorthand_sets_both_x_and_y_ticks() {
        let scene = compile_dsl("axes grid=true ticks=none\nf(x) = x^2 on 0..2").unwrap();
        let axes = scene.axes.expect("axes should be enabled");
        assert!(matches!(axes.x_ticks, figra_scene::TickSpec::None));
        assert!(matches!(axes.y_ticks, figra_scene::TickSpec::None));
    }

    #[test]
    fn dsl_omits_all_text_labels_by_default_until_opted_in() {
        let bare = "size 400 300\nrange x -2..2 y -1..4\nf(x) = x^2 on -2..2";
        let bare_scene = compile_dsl(bare).unwrap();
        let mut bare_sess = SceneSession::new(CompiledScene::compile(bare_scene).unwrap());
        let bare_dl = bare_sess.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            !bare_dl
                .items
                .iter()
                .any(|it| matches!(it, figra_core::DisplayItem::MathLabel { .. })),
            "DSL without explicit label/x/y/origin/ticks must emit zero MathLabel items"
        );

        let opted = "size 400 300\nrange x -2..2 y -1..4\naxes grid=true x=\"x\" y=\"y\" ticks=auto\nf(x) = x^2 on -2..2, label=\"y=x^2\"";
        let opted_scene = compile_dsl(opted).unwrap();
        let mut opted_sess = SceneSession::new(CompiledScene::compile(opted_scene).unwrap());
        let opted_dl = opted_sess.render(&HeuristicLabelMeasurer).unwrap();
        let texts: Vec<&str> = opted_dl
            .items
            .iter()
            .filter_map(|it| match it {
                figra_core::DisplayItem::MathLabel { latex, .. } => Some(latex.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"x"));
        assert!(texts.contains(&"y"));
        assert!(texts.contains(&"y=x^2"));
        assert!(texts.len() > 3);
    }

    #[test]
    fn compiles_polar_axes_pi_ticks_and_pi_step_ticks() {
        let trig_dsl = r#"
            size 540 340
            range x -2*pi..2*pi y -1.4..1.4
            axes grid=true x="x" y="y" origin="O" xticks=pi yticks=step(0.5)
            f(x) = sin(x), color=primary_curve, label="y=\sin x"
        "#;
        let trig_scene = compile_dsl(trig_dsl).expect("trig DSL with xticks=pi compiles");
        let axes = trig_scene.axes.as_ref().expect("axes enabled");
        assert!(matches!(axes.x_ticks, figra_scene::TickSpec::Pi));
        let mut s1 = SceneSession::new(CompiledScene::compile(trig_scene).unwrap());
        let dl1 = s1.render(&HeuristicLabelMeasurer).unwrap();
        let tick_labels: Vec<&str> = dl1
            .items
            .iter()
            .filter_map(|it| match it {
                figra_core::DisplayItem::MathLabel {
                    source: None,
                    latex,
                    ..
                } => Some(latex.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            tick_labels.iter().any(|t| t.contains("\\pi")),
            "expected pi tick labels, got {tick_labels:?}"
        );

        let step_pi_dsl = r#"
            range x 0..2*pi y -1.3..1.3
            axes grid=true x="x" y="y" xticks=step(pi/2)
            f(x) = cos(x)
        "#;
        let step_scene = compile_dsl(step_pi_dsl).expect("xticks=step(pi/2) compiles");
        let mut s_step = SceneSession::new(CompiledScene::compile(step_scene).unwrap());
        let dl_step = s_step.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl_step.items.iter().any(|it| matches!(
            it,
            figra_core::DisplayItem::MathLabel { source: None, latex, .. } if latex == "\\frac{\\pi}{2}"
        )));

        let polar_dsl = r#"
            size 480 480
            range x -2.2..2.2 y -2.2..2.2 aspect=lock
            axes polar x="x" y="y" origin="O"
            polar r(theta) = 1 + cos(theta) on 0..2*pi, color=primary_curve
        "#;
        let polar_scene = compile_dsl(polar_dsl).expect("axes polar compiles");
        assert_eq!(
            polar_scene.axes.as_ref().unwrap().mode,
            figra_scene::AxesMode::Polar
        );
        let mut s2 = SceneSession::new(CompiledScene::compile(polar_scene).unwrap());
        let dl2 = s2.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl2.items.iter().any(|it| matches!(
            it,
            figra_core::DisplayItem::Path {
                source: None,
                commands,
                ..
            } if commands.iter().any(|c| matches!(c, figra_core::PathCommand::Close))
        )));
    }

    #[test]
    fn phase2_plane_geometry_conics_drops_inline_and_anonymous_dsl() {
        let dsl = r#"
            size 540 380
            range auto aspect=lock
            axes grid=true x="x" y="y" origin="O"
            point O = (0, 0), label="O", pos=sw
            point A = (0, 0)
            point B = (4, 0), label="B", pos=se, radius=5.0
            point C = (1.5, 3.0), label="C", pos=n, drops=xy, drop_dash=dotted
            point G = centroid(A, B, C), label="G"
            point I = incenter(A, B, C), label="I"
            point H = orthocenter(A, B, C)
            point M = lerp(A, B, 0.5)
            point P = polar(O, 1.5, pi/4)
            point Cr = reflect(C, (0, 0)..(4, 0))
            point Brot = rotate(B, O, pi/6)
            circle inc = incircle(A, B, C), color=secondary_curve
            circle diam = diameter(A, B), dash=dashed, color=auxiliary
            circle (2, 1), 0.5
            ellipse E = ((1, 1), 2.2, 1.2), rot=pi/8, fill=shaded_fill, fill_opacity=0.12
            arc a1 = (O, 1.0, 0..pi/3), arrow=true, fill=accent, fill_opacity=0.2, label="\\theta"
            arc ((0, 0), 0.7, 0, pi/2)
            segment A -- B, ticks=2, parallel=1
            segment (0, 0) -- (2, 1), dash=dashed
            angle (B, A, C), marks=2, radius=20
            right_angle (C, M, B), size=13
            asymptote x = 4.5, color=auxiliary
            brace (A, B), side=right, offset=10, label="4"
            label at G "G"
            f(x) = x^2 - 1 on -2..3
            g(x) = x + 1 on -2..3
            point I2 = intersect(f, g, nearest(2, 3)), color=accent, label="I_2"
        "#;
        let scene = compile_dsl(dsl).expect("Phase 2 DSL compiles");
        let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
        let rep = session
            .render_with_quality(&HeuristicLabelMeasurer)
            .unwrap();
        assert_ne!(
            rep.quality.status,
            figra_core::QualityStatus::Fail,
            "Phase 2 DSL should not fail audit: {:?}",
            rep.quality
        );

        let dsl3 = r#"
            axes off
            camera auto yaw=-52 pitch=24 proj=persp(10) axes=true
            point3d A = (0, 0, 0), label="A"
            point3d B = (2, 0, 0), label="B"
            point3d C = (1, 1.6, 0), label="C"
            point3d S = (1, 0.5, 2.2), label="S"
            solid pyr = pyramid(base=[A, B, C], apex=S), fill=primary_curve, fill_opacity=0.22
            solid prism1 = prism(base=[A, B, C], extrude=(0, 0, 1.0)), fill=secondary_curve, fill_opacity=0.14
            solid tet = polyhedron(verts=[A, B, C, S], faces=[[0,1,2],[0,1,3],[1,2,3],[2,0,3]]), color=accent
        "#;
        let scene3 = compile_dsl(dsl3).expect("3D point-referenced solid DSL compiles");
        let mut s3 = SceneSession::new(CompiledScene::compile(scene3).unwrap());
        let r3 = s3.render_with_quality(&HeuristicLabelMeasurer).unwrap();
        assert_eq!(
            r3.quality.status,
            figra_core::QualityStatus::Pass,
            "{:?}",
            r3.quality
        );

        // Numeric `drops=4` on point returns an explicit error
        let bad_drop = compile_dsl("point P = (1, 1), drops=4");
        assert!(bad_drop.is_err(), "point drops=4 should be rejected");

        // Phase 2 review regressions:
        // 1) Forward-declared `_anon_1` does not collide with anonymous segment before it
        let reserved_ok = compile_dsl("segment (0, 0) -- (2, 1)\npoint _anon_1 = (1, 1)")
            .expect("pre-reserved user _anon_1 compiles without collision");
        assert_eq!(reserved_ok.nodes[1].id.0, "_anon_1");
        assert_ne!(reserved_ok.nodes[0].id.0, "_anon_1");

        // 2) `segment A -- B, arrow=true` sets arrow_end = true
        let seg_arrow =
            compile_dsl("point A = (0, 0)\npoint B = (2, 1)\nsegment s = A -- B, arrow=true")
                .unwrap();
        assert!(matches!(
            seg_arrow.nodes[2].kind,
            figra_scene::NodeKind::Segment {
                arrow_end: true,
                ..
            }
        ));

        // 3) Default point radius matches PointStyle::default() (3.8)
        let pt_default = compile_dsl("point P = (1, 1)").unwrap();
        match &pt_default.nodes[0].kind {
            figra_scene::NodeKind::Point { style, .. } => {
                assert!((style.radius_px - 3.8).abs() < 1e-12);
            }
            other => panic!("expected point, got {other:?}"),
        }

        // 4) Explicit label named `at` still compiles cleanly
        let lbl_at = compile_dsl("point P = (1, 1)\nlabel at at P \"P\"").unwrap();
        assert_eq!(lbl_at.nodes[1].id.0, "at");

        // 5) Non-positive arc radius is rejected at compile/validate time
        assert!(compile_dsl("arc ((0, 0), 0, 0..pi/2)").is_err());
        assert!(compile_dsl("arc ((0, 0), -1, 0..pi/2)").is_err());

        // 6) Non-point3d vertex in solid3d prism/pyramid is rejected at compile time
        assert!(
            compile_dsl("point A = (0,0)\npoint B = (1,0)\npoint C = (0,1)\nsolid s = prism(base=[A, B, C], extrude=(0,0,1))").is_err()
        );
    }

    #[test]
    fn phase3_normal_riemann_vector_field_callout_and_right_angle3d_dsl() {
        let dsl2 = r#"
            size 540 360
            range x -0.5..3.4 y -0.5..4.5 aspect=lock
            axes grid=true x="x" y="y" origin="O" ticks=auto
            f(x) = 0.35*x^2 + 0.6 on 0..3.2, color=primary_curve
            point P = on(f, 1.5), color=accent, label="P", pos=nw
            riemann of f on 0..3, n=6, mode=trapezoid, fill=shaded_fill, fill_opacity=0.22
            tangent of f at P, span=local(0.7, 0.7), color=accent
            normal of f at P, span=local(0.6, 0.6), color=secondary_curve
            callout at P "f'(1.5)", pos=ne, offset=26, color=accent
        "#;
        let scene2 = compile_dsl(dsl2).expect("Phase 3 calculus DSL compiles");
        assert!(scene2.nodes.iter().any(|n| matches!(
            n.kind,
            figra_scene::NodeKind::TangentLine { normal: true, .. }
        )));
        assert!(scene2.nodes.iter().any(|n| matches!(
            n.kind,
            figra_scene::NodeKind::RiemannSum {
                n: 6,
                mode: figra_scene::RiemannMode::Trapezoid,
                ..
            }
        )));
        assert!(scene2.nodes.iter().any(|n| matches!(
            n.kind,
            figra_scene::NodeKind::Label {
                callout: Some(_),
                ..
            }
        )));

        let dsl_vf = r#"
            range x -3..3 y -3..3 aspect=lock
            axes grid=false
            vector_field (-y, x), grid=9x9, normalize=true, scale=0.7, arrow=5.5, color=auxiliary
        "#;
        let scene_vf = compile_dsl(dsl_vf).expect("vector_field DSL compiles");
        assert!(matches!(
            scene_vf.nodes[0].kind,
            figra_scene::NodeKind::VectorField {
                grid_x: 9,
                grid_y: 9,
                normalize: true,
                ..
            }
        ));

        let dsl3 = r#"
            axes off
            camera auto yaw=-55 pitch=24
            point3d A = (0, 0, 0)
            point3d B = (2, 0, 0)
            point3d C = (0, 2, 0)
            point3d S = (0, 0, 2)
            solid tet = polyhedron(verts=[A, B, C, S], faces=[[0,1,2],[0,1,3],[1,2,3],[2,0,3]])
            right_angle3d (S, A, B), color=accent, fill=accent, fill_opacity=0.2, hidden_dash=dashed
        "#;
        let scene3 = compile_dsl(dsl3).expect("right_angle3d DSL compiles");
        assert!(
            scene3
                .nodes
                .iter()
                .any(|n| matches!(n.kind, figra_scene::NodeKind::RightAngle3d { .. }))
        );

        // Non-point3d node inside right_angle3d fails at validate/compile time
        assert!(
            compile_dsl(
                "point A = (0,0)\npoint B = (1,0)\npoint C = (0,1)\nright_angle3d (A, B, C)"
            )
            .is_err()
        );

        // `tangent of of f at 0` keeps explicit ID `"of"` referencing curve `f`
        let tan_of =
            compile_dsl("f(x) = x^2\ntangent of of f at 0").expect("tangent ID `of` works");
        assert!(tan_of.nodes.iter().any(|n| {
            n.id.0 == "of"
                && matches!(
                    &n.kind,
                    figra_scene::NodeKind::TangentLine { curve, .. } if curve.0 == "f"
                )
        }));

        // `riemann R of P on 0..1` rejects non-function target at compile/validate time
        assert!(compile_dsl("point P = (0, 0)\nriemann R of P on 0..1").is_err());
    }

    #[test]
    fn resource_limits_reject_pathological_dsl_with_resource_limit_code() {
        // 1. Oversized DSL input (> 64 KiB)
        let huge_dsl = "point P = (0, 0)\n".repeat(5_000);
        let r_bytes = compile_dsl_with_diagnostics(&huge_dsl);
        assert!(!r_bytes.ok);
        assert_eq!(r_bytes.errors[0].code, "E_RESOURCE_LIMIT");

        // 2. Too many lines (> 512)
        let many_lines = "\n".repeat(MAX_DSL_LINES + 5);
        let r_lines = compile_dsl_with_diagnostics(&many_lines);
        assert!(!r_lines.ok);
        assert_eq!(r_lines.errors[0].code, "E_RESOURCE_LIMIT");

        // 3. Too many statements (> 256)
        let many_stmts: String = (0..=MAX_DSL_STATEMENTS)
            .map(|i| format!("point p{i} = (0, 0)\n"))
            .collect();
        let r_stmts = compile_dsl_with_diagnostics(&many_stmts);
        assert!(!r_stmts.ok);
        assert_eq!(r_stmts.errors[0].code, "E_RESOURCE_LIMIT");

        // 4. Deep brace nesting (> 16)
        let deep_braces = format!("{}{}", "{".repeat(20), "}".repeat(20));
        let r_braces = compile_dsl_with_diagnostics(&deep_braces);
        assert!(!r_braces.ok);
        assert_eq!(r_braces.errors[0].code, "E_RESOURCE_LIMIT");

        // 5. Exponential `\sqrt[5]{...}` expression bomb via DSL
        let mut bomb = "x".to_owned();
        for _ in 0..24 {
            bomb = format!(r"\sqrt[5]{{{bomb}}}");
        }
        let r_bomb = compile_dsl_with_diagnostics(&format!("f(x) = {bomb}"));
        assert!(!r_bomb.ok);
        assert!(r_bomb.errors.iter().any(|e| e.code == "E_RESOURCE_LIMIT"));

        // 6. Oversized canvas via `size` and cumulative 3D surface overload
        let r_size = compile_dsl_with_diagnostics("size 10000 10000\nf(x) = x");
        assert!(!r_size.ok);
        assert!(r_size.errors.iter().any(|e| e.code == "E_RESOURCE_LIMIT"));

        let r_3d_ok = compile_dsl_with_diagnostics(
            "axes off\ncamera auto\nsurface3d s1: z = x + y on x=-1..1, y=-1..1, grid=64x64\nsurface3d s2: z = x - y on x=-1..1, y=-1..1, grid=64x64",
        );
        assert!(
            r_3d_ok.ok,
            "two 64x64 surfaces clamp to 48x48 (9216 tris <= 12000)"
        );

        let r_3d = compile_dsl_with_diagnostics(
            "axes off\ncamera auto\nsurface3d s1: z = x + y on x=-1..1, y=-1..1, grid=64x64\nsurface3d s2: z = x - y on x=-1..1, y=-1..1, grid=64x64\nsurface3d s3: z = x * y on x=-1..1, y=-1..1, grid=64x64",
        );
        assert!(!r_3d.ok);
        assert!(r_3d.errors.iter().any(|e| e.code == "E_RESOURCE_LIMIT"));

        // 7. Over-limit expression inside `axes` (step and explicit ticks) -> E_RESOURCE_LIMIT
        let over_tokens = vec!["1"; 600].join("+");
        let r_axis_step =
            compile_dsl_with_diagnostics(&format!("axes xticks=step({over_tokens})\nf(x) = x"));
        assert!(!r_axis_step.ok);
        assert!(
            r_axis_step
                .errors
                .iter()
                .any(|e| e.code == "E_RESOURCE_LIMIT"),
            "expected E_RESOURCE_LIMIT for axes step expr, got {:?}",
            r_axis_step.errors
        );

        let r_axis_explicit =
            compile_dsl_with_diagnostics(&format!("axes xticks=({over_tokens}:\"a\")\nf(x) = x"));
        assert!(!r_axis_explicit.ok);
        assert!(
            r_axis_explicit
                .errors
                .iter()
                .any(|e| e.code == "E_RESOURCE_LIMIT"),
            "expected E_RESOURCE_LIMIT for explicit axes tick expr, got {:?}",
            r_axis_explicit.errors
        );
    }

    #[test]
    fn compact_v02_dsl_shorthands_and_auto_3d_defaults() {
        // 1. Axes presets (`xy`, `ticks`, `nogrid`, `numberline xy`, explicit override wins)
        let ax_xy = compile_dsl("axes xy ticks\ny = x^2").unwrap();
        let axes = ax_xy.axes.as_ref().unwrap();
        assert_eq!(axes.x_label.as_deref(), Some("x"));
        assert_eq!(axes.y_label.as_deref(), Some("y"));
        assert_eq!(axes.origin_label.as_deref(), Some("O"));
        assert!(matches!(axes.x_ticks, figra_scene::TickSpec::Auto));
        assert!(matches!(axes.y_ticks, figra_scene::TickSpec::Auto));

        let ax_nogrid = compile_dsl("axes xy nogrid noticks noarrows x=\"t\"\ny = x").unwrap();
        let ng = ax_nogrid.axes.as_ref().unwrap();
        assert!(!ng.grid);
        assert!(!ng.arrows);
        assert_eq!(ng.x_label.as_deref(), Some("t"));
        assert_eq!(ng.y_label.as_deref(), Some("y"));
        assert_eq!(ng.origin_label.as_deref(), Some("O"));

        let ax_nl = compile_dsl("axes numberline xy\ninterval [0..2]").unwrap();
        let nl = ax_nl.axes.as_ref().unwrap();
        assert_eq!(nl.x_label.as_deref(), Some("x"));
        assert_eq!(nl.y_label, None);
        assert_eq!(nl.origin_label.as_deref(), Some("0"));

        // 2. Range `x=... y=... lock`, bare style flags, short attr keys, color aliases, bare label, symmetric span
        let compact_valid = r#"
            size 540 360
            range x=-2..2 y=auto lock
            axes xy ticks
            f(x) = x^2 on -2..2, c=primary, w=2.2, op=0.9, "y=x^2"
            y = x + 1 on -2..2, c=secondary, dashed, "line"
            area of f on 0..1.5, f=shaded, fop=0.25, "A"
            point P = (1, 1), c=accent, hollow, "P", pos=ne
            point Q = (0, 0), nomarker, interactive
            tangent of f at P, span=0.7, c=aux
            normal of f at P, span=local(0.6), c=text
            tangent of f at 1.0, span=inf, dotted
            segment (0, 0) -- (1, 1), arrow, c=bg
            region x >= 0, y >= 0, x + y <= 2, f=shaded, fop=0.2
            band y in 0.2..0.8, dashed
            interval (-inf..1.5), level=0.6
            slope_field dy/dx = y - x, grid=8x8
            implicit x^2 + y^2 = 1, dashed
            polar r(theta) = 1 + cos(theta) on 0..2*pi
            polar_area of r on 0..pi/2, f=shaded, fop=0.2
            vector (1, 1), c=accent
            pmf [(0, 0.3), (1, 0.7)]
            cdf [(0, 0.3), (1, 1.0)] on -0.5..1.5
        "#;
        let s2d = compile_dsl(compact_valid).expect("compact 2D shorthands compile cleanly");
        assert!(s2d.viewport.aspect_lock);
        assert!(!s2d.viewport.auto_x && s2d.viewport.auto_y);
        assert_eq!(s2d.nodes.len(), 19);
        let mut sess2d = SceneSession::new(CompiledScene::compile(s2d).unwrap());
        let dl2d = sess2d.render(&HeuristicLabelMeasurer).unwrap();
        assert!(!dl2d.items.is_empty());

        // Anonymous scan_arrow and slice
        let anon_calc = r#"
            range auto
            f(x) = x^2 on 0..2
            area D between 4 and f on 0..2, f=shaded
            slice of f on 0.4..0.7
            scan_arrow in D, dir=vertical, at=1.0
            polar r(theta) = 2 on 0..pi/2
            polar_slice of r on 0.2..0.4
        "#;
        let sc = compile_dsl(anon_calc).unwrap();
        let mut sess_calc = SceneSession::new(CompiledScene::compile(sc).unwrap());
        assert!(
            !sess_calc
                .render(&HeuristicLabelMeasurer)
                .unwrap()
                .items
                .is_empty()
        );

        // Unknown bare flag after attrs emits structured E_UNKNOWN_OPTION with suggestion
        let bad_flag = compile_dsl_with_diagnostics("y = x, c=primary, dashd");
        assert!(!bad_flag.ok);
        let opt_err = bad_flag
            .errors
            .iter()
            .find(|e| e.code == "E_UNKNOWN_OPTION")
            .expect("expected E_UNKNOWN_OPTION for typo bare flag");
        assert!(opt_err.suggestions.contains(&"dashed".to_owned()));

        // 3. 3D auto-defaults: omit both `axes off` and `camera`, symmetric surface3d bounds, anonymous projection/revolve/solid/segment3d/polygon3d/vector3d
        let auto_3d = r#"
            surface3d z = x^2 + y^2 on -1.2..1.2, grid=10x10, "z=x^2+y^2"
            point3d A = (0, 0, 0), "O"
            point3d B = (1, 0, 0)
            point3d C = (0, 1, 0)
            segment3d A -- B, dashed
            polygon3d (A, B, C), f=accent, fop=0.2
            vector3d (0, 0, 1.2)
            solid box((0, 0, 0), (0.5, 0.5, 0.5))
        "#;
        let s3d = compile_dsl(auto_3d).expect("auto 3D scene compiles cleanly");
        assert!(s3d.axes.is_none(), "3D scene must auto-disable 2D axes");
        let cam = s3d
            .camera3d
            .as_ref()
            .expect("3D scene must auto-enable camera");
        assert!(cam.auto_fit && cam.show_axes);
        let mut sess3d = SceneSession::new(CompiledScene::compile(s3d).unwrap());
        let dl3d = sess3d.render(&HeuristicLabelMeasurer).unwrap();
        assert!(!dl3d.items.is_empty());

        // Named surface3d + anonymous projection3d & revolve3d + compact camera bare tokens
        let rev_3d = r#"
            camera auto yaw=-48 pitch=22 ortho noaxes
            revolve3d sqrt(x) on 0..4 around x, nocaps, nowireframe
            surface3d par: z = x^2 + y^2 on -1..1
            projection3d of par onto xy, drops=4
        "#;
        let s3d_opts = compile_dsl(rev_3d).unwrap();
        let cam_opts = s3d_opts.camera3d.as_ref().unwrap();
        assert!(!cam_opts.show_axes);
        assert!(matches!(
            cam_opts.projection,
            figra_scene::Projection3D::Orthographic
        ));
        let mut sess3d_opts = SceneSession::new(CompiledScene::compile(s3d_opts).unwrap());
        assert!(
            !sess3d_opts
                .render(&HeuristicLabelMeasurer)
                .unwrap()
                .items
                .is_empty()
        );

        // Explicit `axes on` keeps 2D axes even when 3D nodes are present
        let explicit_axes_3d = compile_dsl("axes on\npoint3d A = (1, 1, 1)").unwrap();
        assert!(explicit_axes_3d.axes.is_some());

        // Regression 1: surface3d parameter name `w` (or `rot`) in `on u=0..1, w=0..2` must not collide with `w=` width attr
        let surf_w =
            compile_dsl("surface3d S(u,w) = (u, w, u+w) on u=0..1, w=0..2, w=1.5").unwrap();
        assert_eq!(surf_w.nodes.len(), 1);
        assert_eq!(surf_w.nodes[0].id.0, "S");
        match &surf_w.nodes[0].kind {
            figra_scene::NodeKind::Surface3d { def, stroke, .. } => {
                assert!((stroke.width - 1.5).abs() < 1e-6);
                match def {
                    figra_scene::Surface3dDef::Parametric { v_var, v_range, .. } => {
                        assert_eq!(v_var.as_deref(), Some("w"));
                        assert_eq!(
                            *v_range,
                            [
                                figra_scene::ExprOrNum::Num(0.0),
                                figra_scene::ExprOrNum::Num(2.0),
                            ]
                        );
                    }
                    _ => panic!("expected parametric surface3d"),
                }
            }
            _ => panic!("expected surface3d node"),
        }

        // Regression 2: hybrid 2D+3D without `range`/`camera` keeps 2D auto-framing enabled
        let hybrid = compile_dsl("f(x) = x on 100..110\npoint3d P = (0, 0, 0)").unwrap();
        assert!(hybrid.viewport.auto_x && hybrid.viewport.auto_y);
        assert!(hybrid.camera3d.is_some());
        let mut sess_hybrid = SceneSession::new(CompiledScene::compile(hybrid).unwrap());
        let rep_hybrid = sess_hybrid
            .render_with_quality(&HeuristicLabelMeasurer)
            .unwrap();
        assert_ne!(
            rep_hybrid.quality.status,
            figra_core::QualityStatus::Fail,
            "{:?}",
            rep_hybrid.quality
        );

        // Regression 3: explicit `between` ID before `of` preserves ID `"between"`
        let slice_between = compile_dsl("f(x) = x\nslice between of f on 0..1").unwrap();
        assert_eq!(slice_between.nodes[1].id.0, "between");
        let polar_slice_between =
            compile_dsl("polar r(t) = 1 on 0..2*pi\npolar_slice between of r on 0..1").unwrap();
        assert_eq!(polar_slice_between.nodes[1].id.0, "between");

        // Regression 4: inclined plane slider max (0.68) stays within y-range (-0.5..3.6)
        let fbd = compile_dsl(
            "range x -0.5..4.8 y -0.5..3.6 aspect=lock\naxes off\nparam ang = 0.52 in 0.25..0.68 step 0.02\npoint A = (0, 0), marker=none\npoint B = (4.2, 0), marker=none\npoint C = (4.2, 4.2*tan(ang)), marker=none\npolygon wedge = (A, B, C), color=axis",
        )
        .unwrap();
        let mut sess_fbd = SceneSession::new(CompiledScene::compile(fbd).unwrap());
        sess_fbd
            .set_param(&figra_scene::NodeId("ang".to_owned()), 0.68)
            .unwrap();
        let rep_fbd = sess_fbd
            .render_with_quality(&HeuristicLabelMeasurer)
            .unwrap();
        assert_ne!(
            rep_fbd.quality.status,
            figra_core::QualityStatus::Fail,
            "{:?}",
            rep_fbd.quality
        );
    }

    #[test]
    fn v03_semilog_markers_data_series_and_physics_sugar_compile_and_render() {
        let dsl = r#"
            range x=0.01..1000 y=auto
            axes semilogx x="\\omega" y="|H|" ticks=auto
            f(x) = -10*log10(1 + x^2) on 0.01..1000, "Bode"
            point P = (1, -3.01), marker=cross, c=accent, "P"
            point Q = (10, -20.04), otimes, c=secondary, "Q"
            scatter [(0.1, -0.04, 0.5), (1, -3.0, 0.8), (10, -20.0, 1.2)], square, c=primary
            polyline [(0.01, 0), (1, 0), (1000, -60)], dashed, c=aux
        "#;
        let scene = compile_dsl(dsl).expect("v0.3 semilog + data_series compiles");
        let axes = scene.axes.as_ref().unwrap();
        assert_eq!(axes.x_scale, figra_scene::AxisScale::Log10);
        assert_eq!(axes.y_scale, figra_scene::AxisScale::Linear);
        let mut sess = SceneSession::new(CompiledScene::compile(scene).unwrap());
        let rep = sess.render_with_quality(&HeuristicLabelMeasurer).unwrap();
        assert_ne!(rep.quality.status, figra_core::QualityStatus::Fail);

        let phys = r#"
            range x=-0.4..4.0 y=-0.4..2.0 lock
            axes off
            param dx = 0.3 in -0.5..0.5 step 0.05
            ground (-0.1, 0) -- (3.6, 0), n=8
            point Wall = (0, 0.6), nomarker
            point Mass = (1.8 + dx, 0.6), nomarker
            spring sp = Wall -- Mass, coils=6, amp=0.16, c=primary
        "#;
        let phys_scene = compile_dsl(phys).expect("spring + ground compile");
        let mut phys_sess = SceneSession::new(CompiledScene::compile(phys_scene).unwrap());
        let dl1 = phys_sess.render(&HeuristicLabelMeasurer).unwrap();
        phys_sess
            .set_param(&figra_scene::NodeId("dx".to_owned()), -0.4)
            .unwrap();
        let dl2 = phys_sess.render(&HeuristicLabelMeasurer).unwrap();
        assert_ne!(
            dl1.items, dl2.items,
            "param-driven spring must update on slider change"
        );
    }

    #[test]
    fn v03_codex_review_regressions() {
        // 1. P1: loglog bounded domain [0, 100] clamped to explicit range x=1..100 must not underflow y_range
        let loglog_scene =
            compile_dsl("range x=1..100 y=auto\naxes loglog\nf(x) = x on 0..100").unwrap();
        let mut sess1 = SceneSession::new(CompiledScene::compile(loglog_scene).unwrap());
        let dl1 = sess1.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl1.world_y_range[0] > 0.0 && dl1.world_y_range[1] >= 100.0);

        // 2. P2: semilogy large-scale curve f(x) = 1000000*x must auto-frame ~1e6..1e7 instead of [0.1, 100]
        let semilogy_scene =
            compile_dsl("range x=1..10 y=auto\naxes semilogy\nf(x) = 1000000*x").unwrap();
        let mut sess2 = SceneSession::new(CompiledScene::compile(semilogy_scene).unwrap());
        let dl2 = sess2.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl2.world_y_range[0] >= 1e5 && dl2.world_y_range[1] >= 1e7);

        // 3. P2: out-of-domain point on log10 axis must not emit NaN PointMarker into DisplayList
        let ood_pt_scene =
            compile_dsl("range x=1..100 y=0..4\naxes semilogx\npoint P = (0, 2), cross").unwrap();
        let mut sess3 = SceneSession::new(CompiledScene::compile(ood_pt_scene).unwrap());
        let dl3 = sess3.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            !dl3.items
                .iter()
                .any(|it| matches!(it, figra_core::DisplayItem::PointMarker { .. })),
            "out-of-domain log10 point must not emit PointMarker"
        );

        // 4. P2: drops=xy on semilogx drops horizontally to drawn y-axis while explicit foot(Wc, y_axis) stays at x=0
        let bode_drops = compile_dsl(
            "range x=0.01..1000 y=-65..8\naxes semilogx\npoint Wc = (1, -3.01), drops=xy\npoint Fy = foot(Wc, y_axis), nomarker",
        )
        .unwrap();
        let mut sess4 = SceneSession::new(CompiledScene::compile(bode_drops).unwrap());
        let dl4 = sess4.render(&HeuristicLabelMeasurer).unwrap();
        let drop_paths = dl4
            .items
            .iter()
            .filter(|it| matches!(it, figra_core::DisplayItem::Path { source: Some(s), .. } if s.0.starts_with("_drop_")))
            .count();
        assert_eq!(
            drop_paths, 2,
            "both x and y drops must emit finite segments"
        );
        let fy = sess4
            .evaluated_point(&figra_scene::NodeId("Fy".to_owned()))
            .unwrap();
        assert!(fy.x.abs() < 1e-12, "explicit foot(Wc, y_axis) stays at x=0");

        // 5. P2: draggable free point updates both spring and ground geometry
        let drag_phys = compile_dsl(
            "range x=-1..4 y=-1..3 lock\naxes off\npoint A = (0, 0), interactive\npoint B = (2, 0)\nspring sp = A -- B\nground g = A -- B, n=4",
        )
        .unwrap();
        let mut sess5 = SceneSession::new(CompiledScene::compile(drag_phys).unwrap());
        let before = sess5.render(&HeuristicLabelMeasurer).unwrap();
        sess5
            .set_free_point(
                &figra_scene::NodeId("A".to_owned()),
                figra_scene::WorldPoint::new(0.4, 0.5),
            )
            .unwrap();
        let after = sess5.render(&HeuristicLabelMeasurer).unwrap();
        assert_ne!(before.items, after.items);

        // 6. P2: scatter ..., interactive is rejected at validation
        let bad_scatter = compile_dsl("scatter S = [(1, 2)], interactive");
        assert!(bad_scatter.is_err());

        // 7. P2: out-of-plot-rect DataSeries markers are clipped alongside lines
        let clipped_scatter =
            compile_dsl("range x=1..10 y=0..5\naxes semilogx\nscatter S = [(0.9, 3), (2, 4)]")
                .unwrap();
        let mut sess7 = SceneSession::new(CompiledScene::compile(clipped_scatter).unwrap());
        let dl7 = sess7.render(&HeuristicLabelMeasurer).unwrap();
        let marker_count = dl7
            .items
            .iter()
            .filter(|it| matches!(it, figra_core::DisplayItem::PointMarker { .. }))
            .count();
        assert_eq!(marker_count, 1, "only in-plot marker (2, 4) should emit");

        // 8. P2: auto y-framing ignores DataSeries points outside log10 x domain
        let ood_scatter = compile_dsl(
            "range x=1..100 y=auto\naxes semilogx\nscatter [(0, 1000000), (1, 1), (10, 2)]",
        )
        .unwrap();
        let mut sess8 = SceneSession::new(CompiledScene::compile(ood_scatter).unwrap());
        let dl8 = sess8.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            dl8.world_y_range[1] < 10.0,
            "out-of-domain point must not inflate y_range: {:?}",
            dl8.world_y_range
        );
    }

    #[test]
    fn teaching_step_directives_visibility_and_diagnostics() {
        let dsl = r#"
            range x -3..3 y -2..4
            step 1 "Draw base parabola" focus=f
            step 2 "Highlight point & drops" focus=[P]
            step 3 "Tangent line", focus=T
            param k = 1 in 0..5 step 0.2, step=2
            f(x) = k*x^2, step=1
            point P = (1, k), drops=xy, step=2, hidden
            tangent T of f at P, step=3, visible=false
        "#;
        let scene = compile_dsl(dsl).expect("teaching step DSL compiles cleanly");
        assert_eq!(scene.steps.len(), 3);
        assert_eq!(scene.steps[0].title.as_deref(), Some("Draw base parabola"));
        assert_eq!(scene.steps[0].focus, vec![figra_scene::NodeId("f".into())]);
        assert_eq!(scene.steps[1].focus, vec![figra_scene::NodeId("P".into())]);
        assert_eq!(scene.steps[2].focus, vec![figra_scene::NodeId("T".into())]);

        let p = scene.nodes.iter().find(|n| n.id.0 == "P").unwrap();
        assert!(!p.visible);
        assert_eq!(p.step, Some(2));
        // Drop segments inherit P's visible and step
        let drops: Vec<_> = scene
            .nodes
            .iter()
            .filter(|n| n.id.0.starts_with("_drop_"))
            .collect();
        assert!(!drops.is_empty());
        assert!(drops.iter().all(|d| !d.visible && d.step == Some(2)));

        let t = scene.nodes.iter().find(|n| n.id.0 == "T").unwrap();
        assert!(!t.visible);
        assert_eq!(t.step, Some(3));

        // Invalid step 0 & duplicate step 1 report structured errors
        let rep0 = compile_dsl_with_diagnostics("f(x) = x, step=0");
        assert!(!rep0.ok);
        assert_eq!(rep0.errors[0].code, "E_INVALID_VALUE");

        let rep_dup = compile_dsl_with_diagnostics("step 1 \"A\"\nstep 1 \"B\"\nf(x) = x");
        assert!(!rep_dup.ok);
        assert!(rep_dup.errors.iter().any(|e| e.code == "E_DUPLICATE_STEP"));

        // Function literally named `step` parses as function_plot, not a step directive
        let fn_step = compile_dsl("step (x) = x\nstep2(x) = 2*x").unwrap();
        assert!(fn_step.steps.is_empty());
        assert_eq!(fn_step.nodes[0].id.0, "step");

        // Unknown node in `step` focus reports the step directive line and node hint
        let rep_focus = compile_dsl_with_diagnostics("f(x) = x\nstep 1 \"Intro\" focus=Missng");
        assert!(!rep_focus.ok);
        assert_eq!(rep_focus.errors[0].code, "E_UNKNOWN_NODE");
        assert_eq!(rep_focus.errors[0].line, 2);
        assert_eq!(
            rep_focus.errors[0].hint.as_deref(),
            Some("declare node `Missng` in this diagram")
        );
    }

    #[test]
    fn multiframe_step_lifetimes_and_overrides_parse_and_validate() {
        let dsl = r#"
            range auto
            param a = 1 in -3..3
            param b = 0 in -2..2
            step 1 "a < 0" set a=-1, b=pi/2 focus=f range x=-2..2 y=-1..4
            step 2 "a = 0" focus=[f, P] set(a=0, b=1) camera(yaw=-30, pitch=20, zoom=1.2)
            step 3 set a=1 b=2 "a > 0" range x -4..4 y -2..6 camera yaw=-45 pitch=25
            f(x) = a*x^2 + b, step=1..2
            point P = (0, b), only=2
            point Q = (1, a), step=..2
            point R = (2, a), step=2..
        "#;
        let scene = compile_dsl(dsl).expect("multiframe DSL compiles cleanly");
        assert_eq!(scene.steps.len(), 3);

        let s1 = &scene.steps[0];
        assert_eq!(s1.title.as_deref(), Some("a < 0"));
        assert_eq!(s1.params.len(), 2);
        assert_eq!(s1.params[0].param.0, "a");
        assert!((s1.params[0].value - (-1.0)).abs() < 1e-9);
        assert!((s1.params[1].value - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert_eq!(s1.focus, vec![figra_scene::NodeId("f".into())]);
        let r1 = s1.range.as_ref().unwrap();
        assert_eq!(r1.x_range, Some([-2.0, 2.0]));
        assert_eq!(r1.y_range, Some([-1.0, 4.0]));

        let s2 = &scene.steps[1];
        assert_eq!(s2.params[0].value, 0.0);
        assert_eq!(s2.params[1].value, 1.0);
        let c2 = s2.camera.as_ref().unwrap();
        assert_eq!(c2.yaw_deg, Some(-30.0));
        assert_eq!(c2.pitch_deg, Some(20.0));
        assert_eq!(c2.zoom, Some(1.2));

        let s3 = &scene.steps[2];
        assert_eq!(s3.title.as_deref(), Some("a > 0"));
        assert_eq!(s3.params.len(), 2);
        assert_eq!(s3.params[1].value, 2.0);
        assert_eq!(s3.range.as_ref().unwrap().x_range, Some([-4.0, 4.0]));
        assert_eq!(s3.camera.as_ref().unwrap().pitch_deg, Some(25.0));

        let f = scene.nodes.iter().find(|n| n.id.0 == "f").unwrap();
        assert_eq!(f.step, Some(1));
        assert_eq!(f.step_end, Some(2));
        let p = scene.nodes.iter().find(|n| n.id.0 == "P").unwrap();
        assert_eq!(p.step, Some(2));
        assert_eq!(p.step_end, Some(2));
        let q = scene.nodes.iter().find(|n| n.id.0 == "Q").unwrap();
        assert_eq!(q.step, None);
        assert_eq!(q.step_end, Some(2));
        let r = scene.nodes.iter().find(|n| n.id.0 == "R").unwrap();
        assert_eq!(r.step, Some(2));
        assert_eq!(r.step_end, None);

        // Diagnostics: conflicting step+only, inverted step range, unknown param in set
        let rep_conflict = compile_dsl_with_diagnostics("f(x) = x, step=1, only=2");
        assert!(!rep_conflict.ok);
        assert_eq!(rep_conflict.errors[0].code, "E_DSL_SYNTAX");

        let rep_inverted = compile_dsl_with_diagnostics("f(x) = x, step=3..1");
        assert!(!rep_inverted.ok);
        assert_eq!(rep_inverted.errors[0].code, "E_INVALID_VALUE");

        let rep_bad_param = compile_dsl_with_diagnostics("f(x) = x\nstep 1 set f=2");
        assert!(!rep_bad_param.ok);
        assert_eq!(rep_bad_param.errors[0].code, "E_VALIDATION");
        assert_eq!(rep_bad_param.errors[0].line, 2);

        // Node IDs matching clause keywords (`camera`, `set`, `range`) stay intact in focus=
        let focus_kw_dsl =
            "point camera = (1, 1)\npoint A = (0, 0)\nstep 1 \"Focus\" focus=A,camera";
        let focus_kw_scene = compile_dsl(focus_kw_dsl).expect("focus=A,camera must parse");
        assert_eq!(
            focus_kw_scene.steps[0].focus,
            vec![
                figra_scene::NodeId("A".into()),
                figra_scene::NodeId("camera".into()),
            ]
        );
    }

    #[test]
    fn multi_discipline_ode_contour_spline_and_domain_sugar_compile_and_render() {
        let ode_contour_dsl = r#"
            range x=-3..3 y=-3..3 lock
            axes xy
            param r0 = 1.5 in 0.5..2.5 step 0.1
            ode traj: (-y, x) from (r0, 0) on -pi..pi, steps=180, arrow, c=primary
            contour pot: x^2 + y^2, levels=[1, 2.25, 4], grid=40x40, c=aux
            contour pot2: x^2 + y^2 levels=1..4, n=3, dashed, c=secondary
        "#;
        let scene = compile_dsl(ode_contour_dsl).expect("ode + contour DSL compiles");
        let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
        let dl1 = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            dl1.items
                .iter()
                .any(|it| matches!(it, figra_core::DisplayItem::ArrowHead { .. }))
        );
        let path_count = dl1
            .items
            .iter()
            .filter(|it| matches!(it, figra_core::DisplayItem::Path { .. }))
            .count();
        assert!(path_count >= 5);

        session
            .set_param(&figra_scene::NodeId::new("r0"), 2.2)
            .unwrap();
        let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
        assert_ne!(dl1.items, dl2.items, "param r0 must update ODE trajectory");

        let spline_bar_dsl = r#"
            range x=0..6 y=0..6
            axes xy
            bar hist = [(1, 1.5), (2, 3.2), (3, 4.1), (4, 2.8)], f=primary, fop=0.25
            bar hist2 = [(5, 1.0)], bw=0.5, c=accent
            spline sp = [(0.5, 1.0), (1.5, 2.8), (2.5, 3.9), (3.5, 4.3), (4.5, 4.4)], c=accent
            spline blob = [(1.2, 1.0), (1.8, 1.6), (1.2, 2.2), (0.6, 1.6)], closed, f=shaded, fop=0.2
        "#;
        let sb_scene = compile_dsl(spline_bar_dsl).expect("spline + bar DSL compiles");
        let mut sb_session = SceneSession::new(CompiledScene::compile(sb_scene).unwrap());
        let sb_dl = sb_session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            sb_dl
                .items
                .iter()
                .any(|it| matches!(it, figra_core::DisplayItem::Fill { .. }))
        );

        let phys_dsl = r#"
            range x=-1..6 y=-1..5 lock
            axes off
            param h = 2.0 in 1.0..3.0 step 0.1
            battery V = (0, 0) -- (0, 3), "V_0", pos=w
            resistor R = (0, 3) -- (4, 3), n=6, "R", pos=n
            capacitor C = (4, 3) -- (4, 0), "C", pos=e
            segment (4, 0) -- (0, 0)
            lens L1 = (2, -0.5) -- (2, h), mode=convex, c=primary, "L_1"
            lens L2 = (4.8, -0.5) -- (4.8, 1.5), mode=concave, c=secondary
        "#;
        let phys_scene = compile_dsl(phys_dsl).expect("circuit + lens DSL compiles");
        let mut phys_session = SceneSession::new(CompiledScene::compile(phys_scene).unwrap());
        let pdl1 = phys_session.render(&HeuristicLabelMeasurer).unwrap();
        phys_session
            .set_param(&figra_scene::NodeId::new("h"), 2.8)
            .unwrap();
        let pdl2 = phys_session.render(&HeuristicLabelMeasurer).unwrap();
        assert_ne!(pdl1.items, pdl2.items, "param h must update convex lens");
    }

    #[test]
    fn high_school_geometry_aux_and_physics_sugar_compile_and_render() {
        let aux_dsl = r#"
            range auto lock
            axes off
            step 1 "Base triangle" focus=A,B,C
            step 2 "Auxiliary constructions" focus=H,M,D,E
            point A = (0, 0), "A", pos=sw, step=1
            point B = (4, 0), "B", pos=se, step=1
            point C = (1.5, 3), "C", pos=n, step=1
            segment A -- B, step=1
            segment B -- C, step=1
            segment C -- A, step=1
            altitude H = from C to A -- B, "H", pos=s, step=2
            median M = from C to A -- B, ticks=1, "M", pos=s, step=2
            bisector D = of (A, C, B), marks=1, radius=24, "D", pos=s, step=2
            perp_bisector PM = of A -- B, "M_2", pos=s, step=2
            extend E = C -- M by 1, "E", pos=s, step=2
            segment A -- E, dashed, c=secondary, step=2
        "#;
        let scene = compile_dsl(aux_dsl).expect("2D geometry aux DSL compiles");
        let d_node = scene.nodes.iter().find(|n| n.id.0 == "D").unwrap();
        if let figra_scene::NodeKind::Point { style, .. } = &d_node.kind {
            assert!(
                style.radius_px < 10.0,
                "bisector arc radius=24 must not bloat point D dot radius: {}",
                style.radius_px
            );
        } else {
            panic!("expected Point node for bisector D");
        }
        // Verify step=2 propagates to all helper segments and right-angle marks
        let h_nodes: Vec<_> = scene.nodes.iter().filter(|n| n.step == Some(2)).collect();
        assert!(h_nodes.len() >= 10);
        let mut session = SceneSession::new(CompiledScene::compile(scene).unwrap());
        session.set_active_step(Some(1), true).unwrap();
        let dl1 = session.render(&HeuristicLabelMeasurer).unwrap();
        session.set_active_step(Some(2), true).unwrap();
        let dl2 = session.render(&HeuristicLabelMeasurer).unwrap();
        assert!(dl2.items.len() > dl1.items.len());

        let tangent_dsl = r#"
            range x=-2..6 y=-3..3 lock
            axes off
            param px = 4.5 in 2.5..5.5 step 0.2
            point O = (0, 0), "O"
            circle C = (O, 1.5), c=primary
            point P = (px, 0.5), c=accent, "P"
            point T1 = tangent_pt(P, C, 1), c=secondary, "T_1"
            point T2 = tangent_pt(P, C, -1), c=secondary, "T_2"
            point D = bisector((0, 2), O, (2, 0)), c=accent, "D"
            segment P -- T1
            segment P -- T2
        "#;
        let t_scene =
            compile_dsl(tangent_dsl).expect("tangent_pt & bisector point constructors compile");
        let mut t_session = SceneSession::new(CompiledScene::compile(t_scene).unwrap());
        let td1 = t_session.render(&HeuristicLabelMeasurer).unwrap();
        t_session
            .set_param(&figra_scene::NodeId::new("px"), 3.0)
            .unwrap();
        let td2 = t_session.render(&HeuristicLabelMeasurer).unwrap();
        assert_ne!(td1.items, td2.items);

        let aux3d_dsl = r#"
            camera auto yaw=-55 pitch=22
            point3d A = (0, 0, 0), "A"
            point3d B = (2, 0, 0), "B"
            point3d C = (1, 2, 0), "C"
            point3d S = (0.8, 0.7, 2.2), "S"
            solid pyr = pyramid(base=[A, B, C], apex=S), f=primary, fop=0.18, hidden_dash=dashed
            altitude3d H = from S to (A, B, C), "H", pos=s, step=1
        "#;
        let scene3d = compile_dsl(aux3d_dsl).expect("altitude3d DSL compiles");
        let mut s3d = SceneSession::new(CompiledScene::compile(scene3d).unwrap());
        let dl3d = s3d.render(&HeuristicLabelMeasurer).unwrap();
        assert!(!dl3d.items.is_empty());

        let phys_hs = r#"
            range x=-1..5 y=-1..4 lock
            axes off
            mag_field B = (0, 0)..(3, 2.5), grid=4x3, mode=in, c=aux
            mag_field Bout = (3.2, 0)..(4.5, 2.5), grid=2x3, mode=out, c=secondary
            pulley P = (1.5, 3.2), radius=0.35, c=axis
        "#;
        let phys_scene = compile_dsl(phys_hs).expect("mag_field and pulley DSL compile");
        let mut ps = SceneSession::new(CompiledScene::compile(phys_scene).unwrap());
        let pdl = ps.render(&HeuristicLabelMeasurer).unwrap();
        assert!(
            pdl.items
                .iter()
                .any(|it| matches!(it, figra_core::DisplayItem::PointMarker { .. }))
        );

        let err = compile_dsl("f(x) = x, mode=bogus")
            .expect_err("mode= must be rejected outside riemann/lens/mag_field");
        assert!(err.message.contains("mode"), "unexpected error: {err}");
    }

    #[test]
    fn parses_area_slice_polar_area_and_polar_slice_forms_and_defaults() {
        use figra_scene::{
            ColorRole, ColorSpec, CurveBound, DashPattern, ExprOrNum, NodeId, NodeKind, PolarBound,
            ScalarRef,
        };

        let dsl = r#"
            range auto
            f(x) = x^2 on 0..2
            g(x) = 2*x on 0..2
            area A_of of f on 0..1
            area A_bt between g and f on 0..2
            slice S_of of f on 0.2..0.4
            slice S_bt between g and f on 0.5..0.7, color=primary, width=2.5
            slice S_ov between g and 0.5 on 0.8..1.0, color=primary, border=secondary, width=2.5, border_width=3.2, border_dash=dashed
            polar r1(theta) = 1 + cos(theta) on 0..pi
            polar r2(theta) = 0.5 on 0..pi
            polar_area PA_of of r1 on 0..pi/2
            polar_area PA_bt between r1 and 0.25 on 0..pi/2
            polar_area PA_expr between 1 + 0.5*cos(theta) and r2 on 0..pi/2
            polar_slice PS_of of r1 on 0.1..0.3
            polar_slice PS_bt between r1 and r2 on 0.3..0.5, color=primary, width=2.0
            polar_slice PS_ov between r1 and 0.2 on 0.5..0.7, color=primary, border=secondary, width=2.0, border_width=2.8, border_dash=dotted
        "#;
        let scene = compile_dsl(dsl).expect("all area/slice/polar forms compile");
        let by_id = |id: &str| {
            scene
                .nodes
                .iter()
                .find(|n| n.id.0 == id)
                .unwrap_or_else(|| panic!("missing node {id}"))
        };

        // area of: default fill ShadedFill @ 0.25, no stroke, flat_rect = false, lower = 0.0
        match &by_id("A_of").kind {
            NodeKind::AreaBetween {
                upper,
                lower,
                x_range,
                style,
                stroke,
                flat_rect,
            } => {
                assert_eq!(*upper, CurveBound::Curve(NodeId("f".to_owned())));
                assert_eq!(*lower, CurveBound::Const(ExprOrNum::Num(0.0)));
                assert_eq!(*x_range, [ScalarRef::Num(0.0), ScalarRef::Num(1.0)]);
                assert_eq!(style.color, ColorSpec::Role(ColorRole::ShadedFill));
                assert!((style.opacity - 0.25).abs() < 1e-9);
                assert!(stroke.is_none());
                assert!(!flat_rect);
            }
            other => panic!("expected AreaBetween for A_of, got {other:?}"),
        }

        // area between
        match &by_id("A_bt").kind {
            NodeKind::AreaBetween {
                upper,
                lower,
                stroke,
                flat_rect,
                ..
            } => {
                assert_eq!(*upper, CurveBound::Curve(NodeId("g".to_owned())));
                assert_eq!(*lower, CurveBound::Curve(NodeId("f".to_owned())));
                assert!(stroke.is_none());
                assert!(!flat_rect);
            }
            other => panic!("expected AreaBetween for A_bt, got {other:?}"),
        }

        // slice of: default fill Accent @ 0.35, border defaults (Accent, 1.4, Solid, 1.0), flat_rect = true
        match &by_id("S_of").kind {
            NodeKind::AreaBetween {
                upper,
                lower,
                style,
                stroke,
                flat_rect,
                ..
            } => {
                assert_eq!(*upper, CurveBound::Curve(NodeId("f".to_owned())));
                assert_eq!(*lower, CurveBound::Const(ExprOrNum::Num(0.0)));
                assert_eq!(style.color, ColorSpec::Role(ColorRole::Accent));
                assert!((style.opacity - 0.35).abs() < 1e-9);
                let st = stroke.as_ref().expect("slice must have border stroke");
                assert_eq!(st.color, ColorSpec::Role(ColorRole::Accent));
                assert!((st.width - 1.4).abs() < 1e-9);
                assert_eq!(st.dash, DashPattern::Solid);
                assert!((st.opacity - 1.0).abs() < 1e-9);
                assert!(*flat_rect);
            }
            other => panic!("expected AreaBetween for S_of, got {other:?}"),
        }

        // slice border fallback to color/width when border/border_width omitted
        match &by_id("S_bt").kind {
            NodeKind::AreaBetween { stroke, .. } => {
                let st = stroke.as_ref().expect("slice stroke");
                assert_eq!(st.color, ColorSpec::Role(ColorRole::PrimaryCurve));
                assert!((st.width - 2.5).abs() < 1e-9);
                assert_eq!(st.dash, DashPattern::Solid);
            }
            other => panic!("expected AreaBetween for S_bt, got {other:?}"),
        }

        // slice border precedence: border > color, border_width > width, border_dash applied
        match &by_id("S_ov").kind {
            NodeKind::AreaBetween { lower, stroke, .. } => {
                assert_eq!(*lower, CurveBound::Const(ExprOrNum::Num(0.5)));
                let st = stroke.as_ref().expect("slice stroke");
                assert_eq!(st.color, ColorSpec::Role(ColorRole::SecondaryCurve));
                assert!((st.width - 3.2).abs() < 1e-9);
                assert_eq!(st.dash, DashPattern::Dashed);
                assert!((st.opacity - 1.0).abs() < 1e-9);
            }
            other => panic!("expected AreaBetween for S_ov, got {other:?}"),
        }

        // polar_area of: default fill ShadedFill @ 0.25, stroke None, r_inner = 0.0
        match &by_id("PA_of").kind {
            NodeKind::PolarArea {
                r_outer,
                r_inner,
                style,
                stroke,
                ..
            } => {
                assert_eq!(*r_outer, PolarBound::Curve(NodeId("r1".to_owned())));
                assert_eq!(*r_inner, PolarBound::Const(ExprOrNum::Num(0.0)));
                assert_eq!(style.color, ColorSpec::Role(ColorRole::ShadedFill));
                assert!((style.opacity - 0.25).abs() < 1e-9);
                assert!(stroke.is_none());
            }
            other => panic!("expected PolarArea for PA_of, got {other:?}"),
        }

        // polar_area between curve and finite numeric const
        match &by_id("PA_bt").kind {
            NodeKind::PolarArea {
                r_outer, r_inner, ..
            } => {
                assert_eq!(*r_outer, PolarBound::Curve(NodeId("r1".to_owned())));
                assert_eq!(*r_inner, PolarBound::Const(ExprOrNum::Num(0.25)));
            }
            other => panic!("expected PolarArea for PA_bt, got {other:?}"),
        }

        // polar_area with expression bound
        match &by_id("PA_expr").kind {
            NodeKind::PolarArea {
                r_outer, r_inner, ..
            } => {
                assert_eq!(*r_outer, PolarBound::Expr("1 + 0.5*cos(theta)".to_owned()));
                assert_eq!(*r_inner, PolarBound::Curve(NodeId("r2".to_owned())));
            }
            other => panic!("expected PolarArea for PA_expr, got {other:?}"),
        }

        // polar_slice of: default fill Accent @ 0.35, default border stroke
        match &by_id("PS_of").kind {
            NodeKind::PolarArea {
                r_outer,
                r_inner,
                style,
                stroke,
                ..
            } => {
                assert_eq!(*r_outer, PolarBound::Curve(NodeId("r1".to_owned())));
                assert_eq!(*r_inner, PolarBound::Const(ExprOrNum::Num(0.0)));
                assert_eq!(style.color, ColorSpec::Role(ColorRole::Accent));
                assert!((style.opacity - 0.35).abs() < 1e-9);
                let st = stroke.as_ref().expect("polar_slice stroke");
                assert_eq!(st.color, ColorSpec::Role(ColorRole::Accent));
                assert!((st.width - 1.4).abs() < 1e-9);
                assert_eq!(st.dash, DashPattern::Solid);
                assert!((st.opacity - 1.0).abs() < 1e-9);
            }
            other => panic!("expected PolarArea for PS_of, got {other:?}"),
        }

        // polar_slice border fallback to color/width
        match &by_id("PS_bt").kind {
            NodeKind::PolarArea {
                r_outer,
                r_inner,
                stroke,
                ..
            } => {
                assert_eq!(*r_outer, PolarBound::Curve(NodeId("r1".to_owned())));
                assert_eq!(*r_inner, PolarBound::Curve(NodeId("r2".to_owned())));
                let st = stroke.as_ref().expect("polar_slice stroke");
                assert_eq!(st.color, ColorSpec::Role(ColorRole::PrimaryCurve));
                assert!((st.width - 2.0).abs() < 1e-9);
                assert_eq!(st.dash, DashPattern::Solid);
            }
            other => panic!("expected PolarArea for PS_bt, got {other:?}"),
        }

        // polar_slice border precedence: border > color, border_width > width, border_dash applied
        match &by_id("PS_ov").kind {
            NodeKind::PolarArea {
                r_inner, stroke, ..
            } => {
                assert_eq!(*r_inner, PolarBound::Const(ExprOrNum::Num(0.2)));
                let st = stroke.as_ref().expect("polar_slice stroke");
                assert_eq!(st.color, ColorSpec::Role(ColorRole::SecondaryCurve));
                assert!((st.width - 2.8).abs() < 1e-9);
                assert_eq!(st.dash, DashPattern::Dotted);
                assert!((st.opacity - 1.0).abs() < 1e-9);
            }
            other => panic!("expected PolarArea for PS_ov, got {other:?}"),
        }
    }

    #[test]
    fn preserves_exact_errors_for_area_slice_polar_area_and_polar_slice() {
        // Exact fallback error strings (order of `between` vs `of` differs between area and slice)
        let fallback_cases = [
            (
                "area foo",
                "expected `area [<id>] between <upper> and <lower> on <lo>..<hi>` or `area [<id>] of <curve> on <lo>..<hi>`",
            ),
            (
                "polar_area foo",
                "expected `polar_area [<id>] between <outer> and <inner> on <lo>..<hi>` or `polar_area [<id>] of <curve> on <lo>..<hi>`",
            ),
            (
                "slice foo",
                "expected `slice [<id>] of <curve> on a..b` or `slice [<id>] between <u> and <l> on a..b`",
            ),
            (
                "polar_slice foo",
                "expected `polar_slice [<id>] of <curve> on a..b` or `polar_slice [<id>] between <o> and <i> on a..b`",
            ),
        ];
        for (input, expected_msg) in fallback_cases {
            let err = compile_dsl(input).expect_err("expected fallback parse error");
            assert_eq!(err.message, expected_msg, "input: {input}");
        }

        // Invalid ranges for all four keywords
        let range_cases = [
            (
                "f(x) = x\narea of f on bad",
                "invalid range `bad` in `area`",
            ),
            (
                "f(x) = x\nslice of f on bad",
                "invalid range `bad` in `slice`",
            ),
            (
                "polar r(theta) = 1 on 0..pi\npolar_area of r on bad",
                "invalid range `bad` in `polar_area`",
            ),
            (
                "polar r(theta) = 1 on 0..pi\npolar_slice of r on bad",
                "invalid range `bad` in `polar_slice`",
            ),
        ];
        for (input, expected_msg) in range_cases {
            let err = compile_dsl(input).expect_err("expected invalid range error");
            assert_eq!(err.message, expected_msg, "input: {input}");
        }

        // Missing `and <lower>` vs `and <inner>` noun preservation
        let missing_and_cases = [
            (
                "f(x) = x\narea between f on 0..1",
                "expected `and <lower>` in `area`",
            ),
            (
                "f(x) = x\nslice between f on 0..1",
                "expected `and <lower>` in `slice`",
            ),
            (
                "polar r(theta) = 1 on 0..pi\npolar_area between r on 0..1",
                "expected `and <inner>` in `polar_area`",
            ),
            (
                "polar r(theta) = 1 on 0..pi\npolar_slice between r on 0..1",
                "expected `and <inner>` in `polar_slice`",
            ),
        ];
        for (input, expected_msg) in missing_and_cases {
            let err = compile_dsl(input).expect_err("expected missing `and` error");
            assert_eq!(err.message, expected_msg, "input: {input}");
        }

        // Non-finite `inf` in polar bound must not be treated as PolarBound::Const(Num(inf))
        let inf_scene = compile_dsl("polar_area of inf on 0..1");
        if let Ok(scene) = inf_scene {
            assert!(matches!(
                scene.nodes[0].kind,
                figra_scene::NodeKind::PolarArea {
                    r_outer: figra_scene::PolarBound::Expr(ref s),
                    ..
                } if s == "inf"
            ));
        }
    }
}
