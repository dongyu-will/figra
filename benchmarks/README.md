# Figra LLM Math & STEM Diagram Benchmark

A reproducible benchmark harness measuring how reliably LLMs generate **mathematically accurate, visually legible 2D/3D math & STEM diagrams** in Figra DSL—both on the first shot (`Pass@1`) and after deterministic `self_correction_prompt` feedback (`Self-Healed Pass`), along with DSL compactness and API token consumption.

## Suite Overview

- [`prompts_16.jsonl`](./prompts_16.jsonl) — 16 canonical tasks across 2D calculus, double integrals, polar regions, ODE slope fields, 3D surfaces/solids/curves, linear algebra, probability, optimization, and 1D number-line intervals.
- [`prompts_geometry_10.jsonl`](./prompts_geometry_10.jsonl) — 10 teaching-focused tasks covering π-multiple trigonometric ticks, polar rose grids, triangle centers/incircles with equal-length/angle marks, rotated ellipses & arcs, midpoint Riemann sums, tangent/normal callouts, 2D vector fields, 3D pyramids with `right_angle3d`, 3D polyhedra, and nearest intersections with reflection.
- [`prompts_stem_12.jsonl`](./prompts_stem_12.jsonl) — 12 interdisciplinary STEM tasks covering inclined-plane free-body diagrams, electric dipole vector fields, Snell's law refraction, AM modulation envelopes, damped oscillator phase portraits, 3D ML loss landscapes with gradient descent, linear SVM margins, elliptical Kepler orbits, `semilogx` low-pass Bode plots, s-plane pole-zero maps (`cross`/`hollow`), experimental decay fits with error bars (`scatter`), and coil spring-mass oscillators (`spring`/`ground`).

### Two-Layer Semantic Verification

Passing `Pass@1 Semantic` and `Self-Healed Pass` requires BOTH:
1. **Structural Primitive Check (`expected_primitives`)**: all required `NodeKind` types appear in the compiled scene.
2. **Numerical & Geometric Semantic Check (`semantic_checks`)**: enforced inside [`figra-cli` (`crates/figra-cli/src/semantic.rs`)](../crates/figra-cli/src/semantic.rs) over the evaluated `SceneSession` (`geo_cache` + `viewport`), verifying exact function/parametric/polar/field samples, extremum/foot/reflection coordinates, point marker kinds, tangent slopes, integral/Riemann/LP/SVM region areas, asymptote equations, interval open/closed endpoints, 2D/3D polygons & bounding boxes, projection planes/drop counts, `DataSeries` scatter/polyline/error-bar/spring values, angle marks, ticks, log axis scales, and callouts—independent of user-chosen node IDs.

## Running Locally

### 1. Offline Dry-Run (CI / Harness Verification — 38 Semantic Prompts)
```bash
node benchmarks/run_benchmark.mjs --mock-jsonl fixtures/benchmark/math_suite_16.jsonl
node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_geometry_10.jsonl --mock-jsonl fixtures/benchmark/geometry_teaching_10.jsonl
node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_stem_12.jsonl --mock-jsonl fixtures/benchmark/stem_showcase_8.jsonl --mock-jsonl fixtures/benchmark/stem_v03_4.jsonl
```

### 2. Engine & CLI Performance Benchmark (64 Scenes)
```bash
node benchmarks/run_benchmark.mjs --perf --perf-runs 5
```

### 3. Live Multi-Model Evaluation (OpenAI-Compatible Endpoints)
```bash
# Example: OpenAI (default prompts_16.jsonl; pass --prompts benchmarks/prompts_stem_12.jsonl for STEM)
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
- `--prompts <path>`: custom JSONL prompt suite (`prompts_16.jsonl`, `prompts_geometry_10.jsonl`, or `prompts_stem_12.jsonl`).
- `--mock-jsonl <path>`: offline fixture JSONL (may be passed multiple times to merge fixture suites).
- `--cli-bin <path>`: prebuilt `figra-cli` binary path.
- `--perf`: measure release `figra-cli audit` / `figra-cli render` latency across all 64 benchmark scenes (38 with `semantic_checks`) and `figra.wasm` bundle size.
- `--compare <files...>`: aggregate multiple `--out` JSONL files from the same prompt suite into a single Markdown comparison table.

## Metrics Reported
1. **Pass@1 Compile**: Percentage of diagrams that compile and evaluate without syntax/DAG errors on turn 1.
2. **Pass@1 Quality**: Percentage passing Figra's 8-check deterministic geometry & label placement audit (`compile_ok && runtime_ok && quality_status != "fail"`) on turn 1.
3. **Pass@1 Semantic**: Percentage passing quality audit, `expected_primitives`, AND numerical/geometric `semantic_checks` on turn 1.
4. **Self-Healed Pass**: Percentage passing quality + primitive + semantic checks after up to `--max-retries` rounds of deterministic feedback (`self_correction_prompt`).
5. **Token & Compactness Metrics**: `Avg Chars`, `Avg Est DSL Tok` (`ceil(chars / 4)`), and `Avg API Tok` (sum of real `prompt_tokens + completion_tokens` reported by the LLM API across all attempts).
6. **Latency Metrics**: `Avg Retries`, `Avg Audit` (local Rust audit ms), and `Avg LLM` (API wall time in s).

## Verified Reference & Engine Performance Data (v0.3.0)

### Offline Semantic Reference Baseline (Verified — 38/38 Scenes)

| Suite / Reference | Total | Pass@1 Compile | Pass@1 Quality | Pass@1 Semantic | Self-Healed Pass | Avg Retries | Avg Chars | Avg Est DSL Tok |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mock:math_suite_16.jsonl` | 16 | 16/16 (100.0%) | 16/16 (100.0%) | 16/16 (100.0%) | 16/16 (100.0%) | 0.00 | 353 | 89 |
| `mock:geometry_teaching_10.jsonl` | 10 | 10/10 (100.0%) | 10/10 (100.0%) | 10/10 (100.0%) | 10/10 (100.0%) | 0.00 | 402 | 101 |
| `mock:stem_showcase_8.jsonl+stem_v03_4.jsonl` | 12 | 12/12 (100.0%) | 12/12 (100.0%) | 12/12 (100.0%) | 12/12 (100.0%) | 0.00 | 712 | 179 |

### Release Engine & WASM Performance (Verified across 64 Scenes × 5 Runs)

Measured on `darwin arm64 · Apple M5 · rustc 1.98.0 (88d9e12ae 2026-08-18) · Node v24.22.1` across `calculus_26.jsonl` (26) + `math_suite_16.jsonl` (16) + `geometry_teaching_10.jsonl` (10) + `stem_showcase_8.jsonl` (8) + `stem_v03_4.jsonl` (4) = **64 scenes** (38 with `semantic_checks`, 320 invocations/op):

| Operation | Scenes × Runs | Avg (ms) | Median (ms) | P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| `figra-cli audit` (compile + DAG + 8-check QA + semantic) | 64 × 5 | 1.63 | 1.58 | 1.88 |
| `figra-cli render` (compile + layout + SVG export) | 64 × 5 | 1.72 | 1.67 | 2.09 |

- **WASM bundle (`packages/figra/wasm/figra.wasm`, `wasm-release` without `wasm-opt`)**: `1827.9 KiB` raw (`1,871,729 B`) · `482.8 KiB` gzip (`494,432 B`).
- **Packed npm tarball (`figra-0.3.0.tgz`)**: `583.3 KiB` compressed (26 files). Release CI additionally runs `wasm-opt -Oz` (binaryen) before packing.

### Multi-Model Live LLM Comparison

> [!NOTE]
> Live third-party LLM API evaluations are **not** fabricated or checked in without verifiable API runs. No external LLM API keys are configured in this repository environment; run `node benchmarks/run_benchmark.mjs --model <id> --out ...` followed by `--compare` to record and publish live generation success rate, self-correction success rate, and API token consumption.

| Model | Total | Pass@1 Compile | Pass@1 Quality | Pass@1 Semantic | Self-Healed Pass | Avg Retries | Avg API Tok | Avg LLM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `gpt-4.1-mini` *(pending live API run)* | 16 | — | — | — | — | — | — | — |
| `claude-sonnet-4` *(pending live API run)* | 16 | — | — | — | — | — | — | — |
| `gemini-2.5-flash` *(pending live API run)* | 16 | — | — | — | — | — | — | — |
| `deepseek-chat` *(pending live API run)* | 16 | — | — | — | — | — | — | — |
