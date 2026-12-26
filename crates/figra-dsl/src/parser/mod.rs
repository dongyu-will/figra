mod attrs;
mod directives;
mod domain;
mod geometry_aux;
mod stmt_2d;
mod stmt_3d;
mod tokens;

use attrs::{ParsedAttrs, split_body_and_attrs, split_surface3d_body_and_attrs};
use directives::{
    dsl_default_axes, parse_axes, parse_camera3d, parse_range, parse_size, parse_step_directive,
};
use domain::{
    parse_bar_stmt, parse_battery_stmt, parse_capacitor_stmt, parse_lens_stmt,
    parse_mag_field_stmt, parse_pulley_stmt, parse_resistor_stmt,
};
use geometry_aux::{
    parse_altitude_stmt, parse_altitude3d_stmt, parse_bisector_stmt, parse_extend_stmt,
    parse_median_stmt, parse_perp_bisector_stmt,
};
use stmt_2d::{
    parse_angle_stmt, parse_arc_stmt, parse_area_stmt, parse_asymptote_stmt, parse_band_stmt,
    parse_brace_stmt, parse_callout_stmt, parse_cdf_stmt, parse_circle_stmt, parse_contour_stmt,
    parse_data_series_stmt, parse_ellipse_stmt, parse_function_shorthand, parse_ground_stmt,
    parse_implicit_stmt, parse_interval_stmt, parse_label_stmt, parse_line_stmt, parse_ode_stmt,
    parse_param_stmt, parse_parametric_stmt, parse_piecewise_stmt, parse_pmf_stmt,
    parse_point_stmt, parse_polar_area_stmt, parse_polar_slice_stmt, parse_polar_stmt,
    parse_polygon_stmt, parse_region_stmt, parse_riemann_stmt, parse_scan_arrow_stmt,
    parse_segment_stmt, parse_slice_stmt, parse_slope_field_stmt, parse_spline_stmt,
    parse_spring_stmt, parse_tangent_stmt, parse_vector_field_stmt, parse_vector2d_stmt,
};
use stmt_3d::{
    parse_curve3d_stmt, parse_point3d_stmt, parse_polygon3d_stmt, parse_projection3d_stmt,
    parse_revolve3d_stmt, parse_right_angle3d_stmt, parse_segment3d_stmt, parse_solid3d_stmt,
    parse_surface3d_stmt, parse_vector3d_stmt,
};
use tokens::{
    parse_expr_or_num, preprocess_statements, split_range_op, split_top_level, strip_kw,
    strip_parens,
};

use crate::error::{DslCompileReport, DslError, suggest_closest};
use figra_scene::{
    Camera3D, LineRef, NodeId, NodeKind, PointDef, PointMarker, PointStyle, Scene, SceneError,
    SceneNode, ThemeMode, Viewport,
};
use std::collections::HashSet;

pub const MAX_DSL_BYTES: usize = 64 * 1024;
pub const MAX_DSL_LINES: usize = 512;
pub const MAX_DSL_STATEMENTS: usize = 256;
pub const MAX_DSL_ERRORS: usize = 64;

const COLOR_ROLES: &[&str] = &[
    "canvas_bg",
    "axis",
    "grid",
    "primary_curve",
    "secondary_curve",
    "tertiary_curve",
    "accent",
    "auxiliary",
    "shaded_fill",
    "point_fill",
    "point_stroke",
    "label_text",
];

const DSL_DIRECTIVE_KEYWORDS: &[&str] = &["size", "range", "theme", "axes", "camera", "step"];

const DSL_KEYWORDS: &[&str] = &[
    "size",
    "range",
    "theme",
    "axes",
    "camera",
    "step",
    "param",
    "parametric",
    "polar",
    "piecewise",
    "implicit",
    "slope_field",
    "area",
    "polar_area",
    "region",
    "band",
    "interval",
    "asymptote",
    "point3d",
    "segment3d",
    "polygon3d",
    "solid",
    "surface3d",
    "revolve3d",
    "curve3d",
    "projection3d",
    "scan_arrow",
    "slice",
    "polar_slice",
    "pmf",
    "cdf",
    "scatter",
    "polyline",
    "spline",
    "bar",
    "spring",
    "ground",
    "resistor",
    "capacitor",
    "battery",
    "lens",
    "pulley",
    "mag_field",
    "altitude",
    "median",
    "bisector",
    "perp_bisector",
    "extend",
    "altitude3d",
    "ode",
    "contour",
    "vector",
    "vector3d",
    "point",
    "tangent",
    "normal",
    "riemann",
    "vector_field",
    "callout",
    "right_angle3d",
    "segment",
    "line",
    "circle",
    "arc",
    "ellipse",
    "polygon",
    "angle",
    "right_angle",
    "brace",
    "label",
];

const DSL_STATEMENT_KEYWORDS: &[&str] = DSL_KEYWORDS.split_at(DSL_DIRECTIVE_KEYWORDS.len()).1;

#[derive(Default)]
pub(super) struct DesugarCtx {
    anon_seq: usize,
    pt_seq: usize,
    drop_seq: usize,
    reserved: HashSet<String>,
}

impl DesugarCtx {
    pub(super) fn with_reserved(reserved: HashSet<String>) -> Self {
        Self {
            reserved,
            ..Default::default()
        }
    }

    fn alloc_id(
        seq: &mut usize,
        prefix: &str,
        reserved: &HashSet<String>,
        declared: &HashSet<String>,
        extra: &[SceneNode],
    ) -> String {
        loop {
            *seq += 1;
            let cand = format!("{prefix}{}", *seq);
            if !reserved.contains(&cand)
                && !declared.contains(&cand)
                && !extra.iter().any(|n| n.id.0 == cand)
            {
                return cand;
            }
        }
    }

    pub(super) fn next_anon(&mut self, declared: &HashSet<String>, extra: &[SceneNode]) -> String {
        Self::alloc_id(
            &mut self.anon_seq,
            "_anon_",
            &self.reserved,
            declared,
            extra,
        )
    }

    pub(super) fn next_drop(&mut self, declared: &HashSet<String>, extra: &[SceneNode]) -> String {
        Self::alloc_id(
            &mut self.drop_seq,
            "_drop_",
            &self.reserved,
            declared,
            extra,
        )
    }

    pub(super) fn materialize_point(
        &mut self,
        expr: &str,
        line: usize,
        declared: &HashSet<String>,
        extra: &mut Vec<SceneNode>,
    ) -> Result<NodeId, DslError> {
        let t = expr.trim();
        if let Some(inner) = strip_parens(t) {
            let parts = split_top_level(inner, ',');
            if parts.len() != 2 {
                return Err(DslError::new(
                    line,
                    1,
                    format!("inline coordinate `{t}` requires `(x, y)`"),
                ));
            }
            let pid = Self::alloc_id(&mut self.pt_seq, "_pt_", &self.reserved, declared, extra);
            extra.push(SceneNode {
                id: NodeId(pid.clone()),
                visible: true,
                interactive: false,
                z_index: 0,
                step: None,
                step_end: None,
                label: None,
                kind: NodeKind::Point {
                    def: PointDef::Free {
                        x: parse_expr_or_num(parts[0]),
                        y: parse_expr_or_num(parts[1]),
                    },
                    marker: PointMarker::None,
                    style: PointStyle::default(),
                },
            });
            return Ok(NodeId(pid));
        }
        if t.is_empty() {
            return Err(DslError::new(line, 1, "expected point ID or `(x, y)`"));
        }
        Ok(NodeId(t.to_owned()))
    }

    pub(super) fn materialize_line_ref(
        &mut self,
        s: &str,
        line: usize,
        declared: &HashSet<String>,
        extra: &mut Vec<SceneNode>,
    ) -> Result<LineRef, DslError> {
        let t = s.trim();
        if t == "xaxis" || t == "x_axis" {
            return Ok(LineRef::XAxis);
        }
        if t == "yaxis" || t == "y_axis" {
            return Ok(LineRef::YAxis);
        }
        if let Some((a, b)) = split_range_op(t) {
            let pa = self.materialize_point(a, line, declared, extra)?;
            let pb = self.materialize_point(b, line, declared, extra)?;
            return Ok(LineRef::Through([pa, pb]));
        }
        if t.is_empty() {
            return Err(DslError::new(line, 1, "empty line reference"));
        }
        Ok(LineRef::Node(NodeId(t.to_owned())))
    }
}

fn extract_explicit_id(stmt: &str, line: usize) -> Option<String> {
    let trimmed = stmt.trim();
    if trimmed.is_empty()
        || strip_kw(trimmed, "size").is_some()
        || strip_kw(trimmed, "range").is_some()
        || strip_kw(trimmed, "theme").is_some()
        || strip_kw(trimmed, "axes").is_some()
        || strip_kw(trimmed, "camera").is_some()
        || strip_step_directive(trimmed).is_some()
    {
        return None;
    }
    let after_kw = DSL_STATEMENT_KEYWORDS
        .iter()
        .find_map(|kw| strip_kw(trimmed, kw).map(|rest| (*kw, rest)));

    let (kw, rest) = match after_kw {
        Some(pair) => pair,
        None => {
            let (body, _) = split_body_and_attrs(trimmed, line).ok()?;
            let (lhs, _) = body.split_once('=')?;
            let lhs_trim = lhs.trim();
            if lhs_trim == "y" {
                return None;
            }
            let id = lhs_trim.split('(').next()?.trim();
            return (!id.is_empty()).then(|| id.to_owned());
        }
    };
    let (body, _) = if kw == "surface3d" {
        split_surface3d_body_and_attrs(rest, line).ok()?
    } else {
        split_body_and_attrs(rest, line).ok()?
    };
    let body = body.trim();
    let id = match kw {
        "asymptote" => body
            .split_once(':')
            .filter(|(l, _)| !l.contains('('))
            .map(|(l, _)| l.trim())?,
        "segment" | "circle" | "arc" | "ellipse" | "polygon" | "angle" | "right_angle"
        | "right_angle3d" | "brace" | "vector" | "vector3d" | "segment3d" | "polygon3d"
        | "solid" | "pmf" | "cdf" | "scatter" | "polyline" | "spline" | "bar" | "spring"
        | "ground" | "resistor" | "capacitor" | "battery" | "lens" | "pulley" | "mag_field"
        | "altitude" | "median" | "bisector" | "perp_bisector" | "extend" | "altitude3d" => {
            tokens::find_top_level_str(body, "=").map(|idx| body[..idx].trim())?
        }
        "label" | "callout" => {
            if let Some(after) = body.strip_prefix("at ") {
                if kw == "label" && after.trim_start().starts_with("at ") {
                    "at"
                } else {
                    return None;
                }
            } else {
                let idx = tokens::find_top_level_str(body, " at ")?;
                body[..idx].trim()
            }
        }
        "area" | "polar_area" | "slice" | "polar_slice" | "riemann" => {
            if let Some(idx) = tokens::find_top_level_str(body, " between ") {
                body[..idx].trim()
            } else {
                let idx = tokens::find_top_level_str(body, " of ")?;
                body[..idx].trim()
            }
        }
        "tangent" | "normal" | "projection3d" => {
            if let Some(after) = body.strip_prefix("of ") {
                if matches!(kw, "tangent" | "normal") && after.trim_start().starts_with("of ") {
                    "of"
                } else {
                    return None;
                }
            } else {
                let idx = tokens::find_top_level_str(body, " of ")?;
                body[..idx].trim()
            }
        }
        "vector_field" | "ode" | "contour" => {
            tokens::find_top_level_str(body, ":").map(|idx| body[..idx].trim())?
        }
        "scan_arrow" => {
            if let Some(after) = body.strip_prefix("in ") {
                if after.trim_start().starts_with("in ") {
                    "in"
                } else {
                    return None;
                }
            } else {
                let idx = tokens::find_top_level_str(body, " in ")?;
                body[..idx].trim()
            }
        }
        "parametric" | "polar" | "piecewise" | "curve3d" => body.split('(').next()?.trim(),
        "surface3d" => {
            if let Some(idx) = tokens::find_top_level_str(body, ":") {
                body[..idx].trim()
            } else {
                let idx = tokens::find_top_level_str(body, "=")?;
                let lhs = body[..idx].trim();
                if lhs == "z" {
                    return None;
                }
                lhs.split('(').next()?.trim()
            }
        }
        "revolve3d" | "implicit" | "slope_field" | "region" | "band" | "interval" => {
            tokens::find_top_level_str(body, ":").map(|idx| body[..idx].trim())?
        }
        _ => body.split(['=', ':']).next()?.trim(),
    };
    (!id.is_empty()).then(|| id.to_owned())
}

fn is_internal_desugar_id(id: &str) -> bool {
    id.starts_with("_anon_") || id.starts_with("_pt_") || id.starts_with("_drop_")
}

fn is_3d_node_kind(kind: &NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Point3d { .. }
            | NodeKind::Segment3d { .. }
            | NodeKind::Polygon3d { .. }
            | NodeKind::Solid3d { .. }
            | NodeKind::Surface3d { .. }
            | NodeKind::Revolve3d { .. }
            | NodeKind::Curve3d { .. }
            | NodeKind::Projection3d { .. }
            | NodeKind::RightAngle3d { .. }
    )
}

pub fn compile_dsl_source(source: &str) -> Result<Scene, DslError> {
    let report = compile_dsl_with_diagnostics(source);
    report.scene.ok_or_else(|| {
        report
            .errors
            .into_iter()
            .next()
            .unwrap_or_else(|| DslError::new(1, 1, "DSL compilation failed"))
    })
}

pub fn compile_dsl_with_diagnostics(source: &str) -> DslCompileReport {
    if source.len() > MAX_DSL_BYTES {
        return DslCompileReport {
            ok: false,
            scene: None,
            errors: vec![
                DslError::new(
                    1,
                    1,
                    format!(
                        "DSL input size {} bytes exceeds limit ({MAX_DSL_BYTES})",
                        source.len()
                    ),
                )
                .with_code("E_RESOURCE_LIMIT")
                .with_hint("split or simplify the diagram so DSL stays within 64 KiB"),
            ],
            warnings: Vec::new(),
        };
    }

    let source_lines: Vec<&str> = source.lines().collect();
    if source_lines.len() > MAX_DSL_LINES {
        return DslCompileReport {
            ok: false,
            scene: None,
            errors: vec![
                DslError::new(
                    1,
                    1,
                    format!(
                        "DSL line count {} exceeds limit ({MAX_DSL_LINES})",
                        source_lines.len()
                    ),
                )
                .with_code("E_RESOURCE_LIMIT")
                .with_hint("reduce the number of lines in the diagram"),
            ],
            warnings: Vec::new(),
        };
    }

    let attach_snippet = |mut err: DslError| -> DslError {
        if err.snippet.is_none()
            && err.line >= 1
            && let Some(raw) = source_lines.get(err.line - 1)
        {
            err = err.with_snippet(raw.trim());
        }
        err
    };

    let mut errors: Vec<DslError> = Vec::new();
    let mut warnings: Vec<DslError> = Vec::new();
    let mut errors_truncated = false;
    let push_err = |errors: &mut Vec<DslError>, truncated: &mut bool, err: DslError| {
        if errors.len() + 1 < MAX_DSL_ERRORS {
            errors.push(attach_snippet(err));
        } else if !*truncated {
            *truncated = true;
            errors.push(
                DslError::new(
                    1,
                    1,
                    format!("diagnostic error count exceeded limit ({MAX_DSL_ERRORS}); truncated"),
                )
                .with_code("E_RESOURCE_LIMIT"),
            );
        }
    };

    let stmts = match preprocess_statements(source) {
        Ok(s) => s,
        Err(e) => {
            let err = if e.code == "E_DSL_SYNTAX" {
                e.with_code("E_UNCLOSED_BLOCK")
            } else {
                e
            };
            errors.push(attach_snippet(err));
            return DslCompileReport {
                ok: false,
                scene: None,
                errors,
                warnings,
            };
        }
    };

    if stmts.len() > MAX_DSL_STATEMENTS {
        return DslCompileReport {
            ok: false,
            scene: None,
            errors: vec![
                DslError::new(
                    1,
                    1,
                    format!(
                        "DSL statement count {} exceeds limit ({MAX_DSL_STATEMENTS})",
                        stmts.len()
                    ),
                )
                .with_code("E_RESOURCE_LIMIT")
                .with_hint("reduce the number of statements in the diagram"),
            ],
            warnings,
        };
    }

    let mut scene = Scene {
        schema_version: 1,
        viewport: Viewport {
            width: 560.0,
            height: 360.0,
            x_range: [-4.0, 4.0],
            y_range: [-3.0, 3.0],
            auto_x: false,
            auto_y: false,
            aspect_lock: false,
            padding: Default::default(),
        },
        theme: ThemeMode::Light,
        axes: Some(dsl_default_axes()),
        camera3d: None,
        steps: Vec::new(),
        nodes: Vec::new(),
    };
    let mut range_count = 0usize;
    let mut axes_explicit = false;
    let mut axes_line = 1usize;
    let mut seen_steps: HashSet<u32> = HashSet::new();
    let mut step_lines: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut declared_ids: HashSet<String> = HashSet::new();
    let mut reserved_ids: HashSet<String> = HashSet::new();
    for (line, stmt) in &stmts {
        if let Some(id) = extract_explicit_id(stmt, *line) {
            reserved_ids.insert(id);
        }
    }
    let mut node_lines: Vec<(String, usize)> = Vec::new();
    let mut desugar = DesugarCtx::with_reserved(reserved_ids);

    for (line, stmt) in stmts {
        let trimmed = stmt.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = strip_kw(trimmed, "size") {
            if let Err(e) = parse_size(rest, line, &mut scene.viewport) {
                push_err(&mut errors, &mut errors_truncated, e);
            }
        } else if let Some(rest) = strip_kw(trimmed, "range") {
            range_count += 1;
            if range_count > 1 {
                warnings.push(attach_snippet(
                    DslError::new(
                        line,
                        1,
                        "duplicate `range` directive overrides earlier range",
                    )
                    .with_code("W_DUPLICATE_RANGE"),
                ));
            }
            if let Err(e) = parse_range(rest, line, &mut scene.viewport) {
                push_err(&mut errors, &mut errors_truncated, e);
            }
        } else if let Some(rest) = strip_kw(trimmed, "theme") {
            match rest.trim() {
                "light" => scene.theme = ThemeMode::Light,
                "dark" => scene.theme = ThemeMode::Dark,
                other => {
                    push_err(
                        &mut errors,
                        &mut errors_truncated,
                        DslError::new(line, 1, format!("unknown theme `{other}`"))
                            .with_code("E_UNKNOWN_OPTION")
                            .with_hint("expected `theme light` or `theme dark`")
                            .with_suggestions(suggest_closest(other, &["light", "dark"], 2)),
                    );
                }
            }
        } else if let Some(rest) = strip_kw(trimmed, "axes") {
            axes_explicit = true;
            axes_line = line;
            match parse_axes(rest, line) {
                Ok(a) => scene.axes = a,
                Err(e) => push_err(&mut errors, &mut errors_truncated, e),
            }
        } else if let Some(rest) = strip_kw(trimmed, "camera") {
            match parse_camera3d(rest, line) {
                Ok(c) => scene.camera3d = Some(c),
                Err(e) => push_err(&mut errors, &mut errors_truncated, e),
            }
        } else if let Some(rest) = strip_step_directive(trimmed) {
            match parse_step_directive(rest, line) {
                Ok(spec) => {
                    if !seen_steps.insert(spec.step) {
                        push_err(
                            &mut errors,
                            &mut errors_truncated,
                            DslError::new(
                                line,
                                1,
                                format!("duplicate `step {}` directive", spec.step),
                            )
                            .with_code("E_DUPLICATE_STEP"),
                        );
                    } else {
                        step_lines.insert(spec.step, line);
                        scene.steps.push(spec);
                    }
                }
                Err(e) => push_err(&mut errors, &mut errors_truncated, e),
            }
        } else {
            match parse_node_stmt(trimmed, line, &declared_ids, &mut desugar) {
                Ok(nodes) => {
                    for node in nodes {
                        declared_ids.insert(node.id.0.clone());
                        node_lines.push((node.id.0.clone(), line));
                        scene.nodes.push(node);
                    }
                }
                Err(e) => {
                    push_err(&mut errors, &mut errors_truncated, e);
                }
            }
        }
    }

    let has_explicit_camera = scene.camera3d.is_some();
    let has_3d_nodes = scene.nodes.iter().any(|n| is_3d_node_kind(&n.kind));
    let has_2d_nodes = scene
        .nodes
        .iter()
        .any(|n| !is_3d_node_kind(&n.kind) && !matches!(n.kind, NodeKind::Param { .. }));
    if !has_explicit_camera && has_3d_nodes {
        scene.camera3d = Some(Camera3D {
            auto_fit: true,
            show_axes: true,
            ..Camera3D::default()
        });
    }
    if !axes_explicit && (has_explicit_camera || has_3d_nodes) {
        scene.axes = None;
    }
    if range_count == 0 && !has_explicit_camera && (!has_3d_nodes || has_2d_nodes) {
        scene.viewport.auto_x = true;
        scene.viewport.auto_y = true;
    }

    let id_refs: Vec<&str> = node_lines
        .iter()
        .map(|(id, _)| id.as_str())
        .filter(|id| !is_internal_desugar_id(id))
        .collect();
    for scene_err in scene.validate_all() {
        push_err(
            &mut errors,
            &mut errors_truncated,
            map_scene_error(scene_err, &node_lines, &step_lines, &id_refs),
        );
    }

    // Validate expressions inside axes & parsed nodes to catch syntax/limit errors across all lines
    let _ = scene.visit_axes_exprs(&mut |expr_str| -> Result<(), std::convert::Infallible> {
        if errors_truncated {
            return Ok(());
        }
        if let Err(expr_err) = figra_expr::CompiledExpr::parse(expr_str) {
            let is_limit = matches!(expr_err, figra_expr::ExprError::LimitExceeded(_));
            let code = if is_limit {
                "E_RESOURCE_LIMIT"
            } else {
                "E_INVALID_EXPR"
            };
            let hint = if is_limit {
                "simplify or shorten the mathematical expression"
            } else {
                "check parentheses, operators, and supported math function names"
            };
            push_err(
                &mut errors,
                &mut errors_truncated,
                DslError::new(
                    axes_line,
                    1,
                    format!("invalid expression `{expr_str}` in axes: {expr_err}"),
                )
                .with_code(code)
                .with_hint(hint),
            );
        }
        Ok(())
    });

    for (idx, node) in scene.nodes.iter().enumerate() {
        if errors_truncated {
            break;
        }
        let line = node_lines.get(idx).map(|(_, l)| *l).unwrap_or(1);
        node.for_each_expr(|expr_str| {
            if errors_truncated {
                return;
            }
            if let Err(expr_err) = figra_expr::CompiledExpr::parse(expr_str) {
                let is_limit = matches!(expr_err, figra_expr::ExprError::LimitExceeded(_));
                let code = if is_limit {
                    "E_RESOURCE_LIMIT"
                } else {
                    "E_INVALID_EXPR"
                };
                let hint = if is_limit {
                    "simplify or shorten the mathematical expression"
                } else {
                    "check parentheses, operators, and supported math function names"
                };
                push_err(
                    &mut errors,
                    &mut errors_truncated,
                    DslError::new(
                        line,
                        1,
                        format!(
                            "invalid expression `{expr_str}` in node `{}`: {expr_err}",
                            node.id.0
                        ),
                    )
                    .with_code(code)
                    .with_hint(hint),
                );
            }
        });
    }

    if errors.is_empty() {
        DslCompileReport {
            ok: true,
            scene: Some(scene),
            errors,
            warnings,
        }
    } else {
        DslCompileReport {
            ok: false,
            scene: None,
            errors,
            warnings,
        }
    }
}

fn strip_step_directive(trimmed: &str) -> Option<&str> {
    let rest = strip_kw(trimmed, "step")?;
    if rest.trim_start().starts_with('(') {
        None
    } else {
        Some(rest)
    }
}

fn map_scene_error(
    err: SceneError,
    node_lines: &[(String, usize)],
    step_lines: &std::collections::HashMap<u32, usize>,
    all_ids: &[&str],
) -> DslError {
    let find_line = |node: &str| -> usize {
        if let Some(step_num) = node
            .strip_prefix("step ")
            .and_then(|s| s.parse::<u32>().ok())
            && let Some(&l) = step_lines.get(&step_num)
        {
            return l;
        }
        node_lines
            .iter()
            .rev()
            .find(|(id, _)| id == node)
            .map(|(_, l)| *l)
            .unwrap_or(1)
    };
    match &err {
        SceneError::DuplicateNodeId(id) => DslError::new(find_line(id), 1, err.to_string())
            .with_code("E_DUPLICATE_ID")
            .with_hint(format!("rename one of the duplicate `{id}` declarations")),
        SceneError::InvalidNodeId(id) | SceneError::ReservedParamName(id) => {
            DslError::new(find_line(id), 1, err.to_string()).with_code("E_INVALID_ID")
        }
        SceneError::UnknownNodeRef { node, target } => {
            let is_step = node.starts_with("step ");
            let msg = if is_step {
                format!("{node} references unknown node `{target}`")
            } else {
                format!("node `{node}` references unknown node `{target}`")
            };
            let hint = if is_step {
                format!("declare node `{target}` in this diagram")
            } else {
                format!("declare `{target}` before `{node}`")
            };
            DslError::new(find_line(node), 1, msg)
                .with_code("E_UNKNOWN_NODE")
                .with_hint(hint)
                .with_suggestions(suggest_closest(target, all_ids, 3))
        }
        SceneError::SelfReference { node } | SceneError::CyclicDependency(node) => {
            DslError::new(find_line(node), 1, err.to_string()).with_code("E_CYCLE")
        }
        SceneError::InvalidColor(c) => DslError::new(1, 1, err.to_string())
            .with_code("E_INVALID_COLOR")
            .with_suggestions(suggest_closest(c, COLOR_ROLES, 3)),
        SceneError::InvalidNode { node, .. } => {
            DslError::new(find_line(node), 1, err.to_string()).with_code("E_VALIDATION")
        }
        SceneError::LimitExceeded(_) => DslError::new(1, 1, err.to_string())
            .with_code("E_RESOURCE_LIMIT")
            .with_hint(
                "reduce node count, resolution, canvas dimensions, or expression complexity",
            ),
        _ => DslError::new(1, 1, err.to_string()).with_code("E_VALIDATION"),
    }
}

fn parse_node_stmt(
    stmt: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    if let Some(rest) = strip_kw(stmt, "param") {
        return Ok(vec![parse_param_stmt(rest, line)?]);
    }
    if let Some(rest) = strip_kw(stmt, "parametric") {
        return Ok(vec![parse_parametric_stmt(rest, line)?]);
    }
    if let Some(rest) = strip_kw(stmt, "polar") {
        return Ok(vec![parse_polar_stmt(rest, line)?]);
    }
    if let Some(rest) = strip_kw(stmt, "piecewise") {
        return Ok(vec![parse_piecewise_stmt(rest, line)?]);
    }
    if let Some(rest) = strip_kw(stmt, "implicit") {
        return Ok(vec![parse_implicit_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "slope_field") {
        return Ok(vec![parse_slope_field_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "area") {
        return Ok(vec![parse_area_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "polar_area") {
        return Ok(vec![parse_polar_area_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "region") {
        return Ok(vec![parse_region_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "band") {
        return Ok(vec![parse_band_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "interval") {
        return Ok(vec![parse_interval_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "asymptote") {
        return Ok(vec![parse_asymptote_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "point3d") {
        return Ok(vec![parse_point3d_stmt(rest, line)?]);
    }
    if let Some(rest) = strip_kw(stmt, "segment3d") {
        return Ok(vec![parse_segment3d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "polygon3d") {
        return Ok(vec![parse_polygon3d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "solid") {
        return Ok(vec![parse_solid3d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "surface3d") {
        return Ok(vec![parse_surface3d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "revolve3d") {
        return Ok(vec![parse_revolve3d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "curve3d") {
        return Ok(vec![parse_curve3d_stmt(rest, line)?]);
    }
    if let Some(rest) = strip_kw(stmt, "projection3d") {
        return Ok(vec![parse_projection3d_stmt(
            rest,
            line,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "scan_arrow") {
        return Ok(vec![parse_scan_arrow_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "slice") {
        return Ok(vec![parse_slice_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "polar_slice") {
        return Ok(vec![parse_polar_slice_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "pmf") {
        return Ok(vec![parse_pmf_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "cdf") {
        return Ok(vec![parse_cdf_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "scatter") {
        return Ok(vec![parse_data_series_stmt(
            rest,
            false,
            line,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "polyline") {
        return Ok(vec![parse_data_series_stmt(
            rest,
            true,
            line,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "spline") {
        return Ok(vec![parse_spline_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "bar") {
        return parse_bar_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "spring") {
        return Ok(vec![parse_spring_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "ground") {
        return parse_ground_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "resistor") {
        return Ok(vec![parse_resistor_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "capacitor") {
        return parse_capacitor_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "battery") {
        return parse_battery_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "lens") {
        return Ok(vec![parse_lens_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "pulley") {
        return parse_pulley_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "mag_field") {
        return parse_mag_field_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "altitude") {
        return parse_altitude_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "median") {
        return parse_median_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "bisector") {
        return parse_bisector_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "perp_bisector") {
        return parse_perp_bisector_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "extend") {
        return parse_extend_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "altitude3d") {
        return parse_altitude3d_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "ode") {
        return Ok(vec![parse_ode_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "contour") {
        return Ok(vec![parse_contour_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "vector3d") {
        return Ok(vec![parse_vector3d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "vector") {
        return Ok(vec![parse_vector2d_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "point") {
        return parse_point_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "tangent") {
        return Ok(vec![parse_tangent_stmt(
            rest,
            line,
            false,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "normal") {
        return Ok(vec![parse_tangent_stmt(
            rest,
            line,
            true,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "riemann") {
        return Ok(vec![parse_riemann_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "vector_field") {
        return Ok(vec![parse_vector_field_stmt(
            rest,
            line,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "callout") {
        return Ok(vec![parse_callout_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "right_angle3d") {
        return Ok(vec![parse_right_angle3d_stmt(
            rest,
            line,
            declared_ids,
            ctx,
        )?]);
    }
    if let Some(rest) = strip_kw(stmt, "segment") {
        return Ok(vec![parse_segment_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "line") {
        return parse_line_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "circle") {
        return parse_circle_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "arc") {
        return parse_arc_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "ellipse") {
        return parse_ellipse_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "polygon") {
        return parse_polygon_stmt(rest, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "angle") {
        return parse_angle_stmt(rest, false, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "right_angle") {
        return parse_angle_stmt(rest, true, line, declared_ids, ctx);
    }
    if let Some(rest) = strip_kw(stmt, "brace") {
        return Ok(vec![parse_brace_stmt(rest, line, declared_ids, ctx)?]);
    }
    if let Some(rest) = strip_kw(stmt, "label") {
        return Ok(vec![parse_label_stmt(rest, line, declared_ids, ctx)?]);
    }
    Ok(vec![parse_function_shorthand(
        stmt,
        line,
        declared_ids,
        ctx,
    )?])
}

fn make_node(id: &str, kind: NodeKind, attrs: ParsedAttrs) -> SceneNode {
    SceneNode {
        id: NodeId(id.to_owned()),
        visible: attrs.visible.unwrap_or(true),
        interactive: attrs.interactive,
        z_index: attrs.z_index,
        step: attrs.step,
        step_end: attrs.step_end,
        label: attrs.to_node_label(),
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_table_invariants() {
        assert_eq!(
            &DSL_KEYWORDS[..DSL_DIRECTIVE_KEYWORDS.len()],
            DSL_DIRECTIVE_KEYWORDS
        );
        assert_eq!(
            DSL_STATEMENT_KEYWORDS,
            &DSL_KEYWORDS[DSL_DIRECTIVE_KEYWORDS.len()..]
        );
        assert!(!DSL_STATEMENT_KEYWORDS.is_empty());

        let mut seen = HashSet::new();
        for &kw in DSL_KEYWORDS {
            assert!(seen.insert(kw), "duplicate keyword in DSL_KEYWORDS: `{kw}`");
        }
    }

    #[test]
    fn extract_explicit_id_and_suggestions_for_vector_vector3d_and_step() {
        assert_eq!(
            extract_explicit_id("vector v2 = (0, 0) -> (1, 2)", 1).as_deref(),
            Some("v2")
        );
        assert_eq!(
            extract_explicit_id("vector3d v3 = (0, 0, 0) -> (1, 1, 1)", 1).as_deref(),
            Some("v3")
        );
        assert_eq!(
            extract_explicit_id("step(x) = x^2 on -1..1", 1).as_deref(),
            Some("step")
        );
        assert_eq!(extract_explicit_id("step 1: show v2", 1), None);

        let vec_suggestions = suggest_closest("vectr", DSL_KEYWORDS, 2);
        assert!(
            vec_suggestions.contains(&"vector".to_owned()),
            "expected `vector` suggestion, got {vec_suggestions:?}"
        );
        let vec3d_suggestions = suggest_closest("vectr3d", DSL_KEYWORDS, 2);
        assert!(
            vec3d_suggestions.contains(&"vector3d".to_owned()),
            "expected `vector3d` suggestion, got {vec3d_suggestions:?}"
        );
        let step_suggestions = suggest_closest("stp", DSL_KEYWORDS, 2);
        assert!(
            step_suggestions.contains(&"step".to_owned()),
            "expected `step` suggestion, got {step_suggestions:?}"
        );
    }
}
