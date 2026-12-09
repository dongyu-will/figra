# Obsidian Figra Plugin (`obsidian-figra`)

Renders ```` ```figra ```` fenced code blocks in Obsidian Reading View & Live Preview using the offline `figra.wasm` Rust/WASM kernel.

## Build From Repo Root

```bash
# 1. Build WASM and the figra Web SDK (builds WASM + JS SDK once)
pnpm build:sdk

# 2. Build & typecheck the Obsidian plugin
pnpm build:obsidian && pnpm typecheck
```

Copy `integrations/obsidian-figra/dist/{main.js,manifest.json,styles.css,figra.wasm}` into `<YourVault>/.obsidian/plugins/figra-math-diagrams/` and enable **Figra Math Diagrams** in Obsidian Community Plugins.
