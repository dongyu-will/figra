#![forbid(unsafe_code)]
#![allow(clippy::result_large_err)]

pub mod error;
pub mod parser;

pub use error::{DslCompileReport, DslError};
pub use figra_scene::Scene;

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
}
