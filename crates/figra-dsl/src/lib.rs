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
}
