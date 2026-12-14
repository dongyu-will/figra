use crate::{
    AxesMode, AxisScale, Camera3D, ColorSpec, DashPattern, FillPattern, FillStyle, NodeId,
    NodeKind, Projection3D, Scene, SceneNode, Solid3dDef, StrokeStyle, Viewport,
    limits::{
        MAX_3D_MESH_TRIANGLES, MAX_CENTROID_POINTS, MAX_CUSTOM_DASH_LEN, MAX_DISCRETE_POINTS,
        MAX_EXPLICIT_TICKS, MAX_INEQUALITY_CONSTRAINTS, MAX_LABEL_BYTES, MAX_NODES,
        MAX_PIECEWISE_BRANCHES, MAX_POLYGON_VERTICES, MAX_POLYGON3D_VERTICES,
        MAX_POLYHEDRON_FACE_VERTICES, MAX_POLYHEDRON_FACES, MAX_POLYHEDRON_VERTICES,
        MAX_PROJECTION_DROP_LINES, MAX_SCENE_WORK_UNITS, MAX_SOLID3D_BASE_VERTICES,
        MAX_STEP_TITLE_BYTES, MAX_STEPS, MAX_VIEWPORT_HEIGHT, MAX_VIEWPORT_PIXELS,
        MAX_VIEWPORT_WIDTH, estimate_node_3d_triangles, estimate_node_work_units,
    },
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
    #[error("resource limit exceeded: {0}")]
    LimitExceeded(String),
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
        for (field, lbl) in [
            ("x_label", &axes.x_label),
            ("y_label", &axes.y_label),
            ("origin_label", &axes.origin_label),
        ] {
            if let Some(text) = lbl
                && text.len() > MAX_LABEL_BYTES
            {
                errors.push(SceneError::LimitExceeded(format!(
                    "axes {field} length {} bytes exceeds limit ({MAX_LABEL_BYTES})",
                    text.len()
                )));
            }
        }
        let check_ticks = |field: &str, spec: &crate::TickSpec, errors: &mut Vec<SceneError>| {
            match spec {
                crate::TickSpec::Step(step) if !step.is_finite() || *step <= 0.0 => {
                    errors.push(SceneError::InvalidAxes(format!(
                        "{field} step must be positive and finite"
                    )));
                }
                crate::TickSpec::Explicit(marks) => {
                    if marks.len() > MAX_EXPLICIT_TICKS {
                        errors.push(SceneError::LimitExceeded(format!(
                            "axes {field} count {} exceeds limit ({MAX_EXPLICIT_TICKS})",
                            marks.len()
                        )));
                    }
                    for mark in marks {
                        if let Some(lbl) = &mark.label
                            && lbl.len() > MAX_LABEL_BYTES
                        {
                            errors.push(SceneError::LimitExceeded(format!(
                                "axes {field} tick label length {} bytes exceeds limit ({MAX_LABEL_BYTES})",
                                lbl.len()
                            )));
                            break;
                        }
                    }
                }
                _ => {}
            }
        };
        check_ticks("x_ticks", &axes.x_ticks, &mut errors);
        check_ticks("y_ticks", &axes.y_ticks, &mut errors);
        if (axes.x_scale == AxisScale::Log10 || axes.y_scale == AxisScale::Log10)
            && axes.mode != AxesMode::Cartesian2d
        {
            errors.push(SceneError::InvalidAxes(
                "log10 axis scale is only supported in cartesian_2d mode".to_owned(),
            ));
        }
        if axes.x_scale == AxisScale::Log10
            && !scene.viewport.auto_x
            && scene.viewport.x_range[0] <= 0.0
        {
            errors.push(SceneError::InvalidAxes(
                "log10 x_scale requires x_range[0] > 0".to_owned(),
            ));
        }
        if axes.y_scale == AxisScale::Log10
            && !scene.viewport.auto_y
            && scene.viewport.y_range[0] <= 0.0
        {
            errors.push(SceneError::InvalidAxes(
                "log10 y_scale requires y_range[0] > 0".to_owned(),
            ));
        }
        if scene.viewport.aspect_lock && axes.x_scale != axes.y_scale {
            errors.push(SceneError::InvalidAxes(
                "aspect_lock cannot be combined with mixed linear/log10 axis scales".to_owned(),
            ));
        }
    }

    if scene.nodes.len() > MAX_NODES {
        errors.push(SceneError::LimitExceeded(format!(
            "scene node count {} exceeds limit ({MAX_NODES})",
            scene.nodes.len()
        )));
        return errors;
    }

    let mut seen_ids = HashSet::with_capacity(scene.nodes.len());
    let mut node_kinds = std::collections::HashMap::with_capacity(scene.nodes.len());
    let mut total_work = 0usize;
    let mut total_3d_tris = 0usize;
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
        if let Some(s) = node.step
            && (s == 0 || s > MAX_STEPS as u32)
        {
            errors.push(SceneError::InvalidNode {
                node: node.id.0.clone(),
                reason: format!("node step {s} must be in 1..={MAX_STEPS}"),
            });
        }
        if let Some(e) = node.step_end
            && (e == 0 || e > MAX_STEPS as u32)
        {
            errors.push(SceneError::InvalidNode {
                node: node.id.0.clone(),
                reason: format!("node step_end {e} must be in 1..={MAX_STEPS}"),
            });
        }
        if let (Some(s), Some(e)) = (node.step, node.step_end)
            && s > e
        {
            errors.push(SceneError::InvalidNode {
                node: node.id.0.clone(),
                reason: format!("node step range {s}..{e} requires start <= end"),
            });
        }
        if let Err(e) = validate_node_fields(node) {
            errors.push(e);
        }
        total_work = total_work.saturating_add(estimate_node_work_units(node));
        total_3d_tris = total_3d_tris.saturating_add(estimate_node_3d_triangles(node));
    }
    if total_work > MAX_SCENE_WORK_UNITS {
        errors.push(SceneError::LimitExceeded(format!(
            "scene cumulative work estimate {total_work} exceeds limit ({MAX_SCENE_WORK_UNITS})"
        )));
    }
    if total_3d_tris > MAX_3D_MESH_TRIANGLES {
        errors.push(SceneError::LimitExceeded(format!(
            "scene cumulative 3D mesh triangles {total_3d_tris} exceeds limit ({MAX_3D_MESH_TRIANGLES})"
        )));
    }

    if scene.steps.len() > MAX_STEPS {
        errors.push(SceneError::LimitExceeded(format!(
            "scene step count {} exceeds limit ({MAX_STEPS})",
            scene.steps.len()
        )));
    } else {
        let mut seen_steps = HashSet::with_capacity(scene.steps.len());
        for spec in &scene.steps {
            let step_label = format!("step {}", spec.step);
            if spec.step == 0 || spec.step > MAX_STEPS as u32 {
                errors.push(SceneError::InvalidNode {
                    node: step_label.clone(),
                    reason: format!("step number {} must be in 1..={MAX_STEPS}", spec.step),
                });
            } else if !seen_steps.insert(spec.step) {
                errors.push(SceneError::InvalidNode {
                    node: step_label.clone(),
                    reason: format!("duplicate step {}", spec.step),
                });
            }
            if let Some(title) = &spec.title
                && title.len() > MAX_STEP_TITLE_BYTES
            {
                errors.push(SceneError::LimitExceeded(format!(
                    "{step_label} title length {} bytes exceeds limit ({MAX_STEP_TITLE_BYTES})",
                    title.len()
                )));
            }
            for target in &spec.focus {
                if !seen_ids.contains(target.as_str()) {
                    errors.push(SceneError::UnknownNodeRef {
                        node: step_label.clone(),
                        target: target.0.clone(),
                    });
                }
            }
            let mut seen_step_params = HashSet::with_capacity(spec.params.len());
            for ov in &spec.params {
                if !seen_step_params.insert(ov.param.as_str()) {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: format!("duplicate param override `{}`", ov.param.0),
                    });
                }
                if !seen_ids.contains(ov.param.as_str()) {
                    errors.push(SceneError::UnknownNodeRef {
                        node: step_label.clone(),
                        target: ov.param.0.clone(),
                    });
                } else if !matches!(
                    node_kinds.get(ov.param.as_str()),
                    Some(NodeKind::Param { .. })
                ) {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: format!("step param `{}` is not a Param node", ov.param.0),
                    });
                }
                if !ov.value.is_finite() {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: format!("step param `{}` value must be finite", ov.param.0),
                    });
                }
            }
            if let Some(range) = &spec.range {
                if range.x_range.is_none() && range.y_range.is_none() {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: "step range override must specify x_range or y_range".to_owned(),
                    });
                }
                let x_scale = scene
                    .axes
                    .as_ref()
                    .map(|a| a.x_scale)
                    .unwrap_or(AxisScale::Linear);
                let y_scale = scene
                    .axes
                    .as_ref()
                    .map(|a| a.y_scale)
                    .unwrap_or(AxisScale::Linear);
                if let Some([lo, hi]) = range.x_range {
                    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
                        errors.push(SceneError::InvalidNode {
                            node: step_label.clone(),
                            reason: "step x_range must be finite with min < max".to_owned(),
                        });
                    } else if x_scale == AxisScale::Log10 && lo <= 0.0 {
                        errors.push(SceneError::InvalidNode {
                            node: step_label.clone(),
                            reason: "step x_range[0] must be > 0 for log10 axis".to_owned(),
                        });
                    }
                }
                if let Some([lo, hi]) = range.y_range {
                    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
                        errors.push(SceneError::InvalidNode {
                            node: step_label.clone(),
                            reason: "step y_range must be finite with min < max".to_owned(),
                        });
                    } else if y_scale == AxisScale::Log10 && lo <= 0.0 {
                        errors.push(SceneError::InvalidNode {
                            node: step_label.clone(),
                            reason: "step y_range[0] must be > 0 for log10 axis".to_owned(),
                        });
                    }
                }
            }
            if let Some(cam) = &spec.camera {
                if cam.yaw_deg.is_none() && cam.pitch_deg.is_none() && cam.zoom.is_none() {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: "step camera override must specify yaw, pitch, or zoom".to_owned(),
                    });
                }
                if let Some(yaw) = cam.yaw_deg
                    && !yaw.is_finite()
                {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: "step camera yaw_deg must be finite".to_owned(),
                    });
                }
                if let Some(pitch) = cam.pitch_deg
                    && !pitch.is_finite()
                {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: "step camera pitch_deg must be finite".to_owned(),
                    });
                }
                if let Some(zoom) = cam.zoom
                    && (!zoom.is_finite() || zoom <= 0.0)
                {
                    errors.push(SceneError::InvalidNode {
                        node: step_label.clone(),
                        reason: "step camera zoom must be positive and finite".to_owned(),
                    });
                }
            }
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

pub fn validate_viewport(vp: &Viewport) -> Result<(), SceneError> {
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
    if vp.width > MAX_VIEWPORT_WIDTH
        || vp.height > MAX_VIEWPORT_HEIGHT
        || vp.width * vp.height > MAX_VIEWPORT_PIXELS
    {
        return Err(SceneError::LimitExceeded(format!(
            "viewport {}x{} exceeds limit ({MAX_VIEWPORT_WIDTH}x{MAX_VIEWPORT_HEIGHT})",
            vp.width, vp.height
        )));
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

fn validate_vec2_endpoint(
    id: &str,
    label: &str,
    ep: &crate::VecEndpoint2d,
    depth: usize,
) -> Result<(), SceneError> {
    if depth > 4 {
        return Err(SceneError::InvalidNode {
            node: id.to_owned(),
            reason: format!("{label} endpoint nesting exceeds limit"),
        });
    }
    match ep {
        crate::VecEndpoint2d::World([x, y]) => {
            validate_finite_expr_or_num(id, x, label)?;
            validate_finite_expr_or_num(id, y, label)?;
        }
        crate::VecEndpoint2d::FrameOffset {
            a,
            b,
            t,
            along,
            normal,
        } => {
            if !t.is_finite() || !along.is_finite() || !normal.is_finite() {
                return Err(SceneError::InvalidNode {
                    node: id.to_owned(),
                    reason: format!("{label} frame offset parameters must be finite"),
                });
            }
            validate_vec2_endpoint(id, label, a, depth + 1)?;
            validate_vec2_endpoint(id, label, b, depth + 1)?;
        }
        crate::VecEndpoint2d::Node(_) => {}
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

fn validate_stroke(id: &str, style: &StrokeStyle) -> Result<(), SceneError> {
    validate_color(&style.color)?;
    if let DashPattern::Custom(segs) = &style.dash {
        if segs.len() > MAX_CUSTOM_DASH_LEN {
            return Err(SceneError::LimitExceeded(format!(
                "node `{id}` custom dash pattern length {} exceeds limit ({MAX_CUSTOM_DASH_LEN})",
                segs.len()
            )));
        }
        if segs.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(SceneError::InvalidNode {
                node: id.to_owned(),
                reason: "custom dash pattern entries must be positive and finite".to_owned(),
            });
        }
    }
    Ok(())
}

fn validate_node_fields(node: &SceneNode) -> Result<(), SceneError> {
    let id = &node.id.0;
    if let Some(lbl) = &node.label {
        if lbl.latex.len() > MAX_LABEL_BYTES {
            return Err(SceneError::LimitExceeded(format!(
                "node `{id}` label length {} bytes exceeds limit ({MAX_LABEL_BYTES})",
                lbl.latex.len()
            )));
        }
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
            validate_stroke(id, style)?;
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
            validate_stroke(id, style)?;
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
            validate_stroke(id, style)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Band { fill, border, .. } => {
            validate_fill(id, fill)?;
            if let Some(b) = border {
                validate_stroke(id, b)?;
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
                validate_vec2_endpoint(id, end_name, ep, 0)?;
            }
            validate_stroke(id, style)?;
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
                validate_stroke(id, s)?;
            }
        }
        NodeKind::Point { def, style, .. } => {
            if let crate::PointDef::CircleTangent { side, .. } = def
                && *side != 1
                && *side != -1
            {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "circle_tangent side must be 1 or -1".to_owned(),
                });
            }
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
            if vertices.len() > MAX_POLYGON_VERTICES {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` polygon vertex count {} exceeds limit ({MAX_POLYGON_VERTICES})",
                    vertices.len()
                )));
            }
            if let Some(s) = stroke {
                validate_stroke(id, s)?;
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Circle { style, fill, .. } | NodeKind::AngleMark { style, fill, .. } => {
            validate_stroke(id, style)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
        }
        NodeKind::Label {
            latex,
            color,
            font_size,
            callout,
            ..
        } => {
            if latex.len() > MAX_LABEL_BYTES {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` label length {} bytes exceeds limit ({MAX_LABEL_BYTES})",
                    latex.len()
                )));
            }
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
                validate_stroke(id, &cs.stroke)?;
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
            validate_stroke(id, style)?;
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
            if branches.len() > MAX_PIECEWISE_BRANCHES {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` piecewise branch count {} exceeds limit ({MAX_PIECEWISE_BRANCHES})",
                    branches.len()
                )));
            }
            validate_stroke(id, style)?;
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
            validate_stroke(id, style)?;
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
            if constraints.len() > MAX_INEQUALITY_CONSTRAINTS {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` inequality constraint count {} exceeds limit ({MAX_INEQUALITY_CONSTRAINTS})",
                    constraints.len()
                )));
            }
            if !(8..=256).contains(resolution) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "inequality_region resolution must be between 8 and 256".to_owned(),
                });
            }
            validate_fill(id, style)?;
            if let Some(b) = border {
                validate_stroke(id, b)?;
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
            validate_stroke(id, style)?;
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
                validate_stroke(id, s)?;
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
            validate_stroke(id, style)?;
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
            validate_stroke(id, style)?;
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            if let Some(hs) = hidden_style {
                validate_stroke(id, hs)?;
            }
        }
        NodeKind::Point3d { def, style, .. } => {
            if let crate::Point3dDef::Centroid { points } = def {
                if points.is_empty() {
                    return Err(SceneError::InvalidNode {
                        node: id.clone(),
                        reason: "point3d centroid requires at least one point".to_owned(),
                    });
                }
                if points.len() > MAX_CENTROID_POINTS {
                    return Err(SceneError::LimitExceeded(format!(
                        "node `{id}` point3d centroid count {} exceeds limit ({MAX_CENTROID_POINTS})",
                        points.len()
                    )));
                }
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
            validate_stroke(id, style)?;
            if let Some(hs) = hidden_style {
                validate_stroke(id, hs)?;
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
            if vertices.len() > MAX_POLYGON3D_VERTICES {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` polygon3d vertex count {} exceeds limit ({MAX_POLYGON3D_VERTICES})",
                    vertices.len()
                )));
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            if let Some(s) = stroke {
                validate_stroke(id, s)?;
            }
            if let Some(hs) = hidden_stroke {
                validate_stroke(id, hs)?;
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
            validate_stroke(id, stroke)?;
            if let Some(hs) = hidden_style {
                validate_stroke(id, hs)?;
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
                    if base.len() > MAX_SOLID3D_BASE_VERTICES {
                        return Err(SceneError::LimitExceeded(format!(
                            "node `{id}` prism base vertex count {} exceeds limit ({MAX_SOLID3D_BASE_VERTICES})",
                            base.len()
                        )));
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
                    if base.len() > MAX_SOLID3D_BASE_VERTICES {
                        return Err(SceneError::LimitExceeded(format!(
                            "node `{id}` pyramid base vertex count {} exceeds limit ({MAX_SOLID3D_BASE_VERTICES})",
                            base.len()
                        )));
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
                    if vertices.len() > MAX_POLYHEDRON_VERTICES {
                        return Err(SceneError::LimitExceeded(format!(
                            "node `{id}` polyhedron vertex count {} exceeds limit ({MAX_POLYHEDRON_VERTICES})",
                            vertices.len()
                        )));
                    }
                    if faces.len() > MAX_POLYHEDRON_FACES {
                        return Err(SceneError::LimitExceeded(format!(
                            "node `{id}` polyhedron face count {} exceeds limit ({MAX_POLYHEDRON_FACES})",
                            faces.len()
                        )));
                    }
                    for face in faces {
                        if face.len() < 3 {
                            return Err(SceneError::InvalidNode {
                                node: id.clone(),
                                reason: "polyhedron face requires >= 3 vertex indices".to_owned(),
                            });
                        }
                        if face.len() > MAX_POLYHEDRON_FACE_VERTICES {
                            return Err(SceneError::LimitExceeded(format!(
                                "node `{id}` polyhedron face vertex count {} exceeds limit ({MAX_POLYHEDRON_FACE_VERTICES})",
                                face.len()
                            )));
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
            validate_stroke(id, stroke)?;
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
            validate_stroke(id, stroke)?;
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
            validate_stroke(id, style)?;
            if let Some(hs) = hidden_style {
                validate_stroke(id, hs)?;
            }
        }
        NodeKind::Projection3d {
            drop_lines,
            fill,
            stroke,
            drop_style,
            ..
        } => {
            if *drop_lines > MAX_PROJECTION_DROP_LINES {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` projection3d drop_lines {drop_lines} exceeds limit ({MAX_PROJECTION_DROP_LINES})"
                )));
            }
            if let Some(f) = fill {
                validate_fill(id, f)?;
            }
            validate_stroke(id, stroke)?;
            if let Some(ds) = drop_style {
                validate_stroke(id, ds)?;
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
            validate_stroke(id, style)?;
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
            if points.len() > MAX_DISCRETE_POINTS {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` stem_plot point count {} exceeds limit ({MAX_DISCRETE_POINTS})",
                    points.len()
                )));
            }
            if !dot_radius_px.is_finite() || *dot_radius_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "stem_plot dot_radius_px must be positive and finite".to_owned(),
                });
            }
            validate_stroke(id, style)?;
        }
        NodeKind::StepPlot { points, style, .. } => {
            if points.is_empty() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "step_plot requires at least one point".to_owned(),
                });
            }
            if points.len() > MAX_DISCRETE_POINTS {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` step_plot point count {} exceeds limit ({MAX_DISCRETE_POINTS})",
                    points.len()
                )));
            }
            validate_stroke(id, style)?;
        }
        NodeKind::DataSeries {
            points,
            point_style,
            style,
            basis,
            fill,
            ..
        } => {
            if node.interactive {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "data_series does not support `interactive` dragging".to_owned(),
                });
            }
            if let Some([a, b]) = basis {
                validate_vec2_endpoint(id, "basis_a", a, 0)?;
                validate_vec2_endpoint(id, "basis_b", b, 0)?;
            }
            if points.is_empty() {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "data_series requires at least one point".to_owned(),
                });
            }
            if points.len() > MAX_DISCRETE_POINTS {
                return Err(SceneError::LimitExceeded(format!(
                    "node `{id}` data_series point count {} exceeds limit ({MAX_DISCRETE_POINTS})",
                    points.len()
                )));
            }
            for pt in points {
                validate_finite_expr_or_num(id, &pt.x, "x")?;
                validate_finite_expr_or_num(id, &pt.y, "y")?;
                if let Some(err) = &pt.y_err {
                    validate_finite_expr_or_num(id, err, "y_err")?;
                    if let crate::ExprOrNum::Num(v) = err
                        && *v < 0.0
                    {
                        return Err(SceneError::InvalidNode {
                            node: id.clone(),
                            reason: "data_series y_err must be non-negative".to_owned(),
                        });
                    }
                }
            }
            validate_color(&point_style.color)?;
            if let Some(sc) = &point_style.stroke_color {
                validate_color(sc)?;
            }
            if !point_style.radius_px.is_finite() || point_style.radius_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "data_series point_style radius_px must be positive and finite"
                        .to_owned(),
                });
            }
            if let Some(fill_style) = fill {
                validate_fill(id, fill_style)?;
            }
            validate_stroke(id, style)?;
        }
        NodeKind::OdeCurve {
            start,
            t_range: [t0, t1],
            steps,
            arrow_size_px,
            style,
            ..
        } => {
            if node.interactive {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "ode_curve does not support `interactive` dragging".to_owned(),
                });
            }
            validate_vec2_endpoint(id, "start", start, 0)?;
            validate_finite_expr_or_num(id, t0, "t_start")?;
            validate_finite_expr_or_num(id, t1, "t_end")?;
            if !(8..=1_000).contains(steps) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "ode_curve steps must be in 8..=1000".to_owned(),
                });
            }
            if !arrow_size_px.is_finite() || *arrow_size_px <= 0.0 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "ode_curve arrow_size_px must be positive and finite".to_owned(),
                });
            }
            validate_stroke(id, style)?;
        }
        NodeKind::ContourPlot {
            levels,
            grid_x,
            grid_y,
            style,
            ..
        } => {
            if node.interactive {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "contour_plot does not support `interactive` dragging".to_owned(),
                });
            }
            if levels.is_empty() || levels.len() > 24 {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "contour_plot levels must contain 1..=24 values".to_owned(),
                });
            }
            for lv in levels {
                validate_finite_expr_or_num(id, lv, "level")?;
            }
            if !(8..=160).contains(grid_x) || !(8..=160).contains(grid_y) {
                return Err(SceneError::InvalidNode {
                    node: id.clone(),
                    reason: "contour_plot grid dimensions must be in 8..=160".to_owned(),
                });
            }
            validate_stroke(id, style)?;
        }
    }

    Ok(())
}

pub fn is_valid_node_id(id: &str) -> bool {
    NodeId(id.to_owned()).is_valid()
}
