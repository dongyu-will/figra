# Figra LLM Math-Diagram Benchmark

A reproducible benchmark harness measuring how reliably LLMs generate **valid, visually legible 2D/3D mathematical diagrams** in Figra DSL—both on the first shot (`Pass@1`) and after deterministic `self_correction_prompt` feedback (`Self-Healed Pass`).

## Suite Overview

[`prompts_16.jsonl`](./prompts_16.jsonl) covers 16 canonical tasks across:
- **2D Calculus**: extrema & tangents, integral area & slice elements, asymptote discontinuities, piecewise jump discontinuities, double integral sweep arrows, polar lunes.
- **Differential Equations & 3D**: ODE slope fields with parameter sliders, surfaces of revolution, 3D paraboloid + $xy$ projections, 3D helices + projections, 3D planes + normal vectors.
- **Linear Algebra, Probability & Algebra**: 2D orthogonal vector projection, discrete PMF/CDF, normal distribution confidence intervals, linear programming feasible regions, number-line intervals.

## Running Locally

### 1. Offline Dry-Run (CI / Harness Verification)
```bash
node benchmarks/run_benchmark.mjs --mock-jsonl fixtures/benchmark/math_suite_16.jsonl
```

### 2. Live Model Evaluation (OpenAI-Compatible Endpoint)
```bash
OPENAI_API_KEY=sk-... node benchmarks/run_benchmark.mjs \
  --model gpt-4.1-mini \
  --max-retries 2 \
  --out benchmarks/results_gpt41mini.jsonl
```

Optional flags:
- `--base-url <url>`: custom OpenAI-compatible API base URL (defaults to `OPENAI_BASE_URL` or `https://api.openai.com/v1`).
- `--prompts <path>`: custom JSONL prompt suite.
- `--cli-bin <path>`: prebuilt `figra-cli` binary path.

## Metrics Reported
1. **Pass@1 Compile**: Percentage of diagrams that compile and evaluate without syntax/DAG errors on turn 1.
2. **Pass@1 Quality**: Percentage passing Figra's 8-check deterministic geometry & label placement audit (`compile_ok && runtime_ok && quality_status != "fail"`) on turn 1.
3. **Pass@1 Semantic**: Percentage passing quality audit AND containing the prompt's `expected_primitives` `NodeKind`s on turn 1.
4. **Self-Healed Pass**: Percentage passing both quality and semantic checks after up to `--max-retries` rounds of deterministic feedback.
5. **Avg Retries**: Mean retry count across the suite.
