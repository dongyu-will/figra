use super::*;

impl SceneSession {
    pub(super) fn evaluate_3d_node(
        &self,
        node: &SceneNode,
        id: &str,
        params: &HashMap<String, f64>,
    ) -> Result<EvaluatedNode, CoreError> {
        match &node.kind {
            NodeKind::Point3d { def, .. } => {
                let pt = match def {
                    Point3dDef::Free { x, y, z } => Vec3::new(
                        self.eval_expr_or_num(id, x, params)?,
                        self.eval_expr_or_num(id, y, params)?,
                        self.eval_expr_or_num(id, z, params)?,
                    ),
                    Point3dDef::Midpoint { a, b } => {
                        let pa = self.require_point3d(id, a)?;
                        let pb = self.require_point3d(id, b)?;
                        pa.lerp(pb, 0.5)
                    }
                    Point3dDef::Lerp { a, b, t } => {
                        let pa = self.require_point3d(id, a)?;
                        let pb = self.require_point3d(id, b)?;
                        let tv = self.eval_expr_or_num(id, t, params)?;
                        pa.lerp(pb, tv)
                    }
                    Point3dDef::FootOnLine { point, a, b } => {
                        let p = self.require_point3d(id, point)?;
                        let pa = self.require_point3d(id, a)?;
                        let pb = self.require_point3d(id, b)?;
                        foot_on_line_3d(p, pa, pb).ok_or_else(|| CoreError::Eval {
                            node: id.to_owned(),
                            reason: "degenerate 3d line for foot_on_line".to_owned(),
                        })?
                    }
                    Point3dDef::FootOnPlane { point, p0, p1, p2 } => {
                        let p = self.require_point3d(id, point)?;
                        let q0 = self.require_point3d(id, p0)?;
                        let q1 = self.require_point3d(id, p1)?;
                        let q2 = self.require_point3d(id, p2)?;
                        foot_on_plane_3d(p, q0, q1, q2).ok_or_else(|| CoreError::Eval {
                            node: id.to_owned(),
                            reason: "collinear points cannot define a 3d plane".to_owned(),
                        })?
                    }
                    Point3dDef::Centroid { points } => {
                        let mut sum = Vec3::new(0.0, 0.0, 0.0);
                        for pid in points {
                            sum = sum.add(self.require_point3d(id, pid)?);
                        }
                        sum.scale(1.0 / points.len() as f64)
                    }
                };
                Ok(EvaluatedNode::Point3d(pt))
            }
            NodeKind::Segment3d { a, b, .. } => Ok(EvaluatedNode::Segment3d {
                a: self.eval_vec3_endpoint(id, a, params)?,
                b: self.eval_vec3_endpoint(id, b, params)?,
            }),
            NodeKind::Polygon3d { vertices, .. } => {
                let mut pts = Vec::with_capacity(vertices.len());
                for vid in vertices {
                    pts.push(self.require_point3d(id, vid)?);
                }
                Ok(EvaluatedNode::Polygon3d { vertices: pts })
            }
            NodeKind::Solid3d { solid, .. } => {
                let mesh = match solid {
                    Solid3dDef::Box { min, max } => build_box_mesh(
                        [
                            self.eval_expr_or_num(id, &min[0], params)?,
                            self.eval_expr_or_num(id, &min[1], params)?,
                            self.eval_expr_or_num(id, &min[2], params)?,
                        ],
                        [
                            self.eval_expr_or_num(id, &max[0], params)?,
                            self.eval_expr_or_num(id, &max[1], params)?,
                            self.eval_expr_or_num(id, &max[2], params)?,
                        ],
                    ),
                    Solid3dDef::Prism { base, extrude } => {
                        let base_v = self.eval_vec3_endpoint_list(id, base, params)?;
                        let ext = self.eval_vec3(id, extrude, params)?;
                        build_prism_mesh(&base_v, ext)
                    }
                    Solid3dDef::Pyramid { base, apex } => {
                        let base_v = self.eval_vec3_endpoint_list(id, base, params)?;
                        let ap = self.eval_vec3_endpoint(id, apex, params)?;
                        build_pyramid_mesh(&base_v, ap)
                    }
                    Solid3dDef::Cylinder {
                        center,
                        radius,
                        height,
                        segments,
                    } => build_cylinder_mesh(
                        self.eval_vec3(id, center, params)?,
                        self.eval_expr_or_num(id, radius, params)?,
                        self.eval_expr_or_num(id, height, params)?,
                        *segments,
                    ),
                    Solid3dDef::Cone {
                        base_center,
                        radius,
                        height,
                        segments,
                    } => build_cone_mesh(
                        self.eval_vec3(id, base_center, params)?,
                        self.eval_expr_or_num(id, radius, params)?,
                        self.eval_expr_or_num(id, height, params)?,
                        *segments,
                    ),
                    Solid3dDef::Sphere {
                        center,
                        radius,
                        segments,
                    } => build_sphere_mesh(
                        self.eval_vec3(id, center, params)?,
                        self.eval_expr_or_num(id, radius, params)?,
                        *segments,
                    ),
                    Solid3dDef::Polyhedron { vertices, faces } => {
                        let mut verts = Vec::with_capacity(vertices.len());
                        for vid in vertices {
                            verts.push(self.require_point3d(id, vid)?);
                        }
                        build_polyhedron_mesh(verts, faces.clone())
                    }
                };
                Ok(EvaluatedNode::Solid3d(mesh))
            }
            NodeKind::Surface3d {
                def,
                u_steps,
                v_steps,
                ..
            } => {
                let nu = (*u_steps).clamp(2, 48);
                let nv = (*v_steps).clamp(2, 48);
                let mesh = match def {
                    Surface3dDef::Explicit {
                        z_expr,
                        u_var,
                        v_var,
                        u_range: [u0, u1],
                        v_range: [v0, v1],
                    } => {
                        let u_lo = self.eval_expr_or_num(id, u0, params)?;
                        let u_hi = self.eval_expr_or_num(id, u1, params)?;
                        let v_lo = self.eval_expr_or_num(id, v0, params)?;
                        let v_hi = self.eval_expr_or_num(id, v1, params)?;
                        let z_c = self.compiled.expr_cache.get(z_expr).unwrap();
                        let u_name = u_var.as_deref().unwrap_or("x");
                        let v_name = v_var.as_deref().unwrap_or("y");
                        let z_bound = z_c.bind_2(params, u_name, v_name);
                        let mut grid = Vec::with_capacity((nu + 1) * (nv + 1));
                        for iu in 0..=nu {
                            let u = u_lo + (u_hi - u_lo) * (iu as f64 / nu as f64);
                            for iv in 0..=nv {
                                let v = v_lo + (v_hi - v_lo) * (iv as f64 / nv as f64);
                                let z = z_bound.eval(u, v);
                                grid.push((z.is_finite()).then_some(Vec3::new(u, v, z)));
                            }
                        }
                        build_grid_surface_mesh(&grid, nu, nv, false)
                    }
                    Surface3dDef::Parametric {
                        x_expr,
                        y_expr,
                        z_expr,
                        u_var,
                        v_var,
                        u_range: [u0, u1],
                        v_range: [v0, v1],
                    } => {
                        let u_lo = self.eval_expr_or_num(id, u0, params)?;
                        let u_hi = self.eval_expr_or_num(id, u1, params)?;
                        let v_lo = self.eval_expr_or_num(id, v0, params)?;
                        let v_hi = self.eval_expr_or_num(id, v1, params)?;
                        let xc = self.compiled.expr_cache.get(x_expr).unwrap();
                        let yc = self.compiled.expr_cache.get(y_expr).unwrap();
                        let zc = self.compiled.expr_cache.get(z_expr).unwrap();
                        let u_name = u_var.as_deref().unwrap_or("u");
                        let v_name = v_var.as_deref().unwrap_or("v");
                        let xb = xc.bind_2(params, u_name, v_name);
                        let yb = yc.bind_2(params, u_name, v_name);
                        let zb = zc.bind_2(params, u_name, v_name);
                        let mut grid = Vec::with_capacity((nu + 1) * (nv + 1));
                        for iu in 0..=nu {
                            let u = u_lo + (u_hi - u_lo) * (iu as f64 / nu as f64);
                            for iv in 0..=nv {
                                let v = v_lo + (v_hi - v_lo) * (iv as f64 / nv as f64);
                                let x = xb.eval(u, v);
                                let y = yb.eval(u, v);
                                let z = zb.eval(u, v);
                                grid.push(
                                    (x.is_finite() && y.is_finite() && z.is_finite())
                                        .then_some(Vec3::new(x, y, z)),
                                );
                            }
                        }
                        build_grid_surface_mesh(&grid, nu, nv, false)
                    }
                };
                Ok(EvaluatedNode::Surface3d(mesh))
            }
            NodeKind::Revolve3d {
                expr,
                var,
                domain: [a, b],
                axis,
                theta_range: [t0, t1],
                u_steps,
                v_steps,
                caps,
                ..
            } => {
                let d0 = self.eval_expr_or_num(id, a, params)?;
                let d1 = self.eval_expr_or_num(id, b, params)?;
                let th0 = self.eval_expr_or_num(id, t0, params)?;
                let th1 = self.eval_expr_or_num(id, t1, params)?;
                let nu = (*u_steps).clamp(2, 48);
                let nv = (*v_steps).clamp(3, 48);
                let comp = self.compiled.expr_cache.get(expr).unwrap();
                let vname = var.as_deref().unwrap_or(match axis {
                    RevolveAxis::X => "x",
                    RevolveAxis::Y => "y",
                    RevolveAxis::Z => "z",
                });
                let comp_bound = comp.bind_1(params, vname);
                let mut grid = Vec::with_capacity((nu + 1) * (nv + 1));
                for iu in 0..=nu {
                    let s = d0 + (d1 - d0) * (iu as f64 / nu as f64);
                    let r = comp_bound.eval(s);
                    for iv in 0..=nv {
                        let th = th0 + (th1 - th0) * (iv as f64 / nv as f64);
                        let (st, ct) = th.sin_cos();
                        let pt = if r.is_finite() {
                            let p = match axis {
                                RevolveAxis::X => Vec3::new(s, r * ct, r * st),
                                RevolveAxis::Y => Vec3::new(r * ct, s, r * st),
                                RevolveAxis::Z => Vec3::new(r * ct, r * st, s),
                            };
                            Some(p)
                        } else {
                            None
                        };
                        grid.push(pt);
                    }
                }
                let full_turn = (th1 - th0).abs() >= std::f64::consts::TAU - 1e-4;
                Ok(EvaluatedNode::Surface3d(build_grid_surface_mesh(
                    &grid,
                    nu,
                    nv,
                    *caps && full_turn,
                )))
            }
            NodeKind::Curve3d {
                x_expr,
                y_expr,
                z_expr,
                var,
                domain: [a, b],
                steps,
                ..
            } => {
                let d0 = self.eval_expr_or_num(id, a, params)?;
                let d1 = self.eval_expr_or_num(id, b, params)?;
                let xc = self.compiled.expr_cache.get(x_expr).unwrap();
                let yc = self.compiled.expr_cache.get(y_expr).unwrap();
                let zc = self.compiled.expr_cache.get(z_expr).unwrap();
                let vname = var.as_deref().unwrap_or("t");
                let xb = xc.bind_1(params, vname);
                let yb = yc.bind_1(params, vname);
                let zb = zc.bind_1(params, vname);
                let n = (*steps).clamp(2, 512);
                let mut segments: Vec<Vec<Vec3>> = Vec::new();
                let mut cur: Vec<Vec3> = Vec::new();
                for i in 0..=n {
                    let t = d0 + (d1 - d0) * (i as f64 / n as f64);
                    let x = xb.eval(t);
                    let y = yb.eval(t);
                    let z = zb.eval(t);
                    if x.is_finite() && y.is_finite() && z.is_finite() {
                        cur.push(Vec3::new(x, y, z));
                    } else if !cur.is_empty() {
                        segments.push(std::mem::take(&mut cur));
                    }
                }
                if !cur.is_empty() {
                    segments.push(cur);
                }
                Ok(EvaluatedNode::Curve3d { segments })
            }
            NodeKind::Projection3d {
                target,
                plane,
                coord,
                drop_lines,
                ..
            } => {
                let c_val = self.eval_expr_or_num(id, coord, params)?;
                let target_eval = self.geo_cache.get(target).ok_or_else(|| CoreError::Eval {
                    node: id.to_owned(),
                    reason: format!("unknown projection3d target `{}`", target.0),
                })?;
                let mut polygons: Vec<Vec<Vec3>> = Vec::new();
                let mut polylines: Vec<Vec<Vec3>> = Vec::new();
                let mut point = None;
                let mut drops = Vec::new();
                match target_eval {
                    EvaluatedNode::Point3d(p) => {
                        let q = project_point_to_plane(*p, *plane, c_val);
                        point = Some(q);
                        if *drop_lines > 0 && p.sub(q).len() > 1e-6 {
                            drops.push((*p, q));
                        }
                    }
                    EvaluatedNode::Segment3d { a, b } => {
                        let qa = project_point_to_plane(*a, *plane, c_val);
                        let qb = project_point_to_plane(*b, *plane, c_val);
                        polylines.push(vec![qa, qb]);
                        if *drop_lines >= 1 && a.sub(qa).len() > 1e-6 {
                            drops.push((*a, qa));
                        }
                        if *drop_lines >= 2 && b.sub(qb).len() > 1e-6 {
                            drops.push((*b, qb));
                        }
                    }
                    EvaluatedNode::Curve3d { segments } => {
                        let mut flat_src: Vec<Vec3> = Vec::new();
                        let mut flat_proj: Vec<Vec3> = Vec::new();
                        for seg in segments {
                            if seg.is_empty() {
                                continue;
                            }
                            let proj: Vec<Vec3> = seg
                                .iter()
                                .map(|p| project_point_to_plane(*p, *plane, c_val))
                                .collect();
                            flat_src.extend_from_slice(seg);
                            flat_proj.extend_from_slice(&proj);
                            polylines.push(proj);
                        }
                        if *drop_lines > 0 && !flat_src.is_empty() {
                            let count = (*drop_lines).min(flat_src.len());
                            for k in 0..count {
                                let idx = if count == 1 {
                                    0
                                } else {
                                    k * (flat_src.len() - 1) / (count - 1)
                                };
                                if flat_src[idx].sub(flat_proj[idx]).len() > 1e-6 {
                                    drops.push((flat_src[idx], flat_proj[idx]));
                                }
                            }
                        }
                    }
                    EvaluatedNode::Polygon3d { vertices } => {
                        let proj: Vec<Vec3> = vertices
                            .iter()
                            .map(|p| project_point_to_plane(*p, *plane, c_val))
                            .collect();
                        if *drop_lines > 0 {
                            for (p, q) in vertices.iter().zip(proj.iter()).take(*drop_lines) {
                                if p.sub(*q).len() > 1e-6 {
                                    drops.push((*p, *q));
                                }
                            }
                        }
                        if proj.len() >= 3 {
                            polygons.push(proj);
                        }
                    }
                    EvaluatedNode::Surface3d(mesh) => {
                        polygons = project_faces_footprint(
                            &mesh.vertices,
                            mesh.quads
                                .iter()
                                .map(|q| q.as_slice())
                                .chain(mesh.cap_faces.iter().map(|c| c.as_slice())),
                            *plane,
                            c_val,
                        );
                        if *drop_lines > 0
                            && let Some(outer) = polygons.first()
                            && !outer.is_empty()
                            && !mesh.vertices.is_empty()
                        {
                            let step = (outer.len() / (*drop_lines).max(1)).max(1);
                            for h in outer.iter().step_by(step).take(*drop_lines) {
                                let best_src = mesh
                                    .vertices
                                    .iter()
                                    .min_by(|a, b| {
                                        let da = project_point_to_plane(**a, *plane, c_val)
                                            .sub(*h)
                                            .len();
                                        let db = project_point_to_plane(**b, *plane, c_val)
                                            .sub(*h)
                                            .len();
                                        da.total_cmp(&db)
                                    })
                                    .copied();
                                if let Some(src) = best_src {
                                    let q = project_point_to_plane(src, *plane, c_val);
                                    if src.sub(q).len() > 1e-6 {
                                        drops.push((src, q));
                                    }
                                }
                            }
                        }
                    }
                    EvaluatedNode::Solid3d(mesh) => {
                        polygons =
                            project_faces_footprint(&mesh.vertices, &mesh.faces, *plane, c_val);
                        if *drop_lines > 0
                            && let Some(outer) = polygons.first()
                            && !outer.is_empty()
                            && !mesh.vertices.is_empty()
                        {
                            let step = (outer.len() / (*drop_lines).max(1)).max(1);
                            for h in outer.iter().step_by(step).take(*drop_lines) {
                                if let Some(src) = mesh.vertices.iter().min_by(|a, b| {
                                    let da =
                                        project_point_to_plane(**a, *plane, c_val).sub(*h).len();
                                    let db =
                                        project_point_to_plane(**b, *plane, c_val).sub(*h).len();
                                    da.total_cmp(&db)
                                }) {
                                    let q = project_point_to_plane(*src, *plane, c_val);
                                    if src.sub(q).len() > 1e-6 {
                                        drops.push((*src, q));
                                    }
                                }
                            }
                        }
                    }
                    _ => {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: format!(
                                "node `{}` is not a 3D object for projection3d",
                                target.0
                            ),
                        });
                    }
                }
                Ok(EvaluatedNode::Projection3d {
                    polygons,
                    polylines,
                    point,
                    drops,
                })
            }
            NodeKind::RightAngle3d {
                a, vertex, b, size, ..
            } => {
                let pa = self.require_point3d(id, a)?;
                let pv = self.require_point3d(id, vertex)?;
                let pb = self.require_point3d(id, b)?;
                let va = pa.sub(pv);
                let vb = pb.sub(pv);
                let la = va.len();
                let lb = vb.len();
                if la < 1e-6 || lb < 1e-6 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: "degenerate right_angle3d arms".to_owned(),
                    });
                }
                let ua = va.scale(1.0 / la);
                let ub = vb.scale(1.0 / lb);
                let dot = ua.dot(ub);
                if dot.abs() > 0.05 {
                    return Err(CoreError::Eval {
                        node: id.to_owned(),
                        reason: format!(
                            "right_angle3d arms are not perpendicular (angle ≈ {:.1}°)",
                            dot.clamp(-1.0, 1.0).acos().to_degrees()
                        ),
                    });
                }
                let len = if let Some(sz) = size {
                    let v = self.eval_expr_or_num(id, sz, params)?;
                    if !v.is_finite() || v <= 0.0 {
                        return Err(CoreError::Eval {
                            node: id.to_owned(),
                            reason: "right_angle3d size must be positive and finite".to_owned(),
                        });
                    }
                    v
                } else {
                    (la.min(lb) * 0.18).clamp(0.16, 0.45)
                };
                let p1 = pv.add(ua.scale(len));
                let corner = pv.add(ua.add(ub).scale(len));
                let p2 = pv.add(ub.scale(len));
                Ok(EvaluatedNode::RightAngle3d {
                    vertex: pv,
                    p1,
                    corner,
                    p2,
                })
            }
            _ => unreachable!("non-3D node routed to evaluate_3d_node"),
        }
    }

    pub(super) fn eval_vec3_endpoint(
        &self,
        caller: &str,
        ep: &VecEndpoint3d,
        params: &HashMap<String, f64>,
    ) -> Result<Vec3, CoreError> {
        match ep {
            VecEndpoint3d::World(coords) => self.eval_vec3(caller, coords, params),
            VecEndpoint3d::Node(nid) => self.require_point3d(caller, nid),
        }
    }

    pub(super) fn require_point3d(&self, caller: &str, pid: &NodeId) -> Result<Vec3, CoreError> {
        match self.geo_cache.get(pid) {
            Some(EvaluatedNode::Point3d(p)) => Ok(*p),
            _ => Err(CoreError::Eval {
                node: caller.to_owned(),
                reason: format!("expected point3d `{}`", pid.0),
            }),
        }
    }

    pub(super) fn eval_vec3(
        &self,
        caller: &str,
        coords: &[ExprOrNum; 3],
        params: &HashMap<String, f64>,
    ) -> Result<Vec3, CoreError> {
        Ok(Vec3::new(
            self.eval_expr_or_num(caller, &coords[0], params)?,
            self.eval_expr_or_num(caller, &coords[1], params)?,
            self.eval_expr_or_num(caller, &coords[2], params)?,
        ))
    }

    pub(super) fn eval_vec3_endpoint_list(
        &self,
        caller: &str,
        list: &[VecEndpoint3d],
        params: &HashMap<String, f64>,
    ) -> Result<Vec<Vec3>, CoreError> {
        let mut out = Vec::with_capacity(list.len());
        for ep in list {
            out.push(self.eval_vec3_endpoint(caller, ep, params)?);
        }
        Ok(out)
    }
}
