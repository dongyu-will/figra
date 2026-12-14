use super::DSL_KEYWORDS;
use super::DesugarCtx;
use super::attrs::{DropsAttr, split_body_and_attrs};
use super::make_node;
use super::tokens::{
    find_top_level_str, parse_expr_or_num, parse_f64, split_range_op, split_space_tokens,
    split_top_level, strip_call, strip_parens, unquote,
};
use crate::error::{DslError, suggest_closest};
use figra_scene::{
    AngleMarkKind, AsymptoteKind, BandSpan, BraceEndpoint, BraceSide, CalloutStyle, CircleDef,
    ColorRole, ColorSpec, CurveBound, DashPattern, DataPoint, ExprOrNum, ExtremaMode,
    InequalityConstraint, InequalityOp, InfBound, IntersectionSelector, IntervalBound, LabelAnchor,
    LabelPlacement, LineDef, LineRef, NodeId, NodeKind, PiecewiseBranch, PointCoordRef, PointDef,
    PointMarker, PointStyle, PolarBound, RiemannMode, ScalarRef, ScanDirection, SceneNode,
    SeriesInterpolation, StrokeStyle, TangentAt, TangentAtTagged, VecEndpoint2d,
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

pub(super) fn parse_function_shorthand(
    stmt: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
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
    let (id, var) = if lhs.trim() == "y" {
        (ctx.next_anon(declared_ids, &[]), "x")
    } else {
        match split_fn_signature(lhs, line) {
            Ok((id, var)) => (id.to_owned(), var),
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
        }
    };
    let (expr, domain) = split_on_domain(rhs, line)?;
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        &id,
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
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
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
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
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

    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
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

pub(super) fn parse_implicit_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_colon(&body, ctx, declared_ids);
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
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        &id,
        NodeKind::ImplicitPlot { expr, style },
        attrs,
    ))
}

pub(super) fn parse_slope_field_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_colon(&body, ctx, declared_ids);
    let dy_dx_expr = rhs
        .trim()
        .strip_prefix("dy/dx")
        .and_then(|s| s.trim_start().strip_prefix('='))
        .unwrap_or(rhs)
        .trim()
        .to_owned();
    let (grid_x, grid_y) = attrs.grid.unwrap_or((15, 13));
    let length_factor = attrs.length.unwrap_or(0.6);
    let style = attrs.to_stroke(ColorRole::Auxiliary);
    Ok(make_node(
        &id,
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
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, upper, lower, rng) = match split_interval_area_form(&body, ctx, declared_ids) {
        Some(IntervalAreaForm::Between { id, rest }) => {
            let (upper_s, lower_s, rng) = parse_interval_between_args(rest, line, "area", "lower")?;
            (
                id,
                parse_curve_bound(upper_s, declared_ids),
                parse_curve_bound(lower_s, declared_ids),
                rng,
            )
        }
        Some(IntervalAreaForm::Of { id, rest }) => {
            let (curve_s, rng) = parse_interval_of_args(rest, line, "area")?;
            (
                id,
                parse_curve_bound(curve_s, declared_ids),
                CurveBound::Const(ExprOrNum::Num(0.0)),
                rng,
            )
        }
        None => {
            return Err(DslError::new(
                line,
                1,
                "expected `area [<id>] between <upper> and <lower> on <lo>..<hi>` or `area [<id>] of <curve> on <lo>..<hi>`",
            ));
        }
    };
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `area`")))?;
    let style = attrs.to_fill(ColorRole::ShadedFill, 0.25);
    Ok(make_node(
        &id,
        NodeKind::AreaBetween {
            upper,
            lower,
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
    ctx: &mut DesugarCtx,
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
    let (id, r_outer, r_inner, rng) = match split_interval_area_form(&body, ctx, declared_ids) {
        Some(IntervalAreaForm::Between { id, rest }) => {
            let (outer_s, inner_s, rng) =
                parse_interval_between_args(rest, line, "polar_area", "inner")?;
            (id, parse_pb(outer_s), parse_pb(inner_s), rng)
        }
        Some(IntervalAreaForm::Of { id, rest }) => {
            let (curve_s, rng) = parse_interval_of_args(rest, line, "polar_area")?;
            (
                id,
                parse_pb(curve_s),
                PolarBound::Const(ExprOrNum::Num(0.0)),
                rng,
            )
        }
        None => {
            return Err(DslError::new(
                line,
                1,
                "expected `polar_area [<id>] between <outer> and <inner> on <lo>..<hi>` or `polar_area [<id>] of <curve> on <lo>..<hi>`",
            ));
        }
    };
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `polar_area`")))?;

    let style = attrs.to_fill(ColorRole::ShadedFill, 0.25);
    Ok(make_node(
        &id,
        NodeKind::PolarArea {
            r_outer,
            r_inner,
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

pub(super) fn parse_region_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_colon(&body, ctx, declared_ids);
    let mut constraints = Vec::new();
    for part in split_top_level(rhs, ',') {
        let part = part.trim();
        if !part.is_empty() {
            constraints.push(parse_ineq_constraint(part, line)?);
        }
    }
    let style = attrs.to_fill(ColorRole::ShadedFill, 0.35);
    let border = attrs.border.clone().map(|c| StrokeStyle {
        color: c,
        width: attrs.border_width.unwrap_or(1.6),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Solid),
        opacity: 1.0,
    });
    let resolution = attrs.res.unwrap_or(80);
    Ok(make_node(
        &id,
        NodeKind::InequalityRegion {
            constraints,
            style,
            border,
            resolution,
        },
        attrs,
    ))
}

pub(super) fn parse_band_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_colon(&body, ctx, declared_ids);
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
    let fill = attrs.to_fill(ColorRole::ShadedFill, 0.22);
    let border = attrs.border.clone().map(|c| StrokeStyle {
        color: c,
        width: attrs.border_width.unwrap_or(1.4),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Dashed),
        opacity: 0.9,
    });
    Ok(make_node(&id, NodeKind::Band { span, fill, border }, attrs))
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

pub(super) fn parse_interval_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_colon(&body, ctx, declared_ids);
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
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let fill = attrs.optional_fill();
    let level = attrs.level.unwrap_or(0.5);
    Ok(make_node(
        &id,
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

pub(super) fn parse_asymptote_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = if let Some(colon_idx) = find_top_level_str(&body, ":") {
        (
            body[..colon_idx].trim().to_owned(),
            body[colon_idx + 1..].trim(),
        )
    } else {
        (ctx.next_anon(declared, &[]), body.trim())
    };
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
    let mut style = attrs.to_stroke(ColorRole::Auxiliary);
    if attrs.dash.is_none() {
        style.dash = DashPattern::Dashed;
    }
    Ok(make_node(
        &id,
        NodeKind::Asymptote { orientation, style },
        attrs,
    ))
}

pub(super) fn split_opt_eq<'a>(
    body: &'a str,
    ctx: &mut DesugarCtx,
    declared: &HashSet<String>,
) -> (String, &'a str) {
    if let Some(eq_idx) = find_top_level_str(body, "=") {
        (body[..eq_idx].trim().to_owned(), body[eq_idx + 1..].trim())
    } else {
        (ctx.next_anon(declared, &[]), body.trim())
    }
}

pub(super) fn split_opt_colon<'a>(
    body: &'a str,
    ctx: &mut DesugarCtx,
    declared: &HashSet<String>,
) -> (String, &'a str) {
    if let Some(colon_idx) = find_top_level_str(body, ":") {
        (
            body[..colon_idx].trim().to_owned(),
            body[colon_idx + 1..].trim(),
        )
    } else {
        (ctx.next_anon(declared, &[]), body.trim())
    }
}

pub(super) fn split_opt_kw<'a>(
    body: &'a str,
    kw: &str,
    ctx: &mut DesugarCtx,
    declared: &HashSet<String>,
) -> Option<(String, &'a str)> {
    let t = body.trim();
    let lead = format!("{kw} ");
    if let Some(after_kw) = t.strip_prefix(&lead) {
        let after_trimmed = after_kw.trim_start();
        if let Some(after_second) = after_trimmed.strip_prefix(&lead) {
            return Some((kw.to_owned(), after_second.trim()));
        }
        return Some((ctx.next_anon(declared, &[]), after_trimmed));
    }
    let mid = format!(" {kw} ");
    if let Some(idx) = find_top_level_str(t, &mid) {
        return Some((t[..idx].trim().to_owned(), t[idx + mid.len()..].trim()));
    }
    None
}

enum IntervalAreaForm<'a> {
    Between { id: String, rest: &'a str },
    Of { id: String, rest: &'a str },
}

fn split_interval_area_form<'a>(
    body: &'a str,
    ctx: &mut DesugarCtx,
    declared: &HashSet<String>,
) -> Option<IntervalAreaForm<'a>> {
    let t = body.trim();
    if let Some(idx) = find_top_level_str(t, " between ") {
        return Some(IntervalAreaForm::Between {
            id: t[..idx].trim().to_owned(),
            rest: t[idx + " between ".len()..].trim(),
        });
    }
    if let Some(idx) = find_top_level_str(t, " of ") {
        return Some(IntervalAreaForm::Of {
            id: t[..idx].trim().to_owned(),
            rest: t[idx + " of ".len()..].trim(),
        });
    }
    if let Some(after) = t.strip_prefix("between ") {
        return Some(IntervalAreaForm::Between {
            id: ctx.next_anon(declared, &[]),
            rest: after.trim(),
        });
    }
    if let Some(after) = t.strip_prefix("of ") {
        return Some(IntervalAreaForm::Of {
            id: ctx.next_anon(declared, &[]),
            rest: after.trim(),
        });
    }
    None
}

fn parse_interval_between_args<'a>(
    after_between: &'a str,
    line: usize,
    stmt_name: &str,
    lower_noun: &str,
) -> Result<(&'a str, &'a str, &'a str), DslError> {
    let idx_and = find_top_level_str(after_between, " and ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            format!("expected `and <{lower_noun}>` in `{stmt_name}`"),
        )
    })?;
    let upper_s = after_between[..idx_and].trim();
    let after_and = &after_between[idx_and + " and ".len()..];
    let idx_on = find_top_level_str(after_and, " on ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            format!("expected `on <lo>..<hi>` in `{stmt_name}`"),
        )
    })?;
    let lower_s = after_and[..idx_on].trim();
    let rng = after_and[idx_on + " on ".len()..].trim();
    Ok((upper_s, lower_s, rng))
}

fn parse_interval_of_args<'a>(
    after_of: &'a str,
    line: usize,
    stmt_name: &str,
) -> Result<(&'a str, &'a str), DslError> {
    let idx_on = find_top_level_str(after_of, " on ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            format!("expected `on <lo>..<hi>` in `{stmt_name}`"),
        )
    })?;
    Ok((
        after_of[..idx_on].trim(),
        after_of[idx_on + " on ".len()..].trim(),
    ))
}

pub(super) fn parse_point_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `point <id> = (x, y)` or constructor"))?;
    let id = id_part.trim();
    let rhs = rhs.trim();
    let mut extra: Vec<SceneNode> = Vec::new();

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
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "lerp") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(line, 1, "lerp(a, b, t) requires 3 arguments"));
        }
        PointDef::Lerp {
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            t: parse_expr_or_num(parts[2]),
        }
    } else if let Some(inner) = strip_call(rhs, "polar") {
        let parts = split_top_level(inner, ',');
        match parts.len() {
            2 => PointDef::Polar {
                origin: None,
                r: parse_expr_or_num(parts[0]),
                theta: parse_expr_or_num(parts[1]),
            },
            3 => PointDef::Polar {
                origin: Some(ctx.materialize_point(parts[0], line, declared, &mut extra)?),
                r: parse_expr_or_num(parts[1]),
                theta: parse_expr_or_num(parts[2]),
            },
            _ => {
                return Err(DslError::new(
                    line,
                    1,
                    "polar([origin,] r, theta) requires 2 or 3 arguments",
                ));
            }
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
            point: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            to: ctx.materialize_line_ref(parts[1], line, declared, &mut extra)?,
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
                } else if let Some(n_inner) = strip_call(sel, "nearest") {
                    let np = split_top_level(n_inner, ',');
                    if np.len() != 2 {
                        return Err(DslError::new(
                            line,
                            1,
                            "nearest(x, y) requires 2 coordinates",
                        ));
                    }
                    IntersectionSelector::NearestTo {
                        x: parse_expr_or_num(np[0]),
                        y: parse_expr_or_num(np[1]),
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
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            c: ctx.materialize_point(parts[2], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "centroid") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "centroid(a, b, c) requires 3 points",
            ));
        }
        PointDef::Centroid {
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            c: ctx.materialize_point(parts[2], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "incenter") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "incenter(a, b, c) requires 3 points",
            ));
        }
        PointDef::Incenter {
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            c: ctx.materialize_point(parts[2], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "orthocenter") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "orthocenter(a, b, c) requires 3 points",
            ));
        }
        PointDef::Orthocenter {
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            c: ctx.materialize_point(parts[2], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "reflect") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "reflect(point, line_ref) requires 2 arguments",
            ));
        }
        PointDef::Reflect {
            point: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            over: ctx.materialize_line_ref(parts[1], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "rotate") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "rotate(point, center, angle) requires 3 arguments",
            ));
        }
        PointDef::Rotate {
            point: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            center: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            angle: parse_expr_or_num(parts[2]),
        }
    } else if let Some(inner) = strip_call(rhs, "bisector") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "bisector(a, vertex, b) requires 3 points",
            ));
        }
        PointDef::AngleBisectorFoot {
            a: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            vertex: ctx.materialize_point(parts[1], line, declared, &mut extra)?,
            b: ctx.materialize_point(parts[2], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "tangent_pt") {
        let parts = split_top_level(inner, ',');
        if parts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "tangent_pt(point, circle, 1|-1) requires 3 arguments",
            ));
        }
        let side = match parts[2].trim() {
            "1" | "+1" | "left" => 1_i8,
            "-1" | "right" => -1_i8,
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("invalid tangent_pt side `{other}` (expected 1 or -1)"),
                ));
            }
        };
        PointDef::CircleTangent {
            point: ctx.materialize_point(parts[0], line, declared, &mut extra)?,
            circle: NodeId(parts[1].trim().to_owned()),
            side,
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
    let mut style = PointStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::PointFill)),
        ..Default::default()
    };
    if let Some(r) = attrs.radius.or(attrs.size) {
        style.radius_px = r;
    }
    let drop_axes = match attrs.drops {
        None => None,
        Some(DropsAttr::Axes { x, y }) => Some((x, y)),
        Some(DropsAttr::Count(_)) => {
            return Err(DslError::new(
                line,
                1,
                "point `drops=` expects `x`, `y`, `xy`, or `none`",
            ));
        }
    };
    let drop_z = attrs.z_index.saturating_sub(1);
    let drop_stroke = StrokeStyle {
        color: attrs
            .drop_color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary)),
        width: 1.2,
        dash: attrs.drop_dash.clone().unwrap_or(DashPattern::Dashed),
        opacity: 0.75,
    };

    let node_visible = attrs.visible.unwrap_or(true);
    let node_step = attrs.step;
    let node_step_end = attrs.step_end;
    let mut out = extra;
    out.push(make_node(id, NodeKind::Point { def, marker, style }, attrs));

    if let Some((dx, dy)) = drop_axes {
        let mut add_drop = |to_axis: LineRef| {
            let fid = ctx.next_drop(declared, &out);
            let sid = ctx.next_drop(declared, &out);
            out.push(SceneNode {
                id: NodeId(fid.clone()),
                visible: node_visible,
                interactive: false,
                z_index: drop_z,
                step: node_step,
                step_end: node_step_end,
                label: None,
                kind: NodeKind::Point {
                    def: PointDef::FootOfPerpendicular {
                        point: NodeId(id.to_owned()),
                        to: to_axis,
                    },
                    marker: PointMarker::None,
                    style: PointStyle::default(),
                },
            });
            out.push(SceneNode {
                id: NodeId(sid),
                visible: node_visible,
                interactive: false,
                z_index: drop_z,
                step: node_step,
                step_end: node_step_end,
                label: None,
                kind: NodeKind::Segment {
                    a: VecEndpoint2d::Node(NodeId(id.to_owned())),
                    b: VecEndpoint2d::Node(NodeId(fid)),
                    arrow_start: false,
                    arrow_end: false,
                    arrow_size_px: 7.5,
                    ticks: 0,
                    parallel_marks: 0,
                    style: drop_stroke.clone(),
                },
            });
        };
        if dx {
            add_drop(LineRef::DrawnXAxis);
        }
        if dy {
            add_drop(LineRef::DrawnYAxis);
        }
    }

    Ok(out)
}

pub(super) fn parse_tangent_stmt(
    rest: &str,
    line: usize,
    force_normal: bool,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let trimmed = body.trim();
    let (id, after_of) = if let Some(after) = trimmed.strip_prefix("of ") {
        if let Some(after_second) = after.trim_start().strip_prefix("of ") {
            ("of".to_owned(), after_second)
        } else {
            (ctx.next_anon(declared, &[]), after)
        }
    } else {
        let idx_of = find_top_level_str(trimmed, " of ").ok_or_else(|| {
            DslError::new(
                line,
                1,
                "expected `tangent|normal [<id>] of <curve> at <pt_or_x>`",
            )
        })?;
        (trimmed[..idx_of].trim().to_owned(), &trimmed[idx_of + 4..])
    };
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

    let style = attrs.to_stroke(ColorRole::Accent);
    let normal = force_normal || attrs.normal;
    let span = attrs.span.clone().unwrap_or_default();
    Ok(make_node(
        &id,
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

pub(super) fn parse_segment_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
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
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let arrow_end = arrow_end || (!arrow_start && attrs.arrow.is_some());
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let ticks = attrs.ticks.unwrap_or(0);
    let parallel_marks = attrs.parallel.unwrap_or(0);
    Ok(make_node(
        &id,
        NodeKind::Segment {
            a: parse_vec2_endpoint(a, line)?,
            b: parse_vec2_endpoint(b, line)?,
            arrow_start,
            arrow_end,
            arrow_size_px,
            ticks,
            parallel_marks,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_line_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let mut extra = Vec::new();
    let def = if let Some(inner) = strip_call(rhs, "through") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(line, 1, "through(a, b) requires 2 points"));
        }
        LineDef::Through {
            a: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(p[1], line, declared, &mut extra)?,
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
            origin: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            through: ctx.materialize_point(p[1], line, declared, &mut extra)?,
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
            point: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            to: ctx.materialize_line_ref(p[1], line, declared, &mut extra)?,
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
            point: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            to: ctx.materialize_line_ref(p[1], line, declared, &mut extra)?,
        }
    } else {
        return Err(DslError::new(line, 1, format!("unknown line def `{rhs}`")));
    };
    let style = attrs.to_stroke(ColorRole::Auxiliary);
    extra.push(make_node(&id, NodeKind::Line { def, style }, attrs));
    Ok(extra)
}

pub(super) fn parse_circle_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let mut extra = Vec::new();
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
            center: ctx.materialize_point(p[0], line, declared, &mut extra)?,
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
            center: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            through: ctx.materialize_point(p[1], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "diameter") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(line, 1, "diameter(a, b) requires 2 points"));
        }
        CircleDef::Diameter {
            a: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(p[1], line, declared, &mut extra)?,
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
            a: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(p[1], line, declared, &mut extra)?,
            c: ctx.materialize_point(p[2], line, declared, &mut extra)?,
        }
    } else if let Some(inner) = strip_call(rhs, "incircle") {
        let p = split_top_level(inner, ',');
        if p.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "incircle(a, b, c) requires 3 points",
            ));
        }
        CircleDef::Incircle {
            a: ctx.materialize_point(p[0], line, declared, &mut extra)?,
            b: ctx.materialize_point(p[1], line, declared, &mut extra)?,
            c: ctx.materialize_point(p[2], line, declared, &mut extra)?,
        }
    } else {
        let p = split_top_level(rhs, ',');
        if p.len() == 2 && (strip_parens(p[0]).is_some() || !p[0].contains('(')) {
            CircleDef::CenterRadius {
                center: ctx.materialize_point(p[0], line, declared, &mut extra)?,
                radius: parse_expr_or_num(p[1]),
            }
        } else {
            return Err(DslError::new(
                line,
                1,
                format!("unknown circle def `{rhs}`"),
            ));
        }
    };
    let style = attrs.to_stroke(ColorRole::SecondaryCurve);
    let fill = attrs.optional_fill();
    extra.push(make_node(&id, NodeKind::Circle { def, style, fill }, attrs));
    Ok(extra)
}

pub(super) fn parse_arc_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let inner = strip_parens(rhs).unwrap_or(rhs);
    let p = split_top_level(inner, ',');
    let (center_s, radius_s, start_s, end_s) = match p.len() {
        3 => {
            let (s0, s1) = split_range_op(p[2]).ok_or_else(|| {
                DslError::new(
                    line,
                    1,
                    format!(
                        "expected `<start>..<end>` angle range in arc, got `{}`",
                        p[2]
                    ),
                )
            })?;
            (p[0], p[1], s0, s1)
        }
        4 => (p[0], p[1], p[2], p[3]),
        _ => {
            return Err(DslError::new(
                line,
                1,
                "arc expects `(center, radius, start..end)` or `(center, radius, start, end)`",
            ));
        }
    };
    let mut extra = Vec::new();
    let center = ctx.materialize_point(center_s, line, declared, &mut extra)?;
    let style = attrs.to_stroke(ColorRole::SecondaryCurve);
    let fill = attrs.optional_fill();
    let arrow_end = attrs.arrow.is_some();
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    extra.push(make_node(
        &id,
        NodeKind::Arc {
            center,
            radius: parse_expr_or_num(radius_s),
            start_angle: parse_expr_or_num(start_s),
            end_angle: parse_expr_or_num(end_s),
            arrow_start: false,
            arrow_end,
            arrow_size_px,
            style,
            fill,
        },
        attrs,
    ));
    Ok(extra)
}

pub(super) fn parse_ellipse_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let inner = strip_parens(rhs).unwrap_or(rhs);
    let p = split_top_level(inner, ',');
    if p.len() != 3 {
        return Err(DslError::new(line, 1, "ellipse expects `(center, rx, ry)`"));
    }
    let mut extra = Vec::new();
    let center = ctx.materialize_point(p[0], line, declared, &mut extra)?;
    let rotation = attrs.rot.clone().unwrap_or(ExprOrNum::Num(0.0));
    let style = attrs.to_stroke(ColorRole::SecondaryCurve);
    let fill = attrs.optional_fill();
    extra.push(make_node(
        &id,
        NodeKind::Ellipse {
            center,
            rx: parse_expr_or_num(p[1]),
            ry: parse_expr_or_num(p[2]),
            rotation,
            style,
            fill,
        },
        attrs,
    ));
    Ok(extra)
}

pub(super) fn parse_polygon_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let inner = strip_parens(rhs)
        .ok_or_else(|| DslError::new(line, 1, "expected `(v1, v2, ...)` in polygon"))?;
    let mut extra = Vec::new();
    let mut vertices = Vec::new();
    for s in split_top_level(inner, ',') {
        if !s.is_empty() {
            vertices.push(ctx.materialize_point(s, line, declared, &mut extra)?);
        }
    }
    let fill = attrs.optional_fill();
    let stroke = Some(attrs.to_stroke(ColorRole::PrimaryCurve));
    extra.push(make_node(
        &id,
        NodeKind::Polygon {
            vertices,
            stroke,
            fill,
        },
        attrs,
    ));
    Ok(extra)
}

pub(super) fn parse_angle_stmt(
    rest: &str,
    right_angle: bool,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let inner = strip_parens(rhs).ok_or_else(|| DslError::new(line, 1, "expected `(A, V, B)`"))?;
    let pts = split_top_level(inner, ',');
    if pts.len() != 3 {
        return Err(DslError::new(
            line,
            1,
            "angle requires 3 points `(A, V, B)`",
        ));
    }
    let mut extra = Vec::new();
    let a = ctx.materialize_point(pts[0], line, declared, &mut extra)?;
    let vertex = ctx.materialize_point(pts[1], line, declared, &mut extra)?;
    let b = ctx.materialize_point(pts[2], line, declared, &mut extra)?;
    let mark = if right_angle {
        AngleMarkKind::RightAngle {
            size_px: attrs.size.unwrap_or(11.0),
        }
    } else {
        AngleMarkKind::Arc {
            radius_px: attrs.radius.unwrap_or(24.0),
            count: attrs.marks.unwrap_or(1),
        }
    };
    let style = attrs.to_stroke(ColorRole::Accent);
    let fill = attrs.optional_fill();
    extra.push(make_node(
        &id,
        NodeKind::AngleMark {
            a,
            vertex,
            b,
            mark,
            style,
            fill,
        },
        attrs,
    ));
    Ok(extra)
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

pub(super) fn parse_brace_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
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
    let style = attrs.to_stroke(ColorRole::Axis);
    let side = attrs.side.unwrap_or(BraceSide::Left);
    let amplitude_px = attrs.amp.unwrap_or(10.0);
    let offset_px = attrs.offset.unwrap_or(4.0);
    Ok(make_node(
        &id,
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

fn parse_label_anchor(anchor_str: &str, line: usize) -> Result<LabelAnchor, DslError> {
    if let Some(inner) = strip_call(anchor_str, "mid") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(line, 1, "mid(a, b) requires 2 points"));
        }
        Ok(LabelAnchor::Midpoint([
            NodeId(p[0].trim().to_owned()),
            NodeId(p[1].trim().to_owned()),
        ]))
    } else if let Some(inner) = strip_call(anchor_str, "centroid") {
        Ok(LabelAnchor::RegionCentroid(NodeId(inner.trim().to_owned())))
    } else if let Some(inner) = strip_parens(anchor_str) {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "world anchor `(x, y)` requires 2 coordinates",
            ));
        }
        Ok(LabelAnchor::World {
            x: parse_expr_or_num(p[0]),
            y: parse_expr_or_num(p[1]),
        })
    } else {
        Ok(LabelAnchor::Node(NodeId(anchor_str.trim().to_owned())))
    }
}

pub(super) fn parse_label_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let trimmed_body = body.trim();
    let (id, after_at) = if let Some(after) = trimmed_body.strip_prefix("at ")
        && !after.trim_start().starts_with("at ")
    {
        (ctx.next_anon(declared, &[]), after.trim())
    } else {
        let idx_at = find_top_level_str(trimmed_body, " at ").ok_or_else(|| {
            DslError::new(line, 1, "expected `label [<id>] at <anchor> \"<latex>\"`")
        })?;
        (
            trimmed_body[..idx_at].trim().to_owned(),
            trimmed_body[idx_at + 4..].trim(),
        )
    };
    let tokens = split_space_tokens(after_at);
    if tokens.len() < 2 {
        return Err(DslError::new(
            line,
            1,
            "expected `<anchor> \"<latex>\"` after `at`",
        ));
    }
    let anchor = parse_label_anchor(tokens[0], line)?;
    let latex = unquote(&tokens[1..].join(" "));

    let color = attrs.color.clone();
    let font_size = attrs.font_size;
    let placement = attrs.label_pos.clone().unwrap_or_default();
    Ok(make_node(
        &id,
        NodeKind::Label {
            anchor,
            latex,
            font_size,
            color,
            placement,
            callout: None,
        },
        attrs,
    ))
}

pub(super) fn parse_callout_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let trimmed_body = body.trim();
    let (id, after_at) = if let Some(after) = trimmed_body.strip_prefix("at ") {
        (ctx.next_anon(declared, &[]), after.trim())
    } else {
        let idx_at = find_top_level_str(trimmed_body, " at ").ok_or_else(|| {
            DslError::new(line, 1, "expected `callout [<id>] at <anchor> \"<latex>\"`")
        })?;
        (
            trimmed_body[..idx_at].trim().to_owned(),
            trimmed_body[idx_at + 4..].trim(),
        )
    };
    let tokens = split_space_tokens(after_at);
    if tokens.len() < 2 {
        return Err(DslError::new(
            line,
            1,
            "expected `<anchor> \"<latex>\"` after `at` in callout",
        ));
    }
    let target_anchor = parse_label_anchor(tokens[0], line)?;
    let latex = unquote(&tokens[1..].join(" "));
    let (anchor, target, placement) = if let Some(from_s) = &attrs.from {
        let from_anchor = parse_label_anchor(from_s, line)?;
        let pl = attrs.label_pos.clone().unwrap_or(LabelPlacement::Fixed {
            dx_px: 0.0,
            dy_px: 0.0,
        });
        (from_anchor, Some(target_anchor), pl)
    } else {
        let dist = attrs.offset.unwrap_or(28.0);
        let pl = match &attrs.label_pos {
            Some(LabelPlacement::Auto { prefer, .. }) => LabelPlacement::Auto {
                prefer: *prefer,
                offset_px: dist,
            },
            Some(other) => other.clone(),
            None => LabelPlacement::Auto {
                prefer: None,
                offset_px: dist,
            },
        };
        (target_anchor, None, pl)
    };
    let leader_stroke = StrokeStyle {
        color: attrs
            .drop_color
            .clone()
            .or_else(|| attrs.color.clone())
            .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary)),
        width: attrs.width.unwrap_or(1.25),
        dash: attrs.dash.clone().unwrap_or(DashPattern::Solid),
        opacity: attrs.opacity.unwrap_or(0.9),
    };
    let callout = Some(CalloutStyle {
        target,
        stroke: leader_stroke,
        arrow_size_px: attrs.arrow.unwrap_or(6.0),
    });
    let color = attrs.color.clone();
    let font_size = attrs.font_size;
    Ok(make_node(
        &id,
        NodeKind::Label {
            anchor,
            latex,
            font_size,
            color,
            placement,
            callout,
        },
        attrs,
    ))
}

pub(super) fn parse_riemann_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = super::attrs::split_body_and_attrs_with_mode(rest, line)?;
    let trimmed = body.trim();
    let (id, after_of) = if let Some(after) = trimmed.strip_prefix("of ") {
        if let Some(after_second) = after.trim_start().strip_prefix("of ") {
            ("of".to_owned(), after_second)
        } else {
            (ctx.next_anon(declared, &[]), after)
        }
    } else {
        let idx_of = find_top_level_str(trimmed, " of ").ok_or_else(|| {
            DslError::new(
                line,
                1,
                "expected `riemann [<id>] of <curve> on <lo>..<hi>`",
            )
        })?;
        (trimmed[..idx_of].trim().to_owned(), &trimmed[idx_of + 4..])
    };
    let idx_on = find_top_level_str(after_of, " on ")
        .ok_or_else(|| DslError::new(line, 1, "expected `on <lo>..<hi>` in `riemann`"))?;
    let curve = NodeId(after_of[..idx_on].trim().to_owned());
    let rng = after_of[idx_on + 4..].trim();
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `riemann`")))?;
    let n = attrs.n.unwrap_or(8);
    let mode = attrs.riemann_mode(line)?.unwrap_or(RiemannMode::Midpoint);
    let style = attrs.to_fill(ColorRole::ShadedFill, 0.28);
    let stroke = if attrs.border_width == Some(0.0) {
        None
    } else {
        Some(StrokeStyle {
            color: attrs
                .border
                .clone()
                .or_else(|| attrs.color.clone())
                .unwrap_or(ColorSpec::Role(ColorRole::PrimaryCurve)),
            width: attrs.border_width.unwrap_or(1.1),
            dash: attrs.border_dash.clone().unwrap_or(DashPattern::Solid),
            opacity: 0.85,
        })
    };
    Ok(make_node(
        &id,
        NodeKind::RiemannSum {
            curve,
            x_range: [parse_scalar_ref(a), parse_scalar_ref(b)],
            n,
            mode,
            style,
            stroke,
        },
        attrs,
    ))
}

pub(super) fn parse_vector_field_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = if let Some(idx) = find_top_level_str(&body, ":") {
        (body[..idx].trim().to_owned(), body[idx + 1..].trim())
    } else {
        (ctx.next_anon(declared, &[]), body.trim())
    };
    let inner = strip_parens(rhs)
        .ok_or_else(|| DslError::new(line, 1, "expected `vector_field [<id>:] (<Fx>, <Fy>)`"))?;
    let parts = split_top_level(inner, ',');
    if parts.len() != 2 {
        return Err(DslError::new(
            line,
            1,
            "vector_field requires 2 components `(Fx, Fy)`",
        ));
    }
    let (grid_x, grid_y) = attrs.grid.unwrap_or((11, 11));
    let normalize = attrs.normalize.unwrap_or(false);
    let scale = attrs.scale.unwrap_or(0.72);
    let arrow_size_px = attrs.arrow.unwrap_or(5.5);
    let mut style = attrs.to_stroke(ColorRole::Auxiliary);
    if attrs.width.is_none() {
        style.width = 1.4;
    }
    if attrs.opacity.is_none() {
        style.opacity = 0.85;
    }
    Ok(make_node(
        &id,
        NodeKind::VectorField {
            fx_expr: parts[0].trim().to_owned(),
            fy_expr: parts[1].trim().to_owned(),
            grid_x,
            grid_y,
            normalize,
            scale,
            arrow_size_px,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_scan_arrow_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, region) = split_opt_kw(&body, "in", ctx, declared_ids).ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `scan_arrow [<id>] in <region>, dir=vertical|horizontal|polar, at=<expr>`",
        )
    })?;
    let direction = attrs.dir.unwrap_or(ScanDirection::Vertical);
    let at = attrs
        .at
        .clone()
        .ok_or_else(|| DslError::new(line, 1, "scan_arrow requires `at=<expr>`"))?;
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let show_endpoints = attrs.show_endpoints.unwrap_or(true);
    let style = attrs.to_stroke(ColorRole::Accent);

    Ok(make_node(
        &id,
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
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, upper, lower, rng) = match split_interval_area_form(&body, ctx, declared_ids) {
        Some(IntervalAreaForm::Between { id, rest }) => {
            let (upper_s, lower_s, rng) =
                parse_interval_between_args(rest, line, "slice", "lower")?;
            (
                id,
                parse_curve_bound(upper_s, declared_ids),
                parse_curve_bound(lower_s, declared_ids),
                rng,
            )
        }
        Some(IntervalAreaForm::Of { id, rest }) => {
            let (curve_s, rng) = parse_interval_of_args(rest, line, "slice")?;
            (
                id,
                parse_curve_bound(curve_s, declared_ids),
                CurveBound::Const(ExprOrNum::Num(0.0)),
                rng,
            )
        }
        None => {
            return Err(DslError::new(
                line,
                1,
                "expected `slice [<id>] of <curve> on a..b` or `slice [<id>] between <u> and <l> on a..b`",
            ));
        }
    };
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `slice`")))?;
    let fill = attrs.to_fill(ColorRole::Accent, 0.35);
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
        &id,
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
    ctx: &mut DesugarCtx,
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
    let (id, r_outer, r_inner, rng) = match split_interval_area_form(&body, ctx, declared_ids) {
        Some(IntervalAreaForm::Between { id, rest }) => {
            let (outer_s, inner_s, rng) =
                parse_interval_between_args(rest, line, "polar_slice", "inner")?;
            (id, parse_pb(outer_s), parse_pb(inner_s), rng)
        }
        Some(IntervalAreaForm::Of { id, rest }) => {
            let (curve_s, rng) = parse_interval_of_args(rest, line, "polar_slice")?;
            (
                id,
                parse_pb(curve_s),
                PolarBound::Const(ExprOrNum::Num(0.0)),
                rng,
            )
        }
        None => {
            return Err(DslError::new(
                line,
                1,
                "expected `polar_slice [<id>] of <curve> on a..b` or `polar_slice [<id>] between <o> and <i> on a..b`",
            ));
        }
    };
    let (a, b) = split_range_op(rng)
        .ok_or_else(|| DslError::new(line, 1, format!("invalid range `{rng}` in `polar_slice`")))?;
    let fill = attrs.to_fill(ColorRole::Accent, 0.35);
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
        &id,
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

pub(super) fn parse_pmf_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let points = parse_point2d_list(rhs, line)?;
    let dot_radius_px = attrs.dot_radius.unwrap_or(4.0);
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        &id,
        NodeKind::StemPlot {
            points,
            dot_radius_px,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_cdf_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (list_s, domain) = split_on_domain(rhs, line)?;
    let points = parse_point2d_list(list_s, line)?;
    let show_jumps = attrs.show_jumps.unwrap_or(true);
    let style = attrs.to_stroke(ColorRole::SecondaryCurve);
    Ok(make_node(
        &id,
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

pub(super) fn parse_vector2d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (from, to) = if let Some((a, b)) = rhs.split_once("->") {
        (parse_vec2_endpoint(a, line)?, parse_vec2_endpoint(b, line)?)
    } else {
        (
            VecEndpoint2d::World([ExprOrNum::Num(0.0), ExprOrNum::Num(0.0)]),
            parse_vec2_endpoint(rhs, line)?,
        )
    };
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let style = attrs.to_stroke(ColorRole::Accent);
    Ok(make_node(
        &id,
        NodeKind::Segment {
            a: from,
            b: to,
            arrow_start: false,
            arrow_end: true,
            arrow_size_px,
            ticks: 0,
            parallel_marks: 0,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_data_point_list(s: &str, line: usize) -> Result<Vec<DataPoint>, DslError> {
    let t = s.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .ok_or_else(|| {
            DslError::new(
                line,
                1,
                "expected point list `[(x1, y1), ...]` or `[(x1, y1, err1), ...]`",
            )
        })?;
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
        if p.len() != 2 && p.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                format!("expected `(x, y)` or `(x, y, y_err)`, got `{item}`"),
            ));
        }
        out.push(DataPoint {
            x: parse_expr_or_num(p[0]),
            y: parse_expr_or_num(p[1]),
            y_err: p.get(2).map(|e| parse_expr_or_num(e)),
        });
    }
    Ok(out)
}

pub(super) fn parse_data_series_stmt(
    rest: &str,
    connect: bool,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    parse_data_series_inner(rest, connect, false, line, declared_ids, ctx)
}

pub(super) fn parse_spline_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    parse_data_series_inner(rest, true, true, line, declared_ids, ctx)
}

fn parse_data_series_inner(
    rest: &str,
    connect: bool,
    default_smooth: bool,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let points = parse_data_point_list(rhs, line)?;
    let default_color = if connect {
        ColorRole::PrimaryCurve
    } else {
        ColorRole::Accent
    };
    let style = attrs.to_stroke(default_color);
    let marker = attrs.marker.unwrap_or(if connect {
        PointMarker::None
    } else {
        PointMarker::Solid
    });
    let point_style = PointStyle {
        color: style.color.clone(),
        stroke_color: PointStyle::default().stroke_color,
        radius_px: attrs
            .radius
            .or(attrs.dot_radius)
            .unwrap_or(if connect { 3.6 } else { 4.0 }),
    };
    let interpolation = if default_smooth || attrs.smooth {
        SeriesInterpolation::Smooth
    } else {
        SeriesInterpolation::Linear
    };
    let closed = attrs.closed;
    let fill = attrs.optional_fill();
    Ok(make_node(
        &id,
        NodeKind::DataSeries {
            points,
            connect,
            marker,
            point_style,
            style,
            basis: None,
            interpolation,
            closed,
            fill,
        },
        attrs,
    ))
}

pub(super) fn parse_ode_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = if let Some(idx) = find_top_level_str(&body, ":") {
        (body[..idx].trim().to_owned(), body[idx + 1..].trim())
    } else {
        (ctx.next_anon(declared, &[]), body.trim())
    };
    let idx_from = find_top_level_str(rhs, " from ").ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `ode [<id>:] (<dx>, <dy>) from <start> on <t0>..<t1>`",
        )
    })?;
    let vec_str = rhs[..idx_from].trim();
    let after_from = rhs[idx_from + 6..].trim();
    let idx_on = find_top_level_str(after_from, " on ")
        .ok_or_else(|| DslError::new(line, 1, "expected `on <t0>..<t1>` in `ode`"))?;
    let start_str = after_from[..idx_on].trim();
    let range_str = after_from[idx_on + 4..].trim();

    let inner = strip_parens(vec_str)
        .ok_or_else(|| DslError::new(line, 1, "expected `(<dx>, <dy>)` in `ode`"))?;
    let parts = split_top_level(inner, ',');
    if parts.len() != 2 {
        return Err(DslError::new(
            line,
            1,
            "ode requires 2 derivatives `(dx/dt, dy/dt)`",
        ));
    }
    let start = parse_vec2_endpoint(start_str, line)?;
    let (t0_s, t1_s) = split_range_op(range_str).ok_or_else(|| {
        DslError::new(
            line,
            1,
            format!("invalid time range `{range_str}` in `ode`"),
        )
    })?;
    let steps = attrs.steps.unwrap_or(200);
    let arrow_end = attrs.arrow.is_some();
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        &id,
        NodeKind::OdeCurve {
            dx_expr: parts[0].trim().to_owned(),
            dy_expr: parts[1].trim().to_owned(),
            start,
            t_range: [parse_expr_or_num(t0_s), parse_expr_or_num(t1_s)],
            steps,
            arrow_end,
            arrow_size_px,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_contour_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, mut attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = if let Some(idx) = find_top_level_str(&body, ":") {
        (body[..idx].trim().to_owned(), body[idx + 1..].trim())
    } else {
        (ctx.next_anon(declared, &[]), body.trim())
    };

    let expr_str = if attrs.levels.is_none() && attrs.level_range.is_none() {
        if let Some(lv_idx) = find_top_level_str(rhs, "levels=") {
            let extra = super::attrs::parse_attrs(&[rhs[lv_idx..].trim()], line)?;
            attrs.levels = extra.levels;
            attrs.level_range = extra.level_range;
            rhs[..lv_idx].trim()
        } else {
            rhs
        }
    } else {
        rhs
    };
    if expr_str.is_empty() {
        return Err(DslError::new(
            line,
            1,
            "expected `contour [<id>:] <expr>, levels=[...]`",
        ));
    }
    let levels = if let Some(vs) = attrs.levels.take() {
        vs
    } else if let Some([lo, hi]) = attrs.level_range.take() {
        let count = attrs.n.unwrap_or(5).clamp(2, 24);
        (0..count)
            .map(|i| {
                let v = lo + (hi - lo) * (i as f64 / (count - 1) as f64);
                ExprOrNum::Num(v)
            })
            .collect()
    } else {
        return Err(DslError::new(
            line,
            1,
            "contour requires `levels=[v1, v2, ...]` or `levels=lo..hi`",
        ));
    };
    let (grid_x, grid_y) = attrs.grid.unwrap_or((80, 64));
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        &id,
        NodeKind::ContourPlot {
            expr: expr_str.to_owned(),
            levels,
            grid_x,
            grid_y,
            style,
        },
        attrs,
    ))
}

pub(super) fn parse_spring_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a_s, b_s) = rhs
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `spring [<id> =] <A> -- <B>`"))?;
    let a = parse_vec2_endpoint(a_s, line)?;
    let b = parse_vec2_endpoint(b_s, line)?;

    let coils = attrs.coils.unwrap_or(6).clamp(1, 32);
    let amp = attrs.amp.unwrap_or(0.18).abs();
    let lead = 0.12_f64;
    let body_frac = 1.0 - 2.0 * lead;
    let peaks = 2 * coils;

    let mut points = Vec::with_capacity(peaks + 4);
    let push_local = |pts: &mut Vec<DataPoint>, t: f64, off: f64| {
        pts.push(DataPoint {
            x: ExprOrNum::Num(t),
            y: ExprOrNum::Num(off),
            y_err: None,
        });
    };
    push_local(&mut points, 0.0, 0.0);
    push_local(&mut points, lead, 0.0);
    for k in 0..peaks {
        let t = lead + ((k as f64 + 0.5) / peaks as f64) * body_frac;
        let off = if k % 2 == 0 { amp } else { -amp };
        push_local(&mut points, t, off);
    }
    push_local(&mut points, 1.0 - lead, 0.0);
    push_local(&mut points, 1.0, 0.0);

    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    Ok(make_node(
        &id,
        NodeKind::DataSeries {
            points,
            connect: true,
            marker: PointMarker::None,
            point_style: PointStyle::default(),
            style,
            basis: Some([a, b]),
            interpolation: SeriesInterpolation::Linear,
            closed: false,
            fill: None,
        },
        attrs,
    ))
}

pub(super) fn parse_ground_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a_s, b_s) = rhs
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `ground [<id> =] <A> -- <B>`"))?;
    let a = parse_vec2_endpoint(a_s, line)?;
    let b = parse_vec2_endpoint(b_s, line)?;

    let hatch_n = attrs.n.unwrap_or(7).clamp(2, 32);
    let amp = attrs.amp.unwrap_or(0.22).abs();
    let side_sign = match attrs.side.unwrap_or(BraceSide::Right) {
        BraceSide::Right => 1.0_f64,
        BraceSide::Left => -1.0_f64,
    };
    let z_index = attrs.z_index;
    let node_visible = attrs.visible.unwrap_or(true);
    let node_step = attrs.step;
    let node_step_end = attrs.step_end;
    let style = attrs.to_stroke(ColorRole::Axis);
    let hatch_style = StrokeStyle {
        color: style.color.clone(),
        width: (style.width * 0.72).max(1.0),
        dash: DashPattern::Solid,
        opacity: (style.opacity * 0.8).clamp(0.1, 1.0),
    };

    let mut out = Vec::with_capacity(hatch_n + 1);
    out.push(make_node(
        &id,
        NodeKind::Segment {
            a: a.clone(),
            b: b.clone(),
            arrow_start: false,
            arrow_end: false,
            arrow_size_px: 7.5,
            ticks: 0,
            parallel_marks: 0,
            style,
        },
        attrs,
    ));

    let along_tip = -0.65 * amp;
    let normal_tip = -side_sign * 0.75 * amp;
    for i in 0..hatch_n {
        let t = 0.08 + 0.84 * (i as f64 / (hatch_n - 1).max(1) as f64);
        let hid = ctx.next_anon(declared_ids, &out);
        out.push(SceneNode {
            id: NodeId(hid),
            visible: node_visible,
            interactive: false,
            z_index,
            step: node_step,
            step_end: node_step_end,
            label: None,
            kind: NodeKind::Segment {
                a: VecEndpoint2d::FrameOffset {
                    a: Box::new(a.clone()),
                    b: Box::new(b.clone()),
                    t,
                    along: 0.0,
                    normal: 0.0,
                },
                b: VecEndpoint2d::FrameOffset {
                    a: Box::new(a.clone()),
                    b: Box::new(b.clone()),
                    t,
                    along: along_tip,
                    normal: normal_tip,
                },
                arrow_start: false,
                arrow_end: false,
                arrow_size_px: 7.5,
                ticks: 0,
                parallel_marks: 0,
                style: hatch_style.clone(),
            },
        });
    }

    Ok(out)
}
