import type { FigraSession, FigraWasm } from './wasm.js';

export type ThemeMode = 'light' | 'dark';
export type ThemePreference = ThemeMode | 'auto';
export type SvgLabelMode = 'foreignObject' | 'text';
export type LabelVisibility = 'all' | 'axes' | 'none';
export type DiagramLayout = 'single' | 'storyboard';

export interface ExportSvgOptions {
  labelMode?: SvgLabelMode;
  title?: string;
  labels?: LabelVisibility;
  background?: boolean;
  wasm?: FigraWasm;
  session?: FigraSession;
}

export interface StoryboardFrameInput {
  step: number;
  title?: string | null;
  displayList: DisplayList;
  session?: FigraSession;
}

export interface ExportStoryboardSvgOptions extends ExportSvgOptions {
  columns?: number;
  gapPx?: number;
  outerPaddingPx?: number;
  headerHeightPx?: number;
  panelRadiusPx?: number;
  showStepBadges?: boolean;
}

export interface ExportPngOptions {
  scale?: number;
  labels?: LabelVisibility;
  background?: boolean;
  wasm?: FigraWasm;
}

export type ColorRole =
  | 'canvas_bg'
  | 'axis'
  | 'grid'
  | 'primary_curve'
  | 'secondary_curve'
  | 'tertiary_curve'
  | 'accent'
  | 'auxiliary'
  | 'shaded_fill'
  | 'point_fill'
  | 'point_stroke'
  | 'label_text';

export type ColorSpec = ColorRole | string;

export type DashPattern = 'solid' | 'dashed' | 'dotted' | { custom: number[] };

export type FillPattern =
  | 'solid'
  | { hatch: { angle_deg: number; spacing_px: number; stroke_width: number } }
  | { crosshatch: { angle_deg: number; spacing_px: number; stroke_width: number } }
  | { dots: { spacing_px: number; radius_px: number } };

export interface StrokePaint {
  color: ColorSpec;
  width: number;
  dash: DashPattern;
  opacity: number;
}

export interface FillPaint {
  color: ColorSpec;
  opacity: number;
  pattern?: FillPattern;
  background_opacity?: number;
}

export interface ScreenPoint {
  x: number;
  y: number;
}

export interface ScreenRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type PathCommand =
  | { op: 'move_to'; x: number; y: number }
  | { op: 'line_to'; x: number; y: number }
  | { op: 'quad_to'; cx: number; cy: number; x: number; y: number }
  | {
      op: 'cubic_to';
      c1x: number;
      c1y: number;
      c2x: number;
      c2y: number;
      x: number;
      y: number;
    }
  | { op: 'close' };

export type PointMarkerShape =
  | 'solid'
  | 'hollow'
  | 'none'
  | 'cross'
  | 'plus'
  | 'square'
  | 'circle_cross'
  | 'circle_dot';

export type AxisScale = 'linear' | 'log10';

export type DisplayItem =
  | {
      kind: 'path';
      source: string | null;
      commands: PathCommand[];
      stroke: StrokePaint;
      clipped: boolean;
      label_bound?: boolean;
    }
  | {
      kind: 'fill';
      source: string | null;
      commands: PathCommand[];
      fill: FillPaint;
      clipped: boolean;
    }
  | {
      kind: 'point_marker';
      source: string | null;
      center: ScreenPoint;
      radius_px: number;
      shape: PointMarkerShape;
      fill: ColorSpec;
      stroke: StrokePaint | null;
      opacity?: number;
    }
  | {
      kind: 'arrow_head';
      source: string | null;
      tip: ScreenPoint;
      dir: [number, number];
      size_px: number;
      color: ColorSpec;
      opacity?: number;
      label_bound?: boolean;
    }
  | {
      kind: 'math_label';
      source: string | null;
      box_rect: ScreenRect;
      baseline_y: number;
      anchor: ScreenPoint;
      latex: string;
      font_size: number;
      color: ColorSpec;
      opacity?: number;
    };

export interface DisplayList {
  width: number;
  height: number;
  theme: ThemeMode;
  background: ColorSpec;
  plot_clip_rect: ScreenRect | null;
  world_x_range: [number, number];
  world_y_range: [number, number];
  resolved_camera3d?: Camera3DConfig | null;
  items: DisplayItem[];
}

export interface LabelRequest {
  latex: string;
  font_size: number;
}

export interface MeasuredLabelInput {
  latex: string;
  font_size: number;
  width: number;
  ascent: number;
  descent: number;
}

export interface ViewportConfig {
  width: number;
  height: number;
  x_range: [number, number];
  y_range: [number, number];
  auto_x?: boolean;
  auto_y?: boolean;
  aspect_lock?: boolean;
  padding?: { top: number; right: number; bottom: number; left: number };
}

export interface WorldPoint {
  x: number;
  y: number;
}

export type HitKind = 'point' | 'curve' | 'segment' | 'label';

export interface HitResult {
  node_id: string;
  distance_px: number;
  world_point: WorldPoint;
  kind: HitKind;
  interactive: boolean;
}

export interface ParamDef {
  id: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
}

export interface Camera3DConfig {
  projection?: { type: 'orthographic' } | { type: 'perspective'; distance?: number };
  yaw_deg?: number;
  pitch_deg?: number;
  target?: [number, number, number];
  zoom?: number;
  show_axes?: boolean;
  axis_length?: number;
  auto_fit?: boolean;
}

export interface DslError {
  line: number;
  column: number;
  code: string;
  message: string;
  snippet?: string;
  hint?: string;
  suggestions?: string[];
}

export interface DslCompileReport {
  ok: boolean;
  scene?: SceneJson;
  errors: DslError[];
  warnings: DslError[];
}

export type QualityStatus = 'pass' | 'warn' | 'fail';
export type QualitySeverity = 'warning' | 'error';

export interface QualityIssue {
  code: string;
  severity: QualitySeverity;
  node_id?: string;
  message: string;
  suggestion?: string;
}

export interface QualityMetrics {
  visible_node_count: number;
  rendered_item_count: number;
  label_count: number;
  label_overlap_pairs: number;
  label_clipped_count: number;
  label_curve_collisions: number;
  empty_geometry_nodes: number;
  clipped_anchor_nodes: number;
}

export interface QualityReport {
  status: QualityStatus;
  issues: QualityIssue[];
  metrics: QualityMetrics;
}

export interface RenderWithQuality {
  display_list: DisplayList;
  quality: QualityReport;
}

export interface AuditDslResult {
  compile: DslCompileReport;
  display_list?: DisplayList;
  quality?: QualityReport;
  runtime_error?: string;
}

export interface StepSpec {
  step: number;
  title?: string;
  focus?: string[];
}

export interface TeachingNodeInfo {
  id: string;
  kind: string;
  label?: string;
  visible: boolean;
  base_visible: boolean;
  hidden_by_step: boolean;
  interactive: boolean;
  step?: number;
  step_end?: number;
  highlighted: boolean;
}

export interface TeachingStepInfo {
  step: number;
  title?: string;
  focus: string[];
  node_ids: string[];
  params?: Record<string, number>;
}

export interface TeachingState {
  active_step?: number | null;
  max_step: number;
  steps: TeachingStepInfo[];
  highlighted_nodes: string[];
  visibility_overrides: Record<string, boolean>;
  nodes: TeachingNodeInfo[];
}

export interface SceneJson {
  schema_version?: number;
  viewport: ViewportConfig;
  theme?: ThemeMode;
  axes?: unknown;
  camera3d?: Camera3DConfig | null;
  steps?: StepSpec[];
  nodes: unknown[];
}

export type ResponsiveMode = false | 'contain' | 'fill';

export type FigraInteractionDetail =
  | {
      type: 'point';
      id: string;
      world?: WorldPoint;
      snapped?: boolean;
      snapKind?: 'none' | 'point' | 'axis' | 'grid';
      committed?: boolean;
      dl: DisplayList;
    }
  | {
      type: 'viewport';
      world_x_range: [number, number];
      world_y_range: [number, number];
      committed?: boolean;
      dl: DisplayList;
    }
  | {
      type: 'camera3d';
      yaw_deg: number;
      pitch_deg: number;
      zoom: number;
      target?: [number, number, number];
      committed?: boolean;
      dl: DisplayList;
    }
  | {
      type: 'label';
      nodeId: string;
      dx_px: number;
      dy_px: number;
      committed: true;
      dl: DisplayList;
    }
  | {
      type: 'select';
      nodeId: string;
      committed: true;
      dl: DisplayList;
    }
  | {
      type: 'step';
      step: number | null;
      committed: true;
      dl: DisplayList;
    }
  | {
      type: 'highlight';
      nodeIds: string[];
      committed: true;
      dl: DisplayList;
    }
  | {
      type: 'visibility';
      nodeId: string;
      visible: boolean;
      committed: true;
      dl: DisplayList;
    };
