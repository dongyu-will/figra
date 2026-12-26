# Changelog

All notable changes to Figra are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

When preparing a release (see [`RELEASING.md`](RELEASING.md)), `pnpm version:sync`
renames `## [Unreleased]` to the target version + date and starts a fresh
`## [Unreleased]` section at the top.

## [Unreleased]

## [0.3.1] - 2026-12-26

### Added

- Open-source governance and release files: `VERSION`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md`, `RELEASING.md`, `ROADMAP.md`, `.github/ISSUE_TEMPLATE/`, and `.github/PULL_REQUEST_TEMPLATE.md`.
- Protocol and boundary documentation (`docs/PROTOCOL.md`, `docs/SAFETY_LIMITS.md`) plus `Cargo.lock` lockfile verification in `.github/workflows/ci.yml`.
- Support for tokenless npm OIDC Trusted Publishing (`vars.NPM_TRUSTED_PUBLISHING`) alongside `secrets.NPM_TOKEN` in `.github/workflows/release.yml` and documented setup steps in `RELEASING.md`.
- Unified version synchronization and check script (`scripts/set-version.mjs`, wired into `pnpm version:sync` / `pnpm version:check` and `.github/workflows/release.yml`).
- Workspace-inherited `crates.io` package metadata (`authors`, `repository`, `homepage`, `documentation`, `keywords`, `categories`, `description`) and unified internal workspace dependencies across `Cargo.toml` and all 9 `crates/*/Cargo.toml` manifests.
- Unified pure Rust and `wasm32` ABI crate (`figra-abi`) combining Figra diagram/session rendering with RaTeX math typesetting, with `wasm32-unknown-unknown` clippy coverage in `scripts/check.sh`.
- Multi-frame `step` overrides (`params`, `range`, `camera`), ODE / contour / spline / inequality-region & geometry auxiliary-line primitives, storyboard directives, and expanded multi-discipline & high-school benchmark suites (`figra-scene`, `figra-expr`, `figra-core`, `figra-dsl`, `figra-cli`).
- Storyboard SVG export (`storyboardFramesToSvg`), extensible DSL/Scene plugin & macro API, and multi-discipline Playground galleries (`packages/figra`, `apps/playground`).
- Session-direct WASM SVG/storyboard exports (`figra_session_export_svg`, `figra_storyboard_push_session_frame`), primitive scalar FFI setters (`set_param_raw`, `set_free_point_raw`, `set_camera3d_raw`), and opt-in `dedupe_math` glyph-table deduplication in `figra-abi`.

### Changed

- Redesigned the Playground UI with an English default locale, bilingual switcher, and curated STEM showcase gallery.
- Polished `README.md`, `README.zh-CN.md`, `AGENTS.md`, and `PRODUCT.md` around the "Mermaid for Math & STEM" positioning.
- Switched installation documentation (`README.md`, `README.zh-CN.md`, `packages/figra/README.md`, `docs/INTEGRATIONS.md`, `ROADMAP.md`) to `npm install figra` following the `figra@0.3.0` npm registry release.
- Migrated `figra-mcp` to `rmcp` + `schemars` with `spawn_blocking` and bounded `Semaphore` concurrency.
- Unified SVG and LaTeX rendering via `figra-svg` across WASM and SDK with linear-time hollow marker mask coalescing.
- End-to-end performance pass: decoupled `audit_render` from `SceneSession::render`, 2D curve sampling cache, 2D screen-space BVH 3D occluder index, 2D uniform `SpatialGrid` for `ObstacleField`, single-pass `DualGrad2` & flat marching-squares workspace, incremental auto-viewport dirty propagation & shared implicit/contour grids, reusable WASM/ABI scratch buffers & zero-clone audit paths, em-unit LRU RaTeX cache, batched `KatexMeasurer`, `rAF` interaction coalescing, and lazy Playground gallery auditing.

### Fixed

- Bundled `llms.txt` inside `crates/figra-mcp/llms.txt` (with a workspace sync test) so `figra-mcp` packages cleanly via `cargo package` for `crates.io` without referencing files outside the crate root.
- Hardened Scene JSON size caps, bounded MCP stdio line reading, and consistent `null`-default handling for all optional `figra_render_svg` arguments (including `labels: null`) in `figra-mcp`.
- Fixed step framing, fill pass ordering, plugin audit, and validation edge cases across core, DSL, WASM, and SDK.

## [0.3.0] - 2026-12-10

### Added

- **Pure Rust / WASM Engine (`figra-scene`, `figra-expr`, `figra-core`, `figra-wasm`)**: Scene IR with 39 `NodeKind` variants, Dual2 autodiff and flat RPN expression evaluator, asymptote-safe curve sampling, polygon/overlay triangulation (`earcutr` / `i_overlay`), automatic 2D/3D viewport framing (`range auto` / `camera auto`), 8-direction label collision avoidance, and a deterministic 8-check quality audit with `self_correction_prompt`.
- **AI-Tolerant DSL & STEM Primitives (`figra-dsl`)**: Line-oriented ```` ```figra ```` DSL supporting `x**2`, `|x|`, `π`, `\frac`, implicit multiplication, plane geometry and conic primitives, 3D surfaces and projections, logarithmic axes, `DataSeries` with error bars, extended markers, and `spring` / `ground` physics syntax sugar.
- **Interactive Teaching & Web SDK (`packages/figra`)**: Framework-agnostic `<figra-diagram>` Custom Element, `figra/markdown` (`markdownItFigra`, `remarkFigra`, streaming hydration), 2D pan/zoom, 3D orbit, parameter sliders (`param`), draggable constrained points, click-to-highlight, and progressive `step` playback.
- **Headless Tooling & Integrations**: Pure Rust SVG renderer (`figra-svg`), CLI audit/eval/render tool (`figra-cli`), stdio MCP server (`figra-mcp`), LLM cheat sheet (`llms.txt`), Agent Skill (`skills/figra/SKILL.md`), and offline Obsidian plugin (`integrations/obsidian-figra`).
- **Verification & Release Automation**: 64-scene benchmark suite, 38-scene semantic reference assertions, 3-browser Playwright E2E and cross-renderer parity suite, standalone npm package verification (`scripts/verify-pack.mjs`), and cross-platform GitHub Actions release pipelines.
