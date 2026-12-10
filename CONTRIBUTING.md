# Contributing to Figra

Thanks for contributing to Figra! Keep changes focused, tested, and aligned with the workspace architecture.

## Prerequisites

- **Rust**: `>= 1.88` (via [rustup](https://rustup.rs)) with the `wasm32-unknown-unknown` target, `rustfmt`, and `clippy`:
  ```bash
  rustup target add wasm32-unknown-unknown
  rustup component add rustfmt clippy
  ```
- **Node.js & pnpm**: Node `>= 20.19` (or `>= 22.12`) and `pnpm` (CI uses Node 22 and pnpm 12).
- **Playwright browsers** *(only needed for browser E2E tests)*:
  ```bash
  pnpm exec playwright install --with-deps chromium webkit firefox
  ```

## Local Development & Verification

Install JavaScript dependencies once from the repository root:

```bash
pnpm install --frozen-lockfile
```

### Primary Verification Gates

```bash
# Full Rust + WASM + SDK + Playground + Obsidian + typecheck + knip + unit tests
./scripts/check.sh

# Browser E2E & cross-renderer parity tests (Chromium, WebKit, Firefox)
pnpm test:e2e

# Verify standalone npm tarball distribution
pnpm verify:pack
```

### Benchmark & Semantic Audits

Whenever changing DSL parsing, math evaluation, layout, quality checks, or SVG emission, run the headless benchmark and semantic suites:

```bash
cargo run -p figra-cli -- eval fixtures/benchmark/calculus_26.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/math_suite_16.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/geometry_teaching_10.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/stem_showcase_8.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/stem_v03_4.jsonl --strict
```

To run the local Playground while iterating:

```bash
pnpm dev
```

### Optional Pre-Commit Hook

Enable the repository's lightweight pre-commit hook (runs `cargo fmt --check`, `cargo clippy`, and `pnpm version:check` with zero Node/Husky dependencies):

```bash
git config core.hooksPath .githooks
```

## Architecture & Docs

- [`AGENTS.md`](AGENTS.md) — Crate dependency isolation, Scene/DSL single source of truth, and workspace map
- [`PRODUCT.md`](PRODUCT.md) — Product positioning and core capability scope
- [`DESIGN.md`](DESIGN.md) — Semantic `ColorRole` tokens, canvas/KaTeX overlay surfaces, and visual quality floors
- [`docs/AI_DSL_SPEC.md`](docs/AI_DSL_SPEC.md) — Compact LLM DSL specification and auto-viewport rules
- [`docs/PROTOCOL.md`](docs/PROTOCOL.md) — Stable `Scene`, `DisplayList`, `QualityReport`, and MCP JSON wire contracts
- [`docs/SAFETY_LIMITS.md`](docs/SAFETY_LIMITS.md) — Parser, Scene, render, and WASM resource/stack safety caps

## Pull Request Expectations

1. Keep one logical change per PR and avoid bundling unrelated formatting or fixture churn.
2. Add or update unit tests, JSON fixtures under `fixtures/`, or Playwright E2E coverage for behavior changes.
3. Ensure `./scripts/check.sh` passes with zero warnings (`-D warnings`, `tsc --noEmit`, `knip`).
4. Add a concise bullet under `## [Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md) for user-visible changes.
