mod attrs;
mod directives;
mod stmt_2d;
mod stmt_3d;
mod tokens;

use attrs::ParsedAttrs;
use directives::{parse_axes, parse_camera3d, parse_range, parse_size};
use stmt_2d::{
    parse_angle_stmt, parse_area_stmt, parse_asymptote_stmt, parse_band_stmt, parse_brace_stmt,
    parse_cdf_stmt, parse_circle_stmt, parse_function_shorthand, parse_implicit_stmt,
    parse_interval_stmt, parse_label_stmt, parse_line_stmt, parse_param_stmt,
    parse_parametric_stmt, parse_piecewise_stmt, parse_pmf_stmt, parse_point_stmt,
    parse_polar_area_stmt, parse_polar_slice_stmt, parse_polar_stmt, parse_polygon_stmt,
    parse_region_stmt, parse_scan_arrow_stmt, parse_segment_stmt, parse_slice_stmt,
    parse_slope_field_stmt, parse_tangent_stmt, parse_vector2d_stmt,
};
use stmt_3d::{
    parse_curve3d_stmt, parse_point3d_stmt, parse_polygon3d_stmt, parse_projection3d_stmt,
    parse_revolve3d_stmt, parse_segment3d_stmt, parse_solid3d_stmt, parse_surface3d_stmt,
    parse_vector3d_stmt,
};
use tokens::{preprocess_statements, strip_kw};

use crate::error::{DslCompileReport, DslError, suggest_closest};
use figra_scene::{
    AxesConfig, NodeId, NodeKind, Scene, SceneError, SceneNode, ThemeMode, Viewport,
};
use std::collections::HashSet;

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

const DSL_KEYWORDS: &[&str] = &[
    "size",
    "range",
    "theme",
    "axes",
    "camera",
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
    "vector",
    "vector3d",
    "point",
    "tangent",
    "segment",
    "line",
    "circle",
    "polygon",
    "angle",
    "right_angle",
    "brace",
    "label",
];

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
    let source_lines: Vec<&str> = source.lines().collect();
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

    let stmts = match preprocess_statements(source) {
        Ok(s) => s,
        Err(e) => {
            errors.push(attach_snippet(e.with_code("E_UNCLOSED_BLOCK")));
            return DslCompileReport {
                ok: false,
                scene: None,
                errors,
                warnings,
            };
        }
    };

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
        axes: Some(AxesConfig::default()),
        camera3d: None,
        nodes: Vec::new(),
    };
    let mut range_count = 0usize;
    let mut declared_ids: HashSet<String> = HashSet::new();
    let mut node_lines: Vec<(String, usize)> = Vec::new();

    for (line, stmt) in stmts {
        let trimmed = stmt.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = strip_kw(trimmed, "size") {
            if let Err(e) = parse_size(rest, line, &mut scene.viewport) {
                errors.push(attach_snippet(e));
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
                errors.push(attach_snippet(e));
            }
        } else if let Some(rest) = strip_kw(trimmed, "theme") {
            match rest.trim() {
                "light" => scene.theme = ThemeMode::Light,
                "dark" => scene.theme = ThemeMode::Dark,
                other => {
                    errors.push(attach_snippet(
                        DslError::new(line, 1, format!("unknown theme `{other}`"))
                            .with_code("E_UNKNOWN_OPTION")
                            .with_hint("expected `theme light` or `theme dark`")
                            .with_suggestions(suggest_closest(other, &["light", "dark"], 2)),
                    ));
                }
            }
        } else if let Some(rest) = strip_kw(trimmed, "axes") {
            match parse_axes(rest, line) {
                Ok(a) => scene.axes = a,
                Err(e) => errors.push(attach_snippet(e)),
            }
        } else if let Some(rest) = strip_kw(trimmed, "camera") {
            match parse_camera3d(rest, line) {
                Ok(c) => scene.camera3d = Some(c),
                Err(e) => errors.push(attach_snippet(e)),
            }
        } else {
            match parse_node_stmt(trimmed, line, &declared_ids) {
                Ok(node) => {
                    declared_ids.insert(node.id.0.clone());
                    node_lines.push((node.id.0.clone(), line));
                    scene.nodes.push(node);
                }
                Err(e) => {
                    errors.push(attach_snippet(e));
                }
            }
        }
    }

    if range_count == 0 && scene.camera3d.is_none() {
        scene.viewport.auto_x = true;
        scene.viewport.auto_y = true;
    }

    let id_refs: Vec<&str> = node_lines.iter().map(|(id, _)| id.as_str()).collect();
    for scene_err in scene.validate_all() {
        errors.push(attach_snippet(map_scene_error(
            scene_err,
            &node_lines,
            &id_refs,
        )));
    }

    // Validate expressions inside parsed nodes to catch syntax typos across all lines
    for (idx, node) in scene.nodes.iter().enumerate() {
        let line = node_lines.get(idx).map(|(_, l)| *l).unwrap_or(1);
        node.for_each_expr(|expr_str| {
            if let Err(expr_err) = figra_expr::CompiledExpr::parse(expr_str) {
                errors.push(attach_snippet(
                    DslError::new(
                        line,
                        1,
                        format!(
                            "invalid expression `{expr_str}` in node `{}`: {expr_err}",
                            node.id.0
                        ),
                    )
                    .with_code("E_INVALID_EXPR")
                    .with_hint("check parentheses, operators, and supported math function names"),
                ));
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

fn map_scene_error(err: SceneError, node_lines: &[(String, usize)], all_ids: &[&str]) -> DslError {
    let find_line = |node: &str| -> usize {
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
        SceneError::UnknownNodeRef { node, target } => DslError::new(
            find_line(node),
            1,
            format!("node `{node}` references unknown node `{target}`"),
        )
        .with_code("E_UNKNOWN_NODE")
        .with_hint(format!("declare `{target}` before `{node}`"))
        .with_suggestions(suggest_closest(target, all_ids, 3)),
        SceneError::SelfReference { node } | SceneError::CyclicDependency(node) => {
            DslError::new(find_line(node), 1, err.to_string()).with_code("E_CYCLE")
        }
        SceneError::InvalidColor(c) => DslError::new(1, 1, err.to_string())
            .with_code("E_INVALID_COLOR")
            .with_suggestions(suggest_closest(c, COLOR_ROLES, 3)),
        SceneError::InvalidNode { node, .. } => {
            DslError::new(find_line(node), 1, err.to_string()).with_code("E_VALIDATION")
        }
        _ => DslError::new(1, 1, err.to_string()).with_code("E_VALIDATION"),
    }
}

fn parse_node_stmt(
    stmt: &str,
    line: usize,
    declared_ids: &HashSet<String>,
) -> Result<SceneNode, DslError> {
    if let Some(rest) = strip_kw(stmt, "param") {
        return parse_param_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "parametric") {
        return parse_parametric_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "polar") {
        return parse_polar_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "piecewise") {
        return parse_piecewise_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "implicit") {
        return parse_implicit_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "slope_field") {
        return parse_slope_field_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "area") {
        return parse_area_stmt(rest, line, declared_ids);
    }
    if let Some(rest) = strip_kw(stmt, "polar_area") {
        return parse_polar_area_stmt(rest, line, declared_ids);
    }
    if let Some(rest) = strip_kw(stmt, "region") {
        return parse_region_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "band") {
        return parse_band_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "interval") {
        return parse_interval_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "asymptote") {
        return parse_asymptote_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "point3d") {
        return parse_point3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "segment3d") {
        return parse_segment3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "polygon3d") {
        return parse_polygon3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "solid") {
        return parse_solid3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "surface3d") {
        return parse_surface3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "revolve3d") {
        return parse_revolve3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "curve3d") {
        return parse_curve3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "projection3d") {
        return parse_projection3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "scan_arrow") {
        return parse_scan_arrow_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "slice") {
        return parse_slice_stmt(rest, line, declared_ids);
    }
    if let Some(rest) = strip_kw(stmt, "polar_slice") {
        return parse_polar_slice_stmt(rest, line, declared_ids);
    }
    if let Some(rest) = strip_kw(stmt, "pmf") {
        return parse_pmf_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "cdf") {
        return parse_cdf_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "vector3d") {
        return parse_vector3d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "vector") {
        return parse_vector2d_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "point") {
        return parse_point_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "tangent") {
        return parse_tangent_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "segment") {
        return parse_segment_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "line") {
        return parse_line_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "circle") {
        return parse_circle_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "polygon") {
        return parse_polygon_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "angle") {
        return parse_angle_stmt(rest, false, line);
    }
    if let Some(rest) = strip_kw(stmt, "right_angle") {
        return parse_angle_stmt(rest, true, line);
    }
    if let Some(rest) = strip_kw(stmt, "brace") {
        return parse_brace_stmt(rest, line);
    }
    if let Some(rest) = strip_kw(stmt, "label") {
        return parse_label_stmt(rest, line);
    }
    // Function shorthand: `f(x) = expr [on a..b] [, attrs]`
    parse_function_shorthand(stmt, line)
}

fn make_node(id: &str, kind: NodeKind, attrs: ParsedAttrs) -> SceneNode {
    SceneNode {
        id: NodeId(id.to_owned()),
        visible: true,
        interactive: attrs.interactive,
        z_index: attrs.z_index,
        label: attrs.into_node_label(),
        kind,
    }
}
