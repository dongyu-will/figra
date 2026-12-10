# Figra

### Mermaid for Math & STEM

`Open Source (MIT / Apache-2.0)` · `Rust / WASM` · `AI-native` · `Interactive 2D / 3D`

> **An open-source, AI-native diagram language and Rust/WASM engine that turns declarative text into interactive, verifiable 2D and 3D scientific diagrams.**
>
> *Write less. Visualize more.*

[**Live Playground**](https://dongyu-will.github.io/figra/) · [**Releases (v0.3.0)**](https://github.com/dongyu-will/figra/releases/tag/v0.3.0) · [中文文档](./README.zh-CN.md) · [DSL Spec](./docs/AI_DSL_SPEC.md) · [Integrations](./docs/INTEGRATIONS.md) · [Benchmarks](./benchmarks/README.md) · [`llms.txt`](./llms.txt)

---

## Showcase

<table>
  <tr>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/damped-sine-dark.svg" />
        <img src="./docs/assets/damped-sine-light.svg" alt="2D Calculus: Damped sine integral areas" />
      </picture>
      <br /><sub><b>2D Calculus</b> · Signed areas &amp; auto range</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/paraboloid-proj-dark.svg" />
        <img src="./docs/assets/paraboloid-proj-light.svg" alt="3D Surface and xy projection" />
      </picture>
      <br /><sub><b>3D Surface &amp; Projection</b> · Auto camera</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/step-teaching-dark.svg" />
        <img src="./docs/assets/step-teaching-light.svg" alt="Step-by-step derivative, tangent, and integral construction" />
      </picture>
      <br /><sub><b>Step-by-Step Teaching</b> · Progressive construction</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/inclined-plane-fbd-dark.svg" />
        <img src="./docs/assets/inclined-plane-fbd-light.svg" alt="Physics mechanics inclined plane free-body diagram" />
      </picture>
      <br /><sub><b>Physics · Mechanics</b> · Parametric free-body diagram</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/am-modulation-dark.svg" />
        <img src="./docs/assets/am-modulation-light.svg" alt="Signal processing AM carrier and modulation envelope" />
      </picture>
      <br /><sub><b>Signal Processing</b> · AM carrier &amp; envelope</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/experimental-fit-dark.svg" />
        <img src="./docs/assets/experimental-fit-light.svg" alt="Experimental decay fit with error bars" />
      </picture>
      <br /><sub><b>Experimental Data</b> · Decay fit &amp; error bars</sub>
    </td>
  </tr>
</table>

*All six showcase diagrams above are rendered directly from Figra DSL via `figra-cli render --strict`.*

---

## Why Figra?

AI models can write code far more reliably than they can draw accurate math pixels—yet traditional plotting tools force a bad trade-off between static bitmaps, heavy Python runtimes, verbose LaTeX macros, or closed GUI apps.

**Figra makes math and scientific diagrams behave like code: easy to write, generate, verify, edit, and interact with.**

| Capability | What Figra Does |
| --- | --- |
| **Authoring** | Concise declarative text (` ```figra `) instead of manual dragging or boilerplate plotting code |
| **AI Generation** | LLM-tolerant DSL (`x**2`, `|x|`, `π`, `\frac`, implicit multiplication) with `range auto` and `camera auto` |
| **Quality Gate** | Automatic label placement and a deterministic 8-check quality audit with `self_correction_prompt` |
| **Math Evaluation** | Real symbolic expressions, derivatives, integrals, intersections, and geometric constraints |
| **Interactivity** | Live 2D pan/zoom, 3D orbit, parameter sliders, draggable points, and step-by-step teaching |
| **Embedding** | Framework-agnostic `<figra-diagram>` Web Component, Markdown plugins, and headless SVG |
| **Deployment** | Runs 100% locally in the browser via Rust/WASM—no backend server required |

| Tool | Declarative Text | Browser Interactive (2D/3D) | AI-Friendly & Verifiable | Math & STEM Primitives |
| --- | --- | --- | --- | --- |
| **Mermaid** | Yes | Flowcharts / UML | Yes | No |
| **TikZ / Asymptote** | Verbose | Static PDF / SVG | Fragile for LLMs | High |
| **Desmos / GeoGebra** | Closed GUI / JSON | Yes | No open audit loop | High |
| **Matplotlib** | Python code | Static bitmap | Requires Python runtime | General |
| **Figra** | **Compact DSL** | **Yes (Rust / WASM)** | **Compiler + 8-check QA** | **Calculus, Geometry, Physics, 3D, Signals** |

---

## 30-Second Quick Start

Describe curves, shaded regions, or 3D surfaces in a few lines—and let Figra infer bounds, camera framing, and non-overlapping KaTeX labels automatically:

```figra
size 540 360
range x 0..3*pi y auto
axes grid=true x="x" y="y" origin="O"

f(x) = e^{-x}\sin x on 0..3*pi, color=primary_curve, label="y=e^{-x}\\sin x", param=1.1
area A1 between f and 0 on 0..pi, fill=shaded_fill, fill_opacity=0.28
area A2 between 0 and f on pi..2*pi, fill=accent, fill_opacity=0.28
area A3 between f and 0 on 2*pi..3*pi, fill=shaded_fill, fill_opacity=0.28
```

3D surfaces, projections, and STEM schematics are just as compact:

```figra
size 540 380
camera auto yaw=-52 pitch=25 proj=persp(10) axes=true axis_len=2.2

surface3d par: z = x^2 + y^2 on -1.2..1.2, grid=12x12, color=primary_curve, fill=primary_curve, fill_opacity=0.16, label="z=x^2+y^2"
projection3d Dxy of par onto xy, coord=0, drops=4, color=secondary_curve, fill=shaded_fill, fill_opacity=0.24, label="D_{xy}"
```

Try editing these live—along with physics, optics, signals, ML, and step-by-step teaching examples—in the [**Live Playground**](https://dongyu-will.github.io/figra/).

---

## Core Capabilities

- **Declarative & AI-Ready**: Compact line-oriented DSL that normalizes common math notation, infers viewports (`range auto` / `camera auto`), and keeps labels opt-in with real KaTeX sizing and 8-direction collision avoidance.
- **Interactive 2D / 3D & Step-by-Step Teaching**: Parameter sliders (`param`), draggable constrained points, 2D pan/zoom, 3D camera orbit, click-to-highlight, and progressive `step` playback—all powered by one engine.
- **Deterministic Verification & AI Self-Correction**: Compiles with multi-error diagnostics and spelling `suggestions`, then runs an 8-check geometry and label quality audit to return structured `self_correction_prompt` feedback for LLM retry loops.
- **Embed Anywhere with Zero Backend**: Runs entirely client-side in WASM for web apps and Markdown sites, or headlessly via CLI/MCP to emit theme-aware standalone SVGs.

---

## Installation & Ecosystem

### Web SDK (`<figra-diagram>` & `figra/markdown`)

Install the verified **v0.3.0** release package directly from [GitHub Releases](https://github.com/dongyu-will/figra/releases/tag/v0.3.0):

```bash
npm install https://github.com/dongyu-will/figra/releases/download/v0.3.0/figra-0.3.0.tgz
```

> [!NOTE]
> `npm install figra` and CDN shortcuts (`esm.sh/figra`) will become active once `figra` is published to the npmjs.com registry. Until then, use the GitHub Release tarball above.

Register the `<figra-diagram>` Custom Element with zero manual WASM copying:

```ts
import 'katex/dist/katex.min.css';
import { registerFigraElement } from 'figra';

registerFigraElement();
```

```html
<figra-diagram
  dsl="range auto&#10;axes xy&#10;f(x) = x^2 on -2..2, color=primary_curve, label=&quot;y=x^2&quot;"
  theme="auto"
  responsive
  lightbox
  scroll-guard
></figra-diagram>
```

See [`packages/figra/README.md`](./packages/figra/README.md) for the full SDK API (`exportSvg`, `exportPng`, `setStep`, `setHighlightedNodes`, runtime configuration).

### Ecosystem Integrations

- **Markdown & Static Sites (`figra/markdown`)**: `markdownItFigra`, `remarkFigra`, and streaming AI Markdown hydration for VitePress, Astro, React, Vue, and Svelte — see [`docs/INTEGRATIONS.md`](./docs/INTEGRATIONS.md).
- **Prebuilt CLI & MCP Binaries**: Download `figra-cli` (batch audit, semantic eval, headless SVG render) and `figra-mcp` (stdio MCP server for AI agents) for Linux, macOS, and Windows from [GitHub Releases (v0.3.0)](https://github.com/dongyu-will/figra/releases/tag/v0.3.0).
- **AI Agent Tooling**: Compact LLM cheat sheet in [`llms.txt`](./llms.txt), full syntax reference in [`docs/AI_DSL_SPEC.md`](./docs/AI_DSL_SPEC.md), and official compile-audit-retry workflow in [`skills/figra/SKILL.md`](./skills/figra/SKILL.md).
- **Obsidian Plugin**: Offline vault rendering for ```` ```figra ```` blocks in [`integrations/obsidian-figra/README.md`](./integrations/obsidian-figra/README.md).

---

## Performance & Reliability

Verified **v0.3.0** metrics (full reproduction steps in [`benchmarks/README.md`](./benchmarks/README.md)):

- **Sub-2 ms CLI Audit & Render**: Measured across **64 scenes × 5 runs** (Apple M5 release CLI): `figra-cli audit` averages **1.63 ms** (**1.88 ms** P95); `figra-cli render` averages **1.72 ms** (**2.09 ms** P95).
- **38/38 Semantic Reference Assertions Passing**: Covering `math_suite_16` (16), `geometry_teaching_10` (10), and `stem_12` (12) numerical & geometric checks.
- **Single Self-Contained WASM Runtime**: `~483 KiB` gzipped (`wasm-release`), verified end-to-end across **Chromium, WebKit, and Firefox**.

---

## License & Contributing

Figra is dual-licensed under either of:

- **MIT License** ([`LICENSE-MIT`](./LICENSE-MIT))
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](./LICENSE-APACHE))

at your option.

### Local Development

```bash
./scripts/check.sh   # Full Rust + WASM + SDK + Playground + Obsidian + knip gate
pnpm dev             # Start local Playground & benchmark gallery
pnpm test:e2e        # Run 3-browser Playwright E2E & renderer parity suite
```

Maintainer & contributor reference docs: [`CONTRIBUTING.md`](./CONTRIBUTING.md) · [`CHANGELOG.md`](./CHANGELOG.md) · [`ROADMAP.md`](./ROADMAP.md) · [`SECURITY.md`](./SECURITY.md) · [`RELEASING.md`](./RELEASING.md) · [`docs/PROTOCOL.md`](./docs/PROTOCOL.md) · [`docs/SAFETY_LIMITS.md`](./docs/SAFETY_LIMITS.md) · [`PRODUCT.md`](./PRODUCT.md) · [`AGENTS.md`](./AGENTS.md) · [`DESIGN.md`](./DESIGN.md).
