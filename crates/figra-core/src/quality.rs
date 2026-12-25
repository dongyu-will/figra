use crate::display::{DisplayItem, DisplayList};
use crate::placement::ObstacleField;
use crate::scene3d::Camera3DTransform;
use crate::session::{EvaluatedNode, SceneSession};
use crate::viewport::ViewportTransform;
use figra_scene::{LabelAnchor, NodeKind, PointMarker, ScreenRect, WorldPoint};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualitySeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityIssue {
    pub code: String,
    pub severity: QualitySeverity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityMetrics {
    pub visible_node_count: usize,
    pub rendered_item_count: usize,
    pub label_count: usize,
    pub label_overlap_pairs: usize,
    pub label_clipped_count: usize,
    pub label_curve_collisions: usize,
    pub empty_geometry_nodes: usize,
    pub clipped_anchor_nodes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityReport {
    pub status: QualityStatus,
    pub issues: Vec<QualityIssue>,
    pub metrics: QualityMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderWithQuality {
    pub display_list: DisplayList,
    pub quality: QualityReport,
}

#[cfg(test)]
thread_local! {
    static AUDIT_RENDER_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_audit_render_count() {
    AUDIT_RENDER_CALLS.with(|c| c.set(0));
}

#[cfg(test)]
pub(crate) fn audit_render_count() -> usize {
    AUDIT_RENDER_CALLS.with(|c| c.get())
}

pub(crate) fn audit_render(
    session: &SceneSession,
    tf: &ViewportTransform,
    dl: &DisplayList,
    obstacles: &ObstacleField,
) -> QualityReport {
    #[cfg(test)]
    AUDIT_RENDER_CALLS.with(|c| c.set(c.get() + 1));

    let mut issues: Vec<QualityIssue> = Vec::new();
    let mut metrics = QualityMetrics {
        rendered_item_count: dl.items.len(),
        ..Default::default()
    };

    let canvas_rect = ScreenRect::new(0.0, 0.0, dl.width, dl.height);
    let clip_rect = dl.plot_clip_rect.unwrap_or(canvas_rect);

    let mut non_param_visible = 0usize;
    let mut non_axis_items = 0usize;
    let mut nodes_with_geometry: HashSet<&str> = HashSet::new();
    let mut region_like_nodes: HashSet<&str> = HashSet::new();

    for item in &dl.items {
        if let Some(src) = item_source(item)
            && item_visible_in_rect(item, clip_rect, canvas_rect)
        {
            non_axis_items += 1;
            if matches!(
                item,
                DisplayItem::Path { .. }
                    | DisplayItem::Fill { .. }
                    | DisplayItem::PointMarker { .. }
                    | DisplayItem::ArrowHead { .. }
            ) {
                nodes_with_geometry.insert(src);
            }
        }
    }

    let cam_tf = session
        .camera3d
        .as_ref()
        .map(|cam| Camera3DTransform::from_camera(cam, tf));

    let mut total_point_anchors = 0usize;
    let mut clipped_anchor_issue_indices = Vec::new();
    let mut needs_aspect_lock = false;

    for node in &session.compiled.scene.nodes {
        if !session.is_node_visible(node) {
            continue;
        }
        metrics.visible_node_count += 1;
        if !matches!(node.kind, NodeKind::Param { .. }) {
            non_param_visible += 1;
        }

        match &node.kind {
            NodeKind::AreaBetween { .. }
            | NodeKind::PolarArea { .. }
            | NodeKind::RiemannSum { .. }
            | NodeKind::InequalityRegion { .. }
            | NodeKind::Surface3d { .. }
            | NodeKind::Revolve3d { .. }
            | NodeKind::Projection3d { .. } => {
                region_like_nodes.insert(node.id.as_str());
            }
            NodeKind::Label {
                anchor: LabelAnchor::RegionCentroid(_),
                ..
            } => {
                region_like_nodes.insert(node.id.as_str());
            }
            _ => {}
        }

        if matches!(
            node.kind,
            NodeKind::Circle { .. }
                | NodeKind::Arc { .. }
                | NodeKind::Ellipse { .. }
                | NodeKind::PolarPlot { .. }
                | NodeKind::PolarArea { .. }
                | NodeKind::AngleMark {
                    mark: figra_scene::AngleMarkKind::RightAngle { .. },
                    ..
                }
        ) {
            needs_aspect_lock = true;
        }

        if matches!(
            node.kind,
            NodeKind::FunctionPlot { .. }
                | NodeKind::ParametricPlot { .. }
                | NodeKind::PolarPlot { .. }
                | NodeKind::ImplicitPlot { .. }
                | NodeKind::PiecewisePlot { .. }
                | NodeKind::AreaBetween { .. }
                | NodeKind::PolarArea { .. }
                | NodeKind::RiemannSum { .. }
                | NodeKind::VectorField { .. }
                | NodeKind::Ellipse { .. }
                | NodeKind::InequalityRegion { .. }
                | NodeKind::Surface3d { .. }
                | NodeKind::Revolve3d { .. }
                | NodeKind::Curve3d { .. }
                | NodeKind::Projection3d { .. }
                | NodeKind::ScanArrow { .. }
                | NodeKind::StemPlot { .. }
                | NodeKind::StepPlot { .. }
                | NodeKind::DataSeries { .. }
                | NodeKind::OdeCurve { .. }
                | NodeKind::ContourPlot { .. }
                | NodeKind::Segment {
                    arrow_end: true,
                    ..
                }
                | NodeKind::Segment3d {
                    arrow_end: true,
                    ..
                }
        ) && !nodes_with_geometry.contains(node.id.as_str())
        {
            metrics.empty_geometry_nodes += 1;
            issues.push(QualityIssue {
                code: "Q_EMPTY_GEOMETRY".to_owned(),
                severity: QualitySeverity::Error,
                node_id: Some(node.id.0.clone()),
                message: format!(
                    "node `{}` produced no visible geometry inside the viewport",
                    node.id.0
                ),
                suggestion: Some(
                    "use `range auto` or adjust viewport/domain bounds so the curve or region is visible".to_owned(),
                ),
            });
        }

        match session.geo_cache.get(&node.id) {
            Some(EvaluatedNode::Area { polygon_world, .. }) => {
                if polygon_world.len() < 3 || polygon_area(polygon_world) < 1e-9 {
                    issues.push(QualityIssue {
                        code: "Q_DEGENERATE_AREA".to_owned(),
                        severity: QualitySeverity::Error,
                        node_id: Some(node.id.0.clone()),
                        message: format!("area `{}` has zero or degenerate region", node.id.0),
                        suggestion: Some(
                            "check the upper/lower curves and integration bounds".to_owned(),
                        ),
                    });
                }
            }
            Some(EvaluatedNode::InequalityRegion { polygons, .. }) => {
                let total_area: f64 = polygons.iter().map(|p| polygon_area(p)).sum();
                if polygons.is_empty() || total_area < 1e-9 {
                    issues.push(QualityIssue {
                        code: "Q_DEGENERATE_AREA".to_owned(),
                        severity: QualitySeverity::Error,
                        node_id: Some(node.id.0.clone()),
                        message: format!(
                            "inequality region `{}` is empty in the current viewport",
                            node.id.0
                        ),
                        suggestion: Some(
                            "verify inequality signs and expand viewport or use `range auto`"
                                .to_owned(),
                        ),
                    });
                }
            }
            Some(EvaluatedNode::Polygon(pts))
                if matches!(&node.kind, NodeKind::Polygon { fill: Some(_), .. })
                    && (pts.len() < 3 || polygon_area(pts) < 1e-9) =>
            {
                issues.push(QualityIssue {
                    code: "Q_DEGENERATE_AREA".to_owned(),
                    severity: QualitySeverity::Error,
                    node_id: Some(node.id.0.clone()),
                    message: format!("filled polygon `{}` is degenerate", node.id.0),
                    suggestion: Some("verify polygon vertex coordinates".to_owned()),
                });
            }
            _ => {}
        }

        if let NodeKind::Point { marker, .. } = &node.kind
            && (*marker != PointMarker::None || node.label.is_some())
            && let Some(EvaluatedNode::Point(wp)) = session.geo_cache.get(&node.id)
        {
            total_point_anchors += 1;
            let sp = tf.world_to_screen(*wp);
            if !sp.x.is_finite()
                || !sp.y.is_finite()
                || sp.x < clip_rect.x - 6.0
                || sp.x > clip_rect.right() + 6.0
                || sp.y < clip_rect.y - 6.0
                || sp.y > clip_rect.bottom() + 6.0
            {
                metrics.clipped_anchor_nodes += 1;
                clipped_anchor_issue_indices.push(issues.len());
                issues.push(QualityIssue {
                    code: "Q_CLIPPED_ANCHOR".to_owned(),
                    severity: QualitySeverity::Warning,
                    node_id: Some(node.id.0.clone()),
                    message: format!(
                        "point `{}` at ({:.3}, {:.3}) lies outside the visible plot area",
                        node.id.0, wp.x, wp.y
                    ),
                    suggestion: Some("use `range auto` or widen `x`/`y` range".to_owned()),
                });
            }
        } else if let NodeKind::Point3d { marker, .. } = &node.kind
            && (*marker != PointMarker::None || node.label.is_some())
            && let Some(cam) = &cam_tf
            && let Some(EvaluatedNode::Point3d(v)) = session.geo_cache.get(&node.id)
        {
            total_point_anchors += 1;
            let (sp, _) = cam.project(*v);
            if sp.x < -6.0 || sp.x > dl.width + 6.0 || sp.y < -6.0 || sp.y > dl.height + 6.0 {
                metrics.clipped_anchor_nodes += 1;
                clipped_anchor_issue_indices.push(issues.len());
                issues.push(QualityIssue {
                    code: "Q_CLIPPED_ANCHOR".to_owned(),
                    severity: QualitySeverity::Warning,
                    node_id: Some(node.id.0.clone()),
                    message: format!("3D point `{}` lies outside the canvas", node.id.0),
                    suggestion: Some("use `camera auto` or adjust camera zoom/target".to_owned()),
                });
            }
        }
    }

    if total_point_anchors > 0 && metrics.clipped_anchor_nodes == total_point_anchors {
        for idx in clipped_anchor_issue_indices {
            issues[idx].severity = QualitySeverity::Error;
        }
    }

    if non_param_visible == 0 || non_axis_items == 0 {
        issues.push(QualityIssue {
            code: "Q_EMPTY_SCENE".to_owned(),
            severity: QualitySeverity::Error,
            node_id: None,
            message: if non_param_visible == 0 {
                "scene has no visible geometry nodes".to_owned()
            } else {
                "scene has visible nodes but produced no rendered geometry".to_owned()
            },
            suggestion: Some(
                "add geometry nodes or check expressions and viewport range (`range auto`)"
                    .to_owned(),
            ),
        });
    }

    if needs_aspect_lock && !session.viewport.aspect_lock {
        let ratio = (tf.scale_x / tf.scale_y).max(tf.scale_y / tf.scale_x);
        if ratio > 1.25 {
            issues.push(QualityIssue {
                code: "Q_ASPECT_DISTORTION".to_owned(),
                severity: QualitySeverity::Warning,
                node_id: None,
                message: format!(
                    "geometric/polar shapes drawn with non-uniform scale ratio {ratio:.2}"
                ),
                suggestion: Some("add `aspect=lock` to `range`".to_owned()),
            });
        }
    }

    let mut labels = Vec::new();
    for item in &dl.items {
        if let DisplayItem::MathLabel {
            source,
            box_rect,
            anchor,
            latex,
            ..
        } = item
        {
            labels.push((
                source.as_ref().map(|id| id.0.as_str()),
                *box_rect,
                *anchor,
                latex.as_str(),
            ));
        }
    }
    metrics.label_count = labels.len();

    for (idx, (src, rect, anchor, latex)) in labels.iter().enumerate() {
        let anchor_out =
            anchor.x < 0.0 || anchor.x > dl.width || anchor.y < 0.0 || anchor.y > dl.height;
        let box_out = rect.x < -1.5
            || rect.y < -1.5
            || rect.right() > dl.width + 1.5
            || rect.bottom() > dl.height + 1.5;
        if anchor_out || box_out {
            metrics.label_clipped_count += 1;
            issues.push(QualityIssue {
                code: "Q_LABEL_CLIPPED".to_owned(),
                severity: QualitySeverity::Warning,
                node_id: src.map(str::to_owned),
                message: format!("label `{latex}` is clipped or anchored outside canvas"),
                suggestion: Some("widen viewport padding/range or adjust `pos`".to_owned()),
            });
        }

        if let Some(src_id) = src
            && !region_like_nodes.contains(src_id)
            && obstacles.count_segment_hits(*rect, 0.5) >= 2
        {
            metrics.label_curve_collisions += 1;
            issues.push(QualityIssue {
                code: "Q_LABEL_CURVE_COLLISION".to_owned(),
                severity: QualitySeverity::Warning,
                node_id: Some((*src_id).to_owned()),
                message: format!("label `{latex}` overlaps curve or axis segments"),
                suggestion: Some("adjust `pos=` or `param=` along the curve".to_owned()),
            });
        }

        for (src_b, rect_b, _, latex_b) in &labels[idx + 1..] {
            let ox = (rect.right().min(rect_b.right()) - rect.x.max(rect_b.x)).max(0.0);
            let oy = (rect.bottom().min(rect_b.bottom()) - rect.y.max(rect_b.y)).max(0.0);
            let overlap_area = ox * oy;
            if overlap_area <= 6.0 {
                continue;
            }
            metrics.label_overlap_pairs += 1;
            let area_a = (rect.width * rect.height).max(1.0);
            let area_b = (rect_b.width * rect_b.height).max(1.0);
            let min_area = area_a.min(area_b);
            let severity = if overlap_area > 24.0 && overlap_area > 0.20 * min_area {
                QualitySeverity::Error
            } else {
                QualitySeverity::Warning
            };
            issues.push(QualityIssue {
                code: "Q_LABEL_OVERLAP".to_owned(),
                severity,
                node_id: src.or(*src_b).map(str::to_owned),
                message: format!(
                    "labels `{latex}` and `{latex_b}` overlap ({overlap_area:.1} px^2)"
                ),
                suggestion: Some(
                    "specify distinct `pos=` directions or widen viewport range".to_owned(),
                ),
            });
        }
    }

    let status = if issues.iter().any(|i| i.severity == QualitySeverity::Error) {
        QualityStatus::Fail
    } else if !issues.is_empty() {
        QualityStatus::Warn
    } else {
        QualityStatus::Pass
    };

    QualityReport {
        status,
        issues,
        metrics,
    }
}

fn item_visible_in_rect(
    item: &DisplayItem,
    clip_rect: ScreenRect,
    canvas_rect: ScreenRect,
) -> bool {
    match item {
        DisplayItem::Path {
            commands, clipped, ..
        }
        | DisplayItem::Fill {
            commands, clipped, ..
        } => {
            let rect = if *clipped { clip_rect } else { canvas_rect };
            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            let mut has_pts = false;
            let mut push = |x: f64, y: f64| {
                if x.is_finite() && y.is_finite() {
                    has_pts = true;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            };
            for cmd in commands {
                match *cmd {
                    crate::display::PathCommand::MoveTo { x, y }
                    | crate::display::PathCommand::LineTo { x, y } => push(x, y),
                    crate::display::PathCommand::QuadTo { cx, cy, x, y } => {
                        push(cx, cy);
                        push(x, y);
                    }
                    crate::display::PathCommand::CubicTo {
                        c1x,
                        c1y,
                        c2x,
                        c2y,
                        x,
                        y,
                    } => {
                        push(c1x, c1y);
                        push(c2x, c2y);
                        push(x, y);
                    }
                    crate::display::PathCommand::Close => {}
                }
            }
            has_pts
                && max_x >= rect.x
                && min_x <= rect.right()
                && max_y >= rect.y
                && min_y <= rect.bottom()
        }
        DisplayItem::PointMarker {
            center, radius_px, ..
        } => {
            center.x + radius_px >= canvas_rect.x
                && center.x - radius_px <= canvas_rect.right()
                && center.y + radius_px >= canvas_rect.y
                && center.y - radius_px <= canvas_rect.bottom()
        }
        DisplayItem::ArrowHead { tip, size_px, .. } => {
            tip.x + size_px >= canvas_rect.x
                && tip.x - size_px <= canvas_rect.right()
                && tip.y + size_px >= canvas_rect.y
                && tip.y - size_px <= canvas_rect.bottom()
        }
        DisplayItem::MathLabel { box_rect, .. } => {
            box_rect.right() >= canvas_rect.x
                && box_rect.x <= canvas_rect.right()
                && box_rect.bottom() >= canvas_rect.y
                && box_rect.y <= canvas_rect.bottom()
        }
    }
}

fn item_source(item: &DisplayItem) -> Option<&str> {
    match item {
        DisplayItem::Path { source, .. }
        | DisplayItem::Fill { source, .. }
        | DisplayItem::PointMarker { source, .. }
        | DisplayItem::ArrowHead { source, .. }
        | DisplayItem::MathLabel { source, .. } => source.as_ref().map(|s| s.0.as_str()),
    }
}

fn polygon_area(pts: &[WorldPoint]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let sum: f64 = (0..pts.len())
        .map(|i| {
            let p = pts[i];
            let q = pts[(i + 1) % pts.len()];
            p.x * q.y - q.x * p.y
        })
        .sum();
    0.5 * sum.abs()
}
