# Changelog

All notable changes to Figra are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

When preparing a release (see [`RELEASING.md`](RELEASING.md)), `pnpm version:sync`
renames `## [Unreleased]` to the target version + date and starts a fresh
`## [Unreleased]` section at the top.

## [Unreleased]

### Added

- Open-source governance and release files: `VERSION`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md`, `RELEASING.md`, `ROADMAP.md`, `.github/ISSUE_TEMPLATE/`, and `.github/PULL_REQUEST_TEMPLATE.md`.
- Protocol and boundary documentation (`docs/PROTOCOL.md`, `docs/SAFETY_LIMITS.md`) plus `Cargo.lock` lockfile verification in `.github/workflows/ci.yml`.
- Support for tokenless npm OIDC Trusted Publishing (`vars.NPM_TRUSTED_PUBLISHING`) alongside `secrets.NPM_TOKEN` in `.github/workflows/release.yml` and documented setup steps in `RELEASING.md`.
- Unified version synchronization and check script (`scripts/set-version.mjs`, wired into `pnpm version:sync` / `pnpm version:check` and `.github/workflows/release.yml`).
- Workspace-inherited `crates.io` package metadata (`authors`, `repository`, `homepage`, `documentation`, `keywords`, `categories`, `description`) and unified internal workspace dependencies across `Cargo.toml` and all 9 `crates/*/Cargo.toml` manifests.
- Unified pure Rust and `wasm32` ABI crate (`figra-abi`) combining Figra diagram/session rendering with RaTeX math typesetting, with `wasm32-unknown-unknown` clippy coverage in `scripts/check.sh`.

### Changed

- Redesigned the Playground UI with an English default locale, bilingual switcher, and curated STEM showcase gallery.
- Polished `README.md`, `README.zh-CN.md`, `AGENTS.md`, and `PRODUCT.md` around the "Mermaid for Math & STEM" positioning.
- Switched installation documentation (`README.md`, `README.zh-CN.md`, `packages/figra/README.md`, `docs/INTEGRATIONS.md`, `ROADMAP.md`) to `npm install figra` following the `figra@0.3.0` npm registry release.

### Fixed

- Bundled `llms.txt` inside `crates/figra-mcp/llms.txt` (with a workspace sync test) so `figra-mcp` packages cleanly via `cargo package` for `crates.io` without referencing files outside the crate root.
- Hardened Scene JSON size caps, bounded MCP stdio line reading, and consistent `null`-default handling for all optional `figra_render_svg` arguments (including `labels: null`) in `figra-mcp`.

## [0.3.0] - 2026-12-10

### Added

- **Pure Rust / WASM Engine (`figra-scene`, `figra-expr`, `figra-core`, `figra-wasm`)**: Scene IR with 39 `NodeKind` variants, Dual2 autodiff and flat RPN expression evaluator, asymptote-safe curve sampling, polygon/overlay triangulation (`earcutr` / `i_overlay`), automatic 2D/3D viewport framing (`range auto` / `camera auto`), 8-direction label collision avoidance, and a deterministic 8-check quality audit with `self_correction_prompt`.
- **AI-Tolerant DSL & STEM Primitives (`figra-dsl`)**: Line-oriented ```` ```figra ```` DSL supporting `x**2`, `|x|`, `π`, `\frac`, implicit multiplication, plane geometry and conic primitives, 3D surfaces and projections, logarithmic axes, `DataSeries` with error bars, extended markers, and `spring` / `ground` physics syntax sugar.
- **Interactive Teaching & Web SDK (`packages/figra`)**: Framework-agnostic `<figra-diagram>` Custom Element, `figra/markdown` (`markdownItFigra`, `remarkFigra`, streaming hydration), 2D pan/zoom, 3D orbit, parameter sliders (`param`), draggable constrained points, click-to-highlight, and progressive `step` playback.
- **Headless Tooling & Integrations**: Pure Rust SVG renderer (`figra-svg`), CLI audit/eval/render tool (`figra-cli`), stdio MCP server (`figra-mcp`), LLM cheat sheet (`llms.txt`), Agent Skill (`skills/figra/SKILL.md`), and offline Obsidian plugin (`integrations/obsidian-figra`).
- **Verification & Release Automation**: 64-scene benchmark suite, 38-scene semantic reference assertions, 3-browser Playwright E2E and cross-renderer parity suite, standalone npm package verification (`scripts/verify-pack.mjs`), and cross-platform GitHub Actions release pipelines.
