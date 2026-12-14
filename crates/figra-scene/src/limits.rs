use crate::{NodeKind, SceneNode, Solid3dDef};

pub const MAX_SCENE_JSON_BYTES: usize = 1024 * 1024;
pub const MAX_NODES: usize = 256;
pub const MAX_VIEWPORT_WIDTH: f64 = 4_096.0;
pub const MAX_VIEWPORT_HEIGHT: f64 = 4_096.0;
pub const MAX_VIEWPORT_PIXELS: f64 = 4_096.0 * 4_096.0;
pub const MAX_LABEL_BYTES: usize = 512;
pub const MAX_EXPLICIT_TICKS: usize = 128;
pub const MAX_CUSTOM_DASH_LEN: usize = 16;
pub const MAX_POLYGON_VERTICES: usize = 256;
pub const MAX_POLYGON3D_VERTICES: usize = 128;
pub const MAX_PIECEWISE_BRANCHES: usize = 64;
pub const MAX_INEQUALITY_CONSTRAINTS: usize = 32;
pub const MAX_CENTROID_POINTS: usize = 64;
pub const MAX_SOLID3D_BASE_VERTICES: usize = 128;
pub const MAX_POLYHEDRON_VERTICES: usize = 256;
pub const MAX_POLYHEDRON_FACES: usize = 512;
pub const MAX_POLYHEDRON_FACE_VERTICES: usize = 64;
pub const MAX_PROJECTION_DROP_LINES: usize = 64;
pub const MAX_DISCRETE_POINTS: usize = 512;
pub const MAX_SCENE_WORK_UNITS: usize = 500_000;
pub const MAX_3D_MESH_TRIANGLES: usize = 12_000;
pub const MAX_STEPS: usize = 64;
pub const MAX_STEP_TITLE_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLimits {
    pub max_nodes: usize,
    pub max_viewport_width: f64,
    pub max_viewport_height: f64,
    pub max_viewport_pixels: f64,
    pub max_label_bytes: usize,
    pub max_explicit_ticks: usize,
    pub max_custom_dash_len: usize,
    pub max_polygon_vertices: usize,
    pub max_polygon3d_vertices: usize,
    pub max_piecewise_branches: usize,
    pub max_inequality_constraints: usize,
    pub max_centroid_points: usize,
    pub max_solid3d_base_vertices: usize,
    pub max_polyhedron_vertices: usize,
    pub max_polyhedron_faces: usize,
    pub max_polyhedron_face_vertices: usize,
    pub max_projection_drop_lines: usize,
    pub max_discrete_points: usize,
    pub max_scene_work_units: usize,
    pub max_3d_mesh_triangles: usize,
}

impl Default for SceneLimits {
    fn default() -> Self {
        Self {
            max_nodes: MAX_NODES,
            max_viewport_width: MAX_VIEWPORT_WIDTH,
            max_viewport_height: MAX_VIEWPORT_HEIGHT,
            max_viewport_pixels: MAX_VIEWPORT_PIXELS,
            max_label_bytes: MAX_LABEL_BYTES,
            max_explicit_ticks: MAX_EXPLICIT_TICKS,
            max_custom_dash_len: MAX_CUSTOM_DASH_LEN,
            max_polygon_vertices: MAX_POLYGON_VERTICES,
            max_polygon3d_vertices: MAX_POLYGON3D_VERTICES,
            max_piecewise_branches: MAX_PIECEWISE_BRANCHES,
            max_inequality_constraints: MAX_INEQUALITY_CONSTRAINTS,
            max_centroid_points: MAX_CENTROID_POINTS,
            max_solid3d_base_vertices: MAX_SOLID3D_BASE_VERTICES,
            max_polyhedron_vertices: MAX_POLYHEDRON_VERTICES,
            max_polyhedron_faces: MAX_POLYHEDRON_FACES,
            max_polyhedron_face_vertices: MAX_POLYHEDRON_FACE_VERTICES,
            max_projection_drop_lines: MAX_PROJECTION_DROP_LINES,
            max_discrete_points: MAX_DISCRETE_POINTS,
            max_scene_work_units: MAX_SCENE_WORK_UNITS,
            max_3d_mesh_triangles: MAX_3D_MESH_TRIANGLES,
        }
    }
}

pub fn estimate_node_work_units(node: &SceneNode) -> usize {
    match &node.kind {
        NodeKind::FunctionPlot { .. }
        | NodeKind::ParametricPlot { .. }
        | NodeKind::PolarPlot { .. }
        | NodeKind::AreaBetween { .. }
        | NodeKind::PolarArea { .. } => 1_024,
        NodeKind::PiecewisePlot { branches, .. } => branches.len().saturating_mul(1_024),
        NodeKind::InequalityRegion {
            resolution,
            constraints,
            ..
        } => resolution
            .saturating_mul(*resolution)
            .saturating_mul(constraints.len().max(1)),
        NodeKind::ImplicitPlot { .. } => 10_000,
        NodeKind::SlopeField { grid_x, grid_y, .. } => {
            grid_x.saturating_mul(*grid_y).saturating_mul(4)
        }
        NodeKind::VectorField { grid_x, grid_y, .. } => {
            grid_x.saturating_mul(*grid_y).saturating_mul(6)
        }
        NodeKind::Surface3d {
            u_steps, v_steps, ..
        } => {
            let nu = (*u_steps).clamp(2, 48);
            let nv = (*v_steps).clamp(2, 48);
            nu.saturating_mul(nv).saturating_mul(12)
        }
        NodeKind::Revolve3d {
            u_steps, v_steps, ..
        } => {
            let nu = (*u_steps).clamp(2, 48);
            let nv = (*v_steps).clamp(3, 48);
            nu.saturating_mul(nv).saturating_mul(12)
        }
        NodeKind::Solid3d { solid, .. } => match solid {
            Solid3dDef::Box { .. } => 64,
            Solid3dDef::Prism { base, .. } | Solid3dDef::Pyramid { base, .. } => {
                base.len().saturating_mul(16)
            }
            Solid3dDef::Cylinder { segments, .. } | Solid3dDef::Cone { segments, .. } => {
                (*segments).max(8).saturating_mul(16)
            }
            Solid3dDef::Sphere { segments, .. } => {
                let segs = (*segments).max(12);
                segs.saturating_mul(segs)
            }
            Solid3dDef::Polyhedron { faces, .. } => faces.len().saturating_mul(16),
        },
        NodeKind::Polygon3d { vertices, .. } => vertices.len().saturating_mul(4),
        NodeKind::RiemannSum { n, .. } => n.saturating_mul(4),
        NodeKind::Curve3d { steps, .. } => steps.saturating_mul(4),
        NodeKind::StemPlot { points, .. } | NodeKind::StepPlot { points, .. } => {
            points.len().max(1)
        }
        NodeKind::DataSeries { points, .. } => points.len().max(1),
        NodeKind::OdeCurve { steps, .. } => (*steps).max(16).saturating_mul(4),
        NodeKind::ContourPlot {
            grid_x,
            grid_y,
            levels,
            ..
        } => grid_x
            .saturating_mul(*grid_y)
            .saturating_add(levels.len().saturating_mul(1_200)),
        _ => 16,
    }
}

pub fn estimate_node_3d_triangles(node: &SceneNode) -> usize {
    match &node.kind {
        NodeKind::Surface3d {
            u_steps, v_steps, ..
        } => {
            let nu = (*u_steps).clamp(2, 48);
            let nv = (*v_steps).clamp(2, 48);
            nu.saturating_mul(nv).saturating_mul(2)
        }
        NodeKind::Revolve3d {
            u_steps, v_steps, ..
        } => {
            let nu = (*u_steps).clamp(2, 48);
            let nv = (*v_steps).clamp(3, 48);
            nu.saturating_mul(nv).saturating_mul(2)
        }
        NodeKind::Solid3d { solid, .. } => match solid {
            Solid3dDef::Box { .. } => 12,
            Solid3dDef::Prism { base, .. } => base.len().saturating_mul(4),
            Solid3dDef::Pyramid { base, .. } => base.len().saturating_mul(2),
            Solid3dDef::Cylinder { segments, .. } | Solid3dDef::Cone { segments, .. } => {
                (*segments).max(8).saturating_mul(4)
            }
            Solid3dDef::Sphere { segments, .. } => {
                let segs = (*segments).max(12);
                let rings = (segs / 2).max(6);
                segs.saturating_mul(rings).saturating_mul(2)
            }
            Solid3dDef::Polyhedron { faces, .. } => faces
                .iter()
                .map(|f| f.len().saturating_sub(2))
                .fold(0usize, usize::saturating_add),
        },
        NodeKind::Polygon3d { vertices, .. } => vertices.len().saturating_sub(2),
        _ => 0,
    }
}
