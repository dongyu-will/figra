#![forbid(unsafe_code)]

use figra_core::{
    CompiledScene, HeuristicLabelMeasurer, QualityReport, QualityStatus, SceneSession,
};
use figra_dsl::{DslCompileReport, compile_dsl_with_diagnostics};
use figra_scene::{Scene, ThemeMode};
use figra_svg::{LabelVisibility, SvgOptions, render_display_list_svg};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct RenderSvgResult {
    pub svg: String,
    pub quality: QualityReport,
    pub self_correction_prompt: Option<String>,
}

pub fn render_source_to_svg(
    source: &str,
    is_json: bool,
    theme: Option<ThemeMode>,
    svg_options: &SvgOptions,
) -> Result<RenderSvgResult, String> {
    let scene = if is_json {
        Scene::from_json_str(source).map_err(|e| format!("invalid scene JSON: {e}"))?
    } else {
        let compile = compile_dsl_with_diagnostics(source);
        if !compile.ok {
            return Err(format_compile_correction_prompt(&compile));
        }
        compile.scene.expect("ok compile has scene")
    };

    let compiled =
        CompiledScene::compile(scene).map_err(|e| format!("scene compilation failed: {e}"))?;
    let mut session = SceneSession::new(compiled);
    if let Some(t) = theme {
        session.set_theme(t);
    }
    let (include_axis_labels, include_node_labels) = match svg_options.labels {
        LabelVisibility::All => (true, true),
        LabelVisibility::Axes => (true, false),
        LabelVisibility::None => (false, false),
    };
    let res = session
        .render_with_quality_for_labels(
            &HeuristicLabelMeasurer,
            include_axis_labels,
            include_node_labels,
        )
        .map_err(|e| format!("render failed: {e}"))?;
    let svg = render_display_list_svg(&res.display_list, svg_options);
    let self_correction_prompt = (res.quality.status == QualityStatus::Fail)
        .then(|| format_quality_correction_prompt(&res.quality));
    Ok(RenderSvgResult {
        svg,
        quality: res.quality,
        self_correction_prompt,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalItemReport {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub compile_ok: bool,
    pub runtime_ok: bool,
    pub quality_status: Option<QualityStatus>,
    pub compile: DslCompileReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<QualityReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_correction_prompt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalSummary {
    pub total: usize,
    pub compile_ok: usize,
    pub compile_fail: usize,
    pub runtime_err: usize,
    pub quality_pass: usize,
    pub quality_warn: usize,
    pub quality_fail: usize,
    pub top_compile_errors: Vec<(String, usize)>,
    pub top_quality_issues: Vec<(String, usize)>,
}

#[derive(Debug, Deserialize)]
struct InputRow {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    question_id: Option<String>,
    #[serde(default)]
    subject: Option<String>,
    dsl: String,
}

pub fn evaluate_dsl_item(id: &str, subject: Option<String>, dsl: &str) -> EvalItemReport {
    let compile = compile_dsl_with_diagnostics(dsl);
    if !compile.ok {
        let prompt = format_compile_correction_prompt(&compile);
        return EvalItemReport {
            id: id.to_owned(),
            subject,
            compile_ok: false,
            runtime_ok: false,
            quality_status: None,
            compile,
            quality: None,
            runtime_error: None,
            self_correction_prompt: Some(prompt),
        };
    }

    let scene = compile.scene.clone().expect("ok compile has scene");
    match CompiledScene::compile(scene) {
        Ok(compiled) => {
            let mut session = SceneSession::new(compiled);
            match session.render_with_quality(&HeuristicLabelMeasurer) {
                Ok(res) => {
                    let status = res.quality.status;
                    let prompt = (status == QualityStatus::Fail)
                        .then(|| format_quality_correction_prompt(&res.quality));
                    EvalItemReport {
                        id: id.to_owned(),
                        subject,
                        compile_ok: true,
                        runtime_ok: true,
                        quality_status: Some(status),
                        compile,
                        quality: Some(res.quality),
                        runtime_error: None,
                        self_correction_prompt: prompt,
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    EvalItemReport {
                        id: id.to_owned(),
                        subject,
                        compile_ok: true,
                        runtime_ok: false,
                        quality_status: None,
                        compile,
                        quality: None,
                        runtime_error: Some(msg.clone()),
                        self_correction_prompt: Some(format!(
                            "Figra runtime evaluation error: {msg}. Adjust expressions or domain bounds."
                        )),
                    }
                }
            }
        }
        Err(e) => {
            let msg = e.to_string();
            EvalItemReport {
                id: id.to_owned(),
                subject,
                compile_ok: true,
                runtime_ok: false,
                quality_status: None,
                compile,
                quality: None,
                runtime_error: Some(msg.clone()),
                self_correction_prompt: Some(format!(
                    "Figra scene compilation error: {msg}. Fix referenced nodes or expressions."
                )),
            }
        }
    }
}

pub fn evaluate_jsonl(input: &str) -> Result<(Vec<EvalItemReport>, EvalSummary), String> {
    let mut reports = Vec::new();
    let mut compile_err_counts: HashMap<String, usize> = HashMap::new();
    let mut quality_issue_counts: HashMap<String, usize> = HashMap::new();

    for (idx, raw) in input.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let row: InputRow = serde_json::from_str(trimmed)
            .map_err(|e| format!("invalid JSONL at line {}: {e}", idx + 1))?;
        let item_id = row
            .id
            .or(row.question_id)
            .unwrap_or_else(|| format!("line_{}", idx + 1));
        let report = evaluate_dsl_item(&item_id, row.subject, &row.dsl);

        for err in &report.compile.errors {
            *compile_err_counts.entry(err.code.clone()).or_insert(0) += 1;
        }
        if let Some(q) = &report.quality {
            for issue in &q.issues {
                *quality_issue_counts.entry(issue.code.clone()).or_insert(0) += 1;
            }
        }
        reports.push(report);
    }

    let total = reports.len();
    let compile_ok = reports.iter().filter(|r| r.compile_ok).count();
    let compile_fail = total - compile_ok;
    let runtime_err = reports
        .iter()
        .filter(|r| r.compile_ok && !r.runtime_ok)
        .count();
    let quality_pass = reports
        .iter()
        .filter(|r| r.quality_status == Some(QualityStatus::Pass))
        .count();
    let quality_warn = reports
        .iter()
        .filter(|r| r.quality_status == Some(QualityStatus::Warn))
        .count();
    let quality_fail = reports
        .iter()
        .filter(|r| r.quality_status == Some(QualityStatus::Fail))
        .count();

    let mut top_compile_errors: Vec<(String, usize)> = compile_err_counts.into_iter().collect();
    top_compile_errors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut top_quality_issues: Vec<(String, usize)> = quality_issue_counts.into_iter().collect();
    top_quality_issues.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    Ok((
        reports,
        EvalSummary {
            total,
            compile_ok,
            compile_fail,
            runtime_err,
            quality_pass,
            quality_warn,
            quality_fail,
            top_compile_errors,
            top_quality_issues,
        },
    ))
}

fn format_compile_correction_prompt(compile: &DslCompileReport) -> String {
    let mut lines = vec!["Fix the following Figra DSL compilation errors:".to_owned()];
    for err in &compile.errors {
        let mut s = format!("- line {} [{}]: {}", err.line, err.code, err.message);
        if let Some(h) = &err.hint {
            s.push_str(&format!(" (hint: {h})"));
        }
        if !err.suggestions.is_empty() {
            s.push_str(&format!(" [did you mean: {}]", err.suggestions.join(", ")));
        }
        lines.push(s);
    }
    lines.join("\n")
}

fn format_quality_correction_prompt(q: &QualityReport) -> String {
    let mut lines = vec!["Fix the following Figra diagram quality audit failures:".to_owned()];
    for issue in &q.issues {
        let mut s = format!("- [{}] {}", issue.code, issue.message);
        if let Some(sug) = &issue.suggestion {
            s.push_str(&format!(" (fix: {sug})"));
        }
        lines.push(s);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_suite_16_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/math_suite_16.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("math_suite_16.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 16);
        for r in &reports {
            assert!(
                r.compile_ok && r.runtime_ok,
                "item {} failed compile/runtime: compile={:?}, runtime={:?}",
                r.id,
                r.compile.errors,
                r.runtime_error
            );
            assert_ne!(
                r.quality_status,
                Some(QualityStatus::Fail),
                "item {} failed quality audit: {:?}",
                r.id,
                r.quality
            );
        }
        assert_eq!(summary.compile_fail, 0);
        assert_eq!(summary.runtime_err, 0);
        assert_eq!(summary.quality_fail, 0);
        assert_eq!(summary.quality_pass, 16);
    }

    #[test]
    fn geometry_teaching_10_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/geometry_teaching_10.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("geometry_teaching_10.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 10);
        for r in &reports {
            assert!(
                r.compile_ok && r.runtime_ok,
                "item {} failed compile/runtime: compile={:?}, runtime={:?}",
                r.id,
                r.compile.errors,
                r.runtime_error
            );
            assert_ne!(
                r.quality_status,
                Some(QualityStatus::Fail),
                "item {} failed quality audit: {:?}",
                r.id,
                r.quality
            );
        }
        assert_eq!(summary.compile_fail, 0);
        assert_eq!(summary.runtime_err, 0);
        assert_eq!(summary.quality_fail, 0);
        assert_eq!(summary.quality_pass, 10);
    }

    #[test]
    fn calculus_26_benchmark_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/calculus_26.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("calculus_26.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 26);
        for r in &reports {
            assert!(
                r.compile_ok && r.runtime_ok,
                "item {} failed compile/runtime: compile={:?}, runtime={:?}",
                r.id,
                r.compile.errors,
                r.runtime_error
            );
            assert_eq!(
                r.quality_status,
                Some(QualityStatus::Pass),
                "item {} did not pass cleanly: {:?}",
                r.id,
                r.quality
            );
        }
        assert_eq!(summary.compile_fail, 0);
        assert_eq!(summary.runtime_err, 0);
        assert_eq!(summary.quality_fail, 0);
        assert_eq!(summary.quality_pass, 26);
    }

    #[test]
    fn llm_quirks_and_self_correction_diagnostics_work() {
        let messy_llm_dsl = r#"
            size 540 360
            range x -pi..pi y auto
            axes grid=true x="x" y="y"
            f(x) = e^{-x}\sin x + \frac{1}{2}x**2 - |x|, color=primary_curve
            g(x) = \sqrt{1 + x²}, color=secondary_curve
            point P = (0, 0), color=accent, label="O"
        "#;
        let ok_rep = evaluate_dsl_item("messy_ok", None, messy_llm_dsl);
        assert!(ok_rep.compile_ok, "{:?}", ok_rep.compile.errors);
        assert!(ok_rep.runtime_ok, "{:?}", ok_rep.runtime_error);
        assert_eq!(ok_rep.quality_status, Some(QualityStatus::Pass));
        assert!(ok_rep.self_correction_prompt.is_none());

        let broken_dsl = r#"
            size 540 360
            point Alpha = (0, 0), color=primry_curve
            segmnt s = Alph -- Beta
        "#;
        let bad_rep = evaluate_dsl_item("broken", None, broken_dsl);
        assert!(!bad_rep.compile_ok);
        let prompt = bad_rep.self_correction_prompt.expect("has prompt");
        assert!(prompt.contains("E_INVALID_COLOR"));
        assert!(prompt.contains("primary_curve"));
        assert!(prompt.contains("E_UNKNOWN_KEYWORD"));
        assert!(prompt.contains("segment"));
    }

    #[test]
    fn render_source_to_svg_handles_dsl_json_options_and_benchmarks() {
        let dsl =
            "size 480 320\nrange auto\nf(x) = x^2 on -2..2, color=primary_curve, label=\"y=x^2\"";
        let dark_opts = SvgOptions {
            background: false,
            include_xml_header: true,
            title: Some("Quadratic".to_owned()),
            ..Default::default()
        };
        let rendered = render_source_to_svg(dsl, false, Some(ThemeMode::Dark), &dark_opts)
            .expect("DSL render succeeds");
        assert!(rendered.svg.starts_with("<?xml version=\"1.0\""));
        assert!(rendered.svg.contains("<title>Quadratic</title>"));
        assert!(!rendered.svg.contains("<rect x=\"0\" y=\"0\""));
        assert_eq!(rendered.quality.status, QualityStatus::Pass);
        assert!(rendered.self_correction_prompt.is_none());

        let json_path = format!(
            "{}/../../fixtures/golden/01_extrema_tangent.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let json_raw = std::fs::read_to_string(&json_path).unwrap();
        let json_rendered =
            render_source_to_svg(&json_raw, true, None, &SvgOptions::default()).unwrap();
        assert!(json_rendered.svg.starts_with("<svg "));
        assert!(json_rendered.svg.ends_with("</svg>"));

        let err = render_source_to_svg("segmnt a = A -- B", false, None, &SvgOptions::default())
            .unwrap_err();
        assert!(err.contains("E_UNKNOWN_KEYWORD"));

        for bench in [
            "calculus_26.jsonl",
            "math_suite_16.jsonl",
            "geometry_teaching_10.jsonl",
        ] {
            let path = format!(
                "{}/../../fixtures/benchmark/{bench}",
                env!("CARGO_MANIFEST_DIR")
            );
            let raw = std::fs::read_to_string(path).unwrap();
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                let row: InputRow = serde_json::from_str(line).unwrap();
                let res =
                    render_source_to_svg(&row.dsl, false, None, &SvgOptions::default()).unwrap();
                assert!(res.svg.starts_with("<svg "));
                assert!(res.svg.ends_with("</svg>"));
                assert!(!res.svg.contains("NaN"));
                assert!(!res.svg.contains("Infinity"));
                assert_ne!(res.quality.status, QualityStatus::Fail);
            }
        }
    }

    #[test]
    fn render_source_to_svg_respects_label_visibility_in_strict_quality_audit() {
        let overlap_scene = r#"{
            "viewport": { "width": 400, "height": 300, "x_range": [-2, 2], "y_range": [-2, 2] },
            "axes": { "grid": true },
            "nodes": [
                { "id": "f", "kind": "function_plot", "expr": "x", "domain": [-2, 2] },
                {
                    "id": "L1",
                    "kind": "label",
                    "anchor": { "world": { "x": 0, "y": 0 } },
                    "latex": "AlphaLabelLong",
                    "placement": { "fixed": { "dx_px": 0, "dy_px": 0 } }
                },
                {
                    "id": "L2",
                    "kind": "label",
                    "anchor": { "world": { "x": 0, "y": 0 } },
                    "latex": "BetaLabelLong",
                    "placement": { "fixed": { "dx_px": 2, "dy_px": 2 } }
                }
            ]
        }"#;
        let strict_all =
            render_source_to_svg(overlap_scene, true, None, &SvgOptions::default()).unwrap();
        assert_eq!(strict_all.quality.status, QualityStatus::Fail);

        let strict_none = render_source_to_svg(
            overlap_scene,
            true,
            None,
            &SvgOptions {
                labels: LabelVisibility::None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(strict_none.quality.status, QualityStatus::Pass);
        assert!(!strict_none.svg.contains("<text "));
    }
}
