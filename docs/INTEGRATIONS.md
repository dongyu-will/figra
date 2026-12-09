# Figra Ecosystem Integrations

Complete recipes for embedding ```` ```figra ```` math diagrams across static site generators, SolidJS 2.0 apps, Obsidian, and AI agents.

---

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
import { configureFigraRuntime, registerFigraElement } from 'figra';

if (typeof window !== 'undefined') {
  configureFigraRuntime({ wasmUrl: '/figra_wasm_slim.wasm' });
  registerFigraElement();
}

export default DefaultTheme;
```

Copy `node_modules/figra/wasm/figra_wasm_slim.wasm` into `docs/public/figra_wasm_slim.wasm`.

---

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
import { configureFigraRuntime, registerFigraElement } from 'figra';

configureFigraRuntime({ wasmUrl: '/figra_wasm_slim.wasm' });
registerFigraElement();
```

### Option B: Zero-JS Build-Time Static SVG

Use `figra-cli render` during build/content generation:

```bash
cargo run -p figra-cli -- render diagram.figra -o public/diagrams/area.svg --theme light --strict
```

---

## 3. SolidJS 2.0 (`figra/solid`, Reference Pattern for `daguan-2.0`)

`figra/solid` separates `createEffect` compute/apply phases and returns cleanup from `onSettled` to satisfy SolidJS 2.0 reactivity diagnostics (with automatic Solid 1.x fallback):

```tsx
import 'katex/dist/katex.min.css';
import { FigraDiagram } from 'figra/solid';

export function MathFigure(props: { dsl: string; streaming?: boolean }) {
  return (
    <FigraDiagram
      dsl={props.dsl}
      theme="auto"
      responsive
      lightbox
      scrollGuard
      wasmUrl="/figra_wasm_slim.wasm"
    />
  );
}
```

For streaming AI Markdown replies, pair `markdownItFigra(md, { isStreaming: () => isStreaming(), theme: 'auto' })` with `hydrateFigraMarkdown(containerEl)` after DOM updates.

---

## 4. Obsidian (`integrations/obsidian-figra`)

See [`integrations/obsidian-figra/README.md`](../integrations/obsidian-figra/README.md). The plugin loads `figra_wasm_slim.wasm` directly from local vault binary storage via `configureFigraRuntime({ wasmSource })` with zero network access.

---

## 5. AI Agents: `figra-mcp` + Agent Skill

Build the pure Rust stdio MCP server:

```bash
cargo build --release -p figra-mcp
```

Register in your MCP client config:

```json
{
  "mcpServers": {
    "figra": {
      "command": "/path/to/figra/target/release/figra-mcp"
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
