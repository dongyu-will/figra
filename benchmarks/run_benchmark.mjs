#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const SCORING_VERSION = 2;

function parseArgs(argv) {
  const opts = {
    prompts: path.join(__dirname, 'prompts_16.jsonl'),
    model: '',
    baseUrl: process.env.OPENAI_BASE_URL || 'https://api.openai.com/v1',
    maxRetries: 2,
    cliBin: '',
    mockJsonls: [],
    out: '',
    compare: [],
    perf: false,
    perfRuns: 5,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--prompts') opts.prompts = path.resolve(argv[++i]);
    else if (arg === '--model') opts.model = argv[++i] ?? '';
    else if (arg === '--base-url') opts.baseUrl = argv[++i] ?? opts.baseUrl;
    else if (arg === '--max-retries') opts.maxRetries = Number(argv[++i] ?? 2);
    else if (arg === '--cli-bin') opts.cliBin = path.resolve(argv[++i]);
    else if (arg === '--mock-jsonl') opts.mockJsonls.push(path.resolve(argv[++i]));
    else if (arg === '--out') opts.out = path.resolve(argv[++i]);
    else if (arg === '--perf') opts.perf = true;
    else if (arg === '--perf-runs') {
      const rawRuns = argv[++i];
      const parsedRuns = Number(rawRuns);
      if (!Number.isInteger(parsedRuns) || parsedRuns < 1) {
        throw new Error(`--perf-runs must be a positive integer, got "${rawRuns}"`);
      }
      opts.perfRuns = parsedRuns;
    } else if (arg === '--compare') {
      while (i + 1 < argv.length && !argv[i + 1].startsWith('--')) {
        opts.compare.push(path.resolve(argv[++i]));
      }
    } else if (arg === '-h' || arg === '--help') {
      console.log(`Usage:
  node benchmarks/run_benchmark.mjs --mock-jsonl fixtures/benchmark/math_suite_16.jsonl
  node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_geometry_10.jsonl --mock-jsonl fixtures/benchmark/geometry_teaching_10.jsonl
  node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_stem_12.jsonl --mock-jsonl fixtures/benchmark/stem_showcase_8.jsonl --mock-jsonl fixtures/benchmark/stem_v03_4.jsonl
  node benchmarks/run_benchmark.mjs --perf [--perf-runs 5]
  node benchmarks/run_benchmark.mjs --compare results_a.jsonl results_b.jsonl ...
  OPENAI_API_KEY=... node benchmarks/run_benchmark.mjs --model gpt-4.1-mini [--max-retries 2] [--out results.jsonl]`);
      process.exit(0);
    } else {
      throw new Error(`Unknown option: ${arg}`);
    }
  }
  return opts;
}

function readJsonl(filePath) {
  return fs
    .readFileSync(filePath, 'utf8')
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean)
    .map((l) => JSON.parse(l));
}

function resolveCliBin(explicitBin, release = false) {
  if (explicitBin) return explicitBin;
  const cargoArgs = release
    ? ['build', '-q', '--release', '-p', 'figra-cli']
    : ['build', '-q', '-p', 'figra-cli'];
  const built = spawnSync('cargo', cargoArgs, {
    cwd: REPO_ROOT,
    encoding: 'utf8',
  });
  if (built.status !== 0) {
    throw new Error(`Failed to build figra-cli:\n${built.stderr}`);
  }
  const exe = process.platform === 'win32' ? 'figra-cli.exe' : 'figra-cli';
  return path.join(REPO_ROOT, 'target', release ? 'release' : 'debug', exe);
}

function auditDsl(cliBin, dsl, semanticChecks) {
  const args = ['audit', '-', '--json'];
  if (Array.isArray(semanticChecks) && semanticChecks.length > 0) {
    args.push('--semantic-checks-json', JSON.stringify(semanticChecks));
  }
  const t0 = performance.now();
  const res = spawnSync(cliBin, args, {
    cwd: REPO_ROOT,
    input: dsl,
    encoding: 'utf8',
  });
  const auditMs = performance.now() - t0;
  if (!res.stdout.trim()) {
    throw new Error(`figra-cli audit produced empty stdout (exit ${res.status}): ${res.stderr}`);
  }
  return { report: JSON.parse(res.stdout), auditMs };
}

function renderDslSvg(cliBin, dsl) {
  const t0 = performance.now();
  const res = spawnSync(cliBin, ['render', '-', '--strict'], {
    cwd: REPO_ROOT,
    input: dsl,
    encoding: 'utf8',
  });
  const renderMs = performance.now() - t0;
  if (res.status !== 0 || !res.stdout.includes('<svg')) {
    throw new Error(`figra-cli render failed (exit ${res.status}): ${res.stderr}`);
  }
  return renderMs;
}

function extractFigraDsl(rawText) {
  const trimmed = rawText.trim();
  const figraFence = trimmed.match(/```(?:figra|dsl)\s*\r?\n([\s\S]*?)```/i);
  if (figraFence) return figraFence[1].trim();
  const anyFence = trimmed.match(/```(?:\w+)?\s*\r?\n([\s\S]*?)```/);
  if (anyFence) return anyFence[1].trim();
  return trimmed;
}

async function chatCompletion(baseUrl, apiKey, model, messages) {
  const endpoint = `${baseUrl.replace(/\/+$/, '')}/chat/completions`;
  const t0 = performance.now();
  const resp = await fetch(endpoint, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      authorization: `Bearer ${apiKey}`,
    },
    body: JSON.stringify({
      model,
      temperature: 0.1,
      messages,
    }),
  });
  const llmMs = performance.now() - t0;
  if (!resp.ok) {
    throw new Error(`LLM API ${resp.status}: ${await resp.text()}`);
  }
  const data = await resp.json();
  const content = data?.choices?.[0]?.message?.content;
  if (typeof content !== 'string') {
    throw new Error('Unexpected LLM response without choices[0].message.content');
  }
  return {
    content,
    llmMs,
    promptTokens: typeof data?.usage?.prompt_tokens === 'number' ? data.usage.prompt_tokens : null,
    completionTokens:
      typeof data?.usage?.completion_tokens === 'number' ? data.usage.completion_tokens : null,
  };
}

function isQualityPassed(auditReport) {
  return (
    auditReport.compile_ok === true &&
    auditReport.runtime_ok === true &&
    auditReport.quality_status !== 'fail'
  );
}

function checkExpectedPrimitives(auditReport, expectedPrimitives) {
  if (!Array.isArray(expectedPrimitives) || expectedPrimitives.length === 0) {
    return { matched: true, missing: [] };
  }
  const scene = auditReport?.compile?.scene;
  const nodes = Array.isArray(scene?.nodes) ? scene.nodes : [];
  const presentKinds = new Set();
  for (const node of nodes) {
    if (node && typeof node.kind === 'string') {
      presentKinds.add(node.kind);
    }
  }
  const missing = expectedPrimitives.filter((req) => !presentKinds.has(req));
  return { matched: missing.length === 0, missing };
}

function extractSemanticState(auditReport, checksRequested) {
  if (!checksRequested) {
    return { passed: true, failures: [] };
  }
  if (!auditReport?.semantic) {
    return {
      passed: false,
      failures: [
        {
          check_index: -1,
          check_type: 'semantic_report_missing',
          message: 'figra-cli audit returned no semantic report despite semantic_checks being requested',
        },
      ],
    };
  }
  return {
    passed: auditReport.semantic.passed === true,
    failures: Array.isArray(auditReport.semantic.failures) ? auditReport.semantic.failures : [],
  };
}

function summarizeResults(modelLabel, results) {
  const total = results.length;
  const p1Compile = results.filter((r) => r.pass1_compile).length;
  const p1Quality = results.filter((r) => r.pass1_quality).length;
  const p1Semantic = results.filter((r) => r.pass1_semantic).length;
  const finalPass = results.filter((r) => r.final_pass).length;
  const avgRetries = results.reduce((acc, r) => acc + (r.retries_used ?? 0), 0) / Math.max(total, 1);

  const llmRows = results.filter((r) => typeof r.llm_ms === 'number');
  const avgLlmSec =
    llmRows.length > 0
      ? (llmRows.reduce((acc, r) => acc + r.llm_ms, 0) / llmRows.length / 1000).toFixed(2)
      : '—';

  const auditRows = results.filter((r) => typeof r.audit_ms === 'number');
  const avgAuditMs =
    auditRows.length > 0
      ? (auditRows.reduce((acc, r) => acc + r.audit_ms, 0) / auditRows.length).toFixed(1)
      : '—';

  const charCounts = results
    .map((r) => r.dsl_chars ?? (typeof r.dsl === 'string' ? r.dsl.length : null))
    .filter((v) => typeof v === 'number');
  const avgChars =
    charCounts.length > 0
      ? Math.round(charCounts.reduce((acc, v) => acc + v, 0) / charCounts.length)
      : '—';
  const estTokens =
    charCounts.length > 0
      ? Math.round(
          results
            .map((r) => r.est_tokens ?? (typeof r.dsl === 'string' ? Math.ceil(r.dsl.length / 4) : null))
            .filter((v) => typeof v === 'number')
            .reduce((acc, v) => acc + v, 0) / charCounts.length,
        )
      : '—';

  const apiTokenRows = results.filter(
    (r) => typeof r.prompt_tokens === 'number' || typeof r.completion_tokens === 'number',
  );
  const avgApiTokens =
    apiTokenRows.length > 0
      ? Math.round(
          apiTokenRows.reduce(
            (acc, r) => acc + (r.prompt_tokens ?? 0) + (r.completion_tokens ?? 0),
            0,
          ) / apiTokenRows.length,
        )
      : '—';

  const pct = (n) => `${((n / Math.max(total, 1)) * 100).toFixed(1)}%`;
  return `| ${modelLabel} | ${total} | ${p1Compile}/${total} (${pct(p1Compile)}) | ${p1Quality}/${total} (${pct(p1Quality)}) | ${p1Semantic}/${total} (${pct(p1Semantic)}) | ${finalPass}/${total} (${pct(finalPass)}) | ${avgRetries.toFixed(2)} | ${avgChars} | ${estTokens} | ${avgApiTokens} | ${avgAuditMs} ms | ${avgLlmSec === '—' ? '—' : `${avgLlmSec} s`} |`;
}

function printSummaryTable(rows) {
  console.log(
    '| Model | Total | Pass@1 Compile | Pass@1 Quality | Pass@1 Semantic | Self-Healed Pass | Avg Retries | Avg Chars | Avg Est DSL Tok | Avg API Tok | Avg Audit | Avg LLM |',
  );
  console.log('| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |');
  for (const row of rows) {
    console.log(row);
  }
}

function computeStats(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  const sum = sorted.reduce((acc, v) => acc + v, 0);
  const avg = sum / Math.max(sorted.length, 1);
  const median =
    sorted.length % 2 === 1
      ? sorted[(sorted.length - 1) / 2]
      : 0.5 * (sorted[sorted.length / 2 - 1] + sorted[sorted.length / 2]);
  const p95Idx = Math.min(sorted.length - 1, Math.ceil(sorted.length * 0.95) - 1);
  return { avg, median, p95: sorted[p95Idx] };
}

function runPerfBenchmark(opts) {
  const cliBin = resolveCliBin(opts.cliBin, true);
  const buildWasm = spawnSync('node', [path.join(REPO_ROOT, 'scripts', 'build-wasm.mjs')], {
    cwd: REPO_ROOT,
    stdio: 'inherit',
  });
  if (buildWasm.status !== 0) {
    throw new Error('Failed to build/verify figra.wasm for --perf');
  }
  const wasmPath = path.join(REPO_ROOT, 'packages', 'figra', 'wasm', 'figra.wasm');

  const promptChecksById = new Map();
  for (const promptRel of [
    'benchmarks/prompts_16.jsonl',
    'benchmarks/prompts_geometry_10.jsonl',
    'benchmarks/prompts_stem_12.jsonl',
  ]) {
    const full = path.join(REPO_ROOT, promptRel);
    if (!fs.existsSync(full)) continue;
    for (const row of readJsonl(full)) {
      if (row.id && Array.isArray(row.semantic_checks)) {
        promptChecksById.set(row.id, row.semantic_checks);
      }
    }
  }

  const fixtureFiles = [
    'fixtures/benchmark/calculus_26.jsonl',
    'fixtures/benchmark/math_suite_16.jsonl',
    'fixtures/benchmark/geometry_teaching_10.jsonl',
    'fixtures/benchmark/stem_showcase_8.jsonl',
    'fixtures/benchmark/stem_v03_4.jsonl',
  ];
  const items = [];
  for (const rel of fixtureFiles) {
    for (const row of readJsonl(path.join(REPO_ROOT, rel))) {
      items.push({
        id: row.id,
        dsl: row.dsl,
        semanticChecks: promptChecksById.get(row.id) ?? null,
      });
    }
  }

  // Warmup pass
  for (const item of items.slice(0, 4)) {
    auditDsl(cliBin, item.dsl, item.semanticChecks);
    renderDslSvg(cliBin, item.dsl);
  }

  const auditSamples = [];
  const renderSamples = [];
  let semanticVerifiedCount = 0;
  for (let run = 0; run < opts.perfRuns; run += 1) {
    for (const item of items) {
      const checksRequested = Array.isArray(item.semanticChecks) && item.semanticChecks.length > 0;
      const { report, auditMs } = auditDsl(cliBin, item.dsl, item.semanticChecks);
      if (
        !isQualityPassed(report) ||
        (checksRequested && (!report.semantic || report.semantic.passed !== true))
      ) {
        throw new Error(`Perf fixture ${item.id} failed audit or semantic verification`);
      }
      if (run === 0 && checksRequested) {
        semanticVerifiedCount += 1;
      }
      auditSamples.push(auditMs);
      const renderMs = renderDslSvg(cliBin, item.dsl);
      renderSamples.push(renderMs);
    }
  }

  const auditStats = computeStats(auditSamples);
  const renderStats = computeStats(renderSamples);
  const wasmRaw = fs.readFileSync(wasmPath);
  const wasmGz = zlib.gzipSync(wasmRaw, { level: 9 });

  const rustcVer =
    spawnSync('rustc', ['--version'], { encoding: 'utf8' }).stdout.trim() || 'unknown';
  const cpuModel = os.cpus()[0]?.model ?? 'unknown';

  console.log(
    `Perf environment: ${os.platform()} ${os.arch()} · ${cpuModel} · ${rustcVer} · Node ${process.version}`,
  );
  console.log(
    `Dataset: ${items.length} scenes (${semanticVerifiedCount} with semantic_checks) × ${opts.perfRuns} runs (${auditSamples.length} invocations/op)`,
  );
  console.log('');
  console.log('| Operation | Scenes × Runs | Avg (ms) | Median (ms) | P95 (ms) |');
  console.log('| --- | ---: | ---: | ---: | ---: |');
  console.log(
    `| \`figra-cli audit\` (compile + DAG + 8-check QA + semantic) | ${items.length} × ${opts.perfRuns} | ${auditStats.avg.toFixed(2)} | ${auditStats.median.toFixed(2)} | ${auditStats.p95.toFixed(2)} |`,
  );
  console.log(
    `| \`figra-cli render\` (compile + layout + SVG export) | ${items.length} × ${opts.perfRuns} | ${renderStats.avg.toFixed(2)} | ${renderStats.median.toFixed(2)} | ${renderStats.p95.toFixed(2)} |`,
  );
  console.log('');
  console.log(
    `WASM bundle (\`packages/figra/wasm/figra.wasm\`): ${(wasmRaw.length / 1024).toFixed(1)} KiB raw (${wasmRaw.length} B) · ${(wasmGz.length / 1024).toFixed(1)} KiB gzip (${wasmGz.length} B)`,
  );
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));

  if (opts.perf) {
    runPerfBenchmark(opts);
    return;
  }

  if (opts.compare.length > 0) {
    let expectedSuiteId = null;
    const summaryRows = opts.compare.map((filePath) => {
      const rows = readJsonl(filePath);
      if (rows.length === 0) {
        throw new Error(`--compare file is empty: ${filePath}`);
      }
      for (const r of rows) {
        if (r.scoring_version !== SCORING_VERSION) {
          throw new Error(
            `--compare requires scoring_version=${SCORING_VERSION} in ${filePath} (found ${r.scoring_version ?? 'legacy/unset'})`,
          );
        }
        if (typeof r.suite_id !== 'string' || !r.suite_id) {
          throw new Error(`--compare requires suite_id in ${filePath}`);
        }
        if (expectedSuiteId === null) {
          expectedSuiteId = r.suite_id;
        } else if (r.suite_id !== expectedSuiteId) {
          throw new Error(
            `--compare cannot mix different prompt suites (${expectedSuiteId} vs ${r.suite_id} in ${filePath})`,
          );
        }
      }
      const label =
        rows.find((r) => typeof r.model === 'string' && r.model)?.model ||
        path.basename(filePath, path.extname(filePath));
      return summarizeResults(label, rows);
    });
    printSummaryTable(summaryRows);
    return;
  }

  const suiteId = path.basename(opts.prompts);
  const prompts = readJsonl(opts.prompts);
  const cliBin = resolveCliBin(opts.cliBin);
  const systemSpec = fs.readFileSync(path.join(REPO_ROOT, 'llms.txt'), 'utf8');

  let modelLabel = opts.model;
  const results = [];

  if (opts.mockJsonls.length > 0) {
    modelLabel =
      modelLabel || `mock:${opts.mockJsonls.map((p) => path.basename(p)).join('+')}`;
    const byId = new Map();
    for (const mockFile of opts.mockJsonls) {
      for (const r of readJsonl(mockFile)) {
        byId.set(r.id, r);
      }
    }

    for (const p of prompts) {
      const matched = byId.get(p.id);
      if (!matched || typeof matched.dsl !== 'string') {
        throw new Error(
          `Missing mock DSL entry with id "${p.id}" in ${opts.mockJsonls.join(', ')} (IDs must match prompt IDs)`,
        );
      }
      const checksRequested = Array.isArray(p.semantic_checks) && p.semantic_checks.length > 0;
      const { report: audit, auditMs } = auditDsl(cliBin, matched.dsl, p.semantic_checks);
      const pass1Compile = audit.compile_ok === true;
      const pass1Quality = isQualityPassed(audit);
      const primitives = checkExpectedPrimitives(audit, p.expected_primitives);
      const sem = extractSemanticState(audit, checksRequested);
      const pass1Semantic = pass1Quality && primitives.matched && sem.passed;
      results.push({
        scoring_version: SCORING_VERSION,
        suite_id: suiteId,
        model: modelLabel,
        id: p.id,
        category: p.category,
        pass1_compile: pass1Compile,
        pass1_quality: pass1Quality,
        pass1_semantic: pass1Semantic,
        final_pass: pass1Semantic,
        missing_primitives: primitives.missing,
        semantic_failures: sem.failures,
        retries_used: 0,
        audit_ms: Number(auditMs.toFixed(2)),
        llm_ms: null,
        prompt_tokens: null,
        completion_tokens: null,
        dsl_chars: matched.dsl.length,
        est_tokens: Math.ceil(matched.dsl.length / 4),
        quality_status: audit.quality_status ?? null,
        dsl: matched.dsl,
      });
    }
  } else {
    if (!opts.model) {
      throw new Error('Specify --model <name>, --mock-jsonl <path>, --compare <files...>, or --perf');
    }
    const apiKey = process.env.OPENAI_API_KEY;
    if (!apiKey) {
      throw new Error('OPENAI_API_KEY environment variable is required for live benchmark runs');
    }

    for (const p of prompts) {
      const messages = [
        {
          role: 'system',
          content: `${systemSpec}\n\nOutput ONLY a single \`\`\`figra ... \`\`\` code block with no explanation.`,
        },
        { role: 'user', content: p.prompt },
      ];

      let dsl = '';
      let audit = null;
      let pass1Compile = false;
      let pass1Quality = false;
      let pass1Semantic = false;
      let primitives = { matched: false, missing: p.expected_primitives ?? [] };
      let sem = { passed: false, failures: [] };
      let retriesUsed = 0;
      let totalAuditMs = 0;
      let totalLlmMs = 0;
      let totalPromptTokens = 0;
      let totalCompletionTokens = 0;
      let sawTokens = false;
      const checksRequested = Array.isArray(p.semantic_checks) && p.semantic_checks.length > 0;

      for (let attempt = 0; attempt <= opts.maxRetries; attempt += 1) {
        const completion = await chatCompletion(opts.baseUrl, apiKey, opts.model, messages);
        totalLlmMs += completion.llmMs;
        if (completion.promptTokens !== null) {
          totalPromptTokens += completion.promptTokens;
          sawTokens = true;
        }
        if (completion.completionTokens !== null) {
          totalCompletionTokens += completion.completionTokens;
          sawTokens = true;
        }

        dsl = extractFigraDsl(completion.content);
        const audited = auditDsl(cliBin, dsl, p.semantic_checks);
        audit = audited.report;
        totalAuditMs += audited.auditMs;

        const qualityOk = isQualityPassed(audit);
        primitives = checkExpectedPrimitives(audit, p.expected_primitives);
        sem = extractSemanticState(audit, checksRequested);
        const allOk = qualityOk && primitives.matched && sem.passed;

        if (attempt === 0) {
          pass1Compile = audit.compile_ok === true;
          pass1Quality = qualityOk;
          pass1Semantic = allOk;
        }
        if (allOk || attempt === opts.maxRetries) {
          retriesUsed = attempt;
          break;
        }
        const parts = [];
        if (audit.self_correction_prompt) {
          parts.push(audit.self_correction_prompt);
        }
        if (!primitives.matched) {
          parts.push(
            `Missing required mathematical primitives for this prompt: ${primitives.missing.join(', ')}.`,
          );
        }
        messages.push({ role: 'assistant', content: completion.content });
        messages.push({
          role: 'user',
          content: `${parts.join('\n')}\n\nReturn ONLY the corrected \`\`\`figra ... \`\`\` block.`,
        });
      }

      results.push({
        scoring_version: SCORING_VERSION,
        suite_id: suiteId,
        model: modelLabel,
        id: p.id,
        category: p.category,
        pass1_compile: pass1Compile,
        pass1_quality: pass1Quality,
        pass1_semantic: pass1Semantic,
        final_pass: isQualityPassed(audit) && primitives.matched && sem.passed,
        missing_primitives: primitives.missing,
        semantic_failures: sem.failures,
        retries_used: retriesUsed,
        audit_ms: Number(totalAuditMs.toFixed(2)),
        llm_ms: Number(totalLlmMs.toFixed(2)),
        prompt_tokens: sawTokens ? totalPromptTokens : null,
        completion_tokens: sawTokens ? totalCompletionTokens : null,
        dsl_chars: dsl.length,
        est_tokens: Math.ceil(dsl.length / 4),
        quality_status: audit?.quality_status ?? null,
        dsl,
      });
    }
  }

  if (opts.out) {
    fs.writeFileSync(
      opts.out,
      results.map((r) => JSON.stringify(r)).join('\n') + '\n',
      'utf8',
    );
  }

  printSummaryTable([summarizeResults(modelLabel, results)]);

  const finalPass = results.filter((r) => r.final_pass).length;
  if (finalPass < results.length && opts.mockJsonls.length > 0) {
    process.exitCode = 1;
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
