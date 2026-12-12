# Safety & Resource Limits

Figra compiles and evaluates untrusted text inputs (LLM-generated DSL, interactive math expressions, Scene JSON, and WASM host calls). To prevent stack overflows, CPU hangs, and memory exhaustion, every stage enforces deterministic bounds before deep recursion or large allocations.

Exceeding any compile or structural cap fails cleanly with `"E_RESOURCE_LIMIT"` (in `DslCompileReport`), `SceneError` (in `figra-scene`), or a structured runtime/WASM error rather than panicking.

---

## 1. Expression Engine (`crates/figra-expr/src/lib.rs`)

| Constant | Value | Protects Against |
| --- | --- | --- |
| `MAX_EXPR_BYTES` | `2,048` | Oversized raw expression strings |
| `MAX_NORMALIZED_EXPR_BYTES` | `8,192` | Expansion bombs during LaTeX/math normalization |
| `MAX_NORMALIZE_DEPTH` | `32` | Deeply nested normalization recursion |
| `MAX_EXPR_TOKENS` | `512` | Token explosion |
| `MAX_EXPR_DEPTH` | `128` | Deeply nested parentheses / operator recursion |
| `MAX_AST_NODES` | `1,024` | Oversized expression ASTs and RPN programs |

---

## 2. DSL Parser (`crates/figra-dsl/src/parser/{mod,tokens}.rs`)

| Constant | Value | Protects Against |
| --- | --- | --- |
| `MAX_DSL_BYTES` | `65,536` (`64 KiB`) | Oversized DSL source payloads |
| `MAX_DSL_LINES` | `512` | Excessive line counts |
| `MAX_DSL_STATEMENTS` | `256` | Excessive parsed statements |
| `MAX_DSL_ERRORS` | `64` | Unbounded diagnostic accumulation |
| `MAX_BRACE_DEPTH` | `16` | Deep brace nesting in attributes and expressions |

---

## 3. Scene Structural & Complexity Caps (`crates/figra-scene/src/limits.rs`)

| Constant | Value | Protects Against |
| --- | --- | --- |
| `MAX_SCENE_JSON_BYTES` | `1,048,576` (`1 MiB`) | Oversized Scene JSON payloads parsed via `Scene::from_json_str` / CLI / MCP |
| `MAX_NODES` | `256` | Excessive `SceneNode` count |
| `MAX_VIEWPORT_WIDTH` | `4,096` | Oversized canvas width (CSS px) |
| `MAX_VIEWPORT_HEIGHT` | `4,096` | Oversized canvas height (CSS px) |
| `MAX_VIEWPORT_PIXELS` | `16,777,216` (`4096 × 4096`) | Oversized total canvas pixel area |
| `MAX_LABEL_BYTES` | `512` | Oversized label/LaTeX strings |
| `MAX_EXPLICIT_TICKS` | `128` | Excessive explicit axis tick arrays |
| `MAX_CUSTOM_DASH_LEN` | `16` | Oversized custom dash pattern arrays |
| `MAX_POLYGON_VERTICES` | `256` | Oversized 2D polygon vertex lists |
| `MAX_POLYGON3D_VERTICES` | `128` | Oversized 3D polygon vertex lists |
| `MAX_PIECEWISE_BRANCHES` | `64` | Excessive piecewise curve branches |
| `MAX_INEQUALITY_CONSTRAINTS` | `32` | Excessive inequality system constraints |
| `MAX_CENTROID_POINTS` | `64` | Excessive centroid/hull reference points |
| `MAX_SOLID3D_BASE_VERTICES` | `128` | Excessive 3D solid base polygon vertices |
| `MAX_POLYHEDRON_VERTICES` | `256` | Excessive polyhedron vertices |
| `MAX_POLYHEDRON_FACES` | `512` | Excessive polyhedron face count |
| `MAX_POLYHEDRON_FACE_VERTICES` | `64` | Excessive vertices per polyhedron face |
| `MAX_PROJECTION_DROP_LINES` | `64` | Excessive 3D projection drop lines |
| `MAX_DISCRETE_POINTS` | `512` | Excessive `DiscretePlot` / `DataSeries` point counts |
| `MAX_SCENE_WORK_UNITS` | `500,000` | Cumulative estimated scene evaluation cost |
| `MAX_3D_MESH_TRIANGLES` | `12,000` | Cumulative 3D mesh triangle count (`surface3d` / `solid3d`) |
| `MAX_STEPS` | `64` | Excessive progressive teaching steps |
| `MAX_STEP_TITLE_BYTES` | `256` | Oversized step title text |

---

## 4. Core Render & Label Placement Budgets (`crates/figra-core/src/`)

| Constant | Value | Location | Protects Against |
| --- | --- | --- | --- |
| `MAX_DISPLAY_ITEMS` | `16,384` | `session/mod.rs` | Unbounded `DisplayList` output |
| `MAX_PATH_COMMANDS` | `120,000` | `session/mod.rs` | Path tessellation / memory blowup |
| `MAX_PENDING_LABELS` | `256` | `session/mod.rs` | Quadratic label placement blowup |
| `MAX_SCENE_CURVE_EVALS` | `200,000` | `session/mod.rs` | Cumulative curve evaluation budget |
| `MAX_OBSTACLE_SEGMENTS` | `24,000` | `placement.rs` | Label collision obstacle field blowup |
| `MAX_CACHED_METRICS` | `2,048` | `label.rs` | Unbounded `MapLabelMeasurer` cache growth (evicts oldest entries at capacity) |

---

## 5. WASM FFI Boundary (`crates/figra-wasm/src/lib.rs`)

| Constant | Value | Protects Against |
| --- | --- | --- |
| `MAX_WASM_INPUT_BYTES` | `524,288` (`512 KiB`) | Oversized string/JSON payloads across WASM FFI |
| `MAX_ACTIVE_SESSIONS` | `128` | Session handle leaks in long-lived browser tabs |
| `MAX_METRICS_ENTRIES` | `512` | Oversized batch `LabelMetrics` tables passed from JS |

---

## 6. MCP & CLI Stdio Boundaries (`crates/figra-mcp/src/lib.rs`, `crates/figra-cli/src/main.rs`)

| Constant | Value | Protects Against |
| --- | --- | --- |
| `MAX_MCP_LINE_BYTES` | `4,194,304` (`4 MiB`) | Oversized JSON-RPC lines over MCP stdio (accommodates escaped `1 MiB` Scene JSON) |
| `MAX_OVERSIZED_DRAIN_BYTES` | `16,777,216` (`16 MiB`) | Unterminated oversized stdio streams without `\n` |
| `MAX_SCENE_JSON_BYTES` | `1,048,576` (`1 MiB`) | Oversized `figra-cli render` stdin/file payloads and Scene JSON parsing |

---

## 7. Unified Math/Diagram ABI Boundary (`crates/figra-abi/src/{lib,wasm_abi}.rs`)

| Constant | Value | Protects Against |
| --- | --- | --- |
| `MAX_ABI_REQUEST_BYTES` | `2,097,152` (`2 MiB`) | Oversized JSON request payloads and `wasm32` linear-memory allocations (`figra_alloc`, `read_input`, `render_dsl_json`, `session_*_json`) |
| `MAX_MATH_LATEX_BYTES` | `32,768` (`32 KiB`) | Oversized LaTeX formula strings passed to RaTeX parsing/layout (`render_math`) |
| `MAX_ABI_SESSIONS` | `32` | Active ABI session handle leaks (`session_create_json`) |

---

## Contributor Rules & Regression Tests

When modifying recursive syntax, normalization, sampling loops, or `NodeKind` variants:

1. **Check budgets before allocating**: validate sizes and remaining work units before building vectors, ASTs, or meshes.
2. **Update scene cost estimators**: if a new primitive performs grid, mesh, or point sampling, update `estimate_node_work_units` and `estimate_node_3d_triangles` in [`crates/figra-scene/src/limits.rs`](../crates/figra-scene/src/limits.rs).
3. **Add boundary regressions**: keep boundary tests in:
   - [`crates/figra-dsl/src/lib.rs`](../crates/figra-dsl/src/lib.rs) (`E_RESOURCE_LIMIT` parser/expression/axes cases)
   - [`crates/figra-core/tests/quality_audit.rs`](../crates/figra-core/tests/quality_audit.rs) (viewport and `DisplayList` runtime budgets)
   - [`crates/figra-wasm/src/lib.rs`](../crates/figra-wasm/src/lib.rs) (WASM input, metrics, and session limits)
   - [`crates/figra-abi/src/lib.rs`](../crates/figra-abi/src/lib.rs) (ABI request size, LaTeX input size, and active session limits)
   - [`packages/figra/tests/sdk.test.mjs`](../packages/figra/tests/sdk.test.mjs) (end-to-end WASM rejection of pathological DSL)
