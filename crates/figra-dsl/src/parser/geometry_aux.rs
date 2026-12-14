use super::DesugarCtx;
use super::attrs::{ParsedAttrs, split_body_and_attrs};
use super::make_node;
use super::stmt_2d::split_opt_eq;
use super::tokens::{find_top_level_str, split_top_level, strip_parens};
use crate::error::DslError;
use figra_scene::{
    AngleMarkKind, ColorRole, ColorSpec, DashPattern, ExprOrNum, LineDef, LineRef, NodeId,
    NodeKind, Point3dDef, PointDef, PointMarker, PointStyle, SceneNode, StrokeStyle, VecEndpoint2d,
    VecEndpoint3d,
};
use std::collections::HashSet;

fn aux_stroke(attrs: &ParsedAttrs) -> StrokeStyle {
    StrokeStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary)),
        width: attrs.width.unwrap_or(1.5),
        dash: attrs.dash.clone().unwrap_or(DashPattern::Dashed),
        opacity: attrs.opacity.unwrap_or(1.0),
    }
}

fn clone_attrs_meta(attrs: &ParsedAttrs) -> (bool, i32, Option<u32>, Option<u32>) {
    (
        attrs.visible.unwrap_or(true),
        attrs.z_index,
        attrs.step,
        attrs.step_end,
    )
}

fn point_style_from_attrs(attrs: &ParsedAttrs, default_role: ColorRole) -> PointStyle {
    let mut ps = PointStyle {
        color: attrs.color.clone().unwrap_or(ColorSpec::Role(default_role)),
        ..Default::default()
    };
    if let Some(r) = attrs.radius.or(attrs.dot_radius) {
        ps.radius_px = r;
    }
    ps
}

fn aux_segment_node(
    id: String,
    a: NodeId,
    b: NodeId,
    style: StrokeStyle,
    attrs: &ParsedAttrs,
) -> SceneNode {
    let (visible, z_index, step, step_end) = clone_attrs_meta(attrs);
    SceneNode {
        id: NodeId(id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Segment {
            a: VecEndpoint2d::Node(a),
            b: VecEndpoint2d::Node(b),
            arrow_start: false,
            arrow_end: false,
            arrow_size_px: 7.5,
            ticks: 0,
            parallel_marks: 0,
            style,
        },
    }
}

pub(super) fn parse_altitude_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let after_from = rhs.strip_prefix("from ").map(str::trim).ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `altitude [<H> =] from <P> to <A> -- <B>`",
        )
    })?;
    let to_idx = find_top_level_str(after_from, " to ")
        .ok_or_else(|| DslError::new(line, 1, "expected `to <A> -- <B>` in `altitude`"))?;
    let p_str = after_from[..to_idx].trim();
    let seg_str = after_from[to_idx + 4..].trim();
    let (a_str, b_str) = seg_str
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `<A> -- <B>` after `to` in `altitude`"))?;

    let mut out = Vec::new();
    let p_id = ctx.materialize_point(p_str, line, declared, &mut out)?;
    let a_id = ctx.materialize_point(a_str, line, declared, &mut out)?;
    let b_id = ctx.materialize_point(b_str, line, declared, &mut out)?;
    for n in &mut out {
        n.step = attrs.step;
        n.step_end = attrs.step_end;
        n.visible = attrs.visible.unwrap_or(true);
    }

    let stroke = aux_stroke(&attrs);
    let ra_size = attrs.size.unwrap_or(10.0);
    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let pt_style = point_style_from_attrs(&attrs, ColorRole::PointFill);
    let (visible, z_index, step, step_end) = clone_attrs_meta(&attrs);

    let seg_id = ctx.next_anon(declared, &out);
    let ra_id = ctx.next_anon(declared, &out);
    let foot_node = make_node(
        &id,
        NodeKind::Point {
            def: PointDef::FootOfPerpendicular {
                point: p_id.clone(),
                to: LineRef::Through([a_id, b_id.clone()]),
            },
            marker,
            style: pt_style,
        },
        attrs,
    );
    out.push(foot_node);

    let h_id = NodeId(id);
    out.push(SceneNode {
        id: NodeId(seg_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Segment {
            a: VecEndpoint2d::Node(p_id.clone()),
            b: VecEndpoint2d::Node(h_id.clone()),
            arrow_start: false,
            arrow_end: false,
            arrow_size_px: 7.5,
            ticks: 0,
            parallel_marks: 0,
            style: stroke,
        },
    });

    out.push(SceneNode {
        id: NodeId(ra_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::AngleMark {
            a: p_id,
            vertex: h_id,
            b: b_id,
            mark: AngleMarkKind::RightAngle { size_px: ra_size },
            style: StrokeStyle {
                color: ColorSpec::Role(ColorRole::Accent),
                width: 1.5,
                dash: DashPattern::Solid,
                opacity: 1.0,
            },
            fill: None,
        },
    });

    Ok(out)
}

pub(super) fn parse_median_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let after_from = rhs.strip_prefix("from ").map(str::trim).ok_or_else(|| {
        DslError::new(line, 1, "expected `median [<M> =] from <C> to <A> -- <B>`")
    })?;
    let to_idx = find_top_level_str(after_from, " to ")
        .ok_or_else(|| DslError::new(line, 1, "expected `to <A> -- <B>` in `median`"))?;
    let c_str = after_from[..to_idx].trim();
    let seg_str = after_from[to_idx + 4..].trim();
    let (a_str, b_str) = seg_str
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `<A> -- <B>` after `to` in `median`"))?;

    let mut out = Vec::new();
    let c_id = ctx.materialize_point(c_str, line, declared, &mut out)?;
    let a_id = ctx.materialize_point(a_str, line, declared, &mut out)?;
    let b_id = ctx.materialize_point(b_str, line, declared, &mut out)?;

    let stroke = aux_stroke(&attrs);
    let ticks = attrs.ticks.unwrap_or(0);
    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let pt_style = point_style_from_attrs(&attrs, ColorRole::PointFill);
    let (visible, z_index, step, step_end) = clone_attrs_meta(&attrs);

    let seg_id = ctx.next_anon(declared, &out);
    let t1_id = ctx.next_anon(declared, &out);
    let t2_id = ctx.next_anon(declared, &out);

    out.push(make_node(
        &id,
        NodeKind::Point {
            def: PointDef::Midpoint {
                a: a_id.clone(),
                b: b_id.clone(),
            },
            marker,
            style: pt_style,
        },
        attrs,
    ));

    let m_id = NodeId(id);
    out.push(SceneNode {
        id: NodeId(seg_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Segment {
            a: VecEndpoint2d::Node(c_id),
            b: VecEndpoint2d::Node(m_id.clone()),
            arrow_start: false,
            arrow_end: false,
            arrow_size_px: 7.5,
            ticks: 0,
            parallel_marks: 0,
            style: stroke,
        },
    });

    if ticks > 0 {
        let tick_style = StrokeStyle {
            color: ColorSpec::Role(ColorRole::Axis),
            width: 1.4,
            dash: DashPattern::Solid,
            opacity: 0.75,
        };
        for (tid, (p0, p1)) in [(t1_id, (a_id, m_id.clone())), (t2_id, (m_id, b_id))] {
            out.push(SceneNode {
                id: NodeId(tid),
                visible,
                interactive: false,
                z_index,
                step,
                step_end,
                label: None,
                kind: NodeKind::Segment {
                    a: VecEndpoint2d::Node(p0),
                    b: VecEndpoint2d::Node(p1),
                    arrow_start: false,
                    arrow_end: false,
                    arrow_size_px: 7.5,
                    ticks,
                    parallel_marks: 0,
                    style: tick_style.clone(),
                },
            });
        }
    }

    Ok(out)
}

pub(super) fn parse_bisector_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let tuple_str = rhs.strip_prefix("of ").map(str::trim).unwrap_or(rhs);
    let inner = strip_parens(tuple_str)
        .ok_or_else(|| DslError::new(line, 1, "expected `bisector [<D> =] of (<A>, <V>, <B>)`"))?;
    let pts = split_top_level(inner, ',');
    if pts.len() != 3 {
        return Err(DslError::new(
            line,
            1,
            "bisector requires 3 points `(A, V, B)`",
        ));
    }

    let mut out = Vec::new();
    let a_id = ctx.materialize_point(pts[0], line, declared, &mut out)?;
    let v_id = ctx.materialize_point(pts[1], line, declared, &mut out)?;
    let b_id = ctx.materialize_point(pts[2], line, declared, &mut out)?;

    let stroke = aux_stroke(&attrs);
    let marks = attrs.marks.unwrap_or(1);
    let radius_px = attrs.radius.unwrap_or(20.0);
    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let mut pt_style = point_style_from_attrs(&attrs, ColorRole::PointFill);
    pt_style.radius_px = attrs.dot_radius.unwrap_or(PointStyle::default().radius_px);
    let (visible, z_index, step, step_end) = clone_attrs_meta(&attrs);

    let seg_id = ctx.next_anon(declared, &out);
    let arc1_id = ctx.next_anon(declared, &out);
    let arc2_id = ctx.next_anon(declared, &out);

    out.push(make_node(
        &id,
        NodeKind::Point {
            def: PointDef::AngleBisectorFoot {
                a: a_id.clone(),
                vertex: v_id.clone(),
                b: b_id.clone(),
            },
            marker,
            style: pt_style,
        },
        attrs,
    ));

    let d_id = NodeId(id);
    out.push(SceneNode {
        id: NodeId(seg_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Segment {
            a: VecEndpoint2d::Node(v_id.clone()),
            b: VecEndpoint2d::Node(d_id.clone()),
            arrow_start: false,
            arrow_end: false,
            arrow_size_px: 7.5,
            ticks: 0,
            parallel_marks: 0,
            style: stroke,
        },
    });

    let arc_style = StrokeStyle {
        color: ColorSpec::Role(ColorRole::Accent),
        width: 1.5,
        dash: DashPattern::Solid,
        opacity: 1.0,
    };
    for (aid, p1, p2) in [(arc1_id, a_id, d_id.clone()), (arc2_id, d_id, b_id)] {
        out.push(SceneNode {
            id: NodeId(aid),
            visible,
            interactive: false,
            z_index,
            step,
            step_end,
            label: None,
            kind: NodeKind::AngleMark {
                a: p1,
                vertex: v_id.clone(),
                b: p2,
                mark: AngleMarkKind::Arc {
                    radius_px,
                    count: marks,
                },
                style: arc_style.clone(),
                fill: None,
            },
        });
    }

    Ok(out)
}

pub(super) fn parse_perp_bisector_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let seg_str = rhs.strip_prefix("of ").map(str::trim).unwrap_or(rhs);
    let (a_str, b_str) = seg_str
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `perp_bisector [<M> =] of <A> -- <B>`"))?;

    let mut out = Vec::new();
    let a_id = ctx.materialize_point(a_str, line, declared, &mut out)?;
    let b_id = ctx.materialize_point(b_str, line, declared, &mut out)?;

    let stroke = aux_stroke(&attrs);
    let ra_size = attrs.size.unwrap_or(10.0);
    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let pt_style = point_style_from_attrs(&attrs, ColorRole::PointFill);
    let (visible, z_index, step, step_end) = clone_attrs_meta(&attrs);

    let line_id = ctx.next_anon(declared, &out);
    let rot_id = ctx.next_anon(declared, &out);
    let ra_id = ctx.next_anon(declared, &out);

    out.push(make_node(
        &id,
        NodeKind::Point {
            def: PointDef::Midpoint {
                a: a_id.clone(),
                b: b_id.clone(),
            },
            marker,
            style: pt_style,
        },
        attrs,
    ));

    let m_id = NodeId(id);
    out.push(SceneNode {
        id: NodeId(line_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Line {
            def: LineDef::Perpendicular {
                point: m_id.clone(),
                to: LineRef::Through([a_id, b_id.clone()]),
            },
            style: stroke,
        },
    });

    out.push(SceneNode {
        id: NodeId(rot_id.clone()),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Point {
            def: PointDef::Rotate {
                point: b_id.clone(),
                center: m_id.clone(),
                angle: ExprOrNum::Expr("pi/2".to_owned()),
            },
            marker: PointMarker::None,
            style: PointStyle::default(),
        },
    });

    out.push(SceneNode {
        id: NodeId(ra_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::AngleMark {
            a: NodeId(rot_id),
            vertex: m_id,
            b: b_id,
            mark: AngleMarkKind::RightAngle { size_px: ra_size },
            style: StrokeStyle {
                color: ColorSpec::Role(ColorRole::Accent),
                width: 1.5,
                dash: DashPattern::Solid,
                opacity: 1.0,
            },
            fill: None,
        },
    });

    Ok(out)
}

pub(super) fn parse_extend_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let by_idx = find_top_level_str(rhs, " by ")
        .ok_or_else(|| DslError::new(line, 1, "expected `extend [<E> =] <A> -- <B> by <k>`"))?;
    let seg_str = rhs[..by_idx].trim();
    let k_str = rhs[by_idx + 4..].trim();
    if k_str.is_empty() {
        return Err(DslError::new(line, 1, "expected factor `<k>` after `by`"));
    }
    let (a_str, b_str) = seg_str
        .split_once("--")
        .ok_or_else(|| DslError::new(line, 1, "expected `<A> -- <B>` in `extend`"))?;

    let mut out = Vec::new();
    let a_id = ctx.materialize_point(a_str, line, declared, &mut out)?;
    let b_id = ctx.materialize_point(b_str, line, declared, &mut out)?;

    let t = if let Ok(v) = k_str.parse::<f64>() {
        ExprOrNum::Num(1.0 + v)
    } else {
        ExprOrNum::Expr(format!("1 + ({k_str})"))
    };

    let stroke = aux_stroke(&attrs);
    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let pt_style = point_style_from_attrs(&attrs, ColorRole::PointFill);
    let seg_id = ctx.next_anon(declared, &out);

    let seg_node = aux_segment_node(seg_id, b_id.clone(), NodeId(id.clone()), stroke, &attrs);
    out.push(make_node(
        &id,
        NodeKind::Point {
            def: PointDef::Lerp {
                a: a_id,
                b: b_id,
                t,
            },
            marker,
            style: pt_style,
        },
        attrs,
    ));
    out.push(seg_node);

    Ok(out)
}

pub(super) fn parse_altitude3d_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<Vec<SceneNode>, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let after_from = rhs.strip_prefix("from ").map(str::trim).ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `altitude3d [<H> =] from <S> to (<A>, <B>, <C>)` or `to <A> -- <B>`",
        )
    })?;
    let to_idx = find_top_level_str(after_from, " to ")
        .ok_or_else(|| DslError::new(line, 1, "expected `to ...` in `altitude3d`"))?;
    let s_id = NodeId(after_from[..to_idx].trim().to_owned());
    let target = after_from[to_idx + 4..].trim();

    let (def, b_ref) = if let Some(inner) = strip_parens(target) {
        let pts = split_top_level(inner, ',');
        if pts.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "altitude3d plane target requires 3 point3d IDs `(A, B, C)`",
            ));
        }
        let p0 = NodeId(pts[0].trim().to_owned());
        let p1 = NodeId(pts[1].trim().to_owned());
        let p2 = NodeId(pts[2].trim().to_owned());
        (
            Point3dDef::FootOnPlane {
                point: s_id.clone(),
                p0: p0.clone(),
                p1,
                p2,
            },
            p0,
        )
    } else if let Some((a_s, b_s)) = target.split_once("--") {
        let a = NodeId(a_s.trim().to_owned());
        let b = NodeId(b_s.trim().to_owned());
        (
            Point3dDef::FootOnLine {
                point: s_id.clone(),
                a,
                b: b.clone(),
            },
            b,
        )
    } else {
        return Err(DslError::new(
            line,
            1,
            "expected `(<A>, <B>, <C>)` or `<A> -- <B>` after `to` in `altitude3d`",
        ));
    };

    let marker = attrs.marker.unwrap_or(PointMarker::Solid);
    let pt_style = point_style_from_attrs(&attrs, ColorRole::PointFill);
    let mut stroke = StrokeStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::Accent)),
        width: attrs.width.unwrap_or(1.8),
        dash: attrs.dash.clone().unwrap_or(DashPattern::Dashed),
        opacity: attrs.opacity.unwrap_or(1.0),
    };
    if attrs.dash.is_none() {
        stroke.dash = DashPattern::Dashed;
    }
    let hidden_style = attrs.to_hidden_stroke().or(Some(StrokeStyle {
        color: ColorSpec::Role(ColorRole::Auxiliary),
        width: 1.4,
        dash: DashPattern::Dotted,
        opacity: 0.65,
    }));
    let ra_size = attrs.size.map(ExprOrNum::Num);
    let (visible, z_index, step, step_end) = clone_attrs_meta(&attrs);

    let mut out = Vec::with_capacity(3);
    let seg_id = ctx.next_anon(declared, &out);
    let ra_id = ctx.next_anon(declared, &out);

    out.push(make_node(
        &id,
        NodeKind::Point3d {
            def,
            marker,
            style: pt_style,
        },
        attrs,
    ));

    let h_id = NodeId(id);
    out.push(SceneNode {
        id: NodeId(seg_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::Segment3d {
            a: VecEndpoint3d::Node(s_id.clone()),
            b: VecEndpoint3d::Node(h_id.clone()),
            arrow_end: false,
            arrow_size_px: 7.5,
            style: stroke,
            hidden_style: hidden_style.clone(),
        },
    });

    out.push(SceneNode {
        id: NodeId(ra_id),
        visible,
        interactive: false,
        z_index,
        step,
        step_end,
        label: None,
        kind: NodeKind::RightAngle3d {
            a: s_id,
            vertex: h_id,
            b: b_ref,
            size: ra_size,
            style: StrokeStyle {
                color: ColorSpec::Role(ColorRole::Accent),
                width: 1.5,
                dash: DashPattern::Solid,
                opacity: 1.0,
            },
            fill: None,
            hidden_style,
        },
    });

    Ok(out)
}
