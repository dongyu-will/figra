# Figra Wire Protocols (`Scene`, `DisplayList`, `QualityReport`, & MCP)

This document defines the JSON wire contracts produced and consumed across the Figra pipeline:

```text
DSL / Scene JSON
  -> figra-dsl / figra-scene (compile + structural validation)
  -> figra-core::SceneSession (DAG solve + sampling + placement + audit)
  -> DisplayList + QualityReport
  -> Canvas2D (<figra-diagram>) / figra-svg / figra-cli / figra-mcp
```

Canonical Rust definitions live in [`crates/figra-scene/src/`](../crates/figra-scene/src/lib.rs), [`crates/figra-core/src/display.rs`](../crates/figra-core/src/display.rs), [`crates/figra-core/src/quality.rs`](../crates/figra-core/src/quality.rs), [`crates/figra-dsl/src/error.rs`](../crates/figra-dsl/src/error.rs), and [`crates/figra-mcp/src/lib.rs`](../crates/figra-mcp/src/lib.rs).

---

## 1. `Scene` IR (`schema_version: 1`)

A compiled or authored `Scene` is serialized as JSON with the following top-level shape:

| Field | Type | Default / Optional | Notes |
| --- | --- | --- | --- |
| `schema_version` | `u32` | Default `1` | Current IR schema version |
| `viewport` | `Viewport` | Required | Logical canvas width, height, and padding |
| `theme` | `"light" \| "dark"` | Default `"light"` | Target palette mode |
| `axes` | `AxesConfig \| null` | Default `null` | 2D linear / polar / pi-tick / log axis settings |
| `camera3d` | `Camera3D \| null` | Default `null` | 3D yaw, pitch, projection, and 3D axis settings |
| `steps` | `StepSpec[]` | Omitted when empty | Progressive teaching / multi-frame step definitions (`step`, optional `title`, `focus`, `params`, `range`, `camera`) |
| `nodes` | `SceneNode[]` | Required | Ordered list of scene primitives (`39` `NodeKind` variants; optional `reveal_step` and `step_end` lifetime bounds) |

### Style Primitives (`ColorSpec`, `DashPattern`, `FillPattern`)

- **`ColorSpec`** (`#[serde(untagged)]`): accepts either a semantic `ColorRole` string or a hex color (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`).
  - `ColorRole` values: `"canvas_bg"`, `"axis"`, `"grid"`, `"primary_curve"`, `"secondary_curve"`, `"tertiary_curve"`, `"accent"`, `"auxiliary"`, `"shaded_fill"`, `"point_fill"`, `"point_stroke"`, `"label_text"`.
- **`DashPattern`**: `"solid"`, `"dashed"`, `"dotted"`, or `{"custom": [f64, ...]}`.
- **`FillPattern`**: `"solid"`, `{"hatch": { angle_deg, spacing_px, stroke_width }}`, `{"crosshatch": { angle_deg, spacing_px, stroke_width }}`, or `{"dots": { spacing_px, radius_px }}`.
- **`PointMarker`**: `"solid"`, `"hollow"`, `"none"`, `"cross"`, `"plus"`, `"square"`, `"circle_cross"`, `"circle_dot"`.

---

## 2. `DisplayList` JSON

`DisplayList` is the renderer-agnostic, device-independent 2D drawing output emitted by `SceneSession`.

- **Coordinate Space**: CSS pixels with origin `(0, 0)` at top-left, `+x` pointing right, and `+y` pointing down.

### Top-Level Fields

| Field | Type | Notes |
| --- | --- | --- |
| `width` | `f64` | Logical canvas width in CSS pixels |
| `height` | `f64` | Logical canvas height in CSS pixels |
| `theme` | `"light" \| "dark"` | Active palette mode |
| `background` | `ColorSpec` | Canvas background paint |
| `plot_clip_rect` | `ScreenRect \| null` | Plot area clip bounds in CSS pixels |
| `world_x_range` | `[f64, f64]` | Resolved world X interval `[min, max]` |
| `world_y_range` | `[f64, f64]` | Resolved world Y interval `[min, max]` |
| `resolved_camera3d` | `Camera3D \| null` | Omitted when absent; resolved 3D camera parameters |
| `items` | `DisplayItem[]` | Ordered draw commands from back to front |

### `DisplayItem` Variants (`kind` Tag)

Every item is tagged with `"kind"` (`#[serde(tag = "kind", rename_all = "snake_case")]`):

| `kind` | Fields | Notes |
| --- | --- | --- |
| `"path"` | `source`, `commands`, `stroke`, `clipped`, optional `label_bound` (`false` omitted) | Vector curve, axis, grid, polygon outline, or leader line |
| `"fill"` | `source`, `commands`, `fill`, `clipped` | Closed area/surface fill with `FillPaint` (`color`, `opacity`, `pattern`, `background_opacity`) |
| `"point_marker"` | `source`, `center`, `radius_px`, `shape`, `fill`, `stroke`, optional `opacity` (`1.0` omitted) | Point marker at screen coordinate `center` |
| `"arrow_head"` | `source`, `tip`, `dir`, `size_px`, `color`, optional `opacity`, optional `label_bound` | Directed arrowhead vector (`dir: [dx, dy]`) |
| `"math_label"` | `source`, `box_rect`, `baseline_y`, `anchor`, `latex`, `font_size`, `color`, optional `opacity` | Measured LaTeX / Unicode label placement box |

### `PathCommand` Variants (`op` Tag)

Tagged with `"op"` (`#[serde(tag = "op", rename_all = "snake_case")]`):

- `"move_to"`: `{ "op": "move_to", "x": f64, "y": f64 }`
- `"line_to"`: `{ "op": "line_to", "x": f64, "y": f64 }`
- `"quad_to"`: `{ "op": "quad_to", "cx": f64, "cy": f64, "x": f64, "y": f64 }`
- `"cubic_to"`: `{ "op": "cubic_to", "c1x": f64, "c1y": f64, "c2x": f64, "c2y": f64, "x": f64, "y": f64 }`
- `"close"`: `{ "op": "close" }`

### Interaction & Teaching Payloads

- **`HitResult`**: `{ node_id, distance_px, world_point, kind: "point" | "curve" | "segment" | "label", interactive }`. Interactive points take priority over static points, labels, and polylines.
- **`TeachingState`**: `{ active_step, max_step, steps, highlighted_nodes, visibility_overrides, nodes }`, where each `TeachingNodeInfo` carries `id`, `kind`, optional `label`, `visible`, `base_visible`, `hidden_by_step`, `interactive`, optional `step`, optional `step_end`, and `highlighted`, and each `TeachingStepInfo` carries `step`, optional `title`, `focus`, `node_ids`, and optional `params`. `<figra-diagram layout="storyboard" columns="2">` renders all frames side-by-side in a responsive grid.

---

## 3. Compile & Quality Audit Contracts

### `DslCompileReport` & `DslError`

| Type | Fields | Notes |
| --- | --- | --- |
| `DslCompileReport` | `ok`, optional `scene`, `errors`, `warnings` | Multi-error diagnostic report from `figra-dsl` |
| `DslError` | `line`, `column`, `code`, `message`, optional `snippet`, optional `hint`, `suggestions` | Default code `"E_DSL_SYNTAX"`; resource/stack caps emit `"E_RESOURCE_LIMIT"` |

### `QualityReport`

| Type | Fields | Notes |
| --- | --- | --- |
| `QualityReport` | `status`, `issues`, `metrics` | `status` is `"pass"`, `"warn"`, or `"fail"` |
| `QualityIssue` | `code`, `severity`, optional `node_id`, `message`, optional `suggestion` | `severity` is `"warning"` or `"error"` |
| `QualityMetrics` | `visible_node_count`, `rendered_item_count`, `label_count`, `label_overlap_pairs`, `label_clipped_count`, `label_curve_collisions`, `empty_geometry_nodes`, `clipped_anchor_nodes` | Deterministic summary counters |

Deterministic audit issue codes:

- `Q_EMPTY_SCENE`
- `Q_EMPTY_GEOMETRY`
- `Q_DEGENERATE_AREA`
- `Q_CLIPPED_ANCHOR`
- `Q_ASPECT_DISTORTION`
- `Q_LABEL_CLIPPED`
- `Q_LABEL_CURVE_COLLISION`
- `Q_LABEL_OVERLAP`

When compilation fails or `quality.status == "fail"`, `figra-cli` and `figra-mcp` also synthesize a `self_correction_prompt` string summarizing concrete fixes for LLM retry loops.

---

## 4. MCP Server Contract (`figra-mcp`)

`figra-mcp` implements JSON-RPC 2.0 over stdio supporting MCP protocol versions `"2025-03-26"` and `"2024-11-05"`.

Exposed tools:

- `figra_compile` — compile DSL and return `DslCompileReport` diagnostics
- `figra_audit` — compile, evaluate, and run the 8-check `QualityReport` audit (auditing every step frame when `steps` are present)
- `figra_render_svg` — render standalone light/dark SVG (or a multi-panel storyboard grid via `storyboard: true`, `columns`, `steps`, or a single `step`) plus quality report and optional `self_correction_prompt`
- `figra_dsl_spec` — return compact syntax rules (`all`, `rules`, `2d`, `3d`, `examples`, `audit`)

Every tool response includes both `content` (`[{ "type": "text", "text": ... }]`) and `structuredContent` JSON.

---

## 5. Compatibility & Evolution Policy

- **Additive within `schema_version: 1`**: new optional fields on `Scene`, `DisplayList`, `DisplayItem`, or `QualityReport` must carry `#[serde(default)]` (and `skip_serializing_if` where appropriate) so older producers and consumers remain compatible.
- **Breaking changes**: renaming existing fields, changing enum tag names, or altering coordinate semantics requires bumping `schema_version` and updating all downstream consumers in lockstep:
  - [`crates/figra-svg`](../crates/figra-svg/src/lib.rs)
  - [`packages/figra/src/types.ts`](../packages/figra/src/types.ts), [`canvas-renderer.ts`](../packages/figra/src/canvas-renderer.ts), and [`export.ts`](../packages/figra/src/export.ts)
  - Golden fixtures under `fixtures/` and Playwright E2E parity tests under `tests/e2e/`
