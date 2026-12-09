# Figra for agents

Pure Rust math diagram kernel + Web WASM `<figra-diagram>` SDK (distributed as a single multi-entry npm package `figra`, with `daguan-2.0` SolidJS 2.0 + Markdown as flagship reference host). Never confuse the pure Rust kernel with a LaTeX engine or GUI toolkit, and never leak review workbench or demo code into the production SDK entry.

## Three rules

1. **One-way crate dependency isolation**: `figra-scene`, `figra-expr`, `figra-core`, `figra-dsl`, and `figra-svg` carry `#![forbid(unsafe_code)]` and must remain free of LaTeX layout engines and GUI/DOM frameworks. `figra-wasm`, `figra-svg`, `figra-cli`, and `figra-mcp` sit downstream as thin FFI/SVG/CLI/MCP adapters over `Scene` / `SceneSession` / `DisplayList`.
2. **Single source of truth for Scene expressions & IR desugaring**: Register every `NodeKind` expression field in [`crates/figra-scene/src/visit.rs`](crates/figra-scene/src/visit.rs) (`SceneNode::visit_exprs`, `Scene::visit_axes_exprs`), node references in [`crates/figra-scene/src/node.rs`](crates/figra-scene/src/node.rs) (`SceneNode::explicit_node_refs`), and invariants in [`crates/figra-scene/src/validate.rs`](crates/figra-scene/src/validate.rs). `figra-core/src/dag.rs` and `figra-dsl/src/parser/mod.rs` both traverse via `visit_exprs`. Desugar DSL convenience syntax (`slice`, `polar_slice`, `vector`, `vector3d`) in [`crates/figra-dsl/src/parser/stmt_2d.rs`](crates/figra-dsl/src/parser/stmt_2d.rs) and [`crates/figra-dsl/src/parser/stmt_3d.rs`](crates/figra-dsl/src/parser/stmt_3d.rs) into unified `NodeKind` (`AreaBetween`, `PolarArea`, `Segment`, `Segment3d`).
3. **Strict Web 3-layer boundary**: [`web/src/index.ts`](web/src/index.ts), [`web/src/markdown.ts`](web/src/markdown.ts), [`web/src/solid.ts`](web/src/solid.ts), and [`web/src/wasm.ts`](web/src/wasm.ts) export only runtime SDK modules under [`web/src/sdk/`](web/src/sdk/). `sdk/*` must never import from `workbench/` or `demo/`. Keep review workbench tooling in [`web/src/workbench/`](web/src/workbench/) and local gallery/DSL studio code in [`web/src/demo/`](web/src/demo/).

## Workspace & Module Map

| Layer | Canonical Path | Responsibility |
| --- | --- | --- |
| Scene IR & Schema | `crates/figra-scene/src/{node,visit,validate,style,axes,camera3d}.rs` | `Scene`, 34 `NodeKind` variants, single-source expression/ref traversal, structural validation |
| Math Expression Engine | `crates/figra-expr/src/{normalize,parser,eval,calculus,sampler,implicit,region}.rs` | LLM-tolerant math normalization, AST eval/derivatives/integrals, asymptote-safe curve sampling |
| Core Layout & Audit | `crates/figra-core/src/{dag,viewport,auto_viewport,placement,quality,display,scene3d}.rs`, `crates/figra-core/src/session/{mod,eval_2d,eval_3d,axes,emit_2d,emit_3d}.rs` | Topological DAG solve, `LabelMeasurer` trait + 8-dir placement, `DisplayList`, `HitIndex`, `QualityReport` |
| DSL Compiler | `crates/figra-dsl/src/{lib,error}.rs`, `crates/figra-dsl/src/parser/{mod,tokens,attrs,directives,stmt_2d,stmt_3d}.rs` | Line-level DSL parser, syntax desugaring, multi-error diagnostics + edit-distance suggestions |
| WASM FFI Adapter | `crates/figra-wasm/src/lib.rs`, `crates/figra-wasm/Cargo.toml` | Session handle FFI; features `default = ["dsl", "audit"]`, slim (`--no-default-features --features dsl`), runtime (`--no-default-features`) |
| Headless SVG Renderer | `crates/figra-svg/src/{lib,palette,latex}.rs` | Pure Rust `#![forbid(unsafe_code)]` `DisplayList` / `Scene` → SVG renderer (light/dark, hatch/dots patterns, Unicode/LaTeX labels) |
| Headless CLI | `crates/figra-cli/src/{lib,main}.rs` | `figra-cli audit` / `eval` / `render` batch verification, SVG output & `self_correction_prompt` generation |
| Stdio MCP Server | `crates/figra-mcp/src/{lib,main}.rs` | Pure Rust JSON-RPC 2.0 stdio MCP server (`figra_compile`, `figra_audit`, `figra_render_svg`, `figra_dsl_spec`) |
| Web & Integrations | `web/src/{index,markdown,solid,wasm}.ts`, `web/src/{sdk/,workbench/,demo/}`, `integrations/obsidian-figra/` | Multi-entry `<figra-diagram>` SDK (`sdk/`), batch review workbench (`workbench/`), Playground (`demo/`), Obsidian plugin |

## Project Docs (Read On Demand)

- [`PRODUCT.md`](PRODUCT.md) — Read before changing product positioning, `daguan-2.0` target scope, V1/V2 milestones, or non-goals.
- [`DESIGN.md`](DESIGN.md) — Read before modifying semantic `ColorRole` tokens, Canvas/KaTeX overlay surfaces, layout/z-index, or visual quality floors.
- [`docs/AI_DSL_SPEC.md`](docs/AI_DSL_SPEC.md) — Compact LLM DSL syntax, auto-viewport conventions, and diagram decision rules.

## Engineering & Testing Discipline

- **Explicit Boundaries & Validation**: Model geometry/style states with Rust enums and validate all external Scene/DSL inputs once at the boundary (reject dangling node refs, dependency cycles, typos, and `NaN` coordinates with structured `SceneError` / `DslCompileReport` diagnostics instead of silent fallbacks).
- **Web Unused Code Gate**: Run `pnpm --dir web audit:unused` (`knip`, configured in [`web/knip.json`](web/knip.json)) to forbid orphaned files, dead exports, and unused dependencies. Export symbols from files only when imported externally or part of the library entrypoints (`web/src/{index,markdown,solid,wasm}.ts`) / [`web/src/workbench/index.ts`](web/src/workbench/index.ts).
- **Zero-Regression Benchmark & Fixture Floors**: All 26 items in [`fixtures/benchmark/calculus_26.jsonl`](fixtures/benchmark/calculus_26.jsonl), all 16 items in [`fixtures/benchmark/math_suite_16.jsonl`](fixtures/benchmark/math_suite_16.jsonl), and all JSON fixtures under `fixtures/{golden,calculus,interactive,subjects}/` must compile and pass quality audit with zero `fail` statuses.
- **Anti-Bloat**: Keep plans in Issues/PRs rather than scratch docs; delete dead code and stale fixtures immediately; update docs only when architecture invariants or commands change.
- **Collaboration**: Communicate in concise Chinese with clickable file links and state only verified tool outputs.

## Verification & Local Dev Workflow

- **Unified Full Gate**: `./scripts/check.sh` (runs `cargo fmt --check`, workspace clippy/`-D warnings` check, `figra-wasm` default + slim + runtime feature checks/tests, full `cargo test --workspace`, and `pnpm --dir web check` including `tsc`, `knip`, WASM + slim WASM builds, library build, demo build, and `node --test`).
- **Headless Benchmark Audit**: `cargo run -p figra-cli -- eval fixtures/benchmark/calculus_26.jsonl --strict`
- **Web Dev & Slim WASM Build**: `pnpm --dir web dev` (preview at `web/index.html`) · `pnpm --dir web build:wasm:slim` (builds `web/public/figra_wasm_slim.wasm`).
