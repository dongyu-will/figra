#![forbid(unsafe_code)]

pub mod semantic;

use figra_core::{
    CompiledScene, HeuristicLabelMeasurer, QualityIssue, QualityMetrics, QualityReport,
    QualityStatus, SceneSession, StepFrameRender,
};
use figra_dsl::{DslCompileReport, compile_dsl_with_diagnostics};
use figra_scene::{Scene, ThemeMode};
use figra_svg::{
    LabelVisibility, StoryboardFrame, StoryboardOptions, SvgOptions, render_display_list_svg,
    render_storyboard_svg,
};
pub use semantic::{
    SemanticCheck, SemanticCheckFailure, SemanticReport, evaluate_semantic_checks,
    format_semantic_correction_prompt,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepQualitySummary {
    pub step: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub quality: QualityReport,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RenderTarget {
    #[default]
    Final,
    Step(u32),
    Storyboard {
        steps: Option<Vec<u32>>,
        columns: Option<usize>,
    },
}

#[derive(Debug, Clone)]
pub struct RenderSvgResult {
    pub svg: String,
    pub quality: QualityReport,
    pub self_correction_prompt: Option<String>,
    pub frame_count: usize,
    pub step_qualities: Option<Vec<StepQualitySummary>>,
}

pub fn render_source_to_svg(
    source: &str,
    is_json: bool,
    theme: Option<ThemeMode>,
    svg_options: &SvgOptions,
) -> Result<RenderSvgResult, String> {
    render_source_to_svg_with_target(source, is_json, theme, svg_options, &RenderTarget::Final)
}

fn compile_source_to_session(
    source: &str,
    is_json: bool,
    theme: Option<ThemeMode>,
) -> Result<SceneSession, String> {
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
    Ok(session)
}

fn label_flags(vis: LabelVisibility) -> (bool, bool) {
    match vis {
        LabelVisibility::All => (true, true),
        LabelVisibility::Axes => (true, false),
        LabelVisibility::None => (false, false),
    }
}

fn aggregate_step_qualities(steps: &[StepQualitySummary]) -> QualityReport {
    let mut status = QualityStatus::Pass;
    let mut issues: Vec<QualityIssue> = Vec::new();
    let mut metrics = QualityMetrics::default();

    for entry in steps {
        match entry.quality.status {
            QualityStatus::Fail => status = QualityStatus::Fail,
            QualityStatus::Warn if status == QualityStatus::Pass => status = QualityStatus::Warn,
            _ => {}
        }
        for issue in &entry.quality.issues {
            issues.push(QualityIssue {
                code: issue.code.clone(),
                severity: issue.severity,
                node_id: issue.node_id.clone(),
                message: format!("[step {}] {}", entry.step, issue.message),
                suggestion: issue.suggestion.clone(),
            });
        }
        let m = &entry.quality.metrics;
        metrics.visible_node_count = metrics.visible_node_count.max(m.visible_node_count);
        metrics.rendered_item_count = metrics.rendered_item_count.max(m.rendered_item_count);
        metrics.label_count = metrics.label_count.max(m.label_count);
        metrics.label_overlap_pairs = metrics
            .label_overlap_pairs
            .saturating_add(m.label_overlap_pairs);
        metrics.label_clipped_count = metrics
            .label_clipped_count
            .saturating_add(m.label_clipped_count);
        metrics.label_curve_collisions = metrics
            .label_curve_collisions
            .saturating_add(m.label_curve_collisions);
        metrics.empty_geometry_nodes = metrics
            .empty_geometry_nodes
            .saturating_add(m.empty_geometry_nodes);
        metrics.clipped_anchor_nodes = metrics
            .clipped_anchor_nodes
            .saturating_add(m.clipped_anchor_nodes);
    }

    QualityReport {
        status,
        issues,
        metrics,
    }
}

fn build_step_summaries(frames: &[StepFrameRender]) -> Vec<StepQualitySummary> {
    frames
        .iter()
        .map(|f| StepQualitySummary {
            step: f.step,
            title: f.title.clone(),
            quality: f.quality.clone(),
        })
        .collect()
}

pub fn render_source_to_svg_with_target(
    source: &str,
    is_json: bool,
    theme: Option<ThemeMode>,
    svg_options: &SvgOptions,
    target: &RenderTarget,
) -> Result<RenderSvgResult, String> {
    let mut session = compile_source_to_session(source, is_json, theme)?;
    let (include_axis_labels, include_node_labels) = label_flags(svg_options.labels);

    match target {
        RenderTarget::Final => {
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
                frame_count: 1,
                step_qualities: None,
            })
        }
        RenderTarget::Step(step) => {
            let frames = session
                .render_step_frames(
                    &HeuristicLabelMeasurer,
                    Some(&[*step]),
                    include_axis_labels,
                    include_node_labels,
                )
                .map_err(|e| format!("render failed: {e}"))?;
            let frame = &frames[0];
            let svg = render_display_list_svg(&frame.display_list, svg_options);
            let summary = StepQualitySummary {
                step: frame.step,
                title: frame.title.clone(),
                quality: frame.quality.clone(),
            };
            let self_correction_prompt = (frame.quality.status == QualityStatus::Fail)
                .then(|| format_quality_correction_prompt(&frame.quality));
            Ok(RenderSvgResult {
                svg,
                quality: frame.quality.clone(),
                self_correction_prompt,
                frame_count: 1,
                step_qualities: Some(vec![summary]),
            })
        }
        RenderTarget::Storyboard { steps, columns } => {
            if session.max_step() == 0 {
                return Err("scene defines no steps; cannot render storyboard".to_owned());
            }
            let rendered = session
                .render_step_frames(
                    &HeuristicLabelMeasurer,
                    steps.as_deref(),
                    include_axis_labels,
                    include_node_labels,
                )
                .map_err(|e| format!("render failed: {e}"))?;
            let summaries = build_step_summaries(&rendered);
            let agg_quality = aggregate_step_qualities(&summaries);
            let sb_frames: Vec<StoryboardFrame> = rendered
                .into_iter()
                .map(|f| StoryboardFrame {
                    step: f.step,
                    title: f.title,
                    display_list: f.display_list,
                })
                .collect();
            let sb_opts = StoryboardOptions {
                columns: *columns,
                svg: svg_options.clone(),
                ..Default::default()
            };
            let svg = render_storyboard_svg(&sb_frames, &sb_opts);
            let self_correction_prompt = (agg_quality.status == QualityStatus::Fail)
                .then(|| format_step_quality_correction_prompt(&summaries));
            Ok(RenderSvgResult {
                svg,
                quality: agg_quality,
                self_correction_prompt,
                frame_count: sb_frames.len(),
                step_qualities: Some(summaries),
            })
        }
    }
}

pub fn render_source_steps_to_svgs(
    source: &str,
    is_json: bool,
    theme: Option<ThemeMode>,
    svg_options: &SvgOptions,
    steps: Option<&[u32]>,
) -> Result<Vec<(u32, RenderSvgResult)>, String> {
    let mut session = compile_source_to_session(source, is_json, theme)?;
    if session.max_step() == 0 {
        return Err("scene defines no steps; cannot export step frames".to_owned());
    }
    let (include_axis_labels, include_node_labels) = label_flags(svg_options.labels);
    let rendered = session
        .render_step_frames(
            &HeuristicLabelMeasurer,
            steps,
            include_axis_labels,
            include_node_labels,
        )
        .map_err(|e| format!("render failed: {e}"))?;

    Ok(rendered
        .into_iter()
        .map(|frame| {
            let svg = render_display_list_svg(&frame.display_list, svg_options);
            let self_correction_prompt = (frame.quality.status == QualityStatus::Fail)
                .then(|| format_quality_correction_prompt(&frame.quality));
            let step = frame.step;
            let summary = StepQualitySummary {
                step,
                title: frame.title,
                quality: frame.quality.clone(),
            };
            (
                step,
                RenderSvgResult {
                    svg,
                    quality: frame.quality,
                    self_correction_prompt,
                    frame_count: 1,
                    step_qualities: Some(vec![summary]),
                },
            )
        })
        .collect())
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic: Option<SemanticReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<StepQualitySummary>>,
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
    evaluate_dsl_item_with_checks(id, subject, dsl, None)
}

pub fn evaluate_dsl_item_with_checks(
    id: &str,
    subject: Option<String>,
    dsl: &str,
    checks: Option<&[SemanticCheck]>,
) -> EvalItemReport {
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
            semantic: None,
            steps: None,
            self_correction_prompt: Some(prompt),
        };
    }

    let scene = compile.scene.clone().expect("ok compile has scene");
    match CompiledScene::compile(scene) {
        Ok(compiled) => {
            let mut session = SceneSession::new(compiled);
            if session.max_step() > 0 {
                match session.render_step_frames(&HeuristicLabelMeasurer, None, true, true) {
                    Ok(frames) => {
                        let step_summaries = build_step_summaries(&frames);
                        let agg_quality = aggregate_step_qualities(&step_summaries);
                        let status = agg_quality.status;
                        let semantic = if let Some(c) = checks {
                            if let Err(e) = session.render(&HeuristicLabelMeasurer) {
                                let msg = e.to_string();
                                return EvalItemReport {
                                    id: id.to_owned(),
                                    subject,
                                    compile_ok: true,
                                    runtime_ok: false,
                                    quality_status: None,
                                    compile,
                                    quality: None,
                                    runtime_error: Some(msg.clone()),
                                    semantic: None,
                                    steps: None,
                                    self_correction_prompt: Some(format!(
                                        "Figra runtime evaluation error: {msg}. Adjust expressions or domain bounds."
                                    )),
                                };
                            }
                            Some(evaluate_semantic_checks(&session, c))
                        } else {
                            None
                        };
                        let mut prompt_parts = Vec::new();
                        if status == QualityStatus::Fail {
                            prompt_parts
                                .push(format_step_quality_correction_prompt(&step_summaries));
                        }
                        if let Some(sem) = &semantic
                            && !sem.passed
                        {
                            prompt_parts.push(format_semantic_correction_prompt(sem));
                        }
                        let prompt = (!prompt_parts.is_empty()).then(|| prompt_parts.join("\n\n"));
                        EvalItemReport {
                            id: id.to_owned(),
                            subject,
                            compile_ok: true,
                            runtime_ok: true,
                            quality_status: Some(status),
                            compile,
                            quality: Some(agg_quality),
                            runtime_error: None,
                            semantic,
                            steps: Some(step_summaries),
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
                            semantic: None,
                            steps: None,
                            self_correction_prompt: Some(format!(
                                "Figra runtime evaluation error: {msg}. Adjust expressions or domain bounds."
                            )),
                        }
                    }
                }
            } else {
                match session.render_with_quality(&HeuristicLabelMeasurer) {
                    Ok(res) => {
                        let status = res.quality.status;
                        let semantic = checks.map(|c| evaluate_semantic_checks(&session, c));
                        let mut prompt_parts = Vec::new();
                        if status == QualityStatus::Fail {
                            prompt_parts.push(format_quality_correction_prompt(&res.quality));
                        }
                        if let Some(sem) = &semantic
                            && !sem.passed
                        {
                            prompt_parts.push(format_semantic_correction_prompt(sem));
                        }
                        let prompt = (!prompt_parts.is_empty()).then(|| prompt_parts.join("\n\n"));
                        EvalItemReport {
                            id: id.to_owned(),
                            subject,
                            compile_ok: true,
                            runtime_ok: true,
                            quality_status: Some(status),
                            compile,
                            quality: Some(res.quality),
                            runtime_error: None,
                            semantic,
                            steps: None,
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
                            semantic: None,
                            steps: None,
                            self_correction_prompt: Some(format!(
                                "Figra runtime evaluation error: {msg}. Adjust expressions or domain bounds."
                            )),
                        }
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
                semantic: None,
                steps: None,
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

fn format_step_quality_correction_prompt(steps: &[StepQualitySummary]) -> String {
    let mut lines = vec!["Fix the following Figra multi-frame quality audit failures:".to_owned()];
    for entry in steps {
        if entry.quality.status != QualityStatus::Fail {
            continue;
        }
        for issue in &entry.quality.issues {
            let mut s = format!("- [step {}][{}] {}", entry.step, issue.code, issue.message);
            if let Some(sug) = &issue.suggestion {
                s.push_str(&format!(" (fix: {sug})"));
            }
            lines.push(s);
        }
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
    fn stem_showcase_8_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/stem_showcase_8.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("stem_showcase_8.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 8);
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
        assert_eq!(summary.quality_pass, 8);
    }

    #[test]
    fn stem_v03_4_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/stem_v03_4.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("stem_v03_4.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 4);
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
        assert_eq!(summary.quality_pass, 4);
    }

    #[test]
    fn disciplines_12_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/disciplines_12.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("disciplines_12.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 12);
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
        assert_eq!(summary.quality_pass, 12);
    }

    #[test]
    fn high_school_12_passes_without_fail() {
        let path = format!(
            "{}/../../fixtures/benchmark/high_school_12.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let raw = std::fs::read_to_string(&path).expect("high_school_12.jsonl exists");
        let (reports, summary) = evaluate_jsonl(&raw).expect("valid jsonl");
        assert_eq!(summary.total, 12);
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
        assert_eq!(summary.quality_pass, 12);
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
            "stem_showcase_8.jsonl",
            "stem_v03_4.jsonl",
            "disciplines_12.jsonl",
            "high_school_12.jsonl",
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

    #[derive(Debug, Deserialize)]
    struct PromptSuiteRow {
        id: String,
        #[serde(default)]
        semantic_checks: Vec<SemanticCheck>,
    }

    fn verify_suite_semantics(prompt_rel: &str, fixture_rel: &str, expected_count: usize) {
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let prompts_raw = std::fs::read_to_string(format!("{root}/{prompt_rel}")).unwrap();
        let fixtures_raw = std::fs::read_to_string(format!("{root}/{fixture_rel}")).unwrap();

        let checks_by_id: HashMap<String, Vec<SemanticCheck>> = prompts_raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let row: PromptSuiteRow = serde_json::from_str(l).unwrap();
                (row.id, row.semantic_checks)
            })
            .collect();

        let mut verified = 0usize;
        for line in fixtures_raw.lines().filter(|l| !l.trim().is_empty()) {
            let row: InputRow = serde_json::from_str(line).unwrap();
            let id = row.id.unwrap();
            let checks = checks_by_id
                .get(&id)
                .unwrap_or_else(|| panic!("missing prompt row for `{id}`"));
            assert!(!checks.is_empty(), "`{id}` must define semantic_checks");
            let rep = evaluate_dsl_item_with_checks(&id, row.subject, &row.dsl, Some(checks));
            assert!(
                rep.compile_ok && rep.runtime_ok,
                "`{id}` failed compile/runtime: {:?} / {:?}",
                rep.compile.errors,
                rep.runtime_error
            );
            assert_ne!(rep.quality_status, Some(QualityStatus::Fail));
            let sem = rep.semantic.expect("semantic report present");
            assert!(
                sem.passed,
                "`{id}` failed semantic checks: {:?}",
                sem.failures
            );
            verified += 1;
        }
        assert_eq!(verified, expected_count);
    }

    #[test]
    fn math_suite_16_passes_all_semantic_checks() {
        verify_suite_semantics(
            "benchmarks/prompts_16.jsonl",
            "fixtures/benchmark/math_suite_16.jsonl",
            16,
        );
    }

    #[test]
    fn geometry_teaching_10_passes_all_semantic_checks() {
        verify_suite_semantics(
            "benchmarks/prompts_geometry_10.jsonl",
            "fixtures/benchmark/geometry_teaching_10.jsonl",
            10,
        );
    }

    #[test]
    fn stem_12_passes_all_semantic_checks() {
        verify_suite_semantics(
            "benchmarks/prompts_stem_12.jsonl",
            "fixtures/benchmark/stem_showcase_8.jsonl",
            8,
        );
        verify_suite_semantics(
            "benchmarks/prompts_stem_12.jsonl",
            "fixtures/benchmark/stem_v03_4.jsonl",
            4,
        );
    }

    #[test]
    fn semantic_checks_reject_wrong_math_even_when_primitives_match() {
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let prompts_raw =
            std::fs::read_to_string(format!("{root}/benchmarks/prompts_16.jsonl")).unwrap();
        let checks_by_id: HashMap<String, Vec<SemanticCheck>> = prompts_raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let row: PromptSuiteRow = serde_json::from_str(l).unwrap();
                (row.id, row.semantic_checks)
            })
            .collect();

        // 1) Wrong function formula, wrong extremum point, wrong tangent slope
        let wrong_extrema = "size 540 360\nrange auto\naxes grid=true\nf(x) = x^2 on -2.2..2.2\npoint M_max = (0, 0)\npoint M_min = (2, 4)\npoint P = on(f, 1.5)\ntangent T of f at P";
        let rep1 = evaluate_dsl_item_with_checks(
            "ms_01_extrema_tangent",
            None,
            wrong_extrema,
            Some(&checks_by_id["ms_01_extrema_tangent"]),
        );
        assert!(rep1.compile_ok && rep1.runtime_ok);
        assert!(!rep1.semantic.as_ref().unwrap().passed);
        assert!(
            rep1.self_correction_prompt
                .as_deref()
                .unwrap()
                .contains("mathematical semantic mismatches")
        );

        // 2) Wrong integral area (upper - lower on [0, 2] gives 8/3 instead of 4.5)
        let wrong_area = "size 540 360\nrange auto\naxes grid=true\nf(x) = x^2 on -1..2\ng(x) = x + 2 on -1..2\narea D between g and f on 0..2\nslice dx between g and f on 0.45..0.62";
        let rep2 = evaluate_dsl_item_with_checks(
            "ms_02_integral_slice",
            None,
            wrong_area,
            Some(&checks_by_id["ms_02_integral_slice"]),
        );
        assert!(!rep2.semantic.as_ref().unwrap().passed);

        // 3) Wrong asymptote position (x = 2 instead of x = 1)
        let wrong_asym = "size 540 360\nrange x -3..5 y auto\nf(x) = x/(x-1)\nasymptote va: x = 2\nasymptote ha: y = 1";
        let rep3 = evaluate_dsl_item_with_checks(
            "ms_03_asymptote_break",
            None,
            wrong_asym,
            Some(&checks_by_id["ms_03_asymptote_break"]),
        );
        assert!(!rep3.semantic.as_ref().unwrap().passed);

        // 4) Wrong interval openness ([0.5..3.5] closed instead of half-open [0.5..3.5))
        let wrong_interval = "size 540 220\nrange x -4.5..5.5 y -0.7..2.3\naxes numberline x=\"x\"\ninterval iv1: (-inf..-1.5), level=0.65\ninterval iv2: [0.5..3.5], level=1.05";
        let rep4 = evaluate_dsl_item_with_checks(
            "ms_16_numberline_intervals",
            None,
            wrong_interval,
            Some(&checks_by_id["ms_16_numberline_intervals"]),
        );
        assert!(!rep4.semantic.as_ref().unwrap().passed);

        // 5) Wrong LP feasible area (x + y <= 3 instead of 4)
        let wrong_lp = "size 540 360\nrange auto aspect=lock\nregion D: x >= 0, y >= 0, x + y <= 3, 2*x + y <= 6\npoint P = (2, 2)\nbrace bx = ((0, 0), (3, 0))";
        let rep5 = evaluate_dsl_item_with_checks(
            "ms_15_lp_hatch_brace",
            None,
            wrong_lp,
            Some(&checks_by_id["ms_15_lp_hatch_brace"]),
        );
        assert!(!rep5.semantic.as_ref().unwrap().passed);

        let geom_raw =
            std::fs::read_to_string(format!("{root}/benchmarks/prompts_geometry_10.jsonl"))
                .unwrap();
        let geom_checks: HashMap<String, Vec<SemanticCheck>> = geom_raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let row: PromptSuiteRow = serde_json::from_str(l).unwrap();
                (row.id, row.semantic_checks)
            })
            .collect();

        // 6) Parabolic cylinder z = 2*x^2 shares bbox & vertex count with z = x^2 + y^2
        let wrong_par = "size 540 380\nrange x -2..2 y -2..2 aspect=lock\naxes off\ncamera auto yaw=-52 pitch=25 proj=persp(10) axes=true axis_len=2.2\nsurface3d par: z = 2*x^2 on x=-1.2..1.2, y=-1.2..1.2, grid=12x12\nprojection3d Dxy of par onto xy, coord=0, drops=4";
        let rep6 = evaluate_dsl_item_with_checks(
            "ms_09_surface3d_projection",
            None,
            wrong_par,
            Some(&checks_by_id["ms_09_surface3d_projection"]),
        );
        assert!(!rep6.semantic.as_ref().unwrap().passed);

        // 7) Tetrahedron missing one triangular face (3 faces instead of 4)
        let open_tet = "size 540 380\naxes off\ncamera auto yaw=-50 pitch=24 proj=persp(10) axes=true axis_len=2.8\npoint3d A = (0, 0, 0)\npoint3d B = (2, 0, 0)\npoint3d C = (0.8, 1.8, 0)\npoint3d S = (0.9, 0.6, 2.1)\nsolid tet = polyhedron(verts=[A, B, C, S], faces=[[0,1,2],[0,1,3],[1,2,3]])";
        let rep7 = evaluate_dsl_item_with_checks(
            "gt_09_polyhedron_prism_point3d",
            None,
            open_tet,
            Some(&geom_checks["gt_09_polyhedron_prism_point3d"]),
        );
        assert!(!rep7.semantic.as_ref().unwrap().passed);

        // 8) Reversed helix parameterization (3*pi - t) flips arrow direction
        let rev_helix = "size 540 380\nrange x -2..2 y -2..2 aspect=lock\naxes off\ncamera auto yaw=-50 pitch=24 proj=persp(10) axes=true axis_len=2.6\ncurve3d helix(t) = (cos(3*pi-t), sin(3*pi-t), 0.22*(3*pi-t)) on 0..3*pi, res=90, arrow=7.5\nprojection3d Pxy of helix onto xy, coord=0, drops=4";
        let rep8 = evaluate_dsl_item_with_checks(
            "ms_10_curve3d_helix_proj",
            None,
            rev_helix,
            Some(&checks_by_id["ms_10_curve3d_helix_proj"]),
        );
        assert!(!rep8.semantic.as_ref().unwrap().passed);

        // 9) Hardcoded C = -0.4 instead of using param C
        let hardcoded_ode = "size 540 360\nrange x -2.5..2.5 y -2..3\naxes grid=true\nparam C = -0.4 in -1.5..1.5 step 0.05\nslope_field sf: dy/dx = y - x\nsol(x) = x + 1 - 0.4*exp(x)";
        let rep9 = evaluate_dsl_item_with_checks(
            "ms_07_ode_slope_field",
            None,
            hardcoded_ode,
            Some(&checks_by_id["ms_07_ode_slope_field"]),
        );
        assert!(!rep9.semantic.as_ref().unwrap().passed);

        // 10) Closed endpoint [0..1.5] on piecewise jump
        let closed_jump = "size 540 340\nrange auto\naxes grid=true\npiecewise f(x) = { 0.5*x + 1 on [-2.5..0); x^2 on [0..1.5]; 3.5 - 0.6*x on (1.5..3.5] }\npoint P0 = (1.5, 1.2)";
        let rep10 = evaluate_dsl_item_with_checks(
            "ms_04_piecewise_jumps",
            None,
            closed_jump,
            Some(&checks_by_id["ms_04_piecewise_jumps"]),
        );
        assert!(!rep10.semantic.as_ref().unwrap().passed);

        // 11) Missing dashed perpendicular B -- H in 2D projection
        let missing_bh = "size 540 360\nrange auto aspect=lock\naxes grid=true\npoint O = (0, 0)\npoint A = (3, 1)\npoint B = (2, 2.5)\nline la = through(O, A)\npoint H = foot(B, la)\nvector va = O -> A\nvector vb = O -> B\nright_angle ra = (B, H, O)";
        let rep11 = evaluate_dsl_item_with_checks(
            "ms_12_vector2d_projection",
            None,
            missing_bh,
            Some(&checks_by_id["ms_12_vector2d_projection"]),
        );
        assert!(!rep11.semantic.as_ref().unwrap().passed);

        // 12) Extra 2*pi turn on arc
        let extra_turn = "size 540 380\nrange auto aspect=lock\naxes grid=true\npoint O = (0, 0)\nellipse E = (O, 3.0, 1.5), rot=pi/6\npoint P = on(E, 0.28)\narc (O, 1.15, 0..2*pi+pi/6), arrow=true";
        let rep12 = evaluate_dsl_item_with_checks(
            "gt_04_ellipse_drops",
            None,
            extra_turn,
            Some(&geom_checks["gt_04_ellipse_drops"]),
        );
        assert!(!rep12.semantic.as_ref().unwrap().passed);

        // 13) Replacing normal with a second tangent in gt_06
        let two_tangents = "size 540 360\nrange x -1.2..2.8 y -1.5..4.2 aspect=lock\naxes grid=true\nf(x) = x^2 - 0.5*x + 0.5 on -1..2.5\npoint P = on(f, 1.3)\ntangent T of f at P, span=local(0.8, 0.8)\ntangent N of f at P, span=local(0.7, 0.7)\ncallout at P \"法线\", from=(0.6, 3.4)";
        let rep13 = evaluate_dsl_item_with_checks(
            "gt_06_tangent_normal_callout",
            None,
            two_tangents,
            Some(&geom_checks["gt_06_tangent_normal_callout"]),
        );
        assert!(!rep13.semantic.as_ref().unwrap().passed);

        // 14) Wrong 3D right_angle arm (SMA instead of SMB)
        let wrong_arm_3d = "size 540 380\naxes off\ncamera auto yaw=-62 pitch=22 proj=persp(10) axes=true axis_len=3.2\npoint3d A = (0, 0, 0)\npoint3d B = (2.4, 0, 0)\npoint3d C = (2.4, 2.0, 0)\npoint3d D = (0, 2.0, 0)\npoint3d S = (1.2, 1.0, 2.5)\npoint3d M = centroid(A, B, C, D)\nsolid pyr = pyramid(base=[A, B, C, D], apex=S)\nsegment3d alt = S -- M\nright_angle3d (S, M, A)";
        let rep14 = evaluate_dsl_item_with_checks(
            "gt_08_pyramid_right_angle3d",
            None,
            wrong_arm_3d,
            Some(&geom_checks["gt_08_pyramid_right_angle3d"]),
        );
        assert!(!rep14.semantic.as_ref().unwrap().passed);

        // 15) Bipartite point-set matching succeeds when tolerance intervals overlap
        assert!(semantic::point_set_matches_2d(
            &[
                figra_scene::WorldPoint::new(0.0, 0.0),
                figra_scene::WorldPoint::new(0.014, 0.0),
            ],
            &[[0.006, 0.0], [0.0, 0.0]],
            0.01,
        ));
    }

    #[test]
    fn render_source_to_svg_rejects_oversized_scene_json() {
        let oversized = format!(
            "{{\"viewport\":{{\"width\":400,\"height\":300,\"x_range\":[-1,1],\"y_range\":[-1,1]}},\"nodes\":[],\"pad\":\"{}\"}}",
            "a".repeat(figra_scene::MAX_SCENE_JSON_BYTES)
        );
        let err = render_source_to_svg(&oversized, true, None, &SvgOptions::default())
            .expect_err("oversized scene JSON must fail");
        assert!(
            err.contains("resource limit exceeded"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn compile_to_scene_json_round_trip_supports_dense_spring_diagram() {
        let mut dsl = String::from("size 800 600\nrange x 0..10 y -2..2\n");
        for i in 0..252 {
            let x0 = (i % 10) as f64;
            dsl.push_str(&format!(
                "spring s{i} = ({x0:.1}, -1.0) -- ({x0:.1}, 1.0), coils=32\n"
            ));
        }
        let report = figra_dsl::compile_dsl_with_diagnostics(&dsl);
        let scene = report
            .scene
            .unwrap_or_else(|| panic!("dense DSL should compile: {:?}", report.errors));
        let compact_json = serde_json::to_string(&scene).unwrap();
        assert!(
            compact_json.len() > 512 * 1024
                && compact_json.len() <= figra_scene::MAX_SCENE_JSON_BYTES,
            "expected compact Scene JSON between 512 KiB and MAX_SCENE_JSON_BYTES, got {} bytes",
            compact_json.len()
        );
        let res = render_source_to_svg(&compact_json, true, None, &SvgOptions::default())
            .expect("compiled dense Scene JSON must remain renderable");
        assert!(res.svg.starts_with("<svg "));
    }

    #[test]
    fn multiframe_audit_and_storyboard_render_verify_all_steps() {
        let dsl = r#"
            range auto
            param a = 1 in -3..3
            step 1 "a = -1" set a=-1 focus=f
            step 2 "a = 0" set a=0 focus=f
            step 3 "a = 1" set a=1 focus=f
            f(x) = x^2 - a on -2..2
        "#;
        let report = evaluate_dsl_item("sb_test", None, dsl);
        assert!(report.compile_ok && report.runtime_ok);
        let step_reports = report.steps.as_ref().expect("per-step audit reports");
        assert_eq!(step_reports.len(), 3);
        assert_eq!(report.quality_status, Some(QualityStatus::Pass));

        let sb = render_source_to_svg_with_target(
            dsl,
            false,
            None,
            &SvgOptions::default(),
            &RenderTarget::Storyboard {
                steps: None,
                columns: Some(3),
            },
        )
        .expect("storyboard renders");
        assert_eq!(sb.frame_count, 3);
        assert_eq!(sb.svg.matches("<svg ").count(), 4);
        assert!(sb.svg.contains("a = -1"));
        assert!(sb.svg.contains("a = 1"));

        let per_step =
            render_source_steps_to_svgs(dsl, false, None, &SvgOptions::default(), Some(&[1, 3]))
                .expect("step export works");
        assert_eq!(per_step.len(), 2);
        assert_eq!(per_step[0].0, 1);
        assert_eq!(per_step[1].0, 3);

        // Failing step 1 (only=1 empty/clipped or off-canvas point) surfaces in per-step audit
        let bad_step_dsl = r#"
            range x -2..2 y -2..2
            step 1 "Bad"
            step 2 "Good"
            point Off = (10, 10), only=1, "Off"
            f(x) = x on -1..1, step=2
        "#;
        let bad_rep = evaluate_dsl_item("bad_step", None, bad_step_dsl);
        assert_eq!(bad_rep.quality_status, Some(QualityStatus::Fail));
        assert!(
            bad_rep
                .self_correction_prompt
                .as_deref()
                .is_some_and(|p| p.contains("[step 1]"))
        );
    }
}
