# figra

> **AI-native declarative math & STEM scientific diagram language & pure Rust/WASM engine — *"Mermaid for Math & STEM"*.**

[GitHub Repository](https://github.com/dongyu-will/figra) · [Live Playground](https://dongyu-will.github.io/figra/) · [AI DSL Spec](https://github.com/dongyu-will/figra/blob/main/docs/AI_DSL_SPEC.md) · [Integrations](https://github.com/dongyu-will/figra/blob/main/docs/INTEGRATIONS.md)

## Install

```bash
npm install figra
```

## Zero-Config Usage (`<figra-diagram>`)

`figra` automatically locates its bundled `wasm/figra.wasm` via `import.meta.url` in modern bundlers (Vite, Astro, VitePress, Webpack) and CDNs—no manual WASM file copying required.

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

## CDN / No-Build HTML

```html
<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.21/dist/katex.min.css" />
<script type="module">
  import { registerFigraElement } from 'https://esm.sh/figra';
  registerFigraElement();
</script>

<figra-diagram
  dsl="size 540 360
range auto
axes grid=true x=&quot;x&quot; y=&quot;y&quot; origin=&quot;O&quot;
f(x) = x^2 on -2..2, color=primary_curve, label=&quot;y=x^2&quot;"
  theme="auto"
  lightbox
></figra-diagram>
```

## Markdown Integration (`figra/markdown`)

Exports `markdownItFigra`, `remarkFigra`, `renderFigraBlockHtml`, `detectStreamingFigraFence`, and `hydrateFigraMarkdown`. See the [Integrations Guide](https://github.com/dongyu-will/figra/blob/main/docs/INTEGRATIONS.md) for VitePress, Astro, and streaming AI Markdown recipes.

## License

Dual-licensed under MIT or Apache-2.0.
