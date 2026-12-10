# Figra

> **AI-native declarative math & STEM scientific diagram language & pure Rust/WASM engine — *"Mermaid for Math & STEM"*.**

[**Live Playground**](https://dongyu-will.github.io/figra/) · [中文文档](./README.zh-CN.md) · [AI DSL Spec](./docs/AI_DSL_SPEC.md) · [Integrations](./docs/INTEGRATIONS.md) · [Benchmarks](./benchmarks/README.md) · [LLM Quick Ref (`llms.txt`)](./llms.txt) · [Roadmap](./PRODUCT.md)

Figra turns compact, human- and LLM-readable math & STEM DSL blocks (```` ```figra ````) into interactive 2D/3D scientific diagrams in the browser—covering calculus, geometry, physics, optics, electromagnetism, signal/control, and ML—complete with KaTeX labels, automatic viewport inference, and a **deterministic quality audit gate** that enables LLM self-correction loops.

<table>
  <tr>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/damped-sine-dark.svg" />
        <img src="./docs/assets/damped-sine-light.svg" alt="Damped sine integral area" />
      </picture>
      <br /><sub><b>2D Calculus</b> · Signed areas &amp; auto range</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/paraboloid-proj-dark.svg" />
        <img src="./docs/assets/paraboloid-proj-light.svg" alt="3D paraboloid and xy projection" />
      </picture>
      <br /><sub><b>3D Surface &amp; Projection</b> · Auto camera</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/polar-lune-dark.svg" />
        <img src="./docs/assets/polar-lune-light.svg" alt="Polar lune double integral" />
      </picture>
      <br /><sub><b>Polar Regions</b> · Swept rays &amp; angle arc</sub>
    </td>
  </tr>
</table>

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
2. **Deterministic Audit & Self-Healing**: Collects multi-error compiler diagnostics (with edit-distance `suggestions`) and runs an 8-check geometric & label quality gate ([`crates/figra-core/src/quality.rs`](./crates/figra-core/src/quality.rs)), emitting structured `self_correction_prompt` feedback.
3. **Pure `#![forbid(unsafe_code)]` Rust Kernel**: Static diagrams and interactive scenes (slider `param`s, draggable points, 2D pan/zoom, 3D orbit) share a single topological DAG evaluator and platform-agnostic `DisplayList`.
4. **KaTeX Labels + Collision-Free Placement**: Measures real math typography via the thin `LabelMeasurer` interface and places labels across 8 directions without overlapping curves or other labels.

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

*The showcase SVGs at the top are rendered directly from these blocks (and [`02_polar_lune.json`](./fixtures/calculus/02_polar_lune.json)) via `figra-cli render --strict`.*

## Workspace Architecture

| Crate / Dir | Responsibility |
| --- | --- |
| [`crates/figra-scene`](./crates/figra-scene) | `Scene` IR, 39 `NodeKind` primitives, single-source traversal, structural validation |
| [`crates/figra-expr`](./crates/figra-expr) | LLM-tolerant math normalization, AST evaluation, derivatives/integrals, asymptote-safe sampling |
| [`crates/figra-core`](./crates/figra-core) | Topological DAG engine, auto-viewport, 8-dir label placement, 3D projection, `DisplayList`, `QualityReport` |
| [`crates/figra-dsl`](./crates/figra-dsl) | Line-level DSL compiler, syntax desugaring, multi-error diagnostics & suggestions |
| [`crates/figra-wasm`](./crates/figra-wasm) | Single-build WASM FFI adapter exposing `SceneSession`, `compile_dsl`, and `audit_dsl` |
| [`crates/figra-svg`](./crates/figra-svg) | Pure Rust headless SVG renderer over `DisplayList` / `Scene` (themes, patterns, Unicode/LaTeX labels) |
| [`crates/figra-cli`](./crates/figra-cli) | Headless `figra-cli audit`, `eval`, and `render` CLI with `self_correction_prompt` & SVG output |
| [`crates/figra-mcp`](./crates/figra-mcp) | Pure Rust stdio MCP server (`figra_compile`, `figra_audit`, `figra_render_svg`, `figra_dsl_spec`) |
| [`packages/figra/`](./packages/figra) | Publishable `<figra-diagram>` Web SDK (`figra`, `figra/markdown`, `wasm/figra.wasm`) |
| [`apps/playground/`](./apps/playground) | Interactive Playground & benchmark gallery app consuming `figra` |
| [`integrations/obsidian-figra/`](./integrations/obsidian-figra) | Offline Obsidian plugin rendering ```` ```figra ```` blocks with `figra.wasm` |
| [`skills/figra/`](./skills/figra/SKILL.md) & [`benchmarks/`](./benchmarks/README.md) | Official Agent Skill & public LLM Math-Diagram Benchmark harness |

## Distribution & Roadmap

- **npm Package (`figra`, v0.3.0 public preview)**:
  - `figra` — `<figra-diagram>` Custom Element (`dsl`, `scene`, `theme="light|dark|auto"`, `transparent`, `labels="all|axes|none"`, `interactive`, `responsive`, `lightbox`, `scroll-guard`, `step`, `highlight`, `step-controls`, `click-highlight`, plus `exportSvg()`, `exportPng()`, `setStep()`, `setHighlightedNodes()`, `setNodeVisible()`, `getTeachingState()`), `FigraView`, `displayListToSvg`, and `FigraWasm` / `configureFigraRuntime`.
  - `figra/markdown` — `markdownItFigra`, `remarkFigra`, `renderFigraBlockHtml`, `detectStreamingFigraFence`, `hydrateFigraMarkdown`.
  - `figra/wasm/figra.wasm` — Single self-contained Rust/WASM runtime (`~483 KiB` gzipped from `wasm-release`, smaller with `wasm-opt`), auto-located via `import.meta.url` with zero manual copying in Vite, Astro, VitePress, Webpack, or CDNs. Verified across Chromium, WebKit, and Firefox.
- **GitHub Releases & AI Agent Ecosystem**:
  - Prebuilt `figra-cli` and `figra-mcp` release binaries (Linux, macOS, Windows), official Agent Skill ([`skills/figra/SKILL.md`](./skills/figra/SKILL.md)), and public LLM Math & STEM Benchmark ([`benchmarks/`](./benchmarks/README.md)) covering 64 scenes and 38 numerical/geometric semantic assertions.
  - Offline `integrations/obsidian-figra` plugin (community marketplace distribution planned post-preview) and VitePress / Astro / Web integration guides ([`docs/INTEGRATIONS.md`](./docs/INTEGRATIONS.md)).
- **Roadmap**:
  - **v0.3.0 (Public Preview)**: Stability, cross-browser compatibility, standalone distribution, and external developer onboarding.
  - **v0.4.0**: Real-world user feedback fixes and AI diagramming workflow polish.
  - **v0.5.0 – v0.9.0**: Demand-driven ecosystem capabilities and API convergence.
  - **v1.0.0**: Frozen DSL specification and public API with backward-compatibility commitment.

See [`PRODUCT.md`](./PRODUCT.md) for full details.

## Local Development & Verification

```bash
# Run full quality gate (cargo fmt, clippy/-D warnings, workspace tests, wasm + sdk + playground + obsidian + knip)
./scripts/check.sh

# Run cross-browser E2E & renderer parity tests (Chromium, WebKit, Firefox)
pnpm test:e2e

# Verify standalone npm package install, Node ESM, tsc, Vite bundling & 3-browser rendering
pnpm verify:pack

# Run headless 64-scene benchmark & 38-scene semantic evaluation
cargo run -p figra-cli -- eval fixtures/benchmark/calculus_26.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/math_suite_16.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/geometry_teaching_10.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/stem_showcase_8.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/stem_v03_4.jsonl --strict
node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_stem_12.jsonl --mock-jsonl fixtures/benchmark/stem_showcase_8.jsonl --mock-jsonl fixtures/benchmark/stem_v03_4.jsonl
node benchmarks/run_benchmark.mjs --perf

# Audit a single .figra file from stdin
cargo run -p figra-cli -- audit - --json < my_diagram.figra

# Render a .figra or .json scene to headless SVG
cargo run -p figra-cli -- render - -o diagram.svg --theme dark --strict < my_diagram.figra

# Start local Playground & benchmark gallery
pnpm dev
```

## License

Dual-licensed under either of:

- MIT License ([`LICENSE-MIT`](./LICENSE-MIT))
- Apache License, Version 2.0 ([`LICENSE-APACHE`](./LICENSE-APACHE))

at your option.
