use super::*;

use super::emit_2d::{direction_from_vec, polyline_to_closed_path, polyline_to_open_path};

impl SceneSession {
    pub(super) fn emit_3d_scene(
        &self,
        ordered_nodes: &[(usize, &SceneNode)],
        tf: &ViewportTransform,
        measurer: &dyn LabelMeasurer,
        items: &mut Vec<DisplayItem>,
        obstacles: &mut ObstacleField,
        pending_labels: &mut Vec<PendingLabel>,
    ) -> Result<(), CoreError> {
        let has_3d_nodes = ordered_nodes.iter().any(|(_, n)| {
            self.is_node_visible(n)
                && matches!(
                    n.kind,
                    NodeKind::Point3d { .. }
                        | NodeKind::Segment3d { .. }
                        | NodeKind::Polygon3d { .. }
                        | NodeKind::Solid3d { .. }
                        | NodeKind::Surface3d { .. }
                        | NodeKind::Revolve3d { .. }
                        | NodeKind::Curve3d { .. }
                        | NodeKind::Projection3d { .. }
                        | NodeKind::RightAngle3d { .. }
                )
        });
        if self.camera3d.is_none() && !has_3d_nodes {
            return Ok(());
        }
        let cam = self.camera3d.clone().unwrap_or_default();
        let cam_tf = Camera3DTransform::from_camera(&cam, tf);
        let light_dir = studio_light_dir(&cam_tf);

        let mut occluders: Vec<OccluderTri3d> = Vec::new();
        let mut face_batches: Vec<(f64, Vec<DisplayItem>)> = Vec::new();

        for (_, node) in ordered_nodes {
            if !self.is_node_visible(node) {
                continue;
            }
            let Some(eval) = self.geo_cache.get(&node.id) else {
                continue;
            };
            match (&node.kind, eval) {
                (
                    NodeKind::Polygon3d { fill, occludes, .. },
                    EvaluatedNode::Polygon3d { vertices },
                ) => {
                    if vertices.len() >= 3 {
                        let face: Vec<usize> = (0..vertices.len()).collect();
                        if *occludes {
                            push_occluder_face(vertices, &face, &cam_tf, &mut occluders);
                        }
                        if let Some(f) = fill {
                            let normal = face_normal_newell(vertices, &face);
                            let mut pts = Vec::with_capacity(vertices.len());
                            let mut depth_sum = 0.0;
                            for &v in vertices {
                                let (sp, d) = cam_tf.project(v);
                                pts.push(sp);
                                depth_sum += d;
                            }
                            let base_fill = FillPaint::from(f);
                            let shaded =
                                shaded_fill_paint(&base_fill, normal, light_dir, self.theme);
                            face_batches.push((
                                depth_sum / vertices.len() as f64,
                                vec![DisplayItem::Fill {
                                    source: Some(node.id.clone()),
                                    commands: polyline_to_closed_path(&pts),
                                    fill: shaded,
                                    clipped: true,
                                }],
                            ));
                        }
                    }
                }
                (NodeKind::Solid3d { fill, occludes, .. }, EvaluatedNode::Solid3d(mesh)) => {
                    let base_fill = fill.as_ref().map(FillPaint::from);
                    for face in &mesh.faces {
                        if face.len() < 3 {
                            continue;
                        }
                        if *occludes {
                            push_occluder_face(&mesh.vertices, face, &cam_tf, &mut occluders);
                        }
                        if let Some(bf) = &base_fill {
                            let normal = face_normal_newell(&mesh.vertices, face);
                            let mut pts = Vec::with_capacity(face.len());
                            let mut depth_sum = 0.0;
                            for &vi in face {
                                let (sp, d) = cam_tf.project(mesh.vertices[vi]);
                                pts.push(sp);
                                depth_sum += d;
                            }
                            face_batches.push((
                                depth_sum / face.len() as f64,
                                vec![DisplayItem::Fill {
                                    source: Some(node.id.clone()),
                                    commands: polyline_to_closed_path(&pts),
                                    fill: shaded_fill_paint(bf, normal, light_dir, self.theme),
                                    clipped: true,
                                }],
                            ));
                        }
                    }
                }
                (
                    NodeKind::Surface3d {
                        wireframe,
                        fill,
                        stroke,
                        occludes,
                        ..
                    }
                    | NodeKind::Revolve3d {
                        wireframe,
                        fill,
                        stroke,
                        occludes,
                        ..
                    },
                    EvaluatedNode::Surface3d(mesh),
                ) => {
                    let wire_paint = StrokePaint::from(stroke);
                    let fill_paint = fill.as_ref().map(FillPaint::from);
                    let mut min_d = f64::INFINITY;
                    let mut max_d = f64::NEG_INFINITY;
                    let mut quad_records = Vec::with_capacity(mesh.quads.len());
                    for quad in &mesh.quads {
                        if *occludes {
                            if let Some(tri1) = OccluderTri3d::from_points(
                                mesh.vertices[quad[0]],
                                mesh.vertices[quad[1]],
                                mesh.vertices[quad[2]],
                                &cam_tf,
                            ) {
                                occluders.push(tri1);
                            }
                            if let Some(tri2) = OccluderTri3d::from_points(
                                mesh.vertices[quad[0]],
                                mesh.vertices[quad[2]],
                                mesh.vertices[quad[3]],
                                &cam_tf,
                            ) {
                                occluders.push(tri2);
                            }
                        }
                        let mut pts = Vec::with_capacity(4);
                        let mut depth_sum = 0.0;
                        for &vi in quad {
                            let (sp, d) = cam_tf.project(mesh.vertices[vi]);
                            pts.push(sp);
                            depth_sum += d;
                        }
                        let avg_d = depth_sum * 0.25;
                        min_d = min_d.min(avg_d);
                        max_d = max_d.max(avg_d);
                        let normal = face_normal_newell(&mesh.vertices, quad);
                        quad_records.push((avg_d, normal, polyline_to_closed_path(&pts)));
                    }
                    let d_span = (max_d - min_d).max(1e-6);
                    for (avg_d, normal, cmds) in quad_records {
                        let mut batch = Vec::with_capacity(2);
                        if let Some(fp) = &fill_paint {
                            batch.push(DisplayItem::Fill {
                                source: Some(node.id.clone()),
                                commands: cmds.clone(),
                                fill: shaded_fill_paint(fp, normal, light_dir, self.theme),
                                clipped: true,
                            });
                        }
                        if *wireframe {
                            let depth_t = ((avg_d - min_d) / d_span).clamp(0.0, 1.0);
                            let mut q_wire = wire_paint.clone();
                            q_wire.opacity = if wire_paint.opacity <= 0.0 {
                                0.0
                            } else {
                                (wire_paint.opacity * (1.0 - 0.42 * depth_t)).clamp(0.12, 1.0)
                            };
                            batch.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: cmds,
                                stroke: q_wire,
                                clipped: true,
                                label_bound: false,
                            });
                        }
                        if !batch.is_empty() {
                            face_batches.push((avg_d, batch));
                        }
                    }
                    for cap in &mesh.cap_faces {
                        if cap.len() < 3 {
                            continue;
                        }
                        if *occludes {
                            push_occluder_face(&mesh.vertices, cap, &cam_tf, &mut occluders);
                        }
                        let normal = face_normal_newell(&mesh.vertices, cap);
                        let mut pts = Vec::with_capacity(cap.len());
                        let mut depth_sum = 0.0;
                        for &vi in cap {
                            let (sp, d) = cam_tf.project(mesh.vertices[vi]);
                            pts.push(sp);
                            depth_sum += d;
                        }
                        let cmds = polyline_to_closed_path(&pts);
                        let mut batch = Vec::with_capacity(2);
                        if let Some(fp) = &fill_paint {
                            batch.push(DisplayItem::Fill {
                                source: Some(node.id.clone()),
                                commands: cmds.clone(),
                                fill: shaded_fill_paint(fp, normal, light_dir, self.theme),
                                clipped: true,
                            });
                        }
                        if *wireframe {
                            batch.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: cmds,
                                stroke: wire_paint.clone(),
                                clipped: true,
                                label_bound: false,
                            });
                        }
                        if !batch.is_empty() {
                            face_batches.push((depth_sum / cap.len() as f64, batch));
                        }
                    }
                }
                (
                    NodeKind::Projection3d { fill, stroke, .. },
                    EvaluatedNode::Projection3d { polygons, .. },
                ) => {
                    let valid_loops: Vec<&Vec<Vec3>> =
                        polygons.iter().filter(|verts| verts.len() >= 3).collect();
                    if !valid_loops.is_empty() {
                        let mut cmds = Vec::new();
                        let mut depth_sum = 0.0;
                        let mut vert_count = 0usize;
                        for verts in valid_loops {
                            let mut pts = Vec::with_capacity(verts.len());
                            for &v in verts {
                                let (sp, d) = cam_tf.project(v);
                                pts.push(sp);
                                depth_sum += d;
                                vert_count += 1;
                            }
                            cmds.extend(polyline_to_closed_path(&pts));
                        }
                        let mut batch = Vec::with_capacity(2);
                        if let Some(f) = fill {
                            batch.push(DisplayItem::Fill {
                                source: Some(node.id.clone()),
                                commands: cmds.clone(),
                                fill: FillPaint::from(f),
                                clipped: true,
                            });
                        }
                        batch.push(DisplayItem::Path {
                            source: Some(node.id.clone()),
                            commands: cmds,
                            stroke: StrokePaint::from(stroke),
                            clipped: true,
                            label_bound: false,
                        });
                        face_batches.push((depth_sum / vert_count.max(1) as f64 + 1e-3, batch));
                    }
                }
                (
                    NodeKind::RightAngle3d {
                        fill: Some(fill_s), ..
                    },
                    EvaluatedNode::RightAngle3d {
                        vertex,
                        p1,
                        corner,
                        p2,
                    },
                ) => {
                    let verts = [*vertex, *p1, *corner, *p2];
                    let mut pts = Vec::with_capacity(4);
                    let mut depth_sum = 0.0;
                    for v in verts {
                        let (sp, d) = cam_tf.project(v);
                        pts.push(sp);
                        depth_sum += d;
                    }
                    face_batches.push((
                        depth_sum * 0.25,
                        vec![DisplayItem::Fill {
                            source: Some(node.id.clone()),
                            commands: polyline_to_closed_path(&pts),
                            fill: FillPaint::from(fill_s),
                            clipped: true,
                        }],
                    ));
                }
                _ => {}
            }
        }

        // Painter's sort: farthest first
        face_batches.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, batch) in face_batches {
            items.extend(batch);
        }

        if cam.show_axes {
            emit_3d_axes(
                &cam,
                &cam_tf,
                &occluders,
                measurer,
                items,
                obstacles,
                pending_labels,
            );
        }

        let default_hidden_paint = |style: &StrokeStyle| StrokePaint {
            color: style.color.clone(),
            width: (style.width * 0.85).max(1.0),
            dash: DashPattern::Dashed,
            opacity: (style.opacity * 0.55).min(0.6),
        };

        let emit_split_edge = |id: &NodeId,
                               a: Vec3,
                               b: Vec3,
                               vis_paint: &StrokePaint,
                               hid_paint: &StrokePaint,
                               items: &mut Vec<DisplayItem>,
                               obstacles: &mut ObstacleField| {
            let (sa, _) = cam_tf.project(a);
            let (sb, _) = cam_tf.project(b);
            let segments = split_edge_visibility(a, b, &occluders, &cam_tf);
            for (t0, t1, visible) in segments {
                let p0 = ScreenPoint::new(sa.x + (sb.x - sa.x) * t0, sa.y + (sb.y - sa.y) * t0);
                let p1 = ScreenPoint::new(sa.x + (sb.x - sa.x) * t1, sa.y + (sb.y - sa.y) * t1);
                if visible {
                    obstacles.add_polyline(&[p0, p1]);
                }
                items.push(DisplayItem::Path {
                    source: Some(id.clone()),
                    commands: vec![
                        PathCommand::MoveTo { x: p0.x, y: p0.y },
                        PathCommand::LineTo { x: p1.x, y: p1.y },
                    ],
                    stroke: if visible {
                        vis_paint.clone()
                    } else {
                        hid_paint.clone()
                    },
                    clipped: true,
                    label_bound: false,
                });
            }
        };

        for (_, node) in ordered_nodes {
            if !self.is_node_visible(node) {
                continue;
            }
            let Some(eval) = self.geo_cache.get(&node.id) else {
                continue;
            };
            match (&node.kind, eval) {
                (
                    NodeKind::Solid3d {
                        stroke,
                        hidden_style,
                        ..
                    },
                    EvaluatedNode::Solid3d(mesh),
                ) => {
                    let vis_p = StrokePaint::from(stroke);
                    let hid_p = hidden_style
                        .as_ref()
                        .map(StrokePaint::from)
                        .unwrap_or_else(|| default_hidden_paint(stroke));
                    for &(ia, ib) in &mesh.edges {
                        emit_split_edge(
                            &node.id,
                            mesh.vertices[ia],
                            mesh.vertices[ib],
                            &vis_p,
                            &hid_p,
                            items,
                            obstacles,
                        );
                    }
                    for (sa3, sb3) in solid_silhouette_segments(&mesh.kind, &cam_tf) {
                        emit_split_edge(&node.id, sa3, sb3, &vis_p, &hid_p, items, obstacles);
                    }
                    if let Some(lbl) = &node.label
                        && !mesh.vertices.is_empty()
                    {
                        let mut c = Vec3::new(0.0, 0.0, 0.0);
                        for v in &mesh.vertices {
                            c = c.add(*v);
                        }
                        c = c.scale(1.0 / mesh.vertices.len() as f64);
                        let (sp, _) = cam_tf.project(c);
                        self.queue_node_label(
                            &node.id,
                            lbl,
                            sp,
                            LabelPriority::CurveOrRegion,
                            true,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
                (
                    NodeKind::Polygon3d {
                        stroke: Some(stroke),
                        hidden_stroke,
                        ..
                    },
                    EvaluatedNode::Polygon3d { vertices },
                ) => {
                    let vis_p = StrokePaint::from(stroke);
                    let hid_p = hidden_stroke
                        .as_ref()
                        .map(StrokePaint::from)
                        .unwrap_or_else(|| default_hidden_paint(stroke));
                    let n = vertices.len();
                    for i in 0..n {
                        emit_split_edge(
                            &node.id,
                            vertices[i],
                            vertices[(i + 1) % n],
                            &vis_p,
                            &hid_p,
                            items,
                            obstacles,
                        );
                    }
                    if let Some(lbl) = &node.label
                        && !vertices.is_empty()
                    {
                        let mut c = Vec3::new(0.0, 0.0, 0.0);
                        for v in vertices {
                            c = c.add(*v);
                        }
                        c = c.scale(1.0 / vertices.len() as f64);
                        let (sp, _) = cam_tf.project(c);
                        self.queue_node_label(
                            &node.id,
                            lbl,
                            sp,
                            LabelPriority::CurveOrRegion,
                            true,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
                (
                    NodeKind::Segment3d {
                        arrow_end,
                        arrow_size_px,
                        style,
                        hidden_style,
                        ..
                    },
                    EvaluatedNode::Segment3d { a, b },
                ) => {
                    let vis_p = StrokePaint::from(style);
                    let hid_p = hidden_style
                        .as_ref()
                        .map(StrokePaint::from)
                        .unwrap_or_else(|| default_hidden_paint(style));
                    let (sa, _) = cam_tf.project(*a);
                    let (sb, _) = cam_tf.project(*b);
                    let dx = sb.x - sa.x;
                    let dy = sb.y - sa.y;
                    let len = dx.hypot(dy);
                    let b_draw = if *arrow_end && len > *arrow_size_px * 0.8 {
                        trim_edge_end_3d(*a, *b, *arrow_size_px * 0.62, &cam_tf)
                    } else {
                        *b
                    };
                    emit_split_edge(&node.id, *a, b_draw, &vis_p, &hid_p, items, obstacles);
                    if *arrow_end && len > 1e-4 {
                        items.push(DisplayItem::ArrowHead {
                            source: Some(node.id.clone()),
                            tip: sb,
                            dir: [dx / len, dy / len],
                            size_px: *arrow_size_px,
                            color: style.color.clone(),
                            opacity: style.opacity,
                            label_bound: false,
                        });
                    }
                    if let Some(lbl) = &node.label {
                        let mid = ScreenPoint::new(0.5 * (sa.x + sb.x), 0.5 * (sa.y + sb.y));
                        let mut resolved_lbl = lbl.clone();
                        if len > 1e-4
                            && let LabelPlacement::Auto { prefer, .. } = &mut resolved_lbl.placement
                            && prefer.is_none()
                        {
                            let mut nx = -dy / len;
                            let mut ny = dx / len;
                            if ny > 1e-6 || (ny.abs() <= 1e-6 && nx < 0.0) {
                                nx = -nx;
                                ny = -ny;
                            }
                            *prefer = Some(direction_from_vec(nx, ny));
                        }
                        self.queue_node_label(
                            &node.id,
                            &resolved_lbl,
                            mid,
                            LabelPriority::CurveOrRegion,
                            false,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
                (NodeKind::Point3d { marker, style, .. }, EvaluatedNode::Point3d(p3)) => {
                    let (sp, _) = cam_tf.project(*p3);
                    if *marker != PointMarker::None {
                        obstacles.add_point(sp, style.radius_px);
                        items.push(DisplayItem::PointMarker {
                            source: Some(node.id.clone()),
                            center: sp,
                            radius_px: style.radius_px,
                            shape: *marker,
                            fill: style.color.clone(),
                            stroke: style.stroke_color.as_ref().map(|c| StrokePaint {
                                color: c.clone(),
                                width: 1.5,
                                dash: DashPattern::Solid,
                                opacity: 1.0,
                            }),
                            opacity: 1.0,
                        });
                    }
                    if let Some(lbl) = &node.label {
                        self.queue_node_label(
                            &node.id,
                            lbl,
                            sp,
                            LabelPriority::Point,
                            false,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
                (
                    NodeKind::Surface3d { .. } | NodeKind::Revolve3d { .. },
                    EvaluatedNode::Surface3d(mesh),
                ) => {
                    if let Some(lbl) = &node.label
                        && !mesh.vertices.is_empty()
                    {
                        let mut c = Vec3::new(0.0, 0.0, 0.0);
                        for v in &mesh.vertices {
                            c = c.add(*v);
                        }
                        c = c.scale(1.0 / mesh.vertices.len() as f64);
                        let (sp, _) = cam_tf.project(c);
                        self.queue_node_label(
                            &node.id,
                            lbl,
                            sp,
                            LabelPriority::CurveOrRegion,
                            true,
                            measurer,
                            pending_labels,
                        )?;
                    }
                }
                (
                    NodeKind::Curve3d {
                        arrow_end,
                        arrow_size_px,
                        style,
                        hidden_style,
                        ..
                    },
                    EvaluatedNode::Curve3d { segments },
                ) => {
                    let vis_p = StrokePaint::from(style);
                    let hid_p = hidden_style
                        .as_ref()
                        .map(StrokePaint::from)
                        .unwrap_or_else(|| default_hidden_paint(style));
                    let last_nonempty_idx = segments.iter().rposition(|s| s.len() >= 2);
                    for (seg_idx, seg) in segments.iter().enumerate() {
                        let last_w = seg.len().saturating_sub(2);
                        for (w_idx, w) in seg.windows(2).enumerate() {
                            let mut p_end = w[1];
                            if *arrow_end && Some(seg_idx) == last_nonempty_idx && w_idx == last_w {
                                p_end =
                                    trim_edge_end_3d(w[0], w[1], *arrow_size_px * 0.55, &cam_tf);
                            }
                            emit_split_edge(
                                &node.id, w[0], p_end, &vis_p, &hid_p, items, obstacles,
                            );
                        }
                    }
                    if *arrow_end
                        && let Some(last_seg) = segments.iter().rev().find(|s| s.len() >= 2)
                    {
                        let n = last_seg.len();
                        let (sa, _) = cam_tf.project(last_seg[n - 2]);
                        let (sb, _) = cam_tf.project(last_seg[n - 1]);
                        let dx = sb.x - sa.x;
                        let dy = sb.y - sa.y;
                        let len = dx.hypot(dy);
                        if len > 1e-4 {
                            items.push(DisplayItem::ArrowHead {
                                source: Some(node.id.clone()),
                                tip: sb,
                                dir: [dx / len, dy / len],
                                size_px: *arrow_size_px,
                                color: style.color.clone(),
                                opacity: style.opacity,
                                label_bound: false,
                            });
                        }
                    }
                    if let Some(lbl) = &node.label {
                        let mut sx_sum = 0.0;
                        let mut sy_sum = 0.0;
                        let mut total_pts = 0usize;
                        for seg in segments {
                            for p in seg {
                                let (sp, _) = cam_tf.project(*p);
                                sx_sum += sp.x;
                                sy_sum += sp.y;
                                total_pts += 1;
                            }
                        }
                        if total_pts > 0 {
                            let cx = sx_sum / total_pts as f64;
                            let cy = sy_sum / total_pts as f64;
                            let anchor_pt = if *arrow_end {
                                segments
                                    .iter()
                                    .rev()
                                    .find(|s| !s.is_empty())
                                    .and_then(|s| s.last().copied())
                            } else {
                                segments
                                    .iter()
                                    .filter(|s| !s.is_empty())
                                    .max_by_key(|s| s.len())
                                    .map(|s| s[s.len() / 2])
                            };
                            if let Some(ap) = anchor_pt {
                                let (sp, _) = cam_tf.project(ap);
                                let mut resolved_lbl = lbl.clone();
                                if let LabelPlacement::Auto { prefer, offset_px } =
                                    &mut resolved_lbl.placement
                                    && prefer.is_none()
                                {
                                    let dx = sp.x - cx;
                                    let dy = sp.y - cy;
                                    if dx.hypot(dy) > 1e-3 {
                                        *prefer = Some(direction_from_vec(dx, dy));
                                        *offset_px = offset_px.max(10.0);
                                    }
                                }
                                self.queue_node_label(
                                    &node.id,
                                    &resolved_lbl,
                                    sp,
                                    LabelPriority::CurveOrRegion,
                                    false,
                                    measurer,
                                    pending_labels,
                                )?;
                            }
                        }
                    }
                }
                (
                    NodeKind::Projection3d {
                        stroke, drop_style, ..
                    },
                    EvaluatedNode::Projection3d {
                        polygons,
                        polylines,
                        point,
                        drops,
                    },
                ) => {
                    let dp = drop_style.clone().unwrap_or(StrokeStyle {
                        color: ColorSpec::Role(ColorRole::Auxiliary),
                        width: 1.2,
                        dash: DashPattern::Dashed,
                        opacity: 0.75,
                    });
                    let drop_paint = StrokePaint::from(&dp);
                    for (a, b) in drops {
                        let (sa, _) = cam_tf.project(*a);
                        let (sb, _) = cam_tf.project(*b);
                        items.push(DisplayItem::Path {
                            source: Some(node.id.clone()),
                            commands: vec![
                                PathCommand::MoveTo { x: sa.x, y: sa.y },
                                PathCommand::LineTo { x: sb.x, y: sb.y },
                            ],
                            stroke: drop_paint.clone(),
                            clipped: true,
                            label_bound: false,
                        });
                    }
                    for pts3 in polylines {
                        if pts3.len() >= 2 {
                            let pts_s: Vec<ScreenPoint> =
                                pts3.iter().map(|p| cam_tf.project(*p).0).collect();
                            obstacles.add_polyline(&pts_s);
                            items.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: polyline_to_open_path(&pts_s),
                                stroke: StrokePaint::from(stroke),
                                clipped: true,
                                label_bound: false,
                            });
                        }
                    }
                    if let Some(p3) = point {
                        let (sp, _) = cam_tf.project(*p3);
                        items.push(DisplayItem::PointMarker {
                            source: Some(node.id.clone()),
                            center: sp,
                            radius_px: 3.5,
                            shape: PointMarker::Solid,
                            fill: stroke.color.clone(),
                            stroke: None,
                            opacity: 1.0,
                        });
                    }
                    if let Some(lbl) = &node.label {
                        let anchor_3d = if let Some(verts) = polygons.first()
                            && !verts.is_empty()
                        {
                            let mut c = Vec3::new(0.0, 0.0, 0.0);
                            for v in verts {
                                c = c.add(*v);
                            }
                            Some(c.scale(1.0 / verts.len() as f64))
                        } else if let Some(pts3) = polylines.first()
                            && !pts3.is_empty()
                        {
                            Some(pts3[pts3.len() / 2])
                        } else {
                            *point
                        };
                        if let Some(a3) = anchor_3d {
                            let (sp, _) = cam_tf.project(a3);
                            self.queue_node_label(
                                &node.id,
                                lbl,
                                sp,
                                LabelPriority::CurveOrRegion,
                                !polygons.is_empty(),
                                measurer,
                                pending_labels,
                            )?;
                        }
                    }
                }
                (
                    NodeKind::RightAngle3d {
                        style,
                        hidden_style,
                        ..
                    },
                    EvaluatedNode::RightAngle3d { p1, corner, p2, .. },
                ) => {
                    let vis_p = StrokePaint::from(style);
                    let hid_p = hidden_style
                        .as_ref()
                        .map(StrokePaint::from)
                        .unwrap_or_else(|| default_hidden_paint(style));
                    emit_split_edge(&node.id, *p1, *corner, &vis_p, &hid_p, items, obstacles);
                    emit_split_edge(&node.id, *corner, *p2, &vis_p, &hid_p, items, obstacles);
                }
                _ => {}
            }
        }

        Ok(())
    }
}

fn studio_light_dir(cam_tf: &Camera3DTransform) -> Vec3 {
    cam_tf
        .cam_dir
        .scale(0.65)
        .add(cam_tf.up.scale(0.58))
        .add(cam_tf.right.scale(-0.48))
        .normalize()
        .unwrap_or(cam_tf.cam_dir)
}

fn shaded_fill_paint(
    base: &FillPaint,
    normal: Option<Vec3>,
    light_dir: Vec3,
    theme: ThemeMode,
) -> FillPaint {
    if base.opacity <= 0.0 {
        return base.clone();
    }
    let Some(n) = normal else {
        return base.clone();
    };
    let ndotl = n.dot(light_dir).abs().clamp(0.0, 1.0);
    let factor = match theme {
        ThemeMode::Light => 1.50 - 0.90 * ndotl,
        ThemeMode::Dark => 0.55 + 0.95 * ndotl,
    };
    let mut out = base.clone();
    out.opacity = (base.opacity * factor).clamp(0.04, 0.88);
    out
}
