# Obsidian Figra Plugin (`obsidian-figra`)

Renders ```` ```figra ```` fenced code blocks in Obsidian Reading View & Live Preview using the offline `figra_wasm_slim.wasm` Rust/WASM kernel.

## Build From Repo Root

```bash
# 1. Build the figra Web SDK and slim WASM binary
pnpm --dir web build:wasm:slim && pnpm --dir web build:lib

# 2. Typecheck & bundle the Obsidian plugin
pnpm --dir web exec tsc -p ../integrations/obsidian-figra/tsconfig.json --noEmit
pnpm --dir web exec vite build -c ../integrations/obsidian-figra/vite.config.ts
```

Copy `integrations/obsidian-figra/dist/{main.js,manifest.json,styles.css,figra_wasm_slim.wasm}` into `<YourVault>/.obsidian/plugins/figra-math-diagrams/` and enable **Figra Math Diagrams** in Obsidian Community Plugins.
