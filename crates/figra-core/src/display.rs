use figra_scene::{
    Camera3D, ColorSpec, DashPattern, FillPattern, FillStyle, NodeId, PointMarker, ScreenPoint,
    ScreenRect, StrokeStyle, ThemeMode, WorldPoint,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrokePaint {
    pub color: ColorSpec,
    pub width: f64,
    pub dash: DashPattern,
    pub opacity: f64,
}

impl From<&StrokeStyle> for StrokePaint {
    fn from(s: &StrokeStyle) -> Self {
        Self {
            color: s.color.clone(),
            width: s.width,
            dash: s.dash.clone(),
            opacity: s.opacity,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillPaint {
    pub color: ColorSpec,
    pub opacity: f64,
    #[serde(default)]
    pub pattern: FillPattern,
    #[serde(default)]
    pub background_opacity: f64,
}

impl From<&FillStyle> for FillPaint {
    fn from(f: &FillStyle) -> Self {
        Self {
            color: f.color.clone(),
            opacity: f.opacity,
            pattern: f.pattern.clone(),
            background_opacity: f.background_opacity,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PathCommand {
    MoveTo {
        x: f64,
        y: f64,
    },
    LineTo {
        x: f64,
        y: f64,
    },
    QuadTo {
        cx: f64,
        cy: f64,
        x: f64,
        y: f64,
    },
    CubicTo {
        c1x: f64,
        c1y: f64,
        c2x: f64,
        c2y: f64,
        x: f64,
        y: f64,
    },
    Close,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn default_opaque() -> f64 {
    1.0
}

fn is_opaque(op: &f64) -> bool {
    (*op - 1.0).abs() <= 1e-9
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisplayItem {
    Path {
        source: Option<NodeId>,
        commands: Vec<PathCommand>,
        stroke: StrokePaint,
        clipped: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        label_bound: bool,
    },
    Fill {
        source: Option<NodeId>,
        commands: Vec<PathCommand>,
        fill: FillPaint,
        clipped: bool,
    },
    PointMarker {
        source: Option<NodeId>,
        center: ScreenPoint,
        radius_px: f64,
        shape: PointMarker,
        fill: ColorSpec,
        stroke: Option<StrokePaint>,
        #[serde(default = "default_opaque", skip_serializing_if = "is_opaque")]
        opacity: f64,
    },
    ArrowHead {
        source: Option<NodeId>,
        tip: ScreenPoint,
        dir: [f64; 2],
        size_px: f64,
        color: ColorSpec,
        #[serde(default = "default_opaque", skip_serializing_if = "is_opaque")]
        opacity: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        label_bound: bool,
    },
    MathLabel {
        source: Option<NodeId>,
        box_rect: ScreenRect,
        baseline_y: f64,
        anchor: ScreenPoint,
        latex: String,
        font_size: f64,
        color: ColorSpec,
        #[serde(default = "default_opaque", skip_serializing_if = "is_opaque")]
        opacity: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeachingNodeInfo {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub visible: bool,
    pub base_visible: bool,
    pub hidden_by_step: bool,
    pub interactive: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_end: Option<u32>,
    pub highlighted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeachingStepInfo {
    pub step: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub focus: Vec<String>,
    #[serde(default)]
    pub node_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub params: std::collections::BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeachingState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_step: Option<u32>,
    pub max_step: u32,
    #[serde(default)]
    pub steps: Vec<TeachingStepInfo>,
    #[serde(default)]
    pub highlighted_nodes: Vec<String>,
    #[serde(default)]
    pub visibility_overrides: std::collections::HashMap<String, bool>,
    #[serde(default)]
    pub nodes: Vec<TeachingNodeInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub width: f64,
    pub height: f64,
    pub theme: ThemeMode,
    pub background: ColorSpec,
    pub plot_clip_rect: Option<ScreenRect>,
    pub world_x_range: [f64; 2],
    pub world_y_range: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_camera3d: Option<Camera3D>,
    pub items: Vec<DisplayItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HitKind {
    Point,
    Curve,
    Segment,
    Label,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HitResult {
    pub node_id: NodeId,
    pub distance_px: f64,
    pub world_point: WorldPoint,
    pub kind: HitKind,
    pub interactive: bool,
}

pub type HitPolylineEntry = (NodeId, HitKind, Vec<(ScreenPoint, WorldPoint)>);

#[derive(Debug, Clone, Default)]
pub struct HitIndex {
    pub points: Vec<(NodeId, ScreenPoint, WorldPoint, f64, bool)>,
    pub polylines: Vec<HitPolylineEntry>,
    pub labels: Vec<(NodeId, ScreenRect, WorldPoint)>,
}

impl HitIndex {
    pub fn clear(&mut self) {
        self.points.clear();
        self.polylines.clear();
        self.labels.clear();
    }

    pub fn hit_test(&self, screen_pt: ScreenPoint, radius_px: f64) -> Option<HitResult> {
        self.hit_test_filtered(screen_pt, radius_px, true)
    }

    pub fn hit_test_filtered(
        &self,
        screen_pt: ScreenPoint,
        radius_px: f64,
        include_labels: bool,
    ) -> Option<HitResult> {
        // Interactive points have highest priority, followed by regular points.
        let mut best_interactive: Option<HitResult> = None;
        let mut best_point: Option<HitResult> = None;
        for (id, sp, wp, marker_r, interactive) in &self.points {
            let d = (sp.x - screen_pt.x).hypot(sp.y - screen_pt.y);
            let tol = radius_px.max(*marker_r + 4.0);
            if d <= tol {
                let candidate = HitResult {
                    node_id: id.clone(),
                    distance_px: d,
                    world_point: *wp,
                    kind: HitKind::Point,
                    interactive: *interactive,
                };
                if *interactive {
                    if best_interactive.as_ref().is_none_or(|b| d < b.distance_px) {
                        best_interactive = Some(candidate);
                    }
                } else if best_point.as_ref().is_none_or(|b| d < b.distance_px) {
                    best_point = Some(candidate);
                }
            }
        }
        if best_interactive.is_some() {
            return best_interactive;
        }
        if best_point.is_some() {
            return best_point;
        }

        if include_labels {
            for (id, rect, wp) in &self.labels {
                if screen_pt.x >= rect.x - 2.0
                    && screen_pt.x <= rect.right() + 2.0
                    && screen_pt.y >= rect.y - 2.0
                    && screen_pt.y <= rect.bottom() + 2.0
                {
                    return Some(HitResult {
                        node_id: id.clone(),
                        distance_px: 0.0,
                        world_point: *wp,
                        kind: HitKind::Label,
                        interactive: false,
                    });
                }
            }
        }

        let mut best_line: Option<HitResult> = None;
        for (id, kind, pts) in &self.polylines {
            for w in pts.windows(2) {
                let (a_s, a_w) = w[0];
                let (b_s, b_w) = w[1];
                let dx = b_s.x - a_s.x;
                let dy = b_s.y - a_s.y;
                let len2 = dx * dx + dy * dy;
                let t = if len2 < 1e-9 {
                    0.0
                } else {
                    (((screen_pt.x - a_s.x) * dx + (screen_pt.y - a_s.y) * dy) / len2)
                        .clamp(0.0, 1.0)
                };
                let proj_x = a_s.x + t * dx;
                let proj_y = a_s.y + t * dy;
                let d = (screen_pt.x - proj_x).hypot(screen_pt.y - proj_y);
                if d <= radius_px && best_line.as_ref().is_none_or(|b| d < b.distance_px) {
                    best_line = Some(HitResult {
                        node_id: id.clone(),
                        distance_px: d,
                        world_point: WorldPoint::new(
                            a_w.x + t * (b_w.x - a_w.x),
                            a_w.y + t * (b_w.y - a_w.y),
                        ),
                        kind: *kind,
                        interactive: false,
                    });
                }
            }
        }
        best_line
    }
}
