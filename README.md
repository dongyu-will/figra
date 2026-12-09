# Figra

> **AI-native declarative math diagram language & pure Rust/WASM engine — *"Mermaid for Math"*.**

[中文文档](./README.zh-CN.md) · [AI DSL Spec](./docs/AI_DSL_SPEC.md) · [Integrations](./docs/INTEGRATIONS.md) · [Benchmarks](./benchmarks/README.md) · [LLM Quick Ref (`llms.txt`)](./llms.txt) · [Roadmap](./PRODUCT.md)

Figra turns compact, human- and LLM-readable math DSL blocks (```` ```figra ````) into interactive 2D/3D mathematical diagrams in the browser—complete with KaTeX labels, automatic viewport inference, and a **deterministic quality audit gate** that enables LLM self-correction loops.

---

## Why Figra?

| Tool | Declarative Text | Browser Interactive (2D/3D) | LLM-Friendly & Self-Healing | Math Calculus & Geometry |
| --- | --- | --- | --- | --- |
| **Mermaid** | Yes | Flowcharts / UML | Yes | No |
| **TikZ / Asymptote** | Verbose | Static PDF/SVG | Fragile for LLMs | High |
| **Desmos / GeoGebra** | Proprietary GUI/JSON | Yes | Closed / No audit loop | High |
| **Matplotlib** | Python code | Static bitmap | Needs Python runtime | General |
| **Figra** | **Compact DSL** | **Yes (Rust/WASM)** | **Built-in compiler + 8-check QA** | **Calculus, ODEs, 3D, Prob, LinAlg** |

### Core Pillars
1. **AI-Tolerant Declarative DSL**: Normalizes common LLM quirks (`x**2`, `|x|`, `π`, `\frac`, `\sqrt`, `e^{-x}`, superscript `x²`, implicit multiplication) and infers viewports automatically via `range auto` / `camera auto`.
2. **Deterministic Audit & Self-Healing**: Collects multi-error compiler diagnostics (with edit-distance `suggestions`) and runs an 8-check geometric & label quality gate (`Q_EMPTY_SCENE`, `Q_EMPTY_GEOMETRY`, `Q_DEGENERATE_AREA`, `Q_CLIPPED_ANCHOR`, `Q_LABEL_OVERLAP`, `Q_LABEL_CLIPPED`, `Q_LABEL_CURVE_COLLISION`, `Q_ASPECT_DISTORTION`), emitting structured `self_correction_prompt` feedback.
3. **Pure `#![forbid(unsafe_code)]` Rust Kernel**: Static diagrams and interactive scenes (slider `param`s, draggable points, 2D pan/zoom, 3D orbit) share a single topological DAG evaluator and platform-agnostic `DisplayList`.
4. **KaTeX Labels + Collision-Free Placement**: Measures real math typography via the thin `LabelMeasurer` interface and places labels across 8 directions without overlapping curves or other labels.

---

## Quick DSL Example

```figra
size 540 360
range x 0..3*pi y auto
axes grid=true x="x" y="y" origin="O"

f(x) = e^{-x}\sin x on 0..3*pi, color=primary_curve, label="y=e^{-x}\\sin x", param=1.1
area A1 between f and 0 on 0..pi, fill=shaded_fill, fill_opacity=0.28
area A2 between 0 and f on pi..2*pi, fill=accent, fill_opacity=0.28
area A3 between f and 0 on 2*pi..3*pi, fill=shaded_fill, fill_opacity=0.28
```

3D surfaces, solids of revolution, and coordinate-plane projections are just as concise:

```figra
size 540 380
range x -2..2 y -2..2 aspect=lock
axes off
camera auto yaw=-52 pitch=25 proj=persp(10) axes=true axis_len=2.2

surface3d par: z = x^2 + y^2 on x=-1.2..1.2, y=-1.2..1.2, grid=12x12, color=primary_curve, fill=primary_curve, fill_opacity=0.16, label="z=x^2+y^2"
projection3d Dxy of par onto xy, coord=0, drops=4, color=secondary_curve, fill=shaded_fill, fill_opacity=0.24, label="D_{xy}"
```

---

## Workspace Architecture

| Crate / Dir | Responsibility |
| --- | --- |
| [`crates/figra-scene`](./crates/figra-scene) | `Scene` IR, 34 `NodeKind` primitives, single-source traversal, structural validation |
| [`crates/figra-expr`](./crates/figra-expr) | LLM-tolerant math normalization, AST evaluation, derivatives/integrals, asymptote-safe sampling |
| [`crates/figra-core`](./crates/figra-core) | Topological DAG engine, auto-viewport, 8-dir label placement, 3D projection, `DisplayList`, `QualityReport` |
| [`crates/figra-dsl`](./crates/figra-dsl) | Line-level DSL compiler, syntax desugaring, multi-error diagnostics & suggestions |
| [`crates/figra-wasm`](./crates/figra-wasm) | WASM FFI adapter (`default = ["dsl", "audit"]`, slim `dsl`, and runtime-only builds) |
| [`crates/figra-svg`](./crates/figra-svg) | Pure Rust headless SVG renderer over `DisplayList` / `Scene` (themes, patterns, Unicode/LaTeX labels) |
| [`crates/figra-cli`](./crates/figra-cli) | Headless `figra-cli audit`, `eval`, and `render` CLI with `self_correction_prompt` & SVG output |
| [`crates/figra-mcp`](./crates/figra-mcp) | Pure Rust stdio MCP server (`figra_compile`, `figra_audit`, `figra_render_svg`, `figra_dsl_spec`) |
| [`web/`](./web) | `<figra-diagram>` Web SDK (`src/sdk/`), visual batch review workbench (`src/workbench/`), Playground (`src/demo/`) |
| [`integrations/obsidian-figra/`](./integrations/obsidian-figra) | Offline Obsidian plugin rendering ```` ```figra ```` blocks with `figra_wasm_slim.wasm` |
| [`skills/figra/`](./skills/figra/SKILL.md) & [`benchmarks/`](./benchmarks/README.md) | Official Agent Skill & public LLM Math-Diagram Benchmark harness |

---

## Distribution & Roadmap

- **Single-Package Multi-Entry Web SDK (`figra`)**:
  - `figra` — `<figra-diagram>` Custom Element (`dsl`, `theme="light|dark|auto"`, `transparent`, `labels="all|axes|none"`, `responsive`, `lightbox`, `scroll-guard`, `exportSvg()`, `exportPng()`) + `FigraView` + `displayListToSvg`.
  - `figra/markdown` — `markdownItFigra`, `remarkFigra`, `renderFigraBlockHtml`, `detectStreamingFigraFence`, `hydrateFigraMarkdown`.
  - `figra/solid` — `<FigraDiagram />` wrapper compatible with both SolidJS 2.0 (`createEffect` compute/apply + `onSettled`) and Solid 1.x.
  - `figra/wasm` & `figra/wasm/figra_wasm_slim.wasm` — Shared WASM loader and slim runtime (`~`dsl-only build).
- **Delivered in Phase 4**:
  - AI Agent ecosystem: pure Rust `figra-mcp` stdio server, official Agent Skill (`skills/figra/SKILL.md`), and public LLM Math-Diagram Benchmark (`benchmarks/`).
  - Notes & docs integrations: offline `integrations/obsidian-figra` plugin and VitePress / Astro / SolidJS 2.0 guides (`docs/INTEGRATIONS.md`).
- **Next (Phase 5 / v1.0)**:
  - Real-world host validation (`daguan-2.0`), expanded Euclidean geometry & 3D occlusion polish, optional thin node-`id` highlight/visibility hooks (keeping the DSL purely declarative), and DSL Spec v1.0 freeze with public multi-model benchmark results.

See [`PRODUCT.md`](./PRODUCT.md) for full milestone details.

---

## Local Development & Verification

```bash
# Run full quality gate (cargo fmt, clippy/-D warnings, wasm feature matrix, workspace tests, web check + knip + Vite)
./scripts/check.sh

# Run headless benchmark evaluation
cargo run -p figra-cli -- eval fixtures/benchmark/calculus_26.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/math_suite_16.jsonl --strict

# Audit a single .figra file from stdin
cargo run -p figra-cli -- audit - --json < my_diagram.figra

# Render a .figra or .json scene to headless SVG
cargo run -p figra-cli -- render - -o diagram.svg --theme dark --strict < my_diagram.figra

# Start local Web gallery, workbench & DSL studio
pnpm --dir web dev
```

---

## License

Dual-licensed under either of:

- MIT License ([`LICENSE-MIT`](./LICENSE-MIT))
- Apache License, Version 2.0 ([`LICENSE-APACHE`](./LICENSE-APACHE))

at your option.
