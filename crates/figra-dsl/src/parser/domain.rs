use super::DesugarCtx;
use super::attrs::{ParsedAttrs, split_body_and_attrs};
use super::make_node;
use super::stmt_2d::{parse_data_point_list, parse_vec2_endpoint, split_opt_eq};
use super::tokens::{parse_f64, split_range_op, split_top_level, strip_parens};
use crate::error::DslError;
use figra_scene::{
    CircleDef, ColorRole, ColorSpec, DashPattern, DataPoint, ExprOrNum, NodeId, NodeKind, PointDef,
    PointMarker, PointStyle, SceneNode, SeriesInterpolation, StrokeStyle, VecEndpoint2d,
};
use std::collections::HashSet;

fn push_local(pts: &mut Vec<DataPoint>, t: f64, off: f64) {
    pts.push(DataPoint {
        x: ExprOrNum::Num(t),
        y: ExprOrNum::Num(off),
        y_err: None,
    });
}

fn frame_segment(
    id: String,
    a: &VecEndpoint2d,
    b: &VecEndpoint2d,
    p0: [f64; 2],
    p1: [f64; 2],
    style: StrokeStyle,
    attrs: &ParsedAttrs,
) -> SceneNode {
    SceneNode {
        id: NodeId(id),
        visible: attrs.visible.unwrap_or(true),
        interactive: false,
        z_index: attrs.z_index,
        step: attrs.step,
        step_end: attrs.step_end,
        label: None,
        kind: NodeKind::Segment {
            a: VecEndpoint2d::FrameOffset {
                a: Box::new(a.clone()),
                b: Box::new(b.clone()),
                t: p0[0],
                along: 0.0,
                normal: p0[1],
            },
            b: VecEndpoint2d::FrameOffset {
                a: Box::new(a.clone()),
                b: Box::new(b.clone()),
                t: p1[0],
                along: 0.0,
                normal: p1[1],
            },
            arrow_start: false,
            arrow_end: false,
            arrow_size_px: 7.5,
            ticks: 0,
            parallel_marks: 0,
            style,
        },
    }
}

pub(super) fn parse_resistor_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a_s, b_s) = rhs
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `resistor [<id> =] <A> -- <B>`"))?;
    let a = parse_vec2_endpoint(a_s, line)?;
    let b = parse_vec2_endpoint(b_s, line)?;

    let peaks = attrs.n.unwrap_or(6).clamp(2, 16);
    let amp = attrs.amp.unwrap_or(0.16).abs();
    let lead = 0.22_f64;
    let body_frac = 1.0 - 2.0 * lead;

    let mut points = Vec::with_capacity(peaks + 4);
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

pub(super) fn parse_capacitor_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a_s, b_s) = rhs
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `capacitor [<id> =] <A> -- <B>`"))?;
    let a = parse_vec2_endpoint(a_s, line)?;
    let b = parse_vec2_endpoint(b_s, line)?;

    let amp = attrs.amp.unwrap_or(0.28).abs();
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let plate_style = StrokeStyle {
        color: style.color.clone(),
        width: (style.width * 1.25).max(2.2),
        dash: style.dash.clone(),
        opacity: style.opacity,
    };

    let mut out = Vec::with_capacity(4);
    let mut main = frame_segment(id, &a, &b, [0.0, 0.0], [0.44, 0.0], style.clone(), &attrs);
    main.label = attrs.to_node_label();
    out.push(main);

    let right_id = ctx.next_anon(declared_ids, &out);
    out.push(frame_segment(
        right_id,
        &a,
        &b,
        [0.56, 0.0],
        [1.0, 0.0],
        style,
        &attrs,
    ));

    let p1_id = ctx.next_anon(declared_ids, &out);
    out.push(frame_segment(
        p1_id,
        &a,
        &b,
        [0.44, -amp],
        [0.44, amp],
        plate_style.clone(),
        &attrs,
    ));

    let p2_id = ctx.next_anon(declared_ids, &out);
    out.push(frame_segment(
        p2_id,
        &a,
        &b,
        [0.56, -amp],
        [0.56, amp],
        plate_style,
        &attrs,
    ));

    Ok(out)
}

pub(super) fn parse_battery_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a_s, b_s) = rhs
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `battery [<id> =] <A> -- <B>`"))?;
    let a = parse_vec2_endpoint(a_s, line)?;
    let b = parse_vec2_endpoint(b_s, line)?;

    let amp = attrs.amp.unwrap_or(0.30).abs();
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let pos_style = StrokeStyle {
        color: style.color.clone(),
        width: (style.width * 1.1).max(2.0),
        dash: style.dash.clone(),
        opacity: style.opacity,
    };
    let neg_style = StrokeStyle {
        color: style.color.clone(),
        width: (style.width * 1.65).max(2.8),
        dash: style.dash.clone(),
        opacity: style.opacity,
    };

    let mut out = Vec::with_capacity(4);
    let mut main = frame_segment(id, &a, &b, [0.0, 0.0], [0.45, 0.0], style.clone(), &attrs);
    main.label = attrs.to_node_label();
    out.push(main);

    let right_id = ctx.next_anon(declared_ids, &out);
    out.push(frame_segment(
        right_id,
        &a,
        &b,
        [0.55, 0.0],
        [1.0, 0.0],
        style,
        &attrs,
    ));

    let pos_id = ctx.next_anon(declared_ids, &out);
    out.push(frame_segment(
        pos_id,
        &a,
        &b,
        [0.45, -amp],
        [0.45, amp],
        pos_style,
        &attrs,
    ));

    let neg_id = ctx.next_anon(declared_ids, &out);
    out.push(frame_segment(
        neg_id,
        &a,
        &b,
        [0.55, -0.52 * amp],
        [0.55, 0.52 * amp],
        neg_style,
        &attrs,
    ));

    Ok(out)
}

pub(super) fn parse_lens_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = super::attrs::split_body_and_attrs_with_mode(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a_s, b_s) = rhs
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `lens [<id> =] <A> -- <B>`"))?;
    let a = parse_vec2_endpoint(a_s, line)?;
    let b = parse_vec2_endpoint(b_s, line)?;

    let concave = attrs.lens_concave(line)?;
    let amp = attrs.amp.unwrap_or(0.18).abs();
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let fill = Some(attrs.to_fill(ColorRole::ShadedFill, 0.18));

    let mut points = Vec::new();
    let interpolation = if concave {
        let edge_amp = amp;
        let waist = 0.34 * amp;
        let segs = 8usize;
        for i in 0..=segs {
            let t = i as f64 / segs as f64;
            let u = 2.0 * t - 1.0;
            let n = waist + (edge_amp - waist) * (u * u);
            push_local(&mut points, t, n);
        }
        for i in 0..=segs {
            let t = 1.0 - (i as f64 / segs as f64);
            let u = 2.0 * t - 1.0;
            let n = -(waist + (edge_amp - waist) * (u * u));
            push_local(&mut points, t, n);
        }
        SeriesInterpolation::Linear
    } else {
        push_local(&mut points, 0.0, 0.0);
        push_local(&mut points, 0.25, 0.72 * amp);
        push_local(&mut points, 0.5, amp);
        push_local(&mut points, 0.75, 0.72 * amp);
        push_local(&mut points, 1.0, 0.0);
        push_local(&mut points, 0.75, -0.72 * amp);
        push_local(&mut points, 0.5, -amp);
        push_local(&mut points, 0.25, -0.72 * amp);
        SeriesInterpolation::Smooth
    };

    Ok(make_node(
        &id,
        NodeKind::DataSeries {
            points,
            connect: true,
            marker: PointMarker::None,
            point_style: PointStyle::default(),
            style,
            basis: Some([a, b]),
            interpolation,
            closed: true,
            fill,
        },
        attrs,
    ))
}

fn shift_expr_or_num(v: &ExprOrNum, delta: f64) -> ExprOrNum {
    match v {
        ExprOrNum::Num(n) => ExprOrNum::Num(n + delta),
        ExprOrNum::Expr(s) => {
            if delta >= 0.0 {
                ExprOrNum::Expr(format!("({s}) + {delta}"))
            } else {
                ExprOrNum::Expr(format!("({s}) - {}", -delta))
            }
        }
    }
}

pub(super) fn parse_bar_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let points = parse_data_point_list(rhs, line)?;
    if points.is_empty() {
        return Err(DslError::new(
            line,
            1,
            "bar requires at least one `(x, y)` point",
        ));
    }

    let bw = if let Some(w) = attrs.bar_width {
        w
    } else {
        let mut xs: Vec<f64> = points
            .iter()
            .filter_map(|p| match p.x {
                ExprOrNum::Num(v) if v.is_finite() => Some(v),
                _ => None,
            })
            .collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        let mut min_dx = f64::INFINITY;
        for w in xs.windows(2) {
            let d = w[1] - w[0];
            if d > 1e-6 && d < min_dx {
                min_dx = d;
            }
        }
        if min_dx.is_finite() {
            min_dx * 0.72
        } else {
            0.65
        }
    };
    let hw = 0.5 * bw;

    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let fill = Some(attrs.to_fill(ColorRole::PrimaryCurve, 0.28));
    let label = attrs.to_node_label();
    let label_idx = points.len() / 2;
    let mut out = Vec::with_capacity(points.len() * 5);

    for (i, pt) in points.iter().enumerate() {
        let x_lo = shift_expr_or_num(&pt.x, -hw);
        let x_hi = shift_expr_or_num(&pt.x, hw);
        let zero = ExprOrNum::Num(0.0);
        let y_val = pt.y.clone();
        let corners = [
            (x_lo.clone(), zero.clone()),
            (x_hi.clone(), zero),
            (x_hi, y_val.clone()),
            (x_lo, y_val),
        ];
        let mut vertices = Vec::with_capacity(4);
        for (cx, cy) in corners {
            let pid = ctx.next_anon(declared_ids, &out);
            out.push(SceneNode {
                id: NodeId(pid.clone()),
                visible: attrs.visible.unwrap_or(true),
                interactive: false,
                z_index: attrs.z_index,
                step: attrs.step,
                step_end: attrs.step_end,
                label: None,
                kind: NodeKind::Point {
                    def: PointDef::Free { x: cx, y: cy },
                    marker: PointMarker::None,
                    style: PointStyle::default(),
                },
            });
            vertices.push(NodeId(pid));
        }
        let bar_id = if i == 0 {
            id.clone()
        } else {
            ctx.next_anon(declared_ids, &out)
        };
        out.push(SceneNode {
            id: NodeId(bar_id),
            visible: attrs.visible.unwrap_or(true),
            interactive: false,
            z_index: attrs.z_index,
            step: attrs.step,
            step_end: attrs.step_end,
            label: if i == label_idx { label.clone() } else { None },
            kind: NodeKind::Polygon {
                vertices,
                stroke: Some(style.clone()),
                fill: fill.clone(),
            },
        });
    }

    Ok(out)
}

pub(super) fn parse_pulley_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let mut out = Vec::new();
    let center = ctx.materialize_point(rhs, line, declared, &mut out)?;
    let radius = attrs.radius.unwrap_or(0.35);
    let style = attrs.to_stroke(ColorRole::Axis);
    let fill = Some(attrs.to_fill(ColorRole::ShadedFill, 0.18));

    let hub_id = ctx.next_anon(declared, &out);
    out.push(SceneNode {
        id: NodeId(hub_id),
        visible: attrs.visible.unwrap_or(true),
        interactive: false,
        z_index: attrs.z_index,
        step: attrs.step,
        step_end: attrs.step_end,
        label: None,
        kind: NodeKind::Point {
            def: PointDef::Lerp {
                a: center.clone(),
                b: center.clone(),
                t: ExprOrNum::Num(0.0),
            },
            marker: PointMarker::Solid,
            style: PointStyle {
                color: style.color.clone(),
                stroke_color: None,
                radius_px: 2.8,
            },
        },
    });
    out.push(make_node(
        &id,
        NodeKind::Circle {
            def: CircleDef::CenterRadius {
                center,
                radius: ExprOrNum::Num(radius),
            },
            style,
            fill,
        },
        attrs,
    ));

    Ok(out)
}

fn parse_num_pair(s: &str, line: usize) -> Result<[f64; 2], DslError> {
    let inner = strip_parens(s.trim())
        .ok_or_else(|| DslError::new(line, 1, format!("expected `(x, y)`, got `{s}`")))?;
    let parts = split_top_level(inner, ',');
    if parts.len() != 2 {
        return Err(DslError::new(
            line,
            1,
            format!("expected `(x, y)` pair, got `{s}`"),
        ));
    }
    Ok([
        parse_f64(parts[0], line, "x")?,
        parse_f64(parts[1], line, "y")?,
    ])
}

pub(super) fn parse_mag_field_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = super::attrs::split_body_and_attrs_with_mode(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let (lo_s, hi_s) = split_range_op(rhs).ok_or_else(|| {
        DslError::new(line, 1, "expected `mag_field [<id> =] (x0, y0)..(x1, y1)`")
    })?;
    let [x0, y0] = parse_num_pair(lo_s, line)?;
    let [x1, y1] = parse_num_pair(hi_s, line)?;
    if x0 >= x1 || y0 >= y1 {
        return Err(DslError::new(
            line,
            1,
            "mag_field bounds require x0 < x1 and y0 < y1",
        ));
    }

    let is_out = attrs.mag_field_out(line)?;
    let (gx, gy) = attrs.grid.unwrap_or((5, 4));
    let gx = gx.clamp(1, 16);
    let gy = gy.clamp(1, 16);
    let marker = attrs.marker.unwrap_or(if is_out {
        PointMarker::CircleDot
    } else {
        PointMarker::Cross
    });

    let mut pts = Vec::with_capacity(gx * gy);
    for iy in 0..gy {
        let y = y0 + (y1 - y0) * ((iy as f64 + 0.5) / gy as f64);
        for ix in 0..gx {
            let x = x0 + (x1 - x0) * ((ix as f64 + 0.5) / gx as f64);
            pts.push(DataPoint {
                x: ExprOrNum::Num(x),
                y: ExprOrNum::Num(y),
                y_err: None,
            });
        }
    }

    let rect_pts = vec![
        DataPoint {
            x: ExprOrNum::Num(x0),
            y: ExprOrNum::Num(y0),
            y_err: None,
        },
        DataPoint {
            x: ExprOrNum::Num(x1),
            y: ExprOrNum::Num(y0),
            y_err: None,
        },
        DataPoint {
            x: ExprOrNum::Num(x1),
            y: ExprOrNum::Num(y1),
            y_err: None,
        },
        DataPoint {
            x: ExprOrNum::Num(x0),
            y: ExprOrNum::Num(y1),
            y_err: None,
        },
    ];

    let mut out = Vec::with_capacity(2);
    let border_id = ctx.next_anon(declared, &out);
    let border_style = StrokeStyle {
        color: attrs
            .border
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary)),
        width: attrs.border_width.unwrap_or(1.3),
        dash: attrs.border_dash.clone().unwrap_or(DashPattern::Dashed),
        opacity: 0.75,
    };
    out.push(SceneNode {
        id: NodeId(border_id),
        visible: attrs.visible.unwrap_or(true),
        interactive: false,
        z_index: attrs.z_index,
        step: attrs.step,
        step_end: attrs.step_end,
        label: None,
        kind: NodeKind::DataSeries {
            points: rect_pts,
            connect: true,
            marker: PointMarker::None,
            point_style: PointStyle::default(),
            style: border_style,
            basis: None,
            interpolation: SeriesInterpolation::Linear,
            closed: true,
            fill: attrs.optional_fill(),
        },
    });

    let sym_color = attrs
        .color
        .clone()
        .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary));
    let sym_style = StrokeStyle {
        color: sym_color.clone(),
        width: 1.5,
        dash: DashPattern::Solid,
        opacity: attrs.opacity.unwrap_or(0.85),
    };
    let pt_style = PointStyle {
        color: sym_color,
        stroke_color: None,
        radius_px: attrs.radius.or(attrs.dot_radius).unwrap_or(4.5),
    };

    out.push(make_node(
        &id,
        NodeKind::DataSeries {
            points: pts,
            connect: false,
            marker,
            point_style: pt_style,
            style: sym_style,
            basis: None,
            interpolation: SeriesInterpolation::Linear,
            closed: false,
            fill: None,
        },
        attrs,
    ));

    Ok(out)
}
