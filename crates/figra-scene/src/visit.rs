use crate::{
    AsymptoteKind, BraceEndpoint, CircleDef, CurveBound, ExprOrNum, InequalityConstraint,
    IntersectionSelector, IntervalBound, LabelAnchor, NodeKind, Point3dDef, PointDef, PolarBound,
    ScalarRef, Scene, SceneNode, Solid3dDef, Surface3dDef, TangentAt, TangentAtTagged, TickSpec,
    VecEndpoint2d, VecEndpoint3d,
};

fn visit_vec2<'a, E, F>(ep: &'a VecEndpoint2d, f: &mut F) -> Result<(), E>
where
    F: FnMut(&'a str) -> Result<(), E>,
{
    match ep {
        VecEndpoint2d::World([x, y]) => {
            visit_eon(x, f)?;
            visit_eon(y, f)?;
        }
        VecEndpoint2d::FrameOffset { a, b, .. } => {
            visit_vec2(a, f)?;
            visit_vec2(b, f)?;
        }
        VecEndpoint2d::Node(_) => {}
    }
    Ok(())
}

fn visit_eon<'a, E, F>(v: &'a ExprOrNum, f: &mut F) -> Result<(), E>
where
    F: FnMut(&'a str) -> Result<(), E>,
{
    if let ExprOrNum::Expr(s) = v {
        f(s.as_str())?;
    }
    Ok(())
}

fn visit_scalar<'a, E, F>(v: &'a ScalarRef, f: &mut F) -> Result<(), E>
where
    F: FnMut(&'a str) -> Result<(), E>,
{
    if let ScalarRef::Expr(s) = v {
        f(s.as_str())?;
    }
    Ok(())
}

fn visit_curve_bound<'a, E, F>(b: &'a CurveBound, f: &mut F) -> Result<(), E>
where
    F: FnMut(&'a str) -> Result<(), E>,
{
    match b {
        CurveBound::Const(e) => visit_eon(e, f),
        CurveBound::Curve(_) => Ok(()),
    }
}

fn visit_polar_bound<'a, E, F>(b: &'a PolarBound, f: &mut F) -> Result<(), E>
where
    F: FnMut(&'a str) -> Result<(), E>,
{
    match b {
        PolarBound::Const(e) => visit_eon(e, f),
        PolarBound::Expr(s) => f(s.as_str()),
        PolarBound::Curve(_) => Ok(()),
    }
}

impl Scene {
    /// Visits all expression strings stored in explicit axis tick marks.
    pub fn visit_axes_exprs<'a, E, F>(&'a self, f: &mut F) -> Result<(), E>
    where
        F: FnMut(&'a str) -> Result<(), E>,
    {
        if let Some(axes) = &self.axes {
            for ticks in [&axes.x_ticks, &axes.y_ticks] {
                if let TickSpec::Explicit(marks) = ticks {
                    for m in marks {
                        visit_eon(&m.value, f)?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl SceneNode {
    /// Single source of truth for visiting all expression strings referenced by this node.
    pub fn visit_exprs<'a, E, F>(&'a self, f: &mut F) -> Result<(), E>
    where
        F: FnMut(&'a str) -> Result<(), E>,
    {
        if let Some(lbl) = &self.label
            && let Some(p) = &lbl.param
        {
            visit_eon(p, f)?;
        }

        match &self.kind {
            NodeKind::Param { .. }
            | NodeKind::Line { .. }
            | NodeKind::Polygon { .. }
            | NodeKind::AngleMark { .. }
            | NodeKind::Polygon3d { .. } => {}
            NodeKind::Segment { a, b, .. } => {
                visit_vec2(a, f)?;
                visit_vec2(b, f)?;
            }
            NodeKind::Segment3d { a, b, .. } => {
                for ep in [a, b] {
                    if let VecEndpoint3d::World([x, y, z]) = ep {
                        visit_eon(x, f)?;
                        visit_eon(y, f)?;
                        visit_eon(z, f)?;
                    }
                }
            }
            NodeKind::FunctionPlot { expr, domain, .. } => {
                f(expr.as_str())?;
                if let Some([a, b]) = domain {
                    visit_eon(a, f)?;
                    visit_eon(b, f)?;
                }
            }
            NodeKind::ParametricPlot {
                x_expr,
                y_expr,
                domain: [a, b],
                ..
            } => {
                f(x_expr.as_str())?;
                f(y_expr.as_str())?;
                visit_eon(a, f)?;
                visit_eon(b, f)?;
            }
            NodeKind::PolarPlot {
                r_expr,
                domain: [a, b],
                ..
            } => {
                f(r_expr.as_str())?;
                visit_eon(a, f)?;
                visit_eon(b, f)?;
            }
            NodeKind::AreaBetween {
                upper,
                lower,
                x_range: [x0, x1],
                ..
            } => {
                visit_curve_bound(upper, f)?;
                visit_curve_bound(lower, f)?;
                visit_scalar(x0, f)?;
                visit_scalar(x1, f)?;
            }
            NodeKind::PolarArea {
                r_outer,
                r_inner,
                theta_range: [t0, t1],
                ..
            } => {
                visit_polar_bound(r_outer, f)?;
                visit_polar_bound(r_inner, f)?;
                visit_eon(t0, f)?;
                visit_eon(t1, f)?;
            }
            NodeKind::TangentLine { at, .. } => match at {
                TangentAt::Tagged(TangentAtTagged::Param(e)) => visit_eon(e, f)?,
                TangentAt::Num(_)
                | TangentAt::Point(_)
                | TangentAt::Tagged(TangentAtTagged::Point(_)) => {}
            },
            NodeKind::ImplicitPlot { expr, .. } => f(expr.as_str())?,
            NodeKind::Band { span, .. } => match span {
                crate::BandSpan::Horizontal([a, b]) | crate::BandSpan::Vertical([a, b]) => {
                    visit_eon(a, f)?;
                    visit_eon(b, f)?;
                }
            },
            NodeKind::Asymptote { orientation, .. } => match orientation {
                AsymptoteKind::Vertical(v) | AsymptoteKind::Horizontal(v) => visit_eon(v, f)?,
                AsymptoteKind::Oblique { k, b } => {
                    visit_eon(k, f)?;
                    visit_eon(b, f)?;
                }
            },
            NodeKind::Point { def, .. } => match def {
                PointDef::Free { x, y } => {
                    visit_eon(x, f)?;
                    visit_eon(y, f)?;
                }
                PointDef::OnCurve { param, .. } => visit_eon(param, f)?,
                PointDef::Extrema {
                    x_bracket: [a, b], ..
                } => {
                    visit_eon(a, f)?;
                    visit_eon(b, f)?;
                }
                PointDef::Intersection { selector, .. } => match selector {
                    IntersectionSelector::NearestTo { x, y } => {
                        visit_eon(x, f)?;
                        visit_eon(y, f)?;
                    }
                    IntersectionSelector::Bracket { x_range: [a, b] } => {
                        visit_eon(a, f)?;
                        visit_eon(b, f)?;
                    }
                    IntersectionSelector::Unique
                    | IntersectionSelector::Index(_)
                    | IntersectionSelector::Leftmost
                    | IntersectionSelector::Rightmost
                    | IntersectionSelector::Topmost
                    | IntersectionSelector::Bottommost => {}
                },
                PointDef::Lerp { t, .. } => visit_eon(t, f)?,
                PointDef::Polar { r, theta, .. } => {
                    visit_eon(r, f)?;
                    visit_eon(theta, f)?;
                }
                PointDef::Rotate { angle, .. } => visit_eon(angle, f)?,
                PointDef::Midpoint { .. }
                | PointDef::FootOfPerpendicular { .. }
                | PointDef::Circumcenter { .. }
                | PointDef::Centroid { .. }
                | PointDef::Incenter { .. }
                | PointDef::Orthocenter { .. }
                | PointDef::Reflect { .. }
                | PointDef::AngleBisectorFoot { .. }
                | PointDef::CircleTangent { .. } => {}
            },
            NodeKind::Circle { def, .. } => match def {
                CircleDef::CenterRadius { radius, .. } => visit_eon(radius, f)?,
                CircleDef::CenterThrough { .. }
                | CircleDef::Circumcircle { .. }
                | CircleDef::Diameter { .. }
                | CircleDef::Incircle { .. } => {}
            },
            NodeKind::Arc {
                radius,
                start_angle,
                end_angle,
                ..
            } => {
                visit_eon(radius, f)?;
                visit_eon(start_angle, f)?;
                visit_eon(end_angle, f)?;
            }
            NodeKind::Ellipse {
                rx, ry, rotation, ..
            } => {
                visit_eon(rx, f)?;
                visit_eon(ry, f)?;
                visit_eon(rotation, f)?;
            }
            NodeKind::Label {
                anchor, callout, ..
            } => {
                if let LabelAnchor::World { x, y } = anchor {
                    visit_eon(x, f)?;
                    visit_eon(y, f)?;
                }
                if let Some(cs) = callout
                    && let Some(LabelAnchor::World { x, y }) = &cs.target
                {
                    visit_eon(x, f)?;
                    visit_eon(y, f)?;
                }
            }
            NodeKind::Brace { a, b, .. } => {
                for ep in [a, b] {
                    if let BraceEndpoint::World { x, y } = ep {
                        visit_eon(x, f)?;
                        visit_eon(y, f)?;
                    }
                }
            }
            NodeKind::PiecewisePlot { branches, .. } => {
                for br in branches {
                    f(br.expr.as_str())?;
                    visit_eon(&br.domain[0], f)?;
                    visit_eon(&br.domain[1], f)?;
                }
            }
            NodeKind::Interval { range: [a, b], .. } => {
                for bnd in [a, b] {
                    if let IntervalBound::Finite(e) = bnd {
                        visit_eon(e, f)?;
                    }
                }
            }
            NodeKind::InequalityRegion { constraints, .. } => {
                for InequalityConstraint { expr, .. } in constraints {
                    f(expr.as_str())?;
                }
            }
            NodeKind::SlopeField { dy_dx_expr, .. } => f(dy_dx_expr.as_str())?,
            NodeKind::RiemannSum {
                x_range: [x0, x1], ..
            } => {
                visit_scalar(x0, f)?;
                visit_scalar(x1, f)?;
            }
            NodeKind::VectorField {
                fx_expr, fy_expr, ..
            } => {
                f(fx_expr.as_str())?;
                f(fy_expr.as_str())?;
            }
            NodeKind::RightAngle3d { size, .. } => {
                if let Some(sz) = size {
                    visit_eon(sz, f)?;
                }
            }
            NodeKind::Point3d { def, .. } => match def {
                Point3dDef::Free { x, y, z } => {
                    visit_eon(x, f)?;
                    visit_eon(y, f)?;
                    visit_eon(z, f)?;
                }
                Point3dDef::Lerp { t, .. } => visit_eon(t, f)?,
                Point3dDef::Midpoint { .. }
                | Point3dDef::FootOnLine { .. }
                | Point3dDef::FootOnPlane { .. }
                | Point3dDef::Centroid { .. } => {}
            },
            NodeKind::Solid3d { solid, .. } => match solid {
                Solid3dDef::Box { min, max } => {
                    for v in min.iter().chain(max.iter()) {
                        visit_eon(v, f)?;
                    }
                }
                Solid3dDef::Prism { base, extrude } => {
                    for ep in base {
                        if let VecEndpoint3d::World(pt) = ep {
                            for v in pt {
                                visit_eon(v, f)?;
                            }
                        }
                    }
                    for v in extrude {
                        visit_eon(v, f)?;
                    }
                }
                Solid3dDef::Pyramid { base, apex } => {
                    for ep in base {
                        if let VecEndpoint3d::World(pt) = ep {
                            for v in pt {
                                visit_eon(v, f)?;
                            }
                        }
                    }
                    if let VecEndpoint3d::World(ap) = apex {
                        for v in ap {
                            visit_eon(v, f)?;
                        }
                    }
                }
                Solid3dDef::Cylinder {
                    center,
                    radius,
                    height,
                    ..
                }
                | Solid3dDef::Cone {
                    base_center: center,
                    radius,
                    height,
                    ..
                } => {
                    for v in center {
                        visit_eon(v, f)?;
                    }
                    visit_eon(radius, f)?;
                    visit_eon(height, f)?;
                }
                Solid3dDef::Sphere { center, radius, .. } => {
                    for v in center {
                        visit_eon(v, f)?;
                    }
                    visit_eon(radius, f)?;
                }
                Solid3dDef::Polyhedron { .. } => {}
            },
            NodeKind::Surface3d { def, .. } => match def {
                Surface3dDef::Explicit {
                    z_expr,
                    u_range: [u0, u1],
                    v_range: [v0, v1],
                    ..
                } => {
                    f(z_expr.as_str())?;
                    visit_eon(u0, f)?;
                    visit_eon(u1, f)?;
                    visit_eon(v0, f)?;
                    visit_eon(v1, f)?;
                }
                Surface3dDef::Parametric {
                    x_expr,
                    y_expr,
                    z_expr,
                    u_range: [u0, u1],
                    v_range: [v0, v1],
                    ..
                } => {
                    f(x_expr.as_str())?;
                    f(y_expr.as_str())?;
                    f(z_expr.as_str())?;
                    visit_eon(u0, f)?;
                    visit_eon(u1, f)?;
                    visit_eon(v0, f)?;
                    visit_eon(v1, f)?;
                }
            },
            NodeKind::Revolve3d {
                expr,
                domain: [a, b],
                theta_range: [t0, t1],
                ..
            } => {
                f(expr.as_str())?;
                visit_eon(a, f)?;
                visit_eon(b, f)?;
                visit_eon(t0, f)?;
                visit_eon(t1, f)?;
            }
            NodeKind::Curve3d {
                x_expr,
                y_expr,
                z_expr,
                domain: [a, b],
                ..
            } => {
                f(x_expr.as_str())?;
                f(y_expr.as_str())?;
                f(z_expr.as_str())?;
                visit_eon(a, f)?;
                visit_eon(b, f)?;
            }
            NodeKind::Projection3d { coord, .. } => visit_eon(coord, f)?,
            NodeKind::ScanArrow { at, .. } => visit_eon(at, f)?,
            NodeKind::StemPlot { points, .. } => {
                for [x, y] in points {
                    visit_eon(x, f)?;
                    visit_eon(y, f)?;
                }
            }
            NodeKind::StepPlot { points, domain, .. } => {
                for [x, y] in points {
                    visit_eon(x, f)?;
                    visit_eon(y, f)?;
                }
                if let Some([a, b]) = domain {
                    visit_eon(a, f)?;
                    visit_eon(b, f)?;
                }
            }
            NodeKind::DataSeries { points, basis, .. } => {
                if let Some([a, b]) = basis {
                    visit_vec2(a, f)?;
                    visit_vec2(b, f)?;
                }
                for pt in points {
                    visit_eon(&pt.x, f)?;
                    visit_eon(&pt.y, f)?;
                    if let Some(err) = &pt.y_err {
                        visit_eon(err, f)?;
                    }
                }
            }
            NodeKind::OdeCurve {
                dx_expr,
                dy_expr,
                start,
                t_range: [t0, t1],
                ..
            } => {
                f(dx_expr.as_str())?;
                f(dy_expr.as_str())?;
                visit_vec2(start, f)?;
                visit_eon(t0, f)?;
                visit_eon(t1, f)?;
            }
            NodeKind::ContourPlot { expr, levels, .. } => {
                f(expr.as_str())?;
                for lv in levels {
                    visit_eon(lv, f)?;
                }
            }
        }
        Ok(())
    }

    /// Visits all expression strings referenced by this node with an infallible callback.
    pub fn for_each_expr<'a, F>(&'a self, mut f: F)
    where
        F: FnMut(&'a str),
    {
        let _ = self.visit_exprs::<std::convert::Infallible, _>(&mut |s| {
            f(s);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        ExprOrNum, IntersectionSelector, NodeId, NodeKind, NodeLabel, PointDef, SceneNode,
        StrokeStyle, TangentAt, TangentAtTagged,
    };

    #[test]
    fn visits_label_param_tangent_intersection_and_plot_exprs() {
        let mut collected = Vec::new();
        let node = SceneNode {
            id: NodeId("f".into()),
            visible: true,
            interactive: false,
            z_index: 0,
            step: None,
            step_end: None,
            label: Some(NodeLabel {
                latex: "f".into(),
                font_size: None,
                color: None,
                placement: Default::default(),
                param: Some(ExprOrNum::Expr("a+1".into())),
            }),
            kind: NodeKind::FunctionPlot {
                expr: "a*x^2".into(),
                var: None,
                domain: Some([ExprOrNum::Expr("-pi".into()), ExprOrNum::Num(2.0)]),
                style: StrokeStyle::default(),
            },
        };
        node.for_each_expr(|s| collected.push(s));
        assert_eq!(collected, vec!["a+1", "a*x^2", "-pi"]);

        let mut tan_exprs = Vec::new();
        let tan = SceneNode {
            id: NodeId("t".into()),
            visible: true,
            interactive: false,
            z_index: 0,
            step: None,
            step_end: None,
            label: None,
            kind: NodeKind::TangentLine {
                curve: NodeId("f".into()),
                at: TangentAt::Tagged(TangentAtTagged::Param(ExprOrNum::Expr("k/2".into()))),
                normal: false,
                span: Default::default(),
                style: StrokeStyle::default(),
            },
        };
        tan.for_each_expr(|s| tan_exprs.push(s));
        assert_eq!(tan_exprs, vec!["k/2"]);

        let mut pt_exprs = Vec::new();
        let pt = SceneNode {
            id: NodeId("p".into()),
            visible: true,
            interactive: false,
            z_index: 0,
            step: None,
            step_end: None,
            label: None,
            kind: NodeKind::Point {
                def: PointDef::Intersection {
                    a: NodeId("f".into()),
                    b: NodeId("g".into()),
                    selector: IntersectionSelector::Bracket {
                        x_range: [ExprOrNum::Expr("lo".into()), ExprOrNum::Expr("hi".into())],
                    },
                },
                marker: Default::default(),
                style: Default::default(),
            },
        };
        pt.for_each_expr(|s| pt_exprs.push(s));
        assert_eq!(pt_exprs, vec!["lo", "hi"]);

        let ellipse = SceneNode {
            id: NodeId("E".into()),
            visible: true,
            interactive: false,
            z_index: 0,
            step: None,
            step_end: None,
            label: None,
            kind: NodeKind::Ellipse {
                center: NodeId("O".into()),
                rx: ExprOrNum::Expr("a+1".into()),
                ry: ExprOrNum::Expr("b".into()),
                rotation: ExprOrNum::Expr("pi/6".into()),
                style: StrokeStyle::default(),
                fill: None,
            },
        };
        let mut el_exprs = Vec::new();
        ellipse.for_each_expr(|s| el_exprs.push(s));
        assert_eq!(el_exprs, vec!["a+1", "b", "pi/6"]);
        assert_eq!(ellipse.explicit_node_refs(), vec![&NodeId("O".into())]);
    }
}
