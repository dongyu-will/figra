# Figra Roadmap & Scope

## Shipped (`v0.3.0` Public Preview)

- **Pure Rust / WASM Kernel (`figra-scene`, `figra-expr`, `figra-core`, `figra-wasm`)**: `#![forbid(unsafe_code)]` engine with 39 `NodeKind` variants, Dual2 autodiff, flat RPN bytecode evaluation, asymptote-safe sampling, polygon/overlay operations, 2D/3D auto-framing (`range auto` / `camera auto`), 8-direction label collision avoidance, and an 8-check deterministic `QualityReport`.
- **AI-Tolerant DSL & STEM Primitives (`figra-dsl`)**: Compact ```` ```figra ```` language with `self_correction_prompt` diagnostics, calculus, plane/3D geometry, conics, 3D surfaces and projections, logarithmic axes, `DataSeries` with error bars, extended markers, and physics sugar (`spring`, `ground`).
- **Interactive Teaching & Web SDK (`packages/figra`)**: `<figra-diagram>` Custom Element, `figra/markdown` (`markdownItFigra`, `remarkFigra`, streaming hydration), 2D pan/zoom, 3D orbit, `param` sliders, draggable constrained points, click-to-highlight, and progressive `step` playback (published on [npm](https://www.npmjs.com/package/figra)).
- **Headless & Editor Ecosystem**: Pure Rust SVG renderer (`figra-svg`), CLI (`figra-cli`), stdio MCP server (`figra-mcp`), `llms.txt`, Agent Skill (`skills/figra/SKILL.md`), online Playground, and offline Obsidian plugin (`integrations/obsidian-figra`).
- **Verification**: 64-scene benchmark suite, 38-scene semantic reference suite, 3-browser Playwright E2E and parity tests.

---

## Explicit Scope & Current Boundaries

Figra is intentionally scoped so its kernel stays fast, deterministic, and small (`~483 KiB` gzipped WASM):

- **Quantitative & analytical diagrams, not general flowcharts/UML**: Use Mermaid or D2 for node-edge flowcharts, sequence diagrams, or ERDs. Figra focuses on math, calculus, geometry, physics, signals, and data-backed STEM diagrams.
- **No embedded LaTeX engine in the Rust core**: Browser rendering delegates formula measurement and typography to KaTeX via `LabelMeasurer`. Headless `figra-svg` renders Unicode/LaTeX text modes using heuristic metrics rather than shipping a TeX layout engine or font files.
- **Deterministic vector 3D, not a GPU shader engine or full CAS**: 3D scenes use CPU projection and analytic/painter visibility splitting for exact Canvas2D/SVG parity rather than WebGL/WebGPU shaders, and symbolic helpers target diagram evaluation rather than general computer algebra.
- **Distribution status**: `figra` (`v0.3.0`) is live on [npm](https://www.npmjs.com/package/figra) (`npm install figra`) alongside GitHub Releases prebuilt binaries, while `crates.io` and Obsidian Community Plugin directory listings remain upcoming.

---

## Planned Areas (No Fixed Dates)

### 1. Registry & Channel Publishing
- Publish the 8 workspace crates to `crates.io` in topological order (see [`RELEASING.md`](RELEASING.md))
- Submit `obsidian-figra` to the Obsidian Community Plugin directory

### 2. STEM Primitives & Authoring Ergonomics
- Expanded domain helpers (such as frequency-response / control-system plots, optics/circuit schematics, and richer statistical annotations) while keeping DSL syntax compact for LLMs
- Continued label placement and auto-viewport refinements driven by benchmark failure modes

### 3. AI Tooling & Ecosystem Integrations
- Larger public prompt-to-DSL LLM evaluation suites with reproducible scoring
- Additional editor/static-site recipes and optional native/headless rasterization tooling if demand warrants it
