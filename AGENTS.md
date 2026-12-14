# Figra for agents

Pure Rust math & STEM scientific diagram kernel + Web WASM `<figra-diagram>` SDK (distributed as the npm package `figra`). Never confuse the pure Rust kernel with a LaTeX engine or GUI toolkit, and never leak Playground or app code into `packages/figra/`.

## Three rules

1. **One-way crate dependency isolation**: `figra-scene`, `figra-expr`, `figra-core`, `figra-dsl`, and `figra-svg` carry `#![forbid(unsafe_code)]` and must remain free of LaTeX layout engines and GUI/DOM frameworks. `figra-wasm`, `figra-svg`, `figra-cli`, `figra-mcp`, and `figra-abi` sit downstream as thin FFI/SVG/CLI/MCP/ABI adapters over `Scene` / `SceneSession` / `DisplayList` (with `figra-abi` being the only crate allowed to depend on RaTeX for combined math+diagram ABI bundles).
2. **Single source of truth for Scene expressions & IR desugaring**: Register every `NodeKind` expression field in [`crates/figra-scene/src/visit.rs`](crates/figra-scene/src/visit.rs) (`SceneNode::visit_exprs`, `Scene::visit_axes_exprs`), node references in [`crates/figra-scene/src/node.rs`](crates/figra-scene/src/node.rs) (`SceneNode::explicit_node_refs`), and invariants in [`crates/figra-scene/src/validate.rs`](crates/figra-scene/src/validate.rs). `figra-core/src/dag.rs` and `figra-dsl/src/parser/mod.rs` both traverse via `visit_exprs`. Desugar DSL convenience syntax (`slice`, `polar_slice`, `vector`, `vector3d`) in [`crates/figra-dsl/src/parser/stmt_2d.rs`](crates/figra-dsl/src/parser/stmt_2d.rs) and [`crates/figra-dsl/src/parser/stmt_3d.rs`](crates/figra-dsl/src/parser/stmt_3d.rs) into unified `NodeKind` (`AreaBetween`, `PolarArea`, `Segment`, `Segment3d`).
3. **Strict workspace package separation**: [`packages/figra`](packages/figra) publishes only the runtime SDK (`src/index.ts`, `src/markdown.ts`, and `wasm/figra.wasm`) with zero app dependencies. [`apps/playground`](apps/playground) and [`integrations/obsidian-figra`](integrations/obsidian-figra) consume `figra` as downstream `workspace:*` packages.

## Workspace & Module Map

| Layer | Canonical Path | Responsibility |
| --- | --- | --- |
| Scene IR & Schema | `crates/figra-scene/src/{node,visit,validate,style,axes,camera3d}.rs` | `Scene`, 41 `NodeKind` variants, single-source expression/ref traversal, structural validation |
| Math Expression Engine | `crates/figra-expr/src/{normalize,parser,eval,calculus,sampler,implicit,ode,spline,region}.rs` | LLM-tolerant math normalization, AST eval/derivatives/integrals, asymptote-safe curve sampling, RK4 ODE & splines |
| Core Layout & Audit | `crates/figra-core/src/{dag,viewport,auto_viewport,placement,quality,display,scene3d}.rs`, `crates/figra-core/src/session/{mod,eval_2d,eval_3d,axes,emit_2d,emit_3d}.rs` | Topological DAG solve, `LabelMeasurer` trait + 8-dir placement, `DisplayList`, `HitIndex`, `QualityReport` |
| DSL Compiler | `crates/figra-dsl/src/{lib,error}.rs`, `crates/figra-dsl/src/parser/{mod,tokens,attrs,directives,domain,geometry_aux,stmt_2d,stmt_3d}.rs` | Line-level DSL parser, syntax & STEM/geometry auxiliary-line desugaring, multi-error diagnostics + edit-distance suggestions |
| WASM FFI Adapter | `crates/figra-wasm/src/lib.rs`, `crates/figra-wasm/Cargo.toml` | Session handle + DSL compile/audit FFI producing `packages/figra/wasm/figra.wasm` |
| Headless SVG Renderer | `crates/figra-svg/src/{lib,palette,latex}.rs` | Pure Rust `#![forbid(unsafe_code)]` `DisplayList` / `Scene` → SVG renderer (light/dark, hatch/dots patterns, Unicode/LaTeX labels) |
| Headless CLI | `crates/figra-cli/src/{lib,main}.rs` | `figra-cli audit` / `eval` / `render` batch verification, SVG output & `self_correction_prompt` generation |
| Stdio MCP Server | `crates/figra-mcp/src/{lib,main}.rs` | Pure Rust JSON-RPC 2.0 stdio MCP server (`figra_compile`, `figra_audit`, `figra_render_svg`, `figra_dsl_spec`) |
| Unified Math/Diagram ABI | `crates/figra-abi/src/{lib,wasm_abi}.rs`, `crates/figra-abi/Cargo.toml` | Pure Rust & `wasm32` JSON ABI combining Figra diagrams/sessions with RaTeX math typesetting |
| Web SDK & Apps | `packages/figra/`, `apps/playground/`, `integrations/obsidian-figra/` | `figra` npm SDK (`src/index.ts`, `src/markdown.ts`), Playground & Gallery (`apps/playground`), Obsidian plugin |

## Project Docs (Read On Demand)

- [`PRODUCT.md`](PRODUCT.md) — Read before changing product positioning or core capability scope.
- [`DESIGN.md`](DESIGN.md) — Read before modifying semantic `ColorRole` tokens, Canvas/KaTeX overlay surfaces, layout/z-index, or visual quality floors.
- [`docs/AI_DSL_SPEC.md`](docs/AI_DSL_SPEC.md) — Compact LLM DSL syntax, auto-viewport conventions, and diagram decision rules.

## Engineering & Testing Discipline

- **Explicit Boundaries & Validation**: Model geometry/style states with Rust enums and validate all external Scene/DSL inputs once at the boundary (reject dangling node refs, dependency cycles, typos, and `NaN` coordinates with structured `SceneError` / `DslCompileReport` diagnostics instead of silent fallbacks).
- **JS/TS Unused Code Gate**: Run `pnpm audit:unused` (`knip`, configured in [`knip.json`](knip.json)) to forbid orphaned files, dead exports, and unused dependencies across `packages/figra`, `apps/playground`, and `integrations/obsidian-figra`.
- **Zero-Regression Benchmark & Fixture Floors**: All 26 items in [`fixtures/benchmark/calculus_26.jsonl`](fixtures/benchmark/calculus_26.jsonl), all 16 items in [`fixtures/benchmark/math_suite_16.jsonl`](fixtures/benchmark/math_suite_16.jsonl), all 10 items in [`fixtures/benchmark/geometry_teaching_10.jsonl`](fixtures/benchmark/geometry_teaching_10.jsonl), all 8 items in [`fixtures/benchmark/stem_showcase_8.jsonl`](fixtures/benchmark/stem_showcase_8.jsonl), all 4 items in [`fixtures/benchmark/stem_v03_4.jsonl`](fixtures/benchmark/stem_v03_4.jsonl), all 12 items in [`fixtures/benchmark/disciplines_12.jsonl`](fixtures/benchmark/disciplines_12.jsonl), all 12 items in [`fixtures/benchmark/high_school_12.jsonl`](fixtures/benchmark/high_school_12.jsonl), and all JSON fixtures under `fixtures/{golden,calculus,interactive,subjects}/` must compile and pass quality audit with zero `fail` statuses.
- **Anti-Bloat**: Keep plans in Issues/PRs rather than scratch docs; delete dead code and stale fixtures immediately; update docs only when architecture invariants or commands change.

## Verification & Local Dev Workflow

- **Unified Full Gate**: `./scripts/check.sh` (runs `cargo fmt --check`, workspace + `figra-abi` `wasm32` clippy/`-D warnings` check, full `cargo test --workspace`, and `pnpm check` covering WASM, SDK, Playground, Obsidian plugin, `tsc`, `knip`, and `node --test`).
- **Headless Benchmark Audit**: `cargo run -p figra-cli -- eval fixtures/benchmark/calculus_26.jsonl --strict`
- **Playground & WASM Build**: `pnpm dev` (builds SDK + serves `apps/playground` at `apps/playground/index.html`) · `pnpm build:wasm` (builds `packages/figra/wasm/figra.wasm`).
