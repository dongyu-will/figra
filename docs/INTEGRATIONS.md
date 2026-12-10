# Figra Ecosystem Integrations

Complete recipes for embedding ```` ```figra ```` math & STEM diagrams across static site generators, web frameworks, Obsidian, and AI agents.

## 0. Installation

Install the verified **v0.3.0** Web SDK tarball directly from [GitHub Releases](https://github.com/dongyu-will/figra/releases/tag/v0.3.0):

```bash
npm install https://github.com/dongyu-will/figra/releases/download/v0.3.0/figra-0.3.0.tgz
```

> [!NOTE]
> `npm install figra` from the npmjs.com registry will be enabled after npm publication completes; use the GitHub Release tarball above in the meantime.

For headless SVG generation or AI agent tooling, download prebuilt `figra-cli` and `figra-mcp` binaries for Linux, macOS, or Windows from [GitHub Releases (v0.3.0)](https://github.com/dongyu-will/figra/releases/tag/v0.3.0).

## 1. VitePress (`figra/markdown`)

```ts
// .vitepress/config.ts
import { defineConfig } from 'vitepress';
import { markdownItFigra } from 'figra/markdown';

export default defineConfig({
  markdown: {
    config(md) {
      markdownItFigra(md, {
        theme: 'auto',
        lightbox: true,
        scrollGuard: true,
      });
    },
  },
});
```

Register `<figra-diagram>` once on the client (and import KaTeX CSS):

```ts
// .vitepress/theme/index.ts
import DefaultTheme from 'vitepress/theme';
import 'katex/dist/katex.min.css';
import { registerFigraElement } from 'figra';

if (typeof window !== 'undefined') {
  registerFigraElement();
}

export default DefaultTheme;
```

VitePress automatically bundles `figra.wasm` from the `figra` package via `import.meta.url` (use `configureFigraRuntime({ wasmUrl: '/custom/figra.wasm' })` only if you self-host it at a custom path).

## 2. Astro (`remarkFigra` + Client or Headless SVG)

### Option A: Interactive `<figra-diagram>` via `remark-rehype`

```ts
// astro.config.mjs
import { defineConfig } from 'astro/config';
import { remarkFigra } from 'figra/markdown';

export default defineConfig({
  markdown: {
    remarkPlugins: [[remarkFigra, { mode: 'hast', theme: 'auto', lightbox: true }]],
  },
});
```

In your base layout `<script>`:

```ts
import 'katex/dist/katex.min.css';
import { registerFigraElement } from 'figra';

registerFigraElement();
```

Astro bundles `figra.wasm` automatically from `node_modules/figra/wasm/figra.wasm` (pass `configureFigraRuntime({ wasmUrl })` only to override the URL).

### Option B: Zero-JS Build-Time Static SVG

Use the prebuilt `figra-cli` binary from [GitHub Releases](https://github.com/dongyu-will/figra/releases) (or build locally with `cargo run -p figra-cli --`) during build/content generation:

```bash
figra-cli render diagram.figra -o public/diagrams/area.svg --theme light --strict
```

## 3. Web Frameworks & Streaming Markdown (`<figra-diagram>` + `hydrateFigraMarkdown`)

`<figra-diagram>` is a standard Custom Element, so React, Vue, SolidJS, Svelte, and vanilla apps can render it directly once `registerFigraElement()` runs:

```ts
import 'katex/dist/katex.min.css';
import { registerFigraElement } from 'figra';

registerFigraElement();
```

```html
<figra-diagram
  dsl="f(x) = x^2 on -2..2&#10;range auto"
  theme="auto"
  responsive
  lightbox
  scroll-guard
  step-controls="auto"
  click-highlight
></figra-diagram>
```

For streaming AI Markdown replies, pair `markdownItFigra(md, { isStreaming: () => isStreaming(), theme: 'auto' })` with `hydrateFigraMarkdown(containerEl)` after DOM updates. For step-by-step teaching demos, drive playback declaratively via `step` / `highlight` attributes or imperatively via `el.setStep(n)`, `el.setHighlightedNodes(ids)`, and `el.setNodeVisible(id, visible)`.

## 4. Obsidian (`integrations/obsidian-figra`)

See [`integrations/obsidian-figra/README.md`](../integrations/obsidian-figra/README.md). The plugin loads `figra.wasm` directly from local vault binary storage via `configureFigraRuntime({ wasmSource })` with zero network access.

## 5. AI Agents: `figra-mcp` + Agent Skill

Download prebuilt `figra-cli` and `figra-mcp` binaries from [GitHub Releases](https://github.com/dongyu-will/figra/releases), or build the pure Rust stdio MCP server from source:

```bash
cargo build --release -p figra-mcp
```

Register in your MCP client config:

```json
{
  "mcpServers": {
    "figra": {
      "command": "/path/to/figra-mcp"
    }
  }
}
```

Available MCP tools:
- `figra_dsl_spec` — compact DSL syntax & golden rules (`llms.txt`)
- `figra_compile` — DSL → Scene JSON + diagnostics
- `figra_audit` — compile + evaluation + 8-check `QualityReport` + `self_correction_prompt`
- `figra_render_svg` — standalone SVG rendering (light/dark/transparent, optional `--strict` check)

Install or point coding agents at [`skills/figra/SKILL.md`](../skills/figra/SKILL.md) for the full audit-and-retry workflow.
