# figra

### Mermaid for Math & STEM

> **An open-source, AI-native diagram language and Rust/WASM engine that turns declarative text into interactive, verifiable 2D and 3D scientific diagrams.**

[GitHub Repository](https://github.com/dongyu-will/figra) · [Live Playground](https://dongyu-will.github.io/figra/) · [Releases (v0.3.0)](https://github.com/dongyu-will/figra/releases/tag/v0.3.0) · [AI DSL Spec](https://github.com/dongyu-will/figra/blob/main/docs/AI_DSL_SPEC.md) · [Integrations](https://github.com/dongyu-will/figra/blob/main/docs/INTEGRATIONS.md)

## Install (v0.3.0 Public Preview)

Install the verified **v0.3.0** release tarball directly from [GitHub Releases](https://github.com/dongyu-will/figra/releases/tag/v0.3.0):

```bash
npm install https://github.com/dongyu-will/figra/releases/download/v0.3.0/figra-0.3.0.tgz
```

Or download with GitHub CLI and install locally:

```bash
gh release download v0.3.0 -R dongyu-will/figra -p 'figra-0.3.0.tgz' && npm install ./figra-0.3.0.tgz
```

> [!NOTE]
> `npm install figra` and CDN imports (such as `https://esm.sh/figra`) will become active once `figra` is published to the npmjs.com registry. Until then, install from the verified GitHub Release tarball above.

## Zero-Config Usage (`<figra-diagram>`)

`figra` automatically locates its bundled `wasm/figra.wasm` via `import.meta.url` in modern bundlers (Vite, Astro, VitePress, Webpack) with zero manual WASM file copying required.

```ts
import 'katex/dist/katex.min.css';
import { registerFigraElement } from 'figra';

registerFigraElement();
```

```html
<figra-diagram
  dsl="size 540 360&#10;range auto&#10;axes grid=true x=&quot;x&quot; y=&quot;y&quot; origin=&quot;O&quot;&#10;f(x) = e^{-x}\sin x on 0..3*pi, color=primary_curve, label=&quot;y=e^{-x}\\sin x&quot;"
  theme="auto"
  responsive
  lightbox
  scroll-guard
></figra-diagram>
```

### Element Attributes & Methods

- **Attributes**: `dsl`, `scene`, `theme="light|dark|auto"`, `width`, `height`, `wasm-url`, `interactive`, `label-draggable`, `pan-zoom-enabled`, `responsive`, `lightbox`, `scroll-guard`, `transparent`, `labels="all|axes|none"`, `step`, `highlight`, `step-controls="auto|true|false"`, `click-highlight`.
- **Methods**: `exportSvg(opts?)`, `exportPng(opts?)`, `setParam(id, value)`, `setStep(step)`, `setHighlightedNodes(ids)`, `setNodeVisible(id, visible)`, `resetVisibility()`, `getTeachingState()`.
- **Runtime config**: Use `configureFigraRuntime({ wasmUrl })` or `configureFigraRuntime({ wasmSource })` if you self-host `figra.wasm` at a custom path or load raw WASM bytes manually.

## Markdown Integration (`figra/markdown`)

Exports `markdownItFigra`, `remarkFigra`, `renderFigraBlockHtml`, `detectStreamingFigraFence`, and `hydrateFigraMarkdown`. See the [Integrations Guide](https://github.com/dongyu-will/figra/blob/main/docs/INTEGRATIONS.md) for VitePress, Astro, and streaming AI Markdown recipes.

## License

Dual-licensed under MIT or Apache-2.0.
