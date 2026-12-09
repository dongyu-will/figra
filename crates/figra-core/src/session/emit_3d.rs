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
            n.visible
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
                )
        });
        if self.camera3d.is_none() && !has_3d_nodes {
            return Ok(());
        }
        let cam = self.camera3d.clone().unwrap_or_default();
        let cam_tf = Camera3DTransform::from_camera(&cam, tf);

        let mut occluders: Vec<OccluderTri3d> = Vec::new();
        let mut face_batches: Vec<(f64, Vec<DisplayItem>)> = Vec::new();

        for (_, node) in ordered_nodes {
            if !node.visible {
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
                        if *occludes {
                            for i in 1..vertices.len() - 1 {
                                if let Some(tri) = OccluderTri3d::from_points(
                                    vertices[0],
                                    vertices[i],
                                    vertices[i + 1],
                                    &cam_tf,
                                ) {
                                    occluders.push(tri);
                                }
                            }
                        }
                        if let Some(f) = fill {
                            let mut pts = Vec::with_capacity(vertices.len());
                            let mut depth_sum = 0.0;
                            for &v in vertices {
                                let (sp, d) = cam_tf.project(v);
                                pts.push(sp);
                                depth_sum += d;
                            }
                            face_batches.push((
                                depth_sum / vertices.len() as f64,
                                vec![DisplayItem::Fill {
                                    source: Some(node.id.clone()),
                                    commands: polyline_to_closed_path(&pts),
                                    fill: FillPaint::from(f),
                                    clipped: true,
                                }],
                            ));
                        }
                    }
                }
                (NodeKind::Solid3d { fill, occludes, .. }, EvaluatedNode::Solid3d(mesh)) => {
                    for face in &mesh.faces {
                        if face.len() < 3 {
                            continue;
                        }
                        if *occludes {
                            for i in 1..face.len() - 1 {
                                if let Some(tri) = OccluderTri3d::from_points(
                                    mesh.vertices[face[0]],
                                    mesh.vertices[face[i]],
                                    mesh.vertices[face[i + 1]],
                                    &cam_tf,
                                ) {
                                    occluders.push(tri);
                                }
                            }
                        }
                        if let Some(f) = fill {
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
                                    fill: FillPaint::from(f),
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
                        let cmds = polyline_to_closed_path(&pts);
                        let mut batch = Vec::with_capacity(2);
                        if let Some(fp) = &fill_paint {
                            batch.push(DisplayItem::Fill {
                                source: Some(node.id.clone()),
                                commands: cmds.clone(),
                                fill: fp.clone(),
                                clipped: true,
                            });
                        }
                        if *wireframe {
                            batch.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: cmds,
                                stroke: wire_paint.clone(),
                                clipped: true,
                            });
                        }
                        if !batch.is_empty() {
                            face_batches.push((depth_sum * 0.25, batch));
                        }
                    }
                    for cap in &mesh.cap_faces {
                        if cap.len() < 3 {
                            continue;
                        }
                        if *occludes {
                            for i in 1..cap.len() - 1 {
                                if let Some(tri) = OccluderTri3d::from_points(
                                    mesh.vertices[cap[0]],
                                    mesh.vertices[cap[i]],
                                    mesh.vertices[cap[i + 1]],
                                    &cam_tf,
                                ) {
                                    occluders.push(tri);
                                }
                            }
                        }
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
                                fill: fp.clone(),
                                clipped: true,
                            });
                        }
                        if *wireframe {
                            batch.push(DisplayItem::Path {
                                source: Some(node.id.clone()),
                                commands: cmds,
                                stroke: wire_paint.clone(),
                                clipped: true,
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
                        });
                        face_batches.push((depth_sum / vert_count.max(1) as f64 + 1e-3, batch));
                    }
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
            emit_3d_axes(&cam, &cam_tf, measurer, items, pending_labels);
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
                });
            }
        };

        for (_, node) in ordered_nodes {
            if !node.visible {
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
                    emit_split_edge(&node.id, *a, *b, &vis_p, &hid_p, items, obstacles);
                    let (sa, _) = cam_tf.project(*a);
                    let (sb, _) = cam_tf.project(*b);
                    if *arrow_end {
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
                            });
                        }
                    }
                    if let Some(lbl) = &node.label {
                        let mid = ScreenPoint::new(0.5 * (sa.x + sb.x), 0.5 * (sa.y + sb.y));
                        self.queue_node_label(
                            &node.id,
                            lbl,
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
                    for seg in segments {
                        for w in seg.windows(2) {
                            emit_split_edge(&node.id, w[0], w[1], &vis_p, &hid_p, items, obstacles);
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
                    let dp = drop_style.clone().unwrap_or_else(|| StrokeStyle {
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
                _ => {}
            }
        }

        Ok(())
    }
}

pub(super) fn project_surface_boundary_loops(
    mesh: &SurfaceQuadMesh3d,
    plane: Plane3d,
    c_val: f64,
) -> Vec<Vec<Vec3>> {
    if mesh.vertices.is_empty() {
        return Vec::new();
    }
    let mut pts2d = Vec::with_capacity(mesh.vertices.len());
    let mut weld_map: HashMap<(i64, i64), usize> = HashMap::new();
    let mut welded_sum: Vec<[f64; 2]> = Vec::new();
    let mut welded_cnt: Vec<usize> = Vec::new();
    let mut v_to_wid = Vec::with_capacity(mesh.vertices.len());

    for &v in &mesh.vertices {
        let uv = plane_coords_2d(v, plane);
        pts2d.push(uv);
        let key = ((uv[0] * 1e4).round() as i64, (uv[1] * 1e4).round() as i64);
        let wid = *weld_map.entry(key).or_insert_with(|| {
            let id = welded_sum.len();
            welded_sum.push([0.0, 0.0]);
            welded_cnt.push(0);
            id
        });
        if uv[0].is_finite() && uv[1].is_finite() {
            welded_sum[wid][0] += uv[0];
            welded_sum[wid][1] += uv[1];
            welded_cnt[wid] += 1;
        }
        v_to_wid.push(wid);
    }

    let welded_pts: Vec<[f64; 2]> = welded_sum
        .into_iter()
        .zip(welded_cnt)
        .map(|(s, c)| {
            if c > 0 {
                [s[0] / c as f64, s[1] / c as f64]
            } else {
                [0.0, 0.0]
            }
        })
        .collect();

    let mut edge_counts: HashMap<(usize, usize), usize> = HashMap::new();
    let mut add_face = |indices: &[usize]| {
        let mut ring: Vec<usize> = Vec::with_capacity(indices.len());
        for &vi in indices {
            let wid = v_to_wid[vi];
            if ring.last() != Some(&wid) {
                ring.push(wid);
            }
        }
        if ring.len() >= 2 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() < 3 {
            return;
        }
        for i in 0..ring.len() {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            if a != b {
                let key = if a < b { (a, b) } else { (b, a) };
                *edge_counts.entry(key).or_insert(0) += 1;
            }
        }
    };

    for q in &mesh.quads {
        add_face(q);
    }
    for cap in &mesh.cap_faces {
        add_face(cap);
    }

    let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut boundary_edges: Vec<(usize, usize)> = Vec::new();
    for (&(a, b), &cnt) in &edge_counts {
        if cnt == 1 {
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
            boundary_edges.push((a, b));
        }
    }
    boundary_edges.sort_unstable();

    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut loops2d: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();

    for (start, first_next) in boundary_edges {
        let ek = if start < first_next {
            (start, first_next)
        } else {
            (first_next, start)
        };
        if used.contains(&ek) {
            continue;
        }
        used.insert(ek);
        let mut loop_ids = vec![start, first_next];
        let mut prev = start;
        let mut curr = first_next;

        for _ in 0..welded_pts.len() + 2 {
            if curr == start {
                break;
            }
            let Some(neighbors) = adj.get(&curr) else {
                break;
            };
            let p_prev = welded_pts[prev];
            let p_curr = welded_pts[curr];
            let in_dx = p_curr[0] - p_prev[0];
            let in_dy = p_curr[1] - p_prev[1];
            let mut best: Option<(f64, usize)> = None;
            for &cand in neighbors {
                let ck = if curr < cand {
                    (curr, cand)
                } else {
                    (cand, curr)
                };
                if used.contains(&ck) {
                    continue;
                }
                let p_cand = welded_pts[cand];
                let out_dx = p_cand[0] - p_curr[0];
                let out_dy = p_cand[1] - p_curr[1];
                let dot = in_dx * out_dx + in_dy * out_dy;
                let cross = in_dx * out_dy - in_dy * out_dx;
                let ang = cross.atan2(dot).abs();
                if best.is_none_or(|(best_ang, _)| ang < best_ang) {
                    best = Some((ang, cand));
                }
            }
            let Some((_, next_v)) = best else {
                break;
            };
            let ck = if curr < next_v {
                (curr, next_v)
            } else {
                (next_v, curr)
            };
            used.insert(ck);
            if next_v == start {
                break;
            }
            loop_ids.push(next_v);
            prev = curr;
            curr = next_v;
        }

        if loop_ids.len() >= 3 {
            let poly: Vec<[f64; 2]> = loop_ids.into_iter().map(|id| welded_pts[id]).collect();
            let mut area2 = 0.0_f64;
            for i in 0..poly.len() {
                let p = poly[i];
                let q = poly[(i + 1) % poly.len()];
                area2 += p[0] * q[1] - q[0] * p[1];
            }
            let abs_area = 0.5 * area2.abs();
            if abs_area > 1e-8 {
                loops2d.push((abs_area, poly));
            }
        }
    }

    if loops2d.is_empty() {
        let hull2d = convex_hull_2d(&pts2d);
        if hull2d.len() >= 3 {
            return vec![
                hull2d
                    .into_iter()
                    .map(|uv| lift_plane_2d(uv, plane, c_val))
                    .collect(),
            ];
        }
        return Vec::new();
    }

    loops2d.sort_by(|a, b| b.0.total_cmp(&a.0));
    loops2d
        .into_iter()
        .map(|(_, poly)| {
            poly.into_iter()
                .map(|uv| lift_plane_2d(uv, plane, c_val))
                .collect()
        })
        .collect()
}
