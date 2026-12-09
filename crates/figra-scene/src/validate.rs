use crate::{
    Camera3D, ColorSpec, FillPattern, FillStyle, NodeId, NodeKind, Projection3D, Scene, SceneNode,
    Solid3dDef, Viewport,
};
use std::collections::HashSet;
use thiserror::Error;

const RESERVED_PARAM_NAMES: &[&str] = &[
    "pi", "e", "x", "y", "t", "theta", "sin", "cos", "tan", "tg", "cot", "ctg", "sec", "csc",
    "asin", "arcsin", "acos", "arccos", "atan", "arctan", "atan2", "sinh", "sh", "cosh", "ch",
    "tanh", "th", "ln", "log", "log10", "lg", "log2", "exp", "sqrt", "cbrt", "abs", "floor",
    "ceil", "sign", "sgn", "min", "max", "pow",
];

#[derive(Debug, Error)]
pub enum SceneError {
    #[error("unsupported schema_version {0}; expected 1")]
    UnsupportedSchemaVersion(u32),
    #[error("invalid viewport: {0}")]
    InvalidViewport(String),
    #[error("invalid node id `{0}`: must match [A-Za-z_][A-Za-z0-9_-]*")]
    InvalidNodeId(String),
    #[error("duplicate node id `{0}`")]
    DuplicateNodeId(String),
    #[error("param node `{0}` uses reserved identifier")]
    ReservedParamName(String),
    #[error("node `{node}` references unknown node `{target}`")]
    UnknownNodeRef { node: String, target: String },
    #[error("node `{node}` references itself")]
    SelfReference { node: String },
    #[error(
        "invalid color specification `{0}` (expected semantic color role or #RGB/#RRGGBB/#RRGGBBAA)"
    )]
    InvalidColor(String),
    #[error("node `{node}` has invalid geometry/parameters: {reason}")]
    InvalidNode { node: String, reason: String },
    #[error("invalid axes configuration: {0}")]
    InvalidAxes(String),
    #[error("cyclic dependency involving node `{0}`")]
    CyclicDependency(String),
}

pub fn validate_scene(scene: &Scene) -> Result<(), SceneError> {
    if let Some(err) = validate_scene_all(scene).into_iter().next() {
        Err(err)
    } else {
        Ok(())
    }
}

pub fn validate_scene_all(scene: &Scene) -> Vec<SceneError> {
    let mut errors = Vec::new();
    if scene.schema_version != 1 {
        errors.push(SceneError::UnsupportedSchemaVersion(scene.schema_version));
    }
    if let Err(e) = validate_viewport(&scene.viewport) {
        errors.push(e);
    }

    if let Some(cam) = &scene.camera3d
        && let Err(e) = validate_camera3d(cam)
    {
        errors.push(e);
    }

    if let Some(axes) = &scene.axes {
        if !axes.font_size.is_finite() || axes.font_size <= 0.0 {
            errors.push(SceneError::InvalidAxes(
                "font_size must be positive and finite".to_owned(),
            ));
        }
        if let crate::TickSpec::Step(step) = axes.x_ticks
            && (!step.is_finite() || step <= 0.0)
        {
            errors.push(SceneError::InvalidAxes(
                "x_ticks step must be positive and finite".to_owned(),
            ));
        }
        if let crate::TickSpec::Step(step) = axes.y_ticks
            && (!step.is_finite() || step <= 0.0)
        {
            errors.push(SceneError::InvalidAxes(
                "y_ticks step must be positive and finite".to_owned(),
            ));
        }
    }

    let mut seen_ids = HashSet::with_capacity(scene.nodes.len());
    let mut node_kinds = std::collections::HashMap::with_capacity(scene.nodes.len());
    for node in &scene.nodes {
        if !node.id.is_valid() {
            errors.push(SceneError::InvalidNodeId(node.id.0.clone()));
        }
        if !seen_ids.insert(node.id.0.as_str()) {
            errors.push(SceneError::DuplicateNodeId(node.id.0.clone()));
        }
        node_kinds.entry(node.id.0.as_str()).or_insert(&node.kind);
        if matches!(node.kind, NodeKind::Param { .. })
            && RESERVED_PARAM_NAMES.contains(&node.id.as_str())
        {
            errors.push(SceneError::ReservedParamName(node.id.0.clone()));
        }
        if let Err(e) = validate_node_fields(node) {
            errors.push(e);
        }
    }

    for node in &scene.nodes {
        for target in node.explicit_node_refs() {
            if target == &node.id {
                errors.push(SceneError::SelfReference {
                    node: node.id.0.clone(),
                });
            } else if !seen_ids.contains(target.as_str()) {
                errors.push(SceneError::UnknownNodeRef {
                    node: node.id.0.clone(),
                    target: target.0.clone(),
                });
            }
        }
        if let NodeKind::Solid3d { solid, .. } = &node.kind {
            let check_pt3d = |vid: &NodeId, errors: &mut Vec<SceneError>| {
                if let Some(kind) = node_kinds.get(vid.as_str())
                    && !matches!(kind, NodeKind::Point3d { .. })
                {
                    errors.push(SceneError::InvalidNode {
                        node: node.id.0.clone(),
                        reason: format!("solid3d vertex `{}` must be a point3d node", vid.0),
                    });
                }
            };
            match solid {
                Solid3dDef::Prism { base, .. } => {
                    for ep in base {
                        if let crate::VecEndpoint3d::Node(vid) = ep {
                            check_pt3d(vid, &mut errors);
                        }
                    }
                }
                Solid3dDef::Pyramid { base, apex } => {
                    for ep in base {
                        if let crate::VecEndpoint3d::Node(vid) = ep {
                            check_pt3d(vid, &mut errors);
                        }
                    }
                    if let crate::VecEndpoint3d::Node(vid) = apex {
                        check_pt3d(vid, &mut errors);
                    }
                }
                Solid3dDef::Polyhedron { vertices, .. } => {
                    for vid in vertices {
                        check_pt3d(vid, &mut errors);
                    }
                }
                _ => {}
            }
        } else if let NodeKind::RightAngle3d { a, vertex, b, .. } = &node.kind {
            for vid in [a, vertex, b] {
                if let Some(kind) = node_kinds.get(vid.as_str())
                    && !matches!(kind, NodeKind::Point3d { .. })
                {
                    errors.push(SceneError::InvalidNode {
                        node: node.id.0.clone(),
                        reason: format!("right_angle3d vertex `{}` must be a point3d node", vid.0),
                    });
                }
            }
        } else if let NodeKind::RiemannSum { curve, .. } = &node.kind
            && let Some(kind) = node_kinds.get(curve.as_str())
            && !matches!(kind, NodeKind::FunctionPlot { .. })
        {
            errors.push(SceneError::InvalidNode {
                node: node.id.0.clone(),
                reason: format!(
                    "riemann_sum curve `{}` must be a function_plot node",
                    curve.0
                ),
            });
        }
    }

    // Cycle check on explicit node dependencies when no duplicate IDs obscure the graph
    if !errors
        .iter()
        .any(|e| matches!(e, SceneError::DuplicateNodeId(_)))
    {
        let mut indegree: std::collections::HashMap<&str, usize> =
            std::collections::HashMap::with_capacity(scene.nodes.len());
        let mut adj: std::collections::HashMap<&str, Vec<&str>> =
            std::collections::HashMap::with_capacity(scene.nodes.len());
        for node in &scene.nodes {
            indegree.insert(node.id.as_str(), 0);
            adj.insert(node.id.as_str(), Vec::new());
        }
        for node in &scene.nodes {
            let mut deps = HashSet::new();
            for target in node.explicit_node_refs() {
                if target != &node.id && seen_ids.contains(target.as_str()) {
                    deps.insert(target.as_str());
                }
            }
            for dep in deps {
                if let Some(list) = adj.get_mut(dep) {
                    list.push(node.id.as_str());
                }
                if let Some(deg) = indegree.get_mut(node.id.as_str()) {
                    *deg += 1;
                }
            }
        }
        let mut queue = std::collections::VecDeque::new();
        for (&id, &deg) in &indegree {
            if deg == 0 {
                queue.push_back(id);
            }
        }
        let mut visited = 0usize;
        while let Some(id) = queue.pop_front() {
            visited += 1;
            if let Some(children) = adj.get(id) {
                for &child in children {
                    let deg = indegree.get_mut(child).unwrap();
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(child);
                    }
                }
            }
        }
        if visited < scene.nodes.len() {
            for node in &scene.nodes {
                if indegree.get(node.id.as_str()).copied().unwrap_or(0) > 0 {
                    errors.push(SceneError::CyclicDependency(node.id.0.clone()));
                    break;
                }
            }
        }
    }

    errors
}

fn validate_viewport(vp: &Viewport) -> Result<(), SceneError> {
    let vals = [
        vp.width,
        vp.height,
        vp.x_range[0],
        vp.x_range[1],
        vp.y_range[0],
        vp.y_range[1],
        vp.padding.top,
        vp.padding.right,
        vp.padding.bottom,
        vp.padding.left,
    ];
    if vals.iter().any(|v| !v.is_finite()) {
        return Err(SceneError::InvalidViewport(
            "viewport dimensions and ranges must be finite".to_owned(),
        ));
    }
    if vp.width <= vp.padding.left + vp.padding.right + 8.0 {
        return Err(SceneError::InvalidViewport(
            "viewport width is too small for horizontal padding".to_owned(),
        ));
    }
    if vp.height <= vp.padding.top + vp.padding.bottom + 8.0 {
        return Err(SceneError::InvalidViewport(
            "viewport height is too small for vertical padding".to_owned(),
        ));
    }
    if !vp.auto_x && vp.x_range[0] >= vp.x_range[1] {
        return Err(SceneError::InvalidViewport(
            "x_range[0] must be strictly less than x_range[1]".to_owned(),
        ));
    }
    if !vp.auto_y && vp.y_range[0] >= vp.y_range[1] {
        return Err(SceneError::InvalidViewport(
            "y_range[0] must be strictly less than y_range[1]".to_owned(),
        ));
    }
    Ok(())
}

fn validate_camera3d(cam: &Camera3D) -> Result<(), SceneError> {
    let vals = [
        cam.yaw_deg,
        cam.pitch_deg,
        cam.target[0],
        cam.target[1],
        cam.target[2],
        cam.zoom,
        cam.axis_length,
    ];
    if vals.iter().any(|v| !v.is_finite()) {
        return Err(SceneError::InvalidViewport(
            "camera3d parameters must be finite".to_owned(),
        ));
    }
    if cam.zoom <= 0.0 {
        return Err(SceneError::InvalidViewport(
            "camera3d zoom must be positive".to_owned(),
        ));
    }
    if cam.axis_length <= 0.0 {
        return Err(SceneError::InvalidViewport(
            "camera3d axis_length must be positive".to_owned(),
        ));
    }
    if let Projection3D::Perspective { distance } = cam.projection
        && (!distance.is_finite() || distance <= 0.0)
    {
        return Err(SceneError::InvalidViewport(
            "camera3d perspective distance must be positive and finite".to_owned(),
        ));
    }
    Ok(())
}

fn validate_color(color: &ColorSpec) -> Result<(), SceneError> {
    if !color.is_valid() {
        return Err(SceneError::InvalidColor(match color {
            ColorSpec::Hex(s) => s.clone(),
            ColorSpec::Role(_) => unreachable!(),
        }));
    }
    Ok(())
}

fn validate_finite_expr_or_num(
    id: &str,
    value: &crate::ExprOrNum,
    label: &str,
) -> Result<(), SceneError> {
    if let crate::ExprOrNum::Num(n) = value
        && !n.is_finite()
    {
        return Err(SceneError::InvalidNode {
            node: id.to_owned(),
            reason: format!("{label} coordinate must be finite"),
        });
    }
    Ok(())
}

fn validate_fill(id: &str, fill: &FillStyle) -> Result<(), SceneError> {
    validate_color(&fill.color)?;
    if !fill.opacity.is_finite() || !(0.0..=1.0).contains(&fill.opacity) {
        return Err(SceneError::InvalidNode {
            node: id.to_owned(),
            reason: "fill opacity must be in [0, 1]".to_owned(),
        });
    }
    if !fill.background_opacity.is_finite() || !(0.0..=1.0).contains(&fill.background_opacity) {
        return Err(SceneError::InvalidNode {
            node: id.to_owned(),
            reason: "fill background_opacity must be in [0, 1]".to_owned(),
        });
    }
    match &fill.pattern {
        FillPattern::Solid => {}
        FillPattern::Hatch {
            angle_deg,
            spacing_px,
            stroke_width,
        }
        | FillPattern::Crosshatch {
            angle_deg,
            spacing_px,
            stroke_width,
        } => {
            if !angle_deg.is_finite()
                || !spacing_px.is_finite()
                || *spacing_px <= 0.0
                || !stroke_width.is_finite()
                || *stroke_width <= 0.0
            {
                return Err(SceneError::InvalidNode {
                    node: id.to_owned(),
                    reason: "hatch spacing_px and stroke_width must be positive and finite"
                        .to_owned(),
                });
            }
        }
        FillPattern::Dots {
            spacing_px,
            radius_px,
        } => {
            if !spacing_px.is_finite()
                || *spacing_px <= 0.0
                || !radius_px.is_finite()
                || *radius_px <= 0.0
            {
                return Err(SceneError::InvalidNode {
                    node: id.to_owned(),
                    reason: "dots spacing_px and radius_px must be positive and finite".to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn validate_node_fields(node: &SceneNode) -> Result<(), SceneError> {
    let id = &node.id.0;
    if let Some(lbl) = &node.label {
        if let Some(c) = &lbl.color {
            validate_color(c)?;
        }
        if let Some(fs) = lbl.font_size
            && (!fs.is_finite() || fs <= 0.0)
        {
            return Err(SceneError::InvalidNode {
                node: id.clone(),
                reason: "label font_size must be positive and finite".to_owned(),
            });
        }
    }

    match &node.kind {
        NodeKind::Param {
            value,
            min,
            max,
            step,
        } => {
            if !value.is_finite() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "param value must be finite".to_owned(),
                });
            }
            if let (Some(lo), Some(hi)) = (min, max)
                && lo >= hi
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "param min must be < max".to_owned(),
                });
            }
            if let Some(s) = step
                && (!s.is_finite() || *s <= 0.0)
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "param step must be positive".to_owned(),
                });
            }
        }
        NodeKind::FunctionPlot { style, .. }
        | NodeKind::ParametricPlot { style, .. }
        | NodeKind::PolarPlot { style, .. }
        | NodeKind::ImplicitPlot { style, .. }
        | NodeKind::TangentLine { style, .. }
        | NodeKind::Asymptote { style, .. }
        | NodeKind::Line { style, .. } => {
            validate_color(&style.color)?;
        }
        NodeKind::Arc {
            radius,
            start_angle,
            end_angle,
            arrow_size_px,
            style,
            fill,
            ..
        } => {
            validate_finite_expr_or_num(id, radius, "radius")?;
            validate_finite_expr_or_num(id, start_angle, "start_angle")?;
            validate_finite_expr_or_num(id, end_angle, "end_angle")?;
            if let crate::ExprOrNum::Num(r) = radius
                && *r <= 0.0
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "arc radius must be positive".to_owned(),
                });
            }
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "arc arrow_size_px must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Ellipse {
            rx,
            ry,
            rotation,
            style,
            fill,
            ..
        } => {
            validate_finite_expr_or_num(id, rx, "rx")?;
            validate_finite_expr_or_num(id, ry, "ry")?;
            validate_finite_expr_or_num(id, rotation, "rotation")?;
            if let crate::ExprOrNum::Num(v) = rx
                && *v <= 0.0
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "ellipse rx must be positive".to_owned(),
                });
            }
            if let crate::ExprOrNum::Num(v) = ry
                && *v <= 0.0
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "ellipse ry must be positive".to_owned(),
                });
            }
            validate_color(&style.color)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Band { fill, border, .. } => {
            validate_fill(id, fill)?;
            if let Some(b) = border {
                validate_color(&b.color)?;
            }
        }
        NodeKind::Segment {
            a,
            b,
            style,
            arrow_size_px,
            ticks,
            parallel_marks,
            ..
        } => {
            for (end_name, ep) in [("a", a), ("b", b)] {
                if let crate::VecEndpoint2d::World([x, y]) = ep {
                    validate_finite_expr_or_num(id, x, end_name)?;
                    validate_finite_expr_or_num(id, y, end_name)?;
                }
            }
            validate_color(&style.color)?;
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "segment arrow_size_px must be positive and finite".to_owned(),
                });
            }
            if *ticks > 3 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "segment ticks must be in 0..=3".to_owned(),
                });
            }
            if *parallel_marks > 2 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "segment parallel_marks must be in 0..=2".to_owned(),
                });
            }
        }
        NodeKind::AreaBetween { style, stroke, .. } | NodeKind::PolarArea { style, stroke, .. } => {
            validate_fill(id, style)?;
            if let Some(s) = stroke {
                validate_color(&s.color)?;
            }
        }
        NodeKind::Point { style, .. } => {
            validate_color(&style.color)?;
            if let Some(sc) = &style.stroke_color {
                validate_color(sc)?;
            }
        }
        NodeKind::Polygon {
            vertices,
            stroke,
            fill,
        } => {
            if vertices.len() < 3 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "polygon requires at least 3 vertices".to_owned(),
                });
            }
            if let Some(s) = stroke {
                validate_color(&s.color)?;
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Circle { style, fill, .. } | NodeKind::AngleMark { style, fill, .. } => {
            validate_color(&style.color)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Label {
            color,
            font_size,
            callout,
            ..
        } => {
            if let Some(c) = color {
                validate_color(c)?;
            }
            if let Some(fs) = font_size
                && (!fs.is_finite() || *fs <= 0.0)
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "label font_size must be positive and finite".to_owned(),
                });
            }
            if let Some(cs) = callout {
                validate_color(&cs.stroke.color)?;
                if !cs.arrow_size_px.is_finite() || cs.arrow_size_px <= 0.0 {
                    return Err(SceneError::InvalidNode {
                        node: id.clone(),
                        reason: "callout arrow_size_px must be positive and finite".to_owned(),
                    });
                }
            }
        }
        NodeKind::Brace {
            amplitude_px,
            offset_px,
            style,
            ..
        } => {
            if !amplitude_px.is_finite() || *amplitude_px <= 0.0 || !offset_px.is_finite() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "brace amplitude_px must be positive and offset_px finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
        NodeKind::PiecewisePlot {
            branches, style, ..
        } => {
            if branches.is_empty() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "piecewise_plot requires at least one branch".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
        NodeKind::Interval {
            level, style, fill, ..
        } => {
            if !level.is_finite() || *level <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "interval level must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::InequalityRegion {
            constraints,
            style,
            border,
            resolution,
        } => {
            if constraints.is_empty() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "inequality_region requires at least one constraint".to_owned(),
                });
            }
            if !(8..=256).contains(resolution) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "inequality_region resolution must be between 8 and 256".to_owned(),
                });
            }
            validate_fill(id, style)?;
            if let Some(b) = border {
                validate_color(&b.color)?;
            }
        }
        NodeKind::SlopeField {
            grid_x,
            grid_y,
            length_factor,
            style,
            ..
        } => {
            if !(1..=64).contains(grid_x) || !(1..=64).contains(grid_y) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "slope_field grid_x and grid_y must be in 1..=64".to_owned(),
                });
            }
            if !length_factor.is_finite() || *length_factor <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "slope_field length_factor must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
        NodeKind::RiemannSum {
            n, style, stroke, ..
        } => {
            if !(1..=128).contains(n) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "riemann_sum n must be in 1..=128".to_owned(),
                });
            }
            validate_fill(id, style)?;
            if let Some(s) = stroke {
                validate_color(&s.color)?;
            }
        }
        NodeKind::VectorField {
            grid_x,
            grid_y,
            scale,
            arrow_size_px,
            style,
            ..
        } => {
            if !(1..=32).contains(grid_x) || !(1..=32).contains(grid_y) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "vector_field grid_x and grid_y must be in 1..=32".to_owned(),
                });
            }
            if !scale.is_finite() || *scale <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "vector_field scale must be positive and finite".to_owned(),
                });
            }
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "vector_field arrow_size_px must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
        NodeKind::RightAngle3d {
            size,
            style,
            fill,
            hidden_style,
            ..
        } => {
            if let Some(sz) = size {
                validate_finite_expr_or_num(id, sz, "size")?;
                if let crate::ExprOrNum::Num(v) = sz
                    && *v <= 0.0
                {
                    return Err(SceneError::InvalidNode {
                        node: id.clone(),
                        reason: "right_angle3d size must be positive".to_owned(),
                    });
                }
            }
            validate_color(&style.color)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            if let Some(hs) = hidden_style {
                validate_color(&hs.color)?;
            }
        }
        NodeKind::Point3d { def, style, .. } => {
            if let crate::Point3dDef::Centroid { points } = def
                && points.is_empty()
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "point3d centroid requires at least one point".to_owned(),
                });
            }
            validate_color(&style.color)?;
            if let Some(sc) = &style.stroke_color {
                validate_color(sc)?;
            }
        }
        NodeKind::Segment3d {
            a,
            b,
            arrow_size_px,
            style,
            hidden_style,
            ..
        } => {
            for (end_name, ep) in [("a", a), ("b", b)] {
                if let crate::VecEndpoint3d::World([x, y, z]) = ep {
                    validate_finite_expr_or_num(id, x, end_name)?;
                    validate_finite_expr_or_num(id, y, end_name)?;
                    validate_finite_expr_or_num(id, z, end_name)?;
                }
            }
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "segment3d arrow_size_px must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
            if let Some(hs) = hidden_style {
                validate_color(&hs.color)?;
            }
        }
        NodeKind::Polygon3d {
            vertices,
            fill,
            stroke,
            hidden_stroke,
            ..
        } => {
            if vertices.len() < 3 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "polygon3d requires at least 3 vertices".to_owned(),
                });
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            if let Some(s) = stroke {
                validate_color(&s.color)?;
            }
            if let Some(hs) = hidden_stroke {
                validate_color(&hs.color)?;
            }
        }
        NodeKind::Solid3d {
            solid,
            fill,
            stroke,
            hidden_style,
            ..
        } => {
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            validate_color(&stroke.color)?;
            if let Some(hs) = hidden_style {
                validate_color(&hs.color)?;
            }
            match solid {
                Solid3dDef::Box { .. } => {}
                Solid3dDef::Prism { base, .. } => {
                    if base.len() < 3 {
                        return Err(SceneError::InvalidNode {
                            node: id.clone(),
                            reason: "prism base requires at least 3 vertices".to_owned(),
                        });
                    }
                    for ep in base {
                        if let crate::VecEndpoint3d::World([x, y, z]) = ep {
                            validate_finite_expr_or_num(id, x, "base")?;
                            validate_finite_expr_or_num(id, y, "base")?;
                            validate_finite_expr_or_num(id, z, "base")?;
                        }
                    }
                }
                Solid3dDef::Pyramid { base, apex } => {
                    if base.len() < 3 {
                        return Err(SceneError::InvalidNode {
                            node: id.clone(),
                            reason: "pyramid base requires at least 3 vertices".to_owned(),
                        });
                    }
                    for ep in base {
                        if let crate::VecEndpoint3d::World([x, y, z]) = ep {
                            validate_finite_expr_or_num(id, x, "base")?;
                            validate_finite_expr_or_num(id, y, "base")?;
                            validate_finite_expr_or_num(id, z, "base")?;
                        }
                    }
                    if let crate::VecEndpoint3d::World([x, y, z]) = apex {
                        validate_finite_expr_or_num(id, x, "apex")?;
                        validate_finite_expr_or_num(id, y, "apex")?;
                        validate_finite_expr_or_num(id, z, "apex")?;
                    }
                }
                Solid3dDef::Cylinder { segments, .. }
                | Solid3dDef::Cone { segments, .. }
                | Solid3dDef::Sphere { segments, .. } => {
                    if !(6..=96).contains(segments) {
                        return Err(SceneError::InvalidNode {
                            node: id.clone(),
                            reason: "solid3d segments must be between 6 and 96".to_owned(),
                        });
                    }
                }
                Solid3dDef::Polyhedron { vertices, faces } => {
                    if vertices.len() < 4 || faces.is_empty() {
                        return Err(SceneError::InvalidNode {
                            node: id.clone(),
                            reason: "polyhedron requires >= 4 vertices and >= 1 face".to_owned(),
                        });
                    }
                    for face in faces {
                        if face.len() < 3 {
                            return Err(SceneError::InvalidNode {
                                node: id.clone(),
                                reason: "polyhedron face requires >= 3 vertex indices".to_owned(),
                            });
                        }
                        if face.iter().any(|&idx| idx >= vertices.len()) {
                            return Err(SceneError::InvalidNode {
                                node: id.clone(),
                                reason: "polyhedron face vertex index out of range".to_owned(),
                            });
                        }
                    }
                }
            }
        }
        NodeKind::Surface3d {
            u_steps,
            v_steps,
            fill,
            stroke,
            ..
        } => {
            if !(2..=64).contains(u_steps) || !(2..=64).contains(v_steps) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "surface3d u_steps and v_steps must be in 2..=64".to_owned(),
                });
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            validate_color(&stroke.color)?;
        }
        NodeKind::Revolve3d {
            u_steps,
            v_steps,
            fill,
            stroke,
            ..
        } => {
            if !(2..=64).contains(u_steps) || !(2..=64).contains(v_steps) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "revolve3d u_steps and v_steps must be in 2..=64".to_owned(),
                });
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            validate_color(&stroke.color)?;
        }
        NodeKind::Curve3d {
            steps,
            arrow_size_px,
            style,
            hidden_style,
            ..
        } => {
            if !(2..=512).contains(steps) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "curve3d steps must be in 2..=512".to_owned(),
                });
            }
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "curve3d arrow_size_px must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
            if let Some(hs) = hidden_style {
                validate_color(&hs.color)?;
            }
        }
        NodeKind::Projection3d {
            fill,
            stroke,
            drop_style,
            ..
        } => {
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            validate_color(&stroke.color)?;
            if let Some(ds) = drop_style {
                validate_color(&ds.color)?;
            }
        }
        NodeKind::ScanArrow {
            arrow_size_px,
            style,
            ..
        } => {
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "scan_arrow arrow_size_px must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
        NodeKind::StemPlot {
            points,
            dot_radius_px,
            style,
        } => {
            if points.is_empty() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "stem_plot requires at least one point".to_owned(),
                });
            }
            if !dot_radius_px.is_finite() || *dot_radius_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "stem_plot dot_radius_px must be positive and finite".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
        NodeKind::StepPlot { points, style, .. } => {
            if points.is_empty() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "step_plot requires at least one point".to_owned(),
                });
            }
            validate_color(&style.color)?;
        }
    }

    Ok(())
}

pub fn is_valid_node_id(id: &str) -> bool {
    NodeId(id.to_owned()).is_valid()
}
