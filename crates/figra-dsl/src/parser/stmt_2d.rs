use super::DSL_KEYWORDS;
use super::attrs::split_body_and_attrs;
use super::make_node;
use super::tokens::{
    find_top_level_str, parse_expr_or_num, parse_f64, split_range_op, split_space_tokens,
    split_top_level, strip_call, strip_parens, unquote,
};
use crate::error::{DslError, suggest_closest};
use figra_scene::{
    AngleMarkKind, AsymptoteKind, BandSpan, BraceEndpoint, BraceSide, CircleDef, ColorRole,
    ColorSpec, CurveBound, DashPattern, ExprOrNum, ExtremaMode, InequalityConstraint, InequalityOp,
    InfBound, IntersectionSelector, IntervalBound, LabelAnchor, LineDef, LineRef, NodeId, NodeKind,
    PiecewiseBranch, PointCoordRef, PointDef, PointMarker, PointStyle, PolarBound, ScalarRef,
    ScanDirection, SceneNode, StrokeStyle, TangentAt, TangentAtTagged, VecEndpoint2d,
};
use std::collections::HashSet;

pub(super) fn parse_param_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body.split_once('=').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `param <id> = <value> [in min..max] [step s]`",
        )
    })?;
    let id = id_part.trim();
    let tokens = split_space_tokens(rhs.trim());
    if tokens.is_empty() {
        return Err(DslError::new(line, 1, "missing param value"));
    }
    let value = parse_f64(tokens[0], line, "param value")?;
    let mut min = None;
    let mut max = None;
    let mut step = None;
    let mut i = 1;
    while i < tokens.len() {
        match tokens[i] {
            "in" => {
                i += 1;
                let rng = tokens
                    .get(i)
                    .ok_or_else(|| DslError::new(line, 1, "expected `min..max` after `in`"))?;
                let (a, b) = split_range_op(rng)
                    .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}`")))?;
                min = Some(parse_f64(a, line, "min")?);
                max = Some(parse_f64(b, line, "max")?);
            }
            "step" => {
                i += 1;
                let s = tokens
                    .get(i)
                    .ok_or_else(|| DslError::new(line, 1, "expected step value after `step`"))?;
                step = Some(parse_f64(s, line, "step")?);
            }
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unexpected token `{other}` in `param`"),
                ));
            }
        }
        i += 1;
    }
    Ok(make_node(
        id,
        NodeKind::Param {
            value,
            min,
            max,
            step,
        },
        attrs,
    ))
}

pub(super) fn split_fn_signature(sig: &str, line: usize) -> Result<(&str, &str), DslError> {
    let t = sig.trim();
    let open = t
        .find('(')
        .ok_or_else(|| DslError::new(line, 1, format!("expected `<id>(<var>)`, got `{t}`")))?;
    let close = t
        .rfind(')')
        .ok_or_else(|| DslError::new(line, 1, format!("unclosed `(` in `{t}`")))?;
    let id = t[..open].trim();
    let var = t[open + 1..close].trim();
    if id.is_empty() || var.is_empty() {
        return Err(DslError::new(
            line,
            1,
            format!("invalid function header `{t}`"),
        ));
    }
    Ok((id, var))
}

pub(super) fn split_on_domain(
    rhs: &str,
    line: usize,
) -> Result<(&str, Option<[ExprOrNum; 2]>), DslError> {
    if let Some(idx) = find_top_level_str(rhs, " on ") {
        let expr_part = rhs[..idx].trim();
        let dom_part = rhs[idx + 4..].trim();
        let (a, b) = split_range_op(dom_part).ok_or_else(|| {
            DslError::new(
                line,
                1,
                format!("expected `lo..hi` after `on`, got `{dom_part}`"),
            )
        })?;
        return Ok((
            expr_part,
            Some([parse_expr_or_num(a), parse_expr_or_num(b)]),
        ));
    }
    Ok((rhs.trim(), None))
}

pub(super) fn parse_function_shorthand(stmt: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(stmt, line)?;
    let Some((lhs, rhs)) = body.split_once('=') else {
        let first_word = stmt.split_whitespace().next().unwrap_or(stmt);
        return Err(
            DslError::new(line, 1, format!("unrecognized statement `{stmt}`"))
                .with_code("E_UNKNOWN_KEYWORD")
                .with_hint("check the statement keyword or use `f(x) = ...` for functions")
                .with_suggestions(suggest_closest(first_word, DSL_KEYWORDS, 2)),
        );
    };
    let (id, var) = match split_fn_signature(lhs, line) {
        Ok(pair) => pair,
        Err(orig_err) => {
            let first_word = stmt.split_whitespace().next().unwrap_or(stmt);
            let kw_suggestions = suggest_closest(first_word, DSL_KEYWORDS, 2);
            if !kw_suggestions.is_empty() || !lhs.contains('(') {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unrecognized statement starting with `{first_word}`"),
                )
                .with_code("E_UNKNOWN_KEYWORD")
                .with_hint("use a valid DSL keyword or `f(x) = expr` for functions")
                .with_suggestions(kw_suggestions));
            }
            return Err(orig_err);
        }
    };
    let (expr, domain) = split_on_domain(rhs, line)?;
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        id,
        NodeKind::FunctionPlot {
            expr: expr.to_owned(),
            var: (var != "x").then(|| var.to_owned()),
            domain,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_parametric_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (lhs, rhs) = body.split_once('=').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `parametric id(t) = (x_expr, y_expr) on a..b`",
        )
    })?;
    let (id, var) = split_fn_signature(lhs, line)?;
    let (pair_str, domain_opt) = split_on_domain(rhs, line)?;
    let domain = domain_opt
        .ok_or_else(|| DslError::new(line, 1, "parametric curve requires `on <lo>..<hi>`"))?;
    let inner = strip_parens(pair_str)
        .ok_or_else(|| DslError::new(line, 1, "expected `(x_expr, y_expr)`"))?;
    let parts = split_top_level(inner, ',');
    if parts.len() != 2 {
        return Err(DslError::new(
            line,
            1,
            "expected 2 expressions `(x_expr, y_expr)`",
        ));
    }
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        id,
        NodeKind::ParametricPlot {
            x_expr: parts[0].to_owned(),
            y_expr: parts[1].to_owned(),
            var: (var != "t").then(|| var.to_owned()),
            domain,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_polar_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (lhs, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `polar id(theta) = r_expr on a..b`"))?;
    let (id, var) = split_fn_signature(lhs, line)?;
    let (r_expr, domain_opt) = split_on_domain(rhs, line)?;
    let domain =
        domain_opt.ok_or_else(|| DslError::new(line, 1, "polar curve requires `on <lo>..<hi>`"))?;
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        id,
        NodeKind::PolarPlot {
            r_expr: r_expr.to_owned(),
            var: (var != "theta").then(|| var.to_owned()),
            domain,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_piecewise_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (lhs, rhs) = body.split_once('=').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `piecewise id(x) = { expr on [a..b]; ... }`",
        )
    })?;
    let (id, var) = split_fn_signature(lhs, line)?;
    let block = rhs
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or_else(|| DslError::new(line, 1, "piecewise body must be enclosed in `{ ... }`"))?;

    let mut branches = Vec::new();
    for item in split_top_level(block, ';') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        let idx = find_top_level_str(item, " on ").ok_or_else(|| {
            DslError::new(
                line,
                1,
                format!("piecewise branch `{item}` missing `on [lo..hi]`"),
            )
        })?;
        let expr = item[..idx].trim().to_owned();
        let dom = item[idx + 4..].trim();
        let (left_closed, inner_dom) = if let Some(s) = dom.strip_prefix('[') {
            (true, s)
        } else if let Some(s) = dom.strip_prefix('(') {
            (false, s)
        } else {
            (true, dom)
        };
        let (right_closed, inner_dom) = if let Some(s) = inner_dom.strip_suffix(']') {
            (true, s)
        } else if let Some(s) = inner_dom.strip_suffix(')') {
            (false, s)
        } else {
            (true, inner_dom)
        };
        let (a, b) = split_range_op(inner_dom)
            .ok_or_else(|| DslError::new(line, 1, format!("invalid branch domain `{dom}`")))?;
        branches.push(PiecewiseBranch {
            expr,
            domain: [parse_expr_or_num(a), parse_expr_or_num(b)],
            left_closed,
            right_closed,
        });
    }

    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    let show_endpoints = attrs.show_endpoints.unwrap_or(true);
    Ok(make_node(
        id,
        NodeKind::PiecewisePlot {
            var: (var != "x").then(|| var.to_owned()),
            branches,
            show_endpoints,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_implicit_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once(':')
        .ok_or_else(|| DslError::new(line, 1, "expected `implicit <id>: <lhs> = <rhs>`"))?;
    let id = id_part.trim();
    let expr = if let Some((l, r)) = rhs.split_once('=') {
        let lt = l.trim();
        let rt = r.trim();
        if rt == "0" {
            lt.to_owned()
        } else {
            format!("({lt}) - ({rt})")
        }
    } else {
        rhs.trim().to_owned()
    };
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(id, NodeKind::ImplicitPlot { expr, style }, attrs))
}

pub(super) fn parse_slope_field_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once(':')
        .ok_or_else(|| DslError::new(line, 1, "expected `slope_field <id>: dy/dx = <expr>`"))?;
    let id = id_part.trim();
    let dy_dx_expr = rhs
        .trim()
        .strip_prefix("dy/dx")
        .and_then(|s| s.trim_start().strip_prefix('='))
        .unwrap_or(rhs)
        .trim()
        .to_owned();
    let (grid_x, grid_y) = attrs.grid.unwrap_or((15, 13));
    let length_factor = attrs.length.unwrap_or(0.6);
    let style = attrs.into_stroke(ColorRole::Auxiliary);
    Ok(make_node(
        id,
        NodeKind::SlopeField {
            dy_dx_expr,
            grid_x,
            grid_y,
            length_factor,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_curve_bound(s: &str, declared_ids: &HashSet<String>) -> CurveBound {
    let t = s.trim();
    if let Some(inner) = strip_call(t, "const") {
        return CurveBound::Const(parse_expr_or_num(inner));
    }
    if declared_ids.contains(t) {
        CurveBound::Curve(NodeId(t.to_owned()))
    } else {
        CurveBound::Const(parse_expr_or_num(t))
    }
}

pub(super) fn parse_scalar_ref(s: &str) -> ScalarRef {
    let t = s.trim();
    if let Some(pid) = strip_call(t, "x") {
        return ScalarRef::PointCoord(PointCoordRef::PointX(NodeId(pid.trim().to_owned())));
    }
    if let Some(pid) = strip_call(t, "y") {
        return ScalarRef::PointCoord(PointCoordRef::PointY(NodeId(pid.trim().to_owned())));
    }
    if let Ok(v) = t.parse::<f64>()
        && v.is_finite()
    {
        ScalarRef::Num(v)
    } else {
        ScalarRef::Expr(t.to_owned())
    }
}

pub(super) fn parse_area_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let idx_between = find_top_level_str(&body, " between ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `area <id> between <upper> and <lower> on <lo>..<hi>`",
        )
    })?;
    let id = body[..idx_between].trim();
    let after_between = &body[idx_between + " between ".len()..];
    let idx_and = find_top_level_str(after_between, " and ")
        .ok_or_else(|| DslError::new(line, 1, "expected `and <lower>` in `area`"))?;
    let upper_s = after_between[..idx_and].trim();
    let after_and = &after_between[idx_and + " and ".len()..];
    let idx_on = find_top_level_str(after_and, " on ")
        .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `area`"))?;
    let lower_s = after_and[..idx_on].trim();
    let rng = after_and[idx_on + " on ".len()..].trim();
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `area`")))?;
    let style = attrs.into_fill(ColorRole::ShadedFill, 0.25);
    Ok(make_node(
        id,
        NodeKind::AreaBetween {
            upper: parse_curve_bound(upper_s, declared_ids),
            lower: parse_curve_bound(lower_s, declared_ids),
            x_range: [parse_scalar_ref(a), parse_scalar_ref(b)],
            style,
            stroke: None,
            flat_rect: false,
        },
        attrs,
    ))
}

pub(super) fn parse_polar_area_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let idx_between = find_top_level_str(&body, " between ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `polar_area <id> between <outer> and <inner> on <lo>..<hi>`",
        )
    })?;
    let id = body[..idx_between].trim();
    let after_between = &body[idx_between + " between ".len()..];
    let idx_and = find_top_level_str(after_between, " and ")
        .ok_or_else(|| DslError::new(line, 1, "expected `and <inner>` in `polar_area`"))?;
    let outer_s = after_between[..idx_and].trim();
    let after_and = &after_between[idx_and + " and ".len()..];
    let idx_on = find_top_level_str(after_and, " on ")
        .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `polar_area`"))?;
    let inner_s = after_and[..idx_on].trim();
    let rng = after_and[idx_on + " on ".len()..].trim();
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `polar_area`")))?;

    let parse_pb = |s: &str| -> PolarBound {
        let t = s.trim();
        if declared_ids.contains(t) {
            PolarBound::Curve(NodeId(t.to_owned()))
        } else if let Ok(v) = t.parse::<f64>()
            && v.is_finite()
        {
            PolarBound::Const(ExprOrNum::Num(v))
        } else {
            PolarBound::Expr(t.to_owned())
        }
    };
    let style = attrs.into_fill(ColorRole::ShadedFill, 0.25);
    Ok(make_node(
        id,
        NodeKind::PolarArea {
            r_outer: parse_pb(outer_s),
            r_inner: parse_pb(inner_s),
            theta_range: [parse_expr_or_num(a), parse_expr_or_num(b)],
            style,
            stroke: None,
        },
        attrs,
    ))
}

pub(super) fn parse_ineq_constraint(
    s: &str,
    line: usize,
) -> Result<InequalityConstraint, DslError> {
    for (sym, op) in [
        ("<=", InequalityOp::Le),
        (">=", InequalityOp::Ge),
        ("<", InequalityOp::Lt),
        (">", InequalityOp::Gt),
    ] {
        if let Some(idx) = find_top_level_str(s, sym) {
            let lhs = s[..idx].trim();
            let rhs = s[idx + sym.len()..].trim();
            if lhs.is_empty() || rhs.is_empty() {
                return Err(DslError::new(
                    line,
                    1,
                    format!("incomplete inequality `{s}`"),
                ));
            }
            let expr = if rhs == "0" {
                lhs.to_owned()
            } else {
                format!("({lhs}) - ({rhs})")
            };
            return Ok(InequalityConstraint { expr, op });
        }
    }
    Err(
        DslError::new(line, 1, format!("invalid inequality constraint `{s}`"))
            .with_hint("expected `<=`, `<`, `>=`, or `>`"),
    )
}

pub(super) fn parse_region_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once(':')
        .ok_or_else(|| DslError::new(line, 1, "expected `region <id>: <c1>, <c2>, ...`"))?;
    let id = id_part.trim();
    let mut constraints = Vec::new();
    for part in split_top_level(rhs, ',') {
        let part = part.trim();
        if !part.is_empty() {
            constraints.push(parse_ineq_constraint(part, line)?);
        }
    }
    let style = attrs.into_fill(ColorRole::ShadedFill, 0.35);
    let border = attrs.border.clone().map(|c| StrokeStyle {
        color: c,
        width: attrs.border_width.unwrap_or(1.6),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Solid),
        opacity: 1.0,
    });
    let resolution = attrs.res.unwrap_or(80);
    Ok(make_node(
        id,
        NodeKind::InequalityRegion {
            constraints,
            style,
            border,
            resolution,
        },
        attrs,
    ))
}

pub(super) fn parse_band_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once(':')
        .ok_or_else(|| DslError::new(line, 1, "expected `band <id>: x|y in <lo>..<hi>`"))?;
    let id = id_part.trim();
    let tokens = split_space_tokens(rhs);
    if tokens.len() != 3 || tokens[1] != "in" {
        return Err(DslError::new(
            line,
            1,
            "expected `x in a..b` or `y in a..b`",
        ));
    }
    let (a, b) = split_range_op(tokens[2])
        .ok_or_else(|| DslError::new(line, 1, format!("invalid band range `{}`", tokens[2])))?;
    let pair = [parse_expr_or_num(a), parse_expr_or_num(b)];
    let span = match tokens[0] {
        "y" => BandSpan::Horizontal(pair),
        "x" => BandSpan::Vertical(pair),
        other => {
            return Err(DslError::new(
                line,
                1,
                format!("expected `x` or `y` in band, got `{other}`"),
            ));
        }
    };
    let fill = attrs.into_fill(ColorRole::ShadedFill, 0.22);
    let border = attrs.border.clone().map(|c| StrokeStyle {
        color: c,
        width: attrs.border_width.unwrap_or(1.4),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Dashed),
        opacity: 0.9,
    });
    Ok(make_node(id, NodeKind::Band { span, fill, border }, attrs))
}

pub(super) fn parse_interval_bound(s: &str) -> IntervalBound {
    let t = s.trim();
    if t == "-inf" {
        IntervalBound::Inf(InfBound::NegInf)
    } else if t == "inf" || t == "+inf" {
        IntervalBound::Inf(InfBound::PosInf)
    } else {
        IntervalBound::Finite(parse_expr_or_num(t))
    }
}

pub(super) fn parse_interval_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once(':')
        .ok_or_else(|| DslError::new(line, 1, "expected `interval <id>: [a..b]` or `(a..b]`"))?;
    let id = id_part.trim();
    let dom = rhs.trim();
    let (left_closed, inner) = if let Some(s) = dom.strip_prefix('[') {
        (true, s)
    } else if let Some(s) = dom.strip_prefix('(') {
        (false, s)
    } else {
        return Err(DslError::new(
            line,
            1,
            "interval must start with `[` or `(`",
        ));
    };
    let (right_closed, inner) = if let Some(s) = inner.strip_suffix(']') {
        (true, s)
    } else if let Some(s) = inner.strip_suffix(')') {
        (false, s)
    } else {
        return Err(DslError::new(line, 1, "interval must end with `]` or `)`"));
    };
    let (a, b) = split_range_op(inner)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid interval range `{dom}`")))?;
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    let fill = attrs.optional_fill();
    let level = attrs.level.unwrap_or(0.5);
    Ok(make_node(
        id,
        NodeKind::Interval {
            range: [parse_interval_bound(a), parse_interval_bound(b)],
            left_closed,
            right_closed,
            level,
            style,
            fill,
        },
        attrs,
    ))
}

pub(super) fn parse_asymptote_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body.split_once(':').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `asymptote <id>: x = c` or `y = c` or `oblique(k, b)`",
        )
    })?;
    let id = id_part.trim();
    let rhs = rhs.trim();
    let orientation = if let Some(inner) = strip_call(rhs, "oblique") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 {
            return Err(DslError::new(line, 1, "oblique(k, b) requires 2 arguments"));
        }
        AsymptoteKind::Oblique {
            k: parse_expr_or_num(parts[0]),
            b: parse_expr_or_num(parts[1]),
        }
    } else if let Some((lhs, val)) = rhs.split_once('=') {
        match lhs.trim() {
            "x" => AsymptoteKind::Vertical(parse_expr_or_num(val)),
            "y" => AsymptoteKind::Horizontal(parse_expr_or_num(val)),
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("invalid asymptote lhs `{other}`"),
                ));
            }
        }
    } else {
        return Err(DslError::new(line, 1, "invalid asymptote syntax"));
    };
    let mut style = attrs.into_stroke(ColorRole::Auxiliary);
    if attrs.dash.is_none() {
        style.dash = DashPattern::Dashed;
    }
    Ok(make_node(
        id,
        NodeKind::Asymptote { orientation, style },
        attrs,
    ))
}

pub(super) fn parse_line_ref(s: &str, line: usize) -> Result<LineRef, DslError> {
    let t = s.trim();
    if t == "xaxis" || t == "x_axis" {
        return Ok(LineRef::XAxis);
    }
    if t == "yaxis" || t == "y_axis" {
        return Ok(LineRef::YAxis);
    }
    if let Some((a, b)) = split_range_op(t) {
        return Ok(LineRef::Through([
            NodeId(a.to_owned()),
            NodeId(b.to_owned()),
        ]));
    }
    if t.is_empty() {
        return Err(DslError::new(line, 1, "empty line reference"));
    }
    Ok(LineRef::Node(NodeId(t.to_owned())))
}

pub(super) fn parse_point_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `point <id> = (x, y)` or constructor"))?;
    let id = id_part.trim();
    let rhs = rhs.trim();

    let def = if let Some(inner) = strip_parens(rhs) {
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "point `(x, y)` requires 2 coordinates",
            ));
        }
        PointDef::Free {
            x: parse_expr_or_num(parts[0]),
            y: parse_expr_or_num(parts[1]),
        }
    } else if let Some(inner) = strip_call(rhs, "on") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "on(curve, param) requires 2 arguments",
            ));
        }
        PointDef::OnCurve {
            curve: NodeId(parts[0].trim().to_owned()),
            param: parse_expr_or_num(parts[1]),
        }
    } else if let Some(inner) = strip_call(rhs, "mid") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 {
            return Err(DslError::new(line, 1, "mid(a, b) requires 2 point IDs"));
        }
        PointDef::Midpoint {
            a: NodeId(parts[0].trim().to_owned()),
            b: NodeId(parts[1].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "foot") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "foot(point, line_ref) requires 2 arguments",
            ));
        }
        PointDef::FootOfPerpendicular {
            point: NodeId(parts[0].trim().to_owned()),
            to: parse_line_ref(parts[1], line)?,
        }
    } else if let Some(inner) = strip_call(rhs, "intersect") {
        let parts = split_top_level(inner, ',');
        if parts.len() < 2 || parts.len() > 3 {
            return Err(DslError::new(
                line,
                1,
                "intersect(a, b [, selector]) requires 2 or 3 arguments",
            ));
        }
        let selector = match parts.get(2).map(|s| s.trim()) {
            None | Some("unique") => IntersectionSelector::Unique,
            Some("leftmost") => IntersectionSelector::Leftmost,
            Some("rightmost") => IntersectionSelector::Rightmost,
            Some("topmost") => IntersectionSelector::Topmost,
            Some("bottommost") => IntersectionSelector::Bottommost,
            Some(sel) => {
                if let Some(i) = strip_call(sel, "index") {
                    let idx = i
                        .parse::<usize>()
                        .map_err(|_| DslError::new(line, 1, format!("invalid index `{i}`")))?;
                    IntersectionSelector::Index(idx)
                } else if let Some(b) = strip_call(sel, "bracket") {
                    let (x0, x1) = split_range_op(b)
                        .ok_or_else(|| DslError::new(line, 1, "bracket(lo..hi) requires range"))?;
                    IntersectionSelector::Bracket {
                        x_range: [parse_expr_or_num(x0), parse_expr_or_num(x1)],
                    }
                } else {
                    return Err(DslError::new(
                        line,
                        1,
                        format!("unknown intersection selector `{sel}`"),
                    ));
                }
            }
        };
        PointDef::Intersection {
            a: NodeId(parts[0].trim().to_owned()),
            b: NodeId(parts[1].trim().to_owned()),
            selector,
        }
    } else if let Some(inner) = strip_call(rhs, "circumcenter") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "circumcenter(a, b, c) requires 3 points",
            ));
        }
        PointDef::Circumcenter {
            a: NodeId(parts[0].trim().to_owned()),
            b: NodeId(parts[1].trim().to_owned()),
            c: NodeId(parts[2].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "extrema") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "extrema(curve, min|max|stationary, lo..hi) requires 3 arguments",
            ));
        }
        let mode = match parts[1].trim() {
            "min" => ExtremaMode::Min,
            "max" => ExtremaMode::Max,
            "stationary" => ExtremaMode::Stationary,
            m => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("invalid extrema mode `{m}`"),
                ));
            }
        };
        let (a, b) = split_range_op(parts[2])
            .ok_or_else(|| DslError::new(line, 1, "expected `lo..hi` in extrema"))?;
        PointDef::Extrema {
            curve: NodeId(parts[0].trim().to_owned()),
            x_bracket: [parse_expr_or_num(a), parse_expr_or_num(b)],
            mode,
        }
    } else {
        return Err(DslError::new(
            line,
            1,
            format!("unrecognized point constructor `{rhs}`"),
        ));
    };

    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let style = PointStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::PointFill)),
        ..Default::default()
    };
    Ok(make_node(id, NodeKind::Point { def, marker, style }, attrs))
}

pub(super) fn parse_tangent_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let idx_of = find_top_level_str(&body, " of ")
        .ok_or_else(|| DslError::new(line, 1, "expected `tangent <id> of <curve> at <pt_or_x>`"))?;
    let id = body[..idx_of].trim();
    let after_of = &body[idx_of + 4..];
    let idx_at = find_top_level_str(after_of, " at ")
        .ok_or_else(|| DslError::new(line, 1, "expected `at <pt_or_x>` in `tangent`"))?;
    let curve = NodeId(after_of[..idx_at].trim().to_owned());
    let at_raw = after_of[idx_at + 4..].trim();
    let at = if let Ok(v) = at_raw.parse::<f64>()
        && v.is_finite()
    {
        TangentAt::Num(v)
    } else if at_raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !at_raw.is_empty()
    {
        TangentAt::Point(NodeId(at_raw.to_owned()))
    } else {
        TangentAt::Tagged(TangentAtTagged::Param(parse_expr_or_num(at_raw)))
    };

    let style = attrs.into_stroke(ColorRole::Accent);
    let normal = attrs.normal;
    let span = attrs.span.clone().unwrap_or_default();
    Ok(make_node(
        id,
        NodeKind::TangentLine {
            curve,
            at,
            normal,
            span,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_segment_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `segment <id> = <a> -- <b>`"))?;
    let id = id_part.trim();
    let (a, b, arrow_start, arrow_end) = if let Some((l, r)) = rhs.split_once("<->") {
        (l.trim(), r.trim(), true, true)
    } else if let Some((l, r)) = rhs.split_once("->") {
        (l.trim(), r.trim(), false, true)
    } else if let Some((l, r)) = rhs.split_once("<-") {
        (l.trim(), r.trim(), true, false)
    } else if let Some((l, r)) = rhs.split_once("--") {
        (l.trim(), r.trim(), false, false)
    } else {
        return Err(DslError::new(
            line,
            1,
            "expected `--`, `->`, `<-`, or `<->` in segment",
        ));
    };
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    Ok(make_node(
        id,
        NodeKind::Segment {
            a: parse_vec2_endpoint(a, line)?,
            b: parse_vec2_endpoint(b, line)?,
            arrow_start,
            arrow_end,
            arrow_size_px,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_line_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body.split_once('=').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `line <id> = through(a, b)|ray(a, b)|perp(p, ref)|parallel(p, ref)`",
        )
    })?;
    let id = id_part.trim();
    let def = if let Some(inner) = strip_call(rhs, "through") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(line, 1, "through(a, b) requires 2 points"));
        }
        LineDef::Through {
            a: NodeId(p[0].trim().to_owned()),
            b: NodeId(p[1].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "ray") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "ray(origin, through) requires 2 points",
            ));
        }
        LineDef::Ray {
            origin: NodeId(p[0].trim().to_owned()),
            through: NodeId(p[1].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "perp") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "perp(point, line_ref) requires 2 arguments",
            ));
        }
        LineDef::Perpendicular {
            point: NodeId(p[0].trim().to_owned()),
            to: parse_line_ref(p[1], line)?,
        }
    } else if let Some(inner) = strip_call(rhs, "parallel") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "parallel(point, line_ref) requires 2 arguments",
            ));
        }
        LineDef::Parallel {
            point: NodeId(p[0].trim().to_owned()),
            to: parse_line_ref(p[1], line)?,
        }
    } else {
        return Err(DslError::new(line, 1, format!("unknown line def `{rhs}`")));
    };
    let style = attrs.into_stroke(ColorRole::Auxiliary);
    Ok(make_node(id, NodeKind::Line { def, style }, attrs))
}

pub(super) fn parse_circle_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, raw_rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `circle <id> = (center, radius)`"))?;
    let id = id_part.trim();
    let rhs = raw_rhs.trim();
    let def = if let Some(inner) = strip_parens(rhs)
        .or_else(|| strip_call(rhs, "center_radius"))
        .or_else(|| strip_call(rhs, "center"))
    {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "circle(center, radius) requires 2 arguments",
            ));
        }
        CircleDef::CenterRadius {
            center: NodeId(p[0].trim().to_owned()),
            radius: parse_expr_or_num(p[1]),
        }
    } else if let Some(inner) = strip_call(rhs, "through") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "through(center, pt) requires 2 points",
            ));
        }
        CircleDef::CenterThrough {
            center: NodeId(p[0].trim().to_owned()),
            through: NodeId(p[1].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "circumcircle") {
        let p = split_top_level(inner, ',');
        if p.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "circumcircle(a, b, c) requires 3 points",
            ));
        }
        CircleDef::Circumcircle {
            a: NodeId(p[0].trim().to_owned()),
            b: NodeId(p[1].trim().to_owned()),
            c: NodeId(p[2].trim().to_owned()),
        }
    } else {
        return Err(DslError::new(
            line,
            1,
            format!("unknown circle def `{rhs}`"),
        ));
    };
    let style = attrs.into_stroke(ColorRole::SecondaryCurve);
    let fill = attrs.optional_fill();
    Ok(make_node(id, NodeKind::Circle { def, style, fill }, attrs))
}

pub(super) fn parse_polygon_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `polygon <id> = (A, B, C, ...)`"))?;
    let id = id_part.trim();
    let inner = strip_parens(rhs)
        .ok_or_else(|| DslError::new(line, 1, "expected `(v1, v2, ...)` in polygon"))?;
    let vertices: Vec<NodeId> = split_top_level(inner, ',')
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| NodeId(s.to_owned()))
        .collect();
    let fill = attrs.optional_fill();
    let stroke = Some(attrs.into_stroke(ColorRole::PrimaryCurve));
    Ok(make_node(
        id,
        NodeKind::Polygon {
            vertices,
            stroke,
            fill,
        },
        attrs,
    ))
}

pub(super) fn parse_angle_stmt(
    rest: &str,
    right_angle: bool,
    line: usize,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `angle <id> = (A, V, B)`"))?;
    let id = id_part.trim();
    let inner = strip_parens(rhs).ok_or_else(|| DslError::new(line, 1, "expected `(A, V, B)`"))?;
    let pts = split_top_level(inner, ',');
    if pts.len() != 3 {
        return Err(DslError::new(
            line,
            1,
            "angle requires 3 points `(A, V, B)`",
        ));
    }
    let mark = if right_angle {
        AngleMarkKind::RightAngle { size_px: 11.0 }
    } else {
        AngleMarkKind::Arc {
            radius_px: 24.0,
            count: 1,
        }
    };
    let style = attrs.into_stroke(ColorRole::Accent);
    let fill = attrs.optional_fill();
    Ok(make_node(
        id,
        NodeKind::AngleMark {
            a: NodeId(pts[0].trim().to_owned()),
            vertex: NodeId(pts[1].trim().to_owned()),
            b: NodeId(pts[2].trim().to_owned()),
            mark,
            style,
            fill,
        },
        attrs,
    ))
}

pub(super) fn parse_brace_endpoint(s: &str, line: usize) -> Result<BraceEndpoint, DslError> {
    if let Some(inner) = strip_parens(s) {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "brace endpoint `(x, y)` requires 2 coordinates",
            ));
        }
        Ok(BraceEndpoint::World {
            x: parse_expr_or_num(p[0]),
            y: parse_expr_or_num(p[1]),
        })
    } else {
        Ok(BraceEndpoint::Node(NodeId(s.trim().to_owned())))
    }
}

pub(super) fn parse_brace_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `brace <id> = (a, b)`"))?;
    let id = id_part.trim();
    let inner =
        strip_parens(rhs).ok_or_else(|| DslError::new(line, 1, "expected `(a, b)` in brace"))?;
    let parts = split_top_level(inner, ',');
    if parts.len() != 2 {
        return Err(DslError::new(
            line,
            1,
            "brace requires 2 endpoints `(a, b)`",
        ));
    }
    let style = attrs.into_stroke(ColorRole::Axis);
    let side = attrs.side.unwrap_or(BraceSide::Left);
    let amplitude_px = attrs.amp.unwrap_or(10.0);
    let offset_px = attrs.offset.unwrap_or(4.0);
    Ok(make_node(
        id,
        NodeKind::Brace {
            a: parse_brace_endpoint(parts[0], line)?,
            b: parse_brace_endpoint(parts[1], line)?,
            side,
            amplitude_px,
            offset_px,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_label_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let idx_at = find_top_level_str(&body, " at ")
        .ok_or_else(|| DslError::new(line, 1, "expected `label <id> at <anchor> \"<latex>\"`"))?;
    let id = body[..idx_at].trim();
    let after_at = body[idx_at + 4..].trim();
    let tokens = split_space_tokens(after_at);
    if tokens.len() < 2 {
        return Err(DslError::new(
            line,
            1,
            "expected `<anchor> \"<latex>\"` after `at`",
        ));
    }
    let anchor_str = tokens[0];
    let latex = unquote(&tokens[1..].join(" "));
    let anchor = if let Some(inner) = strip_call(anchor_str, "mid") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(line, 1, "mid(a, b) requires 2 points"));
        }
        LabelAnchor::Midpoint([
            NodeId(p[0].trim().to_owned()),
            NodeId(p[1].trim().to_owned()),
        ])
    } else if let Some(inner) = strip_call(anchor_str, "centroid") {
        LabelAnchor::RegionCentroid(NodeId(inner.trim().to_owned()))
    } else if let Some(inner) = strip_parens(anchor_str) {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "world anchor `(x, y)` requires 2 coordinates",
            ));
        }
        LabelAnchor::World {
            x: parse_expr_or_num(p[0]),
            y: parse_expr_or_num(p[1]),
        }
    } else {
        LabelAnchor::Node(NodeId(anchor_str.to_owned()))
    };

    let color = attrs.color.clone();
    let font_size = attrs.font_size;
    let placement = attrs.label_pos.clone().unwrap_or_default();
    Ok(make_node(
        id,
        NodeKind::Label {
            anchor,
            latex,
            font_size,
            color,
            placement,
        },
        attrs,
    ))
}

pub(super) fn parse_scan_arrow_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let in_idx = find_top_level_str(&body, " in ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `scan_arrow id in <region>, dir=vertical|horizontal|polar, at=<expr>`",
        )
    })?;
    let id = body[..in_idx].trim();
    let region = body[in_idx + 4..].trim();
    let direction = attrs.dir.unwrap_or(ScanDirection::Vertical);
    let at = attrs
        .at
        .clone()
        .ok_or_else(|| DslError::new(line, 1, "scan_arrow requires `at=<expr>`"))?;
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let show_endpoints = attrs.show_endpoints.unwrap_or(true);
    let style = attrs.into_stroke(ColorRole::Accent);

    Ok(make_node(
        id,
        NodeKind::ScanArrow {
            region: NodeId(region.to_owned()),
            direction,
            at,
            arrow_size_px,
            show_endpoints,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_slice_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, upper, lower, rng) = if let Some(idx_between) = find_top_level_str(&body, " between ")
    {
        let id = body[..idx_between].trim();
        let after_b = &body[idx_between + " between ".len()..];
        let idx_and = find_top_level_str(after_b, " and ")
            .ok_or_else(|| DslError::new(line, 1, "expected `and <lower>` in `slice`"))?;
        let upper_s = after_b[..idx_and].trim();
        let after_and = &after_b[idx_and + " and ".len()..];
        let idx_on = find_top_level_str(after_and, " on ")
            .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `slice`"))?;
        let lower_s = after_and[..idx_on].trim();
        let rng = after_and[idx_on + 4..].trim();
        (
            id,
            parse_curve_bound(upper_s, declared_ids),
            parse_curve_bound(lower_s, declared_ids),
            rng,
        )
    } else if let Some(idx_of) = find_top_level_str(&body, " of ") {
        let id = body[..idx_of].trim();
        let after_of = &body[idx_of + 4..];
        let idx_on = find_top_level_str(after_of, " on ")
            .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `slice`"))?;
        let curve_s = after_of[..idx_on].trim();
        let rng = after_of[idx_on + 4..].trim();
        (
            id,
            parse_curve_bound(curve_s, declared_ids),
            CurveBound::Const(ExprOrNum::Num(0.0)),
            rng,
        )
    } else {
        return Err(DslError::new(
            line,
            1,
            "expected `slice id of <curve> on a..b` or `slice id between <u> and <l> on a..b`",
        ));
    };
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `slice`")))?;
    let fill = attrs.into_fill(ColorRole::Accent, 0.35);
    let stroke = Some(StrokeStyle {
        color: attrs
            .border
            .clone()
            .or_else(|| attrs.color.clone())
            .unwrap_or(ColorSpec::Role(ColorRole::Accent)),
        width: attrs.border_width.or(attrs.width).unwrap_or(1.4),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Solid),
        opacity: 1.0,
    });
    Ok(make_node(
        id,
        NodeKind::AreaBetween {
            upper,
            lower,
            x_range: [parse_scalar_ref(a), parse_scalar_ref(b)],
            style: fill,
            stroke,
            flat_rect: true,
        },
        attrs,
    ))
}

pub(super) fn parse_polar_slice_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let parse_pb = |s: &str| -> PolarBound {
        let t = s.trim();
        if declared_ids.contains(t) {
            PolarBound::Curve(NodeId(t.to_owned()))
        } else if let Ok(v) = t.parse::<f64>()
            && v.is_finite()
        {
            PolarBound::Const(ExprOrNum::Num(v))
        } else {
            PolarBound::Expr(t.to_owned())
        }
    };
    let (id, r_outer, r_inner, rng) = if let Some(idx_between) =
        find_top_level_str(&body, " between ")
    {
        let id = body[..idx_between].trim();
        let after_b = &body[idx_between + " between ".len()..];
        let idx_and = find_top_level_str(after_b, " and ")
            .ok_or_else(|| DslError::new(line, 1, "expected `and <inner>` in `polar_slice`"))?;
        let outer_s = after_b[..idx_and].trim();
        let after_and = &after_b[idx_and + " and ".len()..];
        let idx_on = find_top_level_str(after_and, " on ")
            .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `polar_slice`"))?;
        let inner_s = after_and[..idx_on].trim();
        let rng = after_and[idx_on + 4..].trim();
        (id, parse_pb(outer_s), parse_pb(inner_s), rng)
    } else if let Some(idx_of) = find_top_level_str(&body, " of ") {
        let id = body[..idx_of].trim();
        let after_of = &body[idx_of + 4..];
        let idx_on = find_top_level_str(after_of, " on ")
            .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `polar_slice`"))?;
        let curve_s = after_of[..idx_on].trim();
        let rng = after_of[idx_on + 4..].trim();
        (
            id,
            parse_pb(curve_s),
            PolarBound::Const(ExprOrNum::Num(0.0)),
            rng,
        )
    } else {
        return Err(DslError::new(
            line,
            1,
            "expected `polar_slice id of <curve> on a..b` or `polar_slice id between <o> and <i> on a..b`",
        ));
    };
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `polar_slice`")))?;
    let fill = attrs.into_fill(ColorRole::Accent, 0.35);
    let stroke = Some(StrokeStyle {
        color: attrs
            .border
            .clone()
            .or_else(|| attrs.color.clone())
            .unwrap_or(ColorSpec::Role(ColorRole::Accent)),
        width: attrs.border_width.or(attrs.width).unwrap_or(1.4),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Solid),
        opacity: 1.0,
    });
    Ok(make_node(
        id,
        NodeKind::PolarArea {
            r_outer,
            r_inner,
            theta_range: [parse_expr_or_num(a), parse_expr_or_num(b)],
            style: fill,
            stroke,
        },
        attrs,
    ))
}

pub(super) fn parse_point2d_list(s: &str, line: usize) -> Result<Vec<[ExprOrNum; 2]>, DslError> {
    let t = s.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .ok_or_else(|| DslError::new(line, 1, "expected point list `[(x1, y1), ...]`"))?;
    let mut out = Vec::new();
    for item in split_top_level(inner, ',') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        let coords = strip_parens(item).ok_or_else(|| {
            DslError::new(line, 1, format!("expected `(x, y)` pair, got `{item}`"))
        })?;
        let p = split_top_level(coords, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                format!("expected 2 coordinates `(x, y)`, got `{item}`"),
            ));
        }
        out.push([parse_expr_or_num(p[0]), parse_expr_or_num(p[1])]);
    }
    Ok(out)
}

pub(super) fn parse_pmf_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `pmf id = [(x1, y1), ...]`"))?;
    let id = id_part.trim();
    let points = parse_point2d_list(rhs, line)?;
    let dot_radius_px = attrs.dot_radius.unwrap_or(4.0);
    let style = attrs.into_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        id,
        NodeKind::StemPlot {
            points,
            dot_radius_px,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_cdf_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `cdf id = [(x1, y1), ...] [on a..b]`"))?;
    let id = id_part.trim();
    let (list_s, domain) = split_on_domain(rhs, line)?;
    let points = parse_point2d_list(list_s, line)?;
    let show_jumps = attrs.show_jumps.unwrap_or(true);
    let style = attrs.into_stroke(ColorRole::SecondaryCurve);
    Ok(make_node(
        id,
        NodeKind::StepPlot {
            points,
            domain,
            show_jumps,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_vec2_endpoint(s: &str, line: usize) -> Result<VecEndpoint2d, DslError> {
    let t = s.trim();
    if let Some(inner) = strip_parens(t) {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                format!("expected 2 coordinates `(x, y)`, got `{t}`"),
            ));
        }
        Ok(VecEndpoint2d::World([
            parse_expr_or_num(p[0]),
            parse_expr_or_num(p[1]),
        ]))
    } else {
        Ok(VecEndpoint2d::Node(NodeId(t.to_owned())))
    }
}

pub(super) fn parse_vector2d_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body.split_once('=').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `vector id = (x, y)` or `vector id = A -> B`",
        )
    })?;
    let id = id_part.trim();
    let (from, to) = if let Some((a, b)) = rhs.split_once("->") {
        (parse_vec2_endpoint(a, line)?, parse_vec2_endpoint(b, line)?)
    } else {
        (
            VecEndpoint2d::World([ExprOrNum::Num(0.0), ExprOrNum::Num(0.0)]),
            parse_vec2_endpoint(rhs, line)?,
        )
    };
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let style = attrs.into_stroke(ColorRole::Accent);
    Ok(make_node(
        id,
        NodeKind::Segment {
            a: from,
            b: to,
            arrow_start: false,
            arrow_end: true,
            arrow_size_px,
            style,
        },
        attrs,
    ))
}
