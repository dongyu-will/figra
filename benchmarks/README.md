# Figra LLM Math-Diagram Benchmark

A reproducible benchmark harness measuring how reliably LLMs generate **mathematically accurate, visually legible 2D/3D mathematical diagrams** in Figra DSL—both on the first shot (`Pass@1`) and after deterministic `self_correction_prompt` feedback (`Self-Healed Pass`).

## Suite Overview

- [`prompts_16.jsonl`](./prompts_16.jsonl) — 16 canonical tasks across 2D calculus, double integrals, polar regions, ODE slope fields, 3D surfaces/solids/curves, linear algebra, probability, optimization, and 1D number-line intervals.
- [`prompts_geometry_10.jsonl`](./prompts_geometry_10.jsonl) — 10 teaching-focused tasks covering π-multiple trigonometric ticks, polar rose grids, triangle centers/incircles with equal-length/angle marks, rotated ellipses & arcs, midpoint Riemann sums, tangent/normal callouts, 2D vector fields, 3D pyramids with `right_angle3d`, 3D polyhedra, and nearest intersections with reflection.

### Two-Layer Semantic Verification

Passing `Pass@1 Semantic` and `Self-Healed Pass` requires BOTH:
1. **Structural Primitive Check (`expected_primitives`)**: all required `NodeKind` types appear in the compiled scene.
2. **Numerical & Geometric Semantic Check (`semantic_checks`)**: enforced inside [`figra-cli` (`crates/figra-cli/src/semantic.rs`)](../crates/figra-cli/src/semantic.rs) over the evaluated `SceneSession` (`geo_cache` + `viewport`), verifying exact function/polar/field samples, extremum/foot/reflection coordinates, tangent slopes, integral/Riemann/LP polygon areas, asymptote equations, interval open/closed endpoints, 3D bounding boxes/vertices, projection planes/drop counts, angle marks, ticks, and callouts—independent of user-chosen node IDs.

## Running Locally

### 1. Offline Dry-Run (CI / Harness Verification)
```bash
node benchmarks/run_benchmark.mjs --mock-jsonl fixtures/benchmark/math_suite_16.jsonl
node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_geometry_10.jsonl --mock-jsonl fixtures/benchmark/geometry_teaching_10.jsonl
```

### 2. Engine & CLI Performance Benchmark (52 Scenes)
```bash
node benchmarks/run_benchmark.mjs --perf --perf-runs 5
```

### 3. Live Multi-Model Evaluation (OpenAI-Compatible Endpoints)
```bash
# Example: OpenAI
OPENAI_API_KEY=sk-... node benchmarks/run_benchmark.mjs \
  --model gpt-4.1-mini --max-retries 2 --out benchmarks/results_gpt41mini.jsonl

# Example: DeepSeek / Claude / Gemini via OpenAI-compatible proxy or provider endpoint
OPENAI_API_KEY=... OPENAI_BASE_URL=https://api.deepseek.com/v1 \
  node benchmarks/run_benchmark.mjs --model deepseek-chat --max-retries 2 --out benchmarks/results_deepseek.jsonl

# Compare multiple model result files in one table
node benchmarks/run_benchmark.mjs --compare benchmarks/results_*.jsonl
```

Optional flags:
- `--base-url <url>`: custom OpenAI-compatible API base URL (defaults to `OPENAI_BASE_URL` or `https://api.openai.com/v1`).
- `--prompts <path>`: custom JSONL prompt suite.
- `--cli-bin <path>`: prebuilt `figra-cli` binary path.
- `--perf`: measure release `figra-cli audit` / `figra-cli render` latency across all 52 benchmark scenes and `figra.wasm` bundle size.
- `--compare <files...>`: aggregate multiple `--out` JSONL files into a single Markdown comparison table.

## Metrics Reported
1. **Pass@1 Compile**: Percentage of diagrams that compile and evaluate without syntax/DAG errors on turn 1.
2. **Pass@1 Quality**: Percentage passing Figra's 8-check deterministic geometry & label placement audit (`compile_ok && runtime_ok && quality_status != "fail"`) on turn 1.
3. **Pass@1 Semantic**: Percentage passing quality audit, `expected_primitives`, AND numerical/geometric `semantic_checks` on turn 1.
4. **Self-Healed Pass**: Percentage passing quality + primitive + semantic checks after up to `--max-retries` rounds of deterministic feedback (`self_correction_prompt`).
5. **Avg Retries / Avg Audit / Avg LLM**: Mean retry count, local Rust audit latency (ms), and LLM API latency (s).

## Verified Reference & Engine Performance Data

### Offline Semantic Reference Baseline (Verified)

| Model | Total | Pass@1 Compile | Pass@1 Quality | Pass@1 Semantic | Self-Healed Pass | Avg Retries | Avg Audit (Debug CLI) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mock:math_suite_16.jsonl` | 16 | 16/16 (100.0%) | 16/16 (100.0%) | 16/16 (100.0%) | 16/16 (100.0%) | 0.00 | 30.6 ms |
| `mock:geometry_teaching_10.jsonl` | 10 | 10/10 (100.0%) | 10/10 (100.0%) | 10/10 (100.0%) | 10/10 (100.0%) | 0.00 | 25.0 ms |

### Release Engine & WASM Performance (Verified across 52 Scenes × 5 Runs)

Measured on `darwin arm64 · Apple M5 · rustc 1.98.0 (88d9e12ae 2026-08-18) · Node v24.22.1` across `calculus_26.jsonl` (26) + `math_suite_16.jsonl` (16) + `geometry_teaching_10.jsonl` (10) = 52 scenes (260 invocations/op):

| Operation | Scenes × Runs | Avg (ms) | Median (ms) | P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| `figra-cli audit` (compile + DAG + 8-check QA + semantic) | 52 × 5 | 1.55 | 1.50 | 1.80 |
| `figra-cli render` (compile + layout + SVG export) | 52 × 5 | 1.66 | 1.60 | 2.00 |

- **WASM bundle (`packages/figra/wasm/figra.wasm`)**: `1695.0 KiB` raw (`1,735,655 B`) · `446.3 KiB` gzip (`457,061 B`).

### Multi-Model Live LLM Comparison

> [!NOTE]
> Live third-party LLM API evaluations are **not** fabricated or checked in without verifiable API runs. No external LLM API keys are configured in this repository environment; run `node benchmarks/run_benchmark.mjs --model <id> --out ...` followed by `--compare` to populate and publish live multi-model results.

| Model | Total | Pass@1 Compile | Pass@1 Quality | Pass@1 Semantic | Self-Healed Pass | Avg Retries | Avg LLM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `gpt-4.1-mini` *(pending live API key)* | 16 | — | — | — | — | — | — |
| `claude-sonnet-4` *(pending live API key)* | 16 | — | — | — | — | — | — |
| `gemini-2.5-flash` *(pending live API key)* | 16 | — | — | — | — | — | — |
| `deepseek-chat` *(pending live API key)* | 16 | — | — | — | — | — | — |
