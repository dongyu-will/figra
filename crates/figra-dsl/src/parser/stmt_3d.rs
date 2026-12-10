use super::DesugarCtx;
use super::attrs::{DropsAttr, split_body_and_attrs, split_surface3d_body_and_attrs};
use super::make_node;
use super::stmt_2d::{
    split_fn_signature, split_on_domain, split_opt_colon, split_opt_eq, split_opt_kw,
};
use super::tokens::{
    find_top_level_str, parse_expr_or_num, parse_named_arg, parse_named_range_pair,
    split_top_level, strip_call, strip_parens,
};
use crate::error::DslError;
use figra_scene::{
    ColorRole, ColorSpec, DashPattern, ExprOrNum, NodeId, NodeKind, Plane3d, Point3dDef,
    PointMarker, PointStyle, RevolveAxis, SceneNode, Solid3dDef, StrokeStyle, Surface3dDef,
    VecEndpoint3d,
};
use std::collections::HashSet;

pub(super) fn parse_vec3_expr(s: &str, line: usize) -> Result<[ExprOrNum; 3], DslError> {
    let inner = strip_parens(s)
        .ok_or_else(|| DslError::new(line, 1, format!("expected `(x, y, z)`, got `{s}`")))?;
    let p = split_top_level(inner, ',');
    if p.len() != 3 {
        return Err(DslError::new(
            line,
            1,
            format!("expected 3 coordinates `(x, y, z)`, got `{s}`"),
        ));
    }
    Ok([
        parse_expr_or_num(p[0]),
        parse_expr_or_num(p[1]),
        parse_expr_or_num(p[2]),
    ])
}

pub(super) fn parse_vec3_endpoint_list(
    s: &str,
    line: usize,
) -> Result<Vec<VecEndpoint3d>, DslError> {
    let t = s.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .ok_or_else(|| {
            DslError::new(
                line,
                1,
                format!("expected `[P1, P2, ...]` or `[(x,y,z), ...]`, got `{t}`"),
            )
        })?;
    let mut out = Vec::new();
    for item in split_top_level(inner, ',') {
        if !item.is_empty() {
            out.push(parse_vec3_endpoint(item, line)?);
        }
    }
    Ok(out)
}

pub(super) fn parse_node_id_list(s: &str, line: usize) -> Result<Vec<NodeId>, DslError> {
    let t = s.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .ok_or_else(|| DslError::new(line, 1, format!("expected `[A, B, C, ...]`, got `{t}`")))?;
    let out: Vec<NodeId> = split_top_level(inner, ',')
        .into_iter()
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(|x| NodeId(x.to_owned()))
        .collect();
    if out.is_empty() {
        return Err(DslError::new(line, 1, "vertex list must not be empty"));
    }
    Ok(out)
}

pub(super) fn parse_face_index_lists(s: &str, line: usize) -> Result<Vec<Vec<usize>>, DslError> {
    let t = s.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .ok_or_else(|| {
            DslError::new(
                line,
                1,
                format!("expected `[[0,1,2], ...]` for `faces`, got `{t}`"),
            )
        })?;
    let mut faces = Vec::new();
    for item in split_top_level(inner, ',') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        let face_inner = item
            .strip_prefix('[')
            .and_then(|x| x.strip_suffix(']'))
            .ok_or_else(|| DslError::new(line, 1, format!("expected `[i, j, k]`, got `{item}`")))?;
        let mut indices = Vec::new();
        for idx_s in split_top_level(face_inner, ',') {
            let idx_t = idx_s.trim();
            if idx_t.is_empty() {
                continue;
            }
            let idx = idx_t.parse::<usize>().map_err(|_| {
                DslError::new(line, 1, format!("invalid face vertex index `{idx_t}`"))
            })?;
            indices.push(idx);
        }
        faces.push(indices);
    }
    Ok(faces)
}

pub(super) fn parse_point3d_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id_part, rhs) = body
        .split_once('=')
        .ok_or_else(|| DslError::new(line, 1, "expected `point3d <id> = (x, y, z)`"))?;
    let id = id_part.trim();
    let rhs = rhs.trim();
    let def = if strip_parens(rhs).is_some() {
        let [x, y, z] = parse_vec3_expr(rhs, line)?;
        Point3dDef::Free { x, y, z }
    } else if let Some(inner) = strip_call(rhs, "mid") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(line, 1, "mid(a, b) requires 2 point3d IDs"));
        }
        Point3dDef::Midpoint {
            a: NodeId(p[0].trim().to_owned()),
            b: NodeId(p[1].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "lerp") {
        let p = split_top_level(inner, ',');
        if p.len() != 3 {
            return Err(DslError::new(line, 1, "lerp(a, b, t) requires 3 arguments"));
        }
        Point3dDef::Lerp {
            a: NodeId(p[0].trim().to_owned()),
            b: NodeId(p[1].trim().to_owned()),
            t: parse_expr_or_num(p[2]),
        }
    } else if let Some(inner) = strip_call(rhs, "foot_line") {
        let p = split_top_level(inner, ',');
        if p.len() != 3 {
            return Err(DslError::new(
                line,
                1,
                "foot_line(p, a, b) requires 3 points",
            ));
        }
        Point3dDef::FootOnLine {
            point: NodeId(p[0].trim().to_owned()),
            a: NodeId(p[1].trim().to_owned()),
            b: NodeId(p[2].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "foot_plane") {
        let p = split_top_level(inner, ',');
        if p.len() != 4 {
            return Err(DslError::new(
                line,
                1,
                "foot_plane(p, p0, p1, p2) requires 4 points",
            ));
        }
        Point3dDef::FootOnPlane {
            point: NodeId(p[0].trim().to_owned()),
            p0: NodeId(p[1].trim().to_owned()),
            p1: NodeId(p[2].trim().to_owned()),
            p2: NodeId(p[3].trim().to_owned()),
        }
    } else if let Some(inner) = strip_call(rhs, "centroid") {
        let pts = split_top_level(inner, ',')
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(|s| NodeId(s.to_owned()))
            .collect();
        Point3dDef::Centroid { points: pts }
    } else {
        return Err(DslError::new(
            line,
            1,
            format!("unknown point3d def `{rhs}`"),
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
    Ok(make_node(
        id,
        NodeKind::Point3d { def, marker, style },
        attrs,
    ))
}

pub(super) fn parse_segment3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (a, b, arrow_end) = if let Some((l, r)) = rhs.split_once("->") {
        (l.trim(), r.trim(), true)
    } else if let Some((l, r)) = rhs.split_once("--") {
        (l.trim(), r.trim(), false)
    } else {
        return Err(DslError::new(line, 1, "expected `--` or `->` in segment3d"));
    };
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let hidden_style = attrs.to_hidden_stroke();
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    Ok(make_node(
        &id,
        NodeKind::Segment3d {
            a: parse_vec3_endpoint(a, line)?,
            b: parse_vec3_endpoint(b, line)?,
            arrow_end,
            arrow_size_px,
            style,
            hidden_style,
        },
        attrs,
    ))
}

pub(super) fn parse_polygon3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let inner = strip_parens(rhs)
        .ok_or_else(|| DslError::new(line, 1, "expected `(P1, P2, ...)` in polygon3d"))?;
    let vertices: Vec<NodeId> = split_top_level(inner, ',')
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| NodeId(s.to_owned()))
        .collect();
    let fill = attrs.optional_fill();
    let stroke = Some(attrs.to_stroke(ColorRole::Accent));
    let hidden_stroke = attrs.to_hidden_stroke();
    let occludes = attrs.occludes.unwrap_or(true);
    Ok(make_node(
        &id,
        NodeKind::Polygon3d {
            vertices,
            fill,
            stroke,
            hidden_stroke,
            occludes,
        },
        attrs,
    ))
}

pub(super) fn parse_solid3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let rhs = rhs.trim();

    let solid = if let Some(inner) = strip_call(rhs, "box") {
        let p = split_top_level(inner, ',');
        if p.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "box((x0,y0,z0), (x1,y1,z1)) requires 2 points",
            ));
        }
        Solid3dDef::Box {
            min: parse_vec3_expr(p[0], line)?,
            max: parse_vec3_expr(p[1], line)?,
        }
    } else if let Some(inner) = strip_call(rhs, "prism") {
        let args = split_top_level(inner, ',');
        let base_s = parse_named_arg(&args, "base")
            .ok_or_else(|| DslError::new(line, 1, "prism requires `base=[...]`"))?;
        let ext_s = parse_named_arg(&args, "extrude")
            .ok_or_else(|| DslError::new(line, 1, "prism requires `extrude=(dx,dy,dz)`"))?;
        Solid3dDef::Prism {
            base: parse_vec3_endpoint_list(base_s, line)?,
            extrude: parse_vec3_expr(ext_s, line)?,
        }
    } else if let Some(inner) = strip_call(rhs, "pyramid") {
        let args = split_top_level(inner, ',');
        let base_s = parse_named_arg(&args, "base")
            .ok_or_else(|| DslError::new(line, 1, "pyramid requires `base=[...]`"))?;
        let apex_s = parse_named_arg(&args, "apex").ok_or_else(|| {
            DslError::new(line, 1, "pyramid requires `apex=(x,y,z)` or point3d ID")
        })?;
        Solid3dDef::Pyramid {
            base: parse_vec3_endpoint_list(base_s, line)?,
            apex: parse_vec3_endpoint(apex_s, line)?,
        }
    } else if let Some(inner) = strip_call(rhs, "polyhedron") {
        let args = split_top_level(inner, ',');
        let verts_s = parse_named_arg(&args, "verts")
            .or_else(|| parse_named_arg(&args, "vertices"))
            .ok_or_else(|| DslError::new(line, 1, "polyhedron requires `verts=[P0, P1, ...]`"))?;
        let faces_s = parse_named_arg(&args, "faces")
            .ok_or_else(|| DslError::new(line, 1, "polyhedron requires `faces=[[0,1,2], ...]`"))?;
        Solid3dDef::Polyhedron {
            vertices: parse_node_id_list(verts_s, line)?,
            faces: parse_face_index_lists(faces_s, line)?,
        }
    } else if let Some(inner) = strip_call(rhs, "cylinder") {
        let args = split_top_level(inner, ',');
        if args.len() < 3 {
            return Err(DslError::new(
                line,
                1,
                "cylinder((x,y,z), r=..., h=...) requires center, r, h",
            ));
        }
        let center = parse_vec3_expr(args[0], line)?;
        let r_s = parse_named_arg(&args[1..], "r").unwrap_or(args[1]);
        let h_s = parse_named_arg(&args[1..], "h").unwrap_or(args[2]);
        let segments = parse_named_arg(&args[1..], "seg")
            .map(|s| s.parse::<usize>().unwrap_or(24))
            .unwrap_or(24);
        Solid3dDef::Cylinder {
            center,
            radius: parse_expr_or_num(r_s),
            height: parse_expr_or_num(h_s),
            segments,
        }
    } else if let Some(inner) = strip_call(rhs, "cone") {
        let args = split_top_level(inner, ',');
        if args.len() < 3 {
            return Err(DslError::new(
                line,
                1,
                "cone((x,y,z), r=..., h=...) requires base_center, r, h",
            ));
        }
        let base_center = parse_vec3_expr(args[0], line)?;
        let r_s = parse_named_arg(&args[1..], "r").unwrap_or(args[1]);
        let h_s = parse_named_arg(&args[1..], "h").unwrap_or(args[2]);
        let segments = parse_named_arg(&args[1..], "seg")
            .map(|s| s.parse::<usize>().unwrap_or(24))
            .unwrap_or(24);
        Solid3dDef::Cone {
            base_center,
            radius: parse_expr_or_num(r_s),
            height: parse_expr_or_num(h_s),
            segments,
        }
    } else if let Some(inner) = strip_call(rhs, "sphere") {
        let args = split_top_level(inner, ',');
        if args.len() < 2 {
            return Err(DslError::new(
                line,
                1,
                "sphere((x,y,z), r=...) requires center and radius",
            ));
        }
        let center = parse_vec3_expr(args[0], line)?;
        let r_s = parse_named_arg(&args[1..], "r").unwrap_or(args[1]);
        let segments = parse_named_arg(&args[1..], "seg")
            .map(|s| s.parse::<usize>().unwrap_or(24))
            .unwrap_or(24);
        Solid3dDef::Sphere {
            center,
            radius: parse_expr_or_num(r_s),
            segments,
        }
    } else {
        return Err(DslError::new(
            line,
            1,
            format!("unknown solid3d constructor `{rhs}`"),
        ));
    };

    let fill = attrs.optional_fill();
    let stroke = attrs.to_stroke(ColorRole::PrimaryCurve);
    let hidden_style = attrs.to_hidden_stroke();
    let occludes = attrs.occludes.unwrap_or(true);
    Ok(make_node(
        &id,
        NodeKind::Solid3d {
            solid,
            fill,
            stroke,
            hidden_style,
            occludes,
        },
        attrs,
    ))
}

pub(super) fn parse_surface3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_surface3d_body_and_attrs(rest, line)?;
    let (id, def) = if let Some((id_part, rhs)) = body.split_once(':') {
        let id = id_part.trim().to_owned();
        let rhs = rhs.trim();
        let on_idx = find_top_level_str(rhs, " on ").ok_or_else(|| {
            DslError::new(
                line,
                1,
                "expected `surface3d id: z = expr on x=a..b, y=c..d`",
            )
        })?;
        let mut expr_part = rhs[..on_idx].trim();
        if let Some((lhs_eq, rhs_eq)) = expr_part.split_once('=')
            && lhs_eq.trim() == "z"
        {
            expr_part = rhs_eq.trim();
        }
        let dom_str = rhs[on_idx + 4..].trim();
        let (u_var, u_range, v_var, v_range) = parse_named_range_pair(dom_str, "x", "y", line)?;
        let def = Surface3dDef::Explicit {
            z_expr: expr_part.to_owned(),
            u_var: (u_var != "x").then_some(u_var),
            v_var: (v_var != "y").then_some(v_var),
            u_range,
            v_range,
        };
        (id, def)
    } else {
        let (lhs, rhs) = body.split_once('=').ok_or_else(|| {
            DslError::new(
                line,
                1,
                "expected `surface3d id: z = expr on x=a..b, y=c..d`, `surface3d z = expr on a..b`, or `surface3d id(u,v) = (x,y,z) on u=a..b, v=c..d`",
            )
        })?;
        if lhs.trim() == "z" {
            let on_idx = find_top_level_str(rhs, " on ")
                .ok_or_else(|| DslError::new(line, 1, "expected `surface3d z = expr on a..b`"))?;
            let expr_part = rhs[..on_idx].trim();
            let dom_str = rhs[on_idx + 4..].trim();
            let (u_var, u_range, v_var, v_range) = parse_named_range_pair(dom_str, "x", "y", line)?;
            let def = Surface3dDef::Explicit {
                z_expr: expr_part.to_owned(),
                u_var: (u_var != "x").then_some(u_var),
                v_var: (v_var != "y").then_some(v_var),
                u_range,
                v_range,
            };
            (ctx.next_anon(declared_ids, &[]), def)
        } else {
            let (id, vars) = split_fn_signature(lhs, line)?;
            let var_parts = split_top_level(vars, ',');
            if var_parts.len() != 2 {
                return Err(DslError::new(
                    line,
                    1,
                    "parametric surface3d requires two parameters `(u, v)`",
                ));
            }
            let on_idx = find_top_level_str(rhs, " on ").ok_or_else(|| {
                DslError::new(line, 1, "parametric surface3d requires `on u=a..b, v=c..d`")
            })?;
            let tuple_str = rhs[..on_idx].trim();
            let inner = strip_parens(tuple_str)
                .ok_or_else(|| DslError::new(line, 1, "expected `(x_expr, y_expr, z_expr)`"))?;
            let coords = split_top_level(inner, ',');
            if coords.len() != 3 {
                return Err(DslError::new(
                    line,
                    1,
                    "parametric surface3d requires 3 coordinate expressions",
                ));
            }
            let dom_str = rhs[on_idx + 4..].trim();
            let (u_var, u_range, v_var, v_range) =
                parse_named_range_pair(dom_str, var_parts[0].trim(), var_parts[1].trim(), line)?;
            let def = Surface3dDef::Parametric {
                x_expr: coords[0].trim().to_owned(),
                y_expr: coords[1].trim().to_owned(),
                z_expr: coords[2].trim().to_owned(),
                u_var: (u_var != "u").then_some(u_var),
                v_var: (v_var != "v").then_some(v_var),
                u_range,
                v_range,
            };
            (id.to_owned(), def)
        }
    };

    let u_steps = attrs.grid.map(|g| g.0).or(attrs.res).unwrap_or(14);
    let v_steps = attrs.grid.map(|g| g.1).or(attrs.res).unwrap_or(14);
    let wireframe = attrs.wireframe.unwrap_or(true);
    let occludes = attrs.occludes.unwrap_or(true);
    let stroke = StrokeStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::PrimaryCurve)),
        width: attrs.width.unwrap_or(1.1),
        dash: attrs.dash.clone().unwrap_or(DashPattern::Solid),
        opacity: attrs.opacity.unwrap_or(0.68),
    };
    let fill = if attrs.fill_opacity == Some(0.0) {
        None
    } else {
        Some(attrs.to_fill(ColorRole::PrimaryCurve, 0.16))
    };

    Ok(make_node(
        &id,
        NodeKind::Surface3d {
            def,
            u_steps,
            v_steps,
            wireframe,
            fill,
            stroke,
            occludes,
        },
        attrs,
    ))
}

pub(super) fn parse_revolve3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_colon(&body, ctx, declared_ids);
    let around_idx = find_top_level_str(rhs, " around ")
        .ok_or_else(|| DslError::new(line, 1, "revolve3d requires `around <x|y|z>`"))?;
    let curve_part = rhs[..around_idx].trim();
    let axis_str = rhs[around_idx + " around ".len()..].trim();
    let axis = match axis_str {
        "x" => RevolveAxis::X,
        "y" => RevolveAxis::Y,
        "z" => RevolveAxis::Z,
        _ => {
            return Err(DslError::new(
                line,
                1,
                format!("invalid revolve axis `{axis_str}` (expected x, y, or z)"),
            ));
        }
    };
    let (expr, domain_opt) = split_on_domain(curve_part, line)?;
    let domain =
        domain_opt.ok_or_else(|| DslError::new(line, 1, "revolve3d requires `on <lo>..<hi>`"))?;
    let theta_range = attrs
        .angle
        .clone()
        .unwrap_or_else(|| [ExprOrNum::Num(0.0), ExprOrNum::Expr("2*pi".to_owned())]);
    let u_steps = attrs.grid.map(|g| g.0).or(attrs.res).unwrap_or(14);
    let v_steps = attrs.grid.map(|g| g.1).unwrap_or(18);
    let caps = attrs.caps.unwrap_or(true);
    let wireframe = attrs.wireframe.unwrap_or(true);
    let occludes = attrs.occludes.unwrap_or(true);
    let stroke = StrokeStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::PrimaryCurve)),
        width: attrs.width.unwrap_or(1.1),
        dash: attrs.dash.clone().unwrap_or(DashPattern::Solid),
        opacity: attrs.opacity.unwrap_or(0.68),
    };
    let fill = if attrs.fill_opacity == Some(0.0) {
        None
    } else {
        Some(attrs.to_fill(ColorRole::PrimaryCurve, 0.18))
    };

    Ok(make_node(
        &id,
        NodeKind::Revolve3d {
            expr: expr.to_owned(),
            var: None,
            domain,
            axis,
            theta_range,
            u_steps,
            v_steps,
            caps,
            wireframe,
            fill,
            stroke,
            occludes,
        },
        attrs,
    ))
}

pub(super) fn parse_curve3d_stmt(rest: &str, line: usize) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (lhs, rhs) = body.split_once('=').ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `curve3d id(t) = (x_expr, y_expr, z_expr) on a..b`",
        )
    })?;
    let (id, var) = split_fn_signature(lhs, line)?;
    let (tuple_str, domain_opt) = split_on_domain(rhs, line)?;
    let domain =
        domain_opt.ok_or_else(|| DslError::new(line, 1, "curve3d requires `on <lo>..<hi>`"))?;
    let inner = strip_parens(tuple_str)
        .ok_or_else(|| DslError::new(line, 1, "expected `(x_expr, y_expr, z_expr)`"))?;
    let parts = split_top_level(inner, ',');
    if parts.len() != 3 {
        return Err(DslError::new(
            line,
            1,
            "curve3d requires 3 coordinate expressions",
        ));
    }
    let steps = attrs.res.unwrap_or(80);
    let arrow_end = attrs.arrow.is_some();
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let style = attrs.to_stroke(ColorRole::PrimaryCurve);
    let hidden_style = attrs.to_hidden_stroke();
    Ok(make_node(
        id,
        NodeKind::Curve3d {
            x_expr: parts[0].trim().to_owned(),
            y_expr: parts[1].trim().to_owned(),
            z_expr: parts[2].trim().to_owned(),
            var: (var != "t").then(|| var.to_owned()),
            domain,
            steps,
            arrow_end,
            arrow_size_px,
            style,
            hidden_style,
        },
        attrs,
    ))
}

pub(super) fn parse_projection3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, after_of) = split_opt_kw(&body, "of", ctx, declared_ids).ok_or_else(|| {
        DslError::new(
            line,
            1,
            "expected `projection3d [<id>] of <target> [onto xy|xz|yz]`",
        )
    })?;
    let (target_s, plane_from_kw) = if let Some(onto_idx) = find_top_level_str(after_of, " onto ") {
        let t = after_of[..onto_idx].trim();
        let p_str = after_of[onto_idx + 6..].trim();
        let p = match p_str {
            "xy" | "xOy" => Plane3d::Xy,
            "xz" | "xOz" => Plane3d::Xz,
            "yz" | "yOz" => Plane3d::Yz,
            _ => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("invalid projection plane `{p_str}` (expected xy, xz, or yz)"),
                ));
            }
        };
        (t, Some(p))
    } else {
        (after_of, None)
    };
    let plane = attrs.plane.or(plane_from_kw).unwrap_or(Plane3d::Xy);
    let coord = attrs.coord.clone().unwrap_or(ExprOrNum::Num(0.0));
    let drop_lines = match attrs.drops {
        None => 4,
        Some(DropsAttr::Count(n)) => n,
        Some(DropsAttr::Axes { .. }) => {
            return Err(DslError::new(
                line,
                1,
                "projection3d `drops=` expects a non-negative integer count",
            ));
        }
    };
    let fill = if attrs.fill_opacity == Some(0.0) {
        None
    } else {
        Some(attrs.to_fill(ColorRole::ShadedFill, 0.22))
    };
    let stroke = StrokeStyle {
        color: attrs
            .color
            .clone()
            .unwrap_or(ColorSpec::Role(ColorRole::SecondaryCurve)),
        width: attrs.width.unwrap_or(1.6),
        dash: attrs.dash.clone().unwrap_or(DashPattern::Solid),
        opacity: attrs.opacity.unwrap_or(0.9),
    };
    let drop_style = if attrs.drop_dash.is_some() || attrs.drop_color.is_some() {
        Some(StrokeStyle {
            color: attrs
                .drop_color
                .clone()
                .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary)),
            width: 1.2,
            dash: attrs.drop_dash.clone().unwrap_or(DashPattern::Dashed),
            opacity: 0.75,
        })
    } else {
        None
    };

    Ok(make_node(
        &id,
        NodeKind::Projection3d {
            target: NodeId(target_s.to_owned()),
            plane,
            coord,
            drop_lines,
            fill,
            stroke,
            drop_style,
        },
        attrs,
    ))
}

pub(super) fn parse_vec3_endpoint(s: &str, line: usize) -> Result<VecEndpoint3d, DslError> {
    let t = s.trim();
    if strip_parens(t).is_some() {
        Ok(VecEndpoint3d::World(parse_vec3_expr(t, line)?))
    } else {
        Ok(VecEndpoint3d::Node(NodeId(t.to_owned())))
    }
}

pub(super) fn parse_vector3d_stmt(
    rest: &str,
    line: usize,
    declared_ids: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared_ids);
    let (from, to) = if let Some((a, b)) = rhs.split_once("->") {
        (parse_vec3_endpoint(a, line)?, parse_vec3_endpoint(b, line)?)
    } else {
        (
            VecEndpoint3d::World([
                ExprOrNum::Num(0.0),
                ExprOrNum::Num(0.0),
                ExprOrNum::Num(0.0),
            ]),
            parse_vec3_endpoint(rhs, line)?,
        )
    };
    let arrow_size_px = attrs.arrow.unwrap_or(7.5);
    let style = attrs.to_stroke(ColorRole::Accent);
    let hidden_style = attrs.to_hidden_stroke();
    Ok(make_node(
        &id,
        NodeKind::Segment3d {
            a: from,
            b: to,
            arrow_end: true,
            arrow_size_px,
            style,
            hidden_style,
        },
        attrs,
    ))
}

pub(super) fn parse_right_angle3d_stmt(
    rest: &str,
    line: usize,
    declared: &HashSet<String>,
    ctx: &mut DesugarCtx,
) -> Result<SceneNode, DslError> {
    let (body, attrs) = split_body_and_attrs(rest, line)?;
    let (id, rhs) = split_opt_eq(&body, ctx, declared);
    let inner = strip_parens(rhs)
        .ok_or_else(|| DslError::new(line, 1, "expected `right_angle3d [<id> =] (A, V, B)`"))?;
    let pts = split_top_level(inner, ',');
    if pts.len() != 3 {
        return Err(DslError::new(
            line,
            1,
            "right_angle3d requires 3 point3d IDs `(A, V, B)`",
        ));
    }
    let size = attrs.size.map(ExprOrNum::Num);
    let style = attrs.to_stroke(ColorRole::Accent);
    let fill = attrs.optional_fill();
    let hidden_style = attrs.to_hidden_stroke();
    Ok(make_node(
        &id,
        NodeKind::RightAngle3d {
            a: NodeId(pts[0].trim().to_owned()),
            vertex: NodeId(pts[1].trim().to_owned()),
            b: NodeId(pts[2].trim().to_owned()),
            size,
            style,
            fill,
            hidden_style,
        },
        attrs,
    ))
}
