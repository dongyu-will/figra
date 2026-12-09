#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');

function parseArgs(argv) {
  const opts = {
    prompts: path.join(__dirname, 'prompts_16.jsonl'),
    model: '',
    baseUrl: process.env.OPENAI_BASE_URL || 'https://api.openai.com/v1',
    maxRetries: 2,
    cliBin: '',
    mockJsonl: '',
    out: '',
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--prompts') opts.prompts = path.resolve(argv[++i]);
    else if (arg === '--model') opts.model = argv[++i] ?? '';
    else if (arg === '--base-url') opts.baseUrl = argv[++i] ?? opts.baseUrl;
    else if (arg === '--max-retries') opts.maxRetries = Number(argv[++i] ?? 2);
    else if (arg === '--cli-bin') opts.cliBin = path.resolve(argv[++i]);
    else if (arg === '--mock-jsonl') opts.mockJsonl = path.resolve(argv[++i]);
    else if (arg === '--out') opts.out = path.resolve(argv[++i]);
    else if (arg === '-h' || arg === '--help') {
      console.log(`Usage:
  node benchmarks/run_benchmark.mjs --mock-jsonl fixtures/benchmark/math_suite_16.jsonl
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

function resolveCliBin(explicitBin) {
  if (explicitBin) return explicitBin;
  const built = spawnSync('cargo', ['build', '-q', '-p', 'figra-cli'], {
    cwd: REPO_ROOT,
    encoding: 'utf8',
  });
  if (built.status !== 0) {
    throw new Error(`Failed to build figra-cli:\n${built.stderr}`);
  }
  const exe = process.platform === 'win32' ? 'figra-cli.exe' : 'figra-cli';
  return path.join(REPO_ROOT, 'target', 'debug', exe);
}

function auditDsl(cliBin, dsl) {
  const res = spawnSync(cliBin, ['audit', '-', '--json'], {
    cwd: REPO_ROOT,
    input: dsl,
    encoding: 'utf8',
  });
  if (!res.stdout.trim()) {
    throw new Error(`figra-cli audit produced empty stdout (exit ${res.status}): ${res.stderr}`);
  }
  return JSON.parse(res.stdout);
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
  if (!resp.ok) {
    throw new Error(`LLM API ${resp.status}: ${await resp.text()}`);
  }
  const data = await resp.json();
  const content = data?.choices?.[0]?.message?.content;
  if (typeof content !== 'string') {
    throw new Error('Unexpected LLM response without choices[0].message.content');
  }
  return content;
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

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const prompts = readJsonl(opts.prompts);
  const cliBin = resolveCliBin(opts.cliBin);
  const systemSpec = fs.readFileSync(path.join(REPO_ROOT, 'llms.txt'), 'utf8');

  let modelLabel = opts.model;
  const results = [];

  if (opts.mockJsonl) {
    modelLabel = modelLabel || `mock:${path.basename(opts.mockJsonl)}`;
    const mockRows = readJsonl(opts.mockJsonl);
    const byId = new Map(mockRows.map((r) => [r.id, r]));

    for (const p of prompts) {
      const matched = byId.get(p.id);
      if (!matched || typeof matched.dsl !== 'string') {
        throw new Error(
          `Missing mock DSL entry with id "${p.id}" in ${opts.mockJsonl} (IDs must match prompt IDs)`,
        );
      }
      const audit = auditDsl(cliBin, matched.dsl);
      const pass1Compile = audit.compile_ok === true;
      const pass1Quality = isQualityPassed(audit);
      const semantic = checkExpectedPrimitives(audit, p.expected_primitives);
      const pass1Semantic = pass1Quality && semantic.matched;
      results.push({
        id: p.id,
        category: p.category,
        pass1_compile: pass1Compile,
        pass1_quality: pass1Quality,
        pass1_semantic: pass1Semantic,
        final_pass: pass1Semantic,
        missing_primitives: semantic.missing,
        retries_used: 0,
        quality_status: audit.quality_status ?? null,
        dsl: matched.dsl,
      });
    }
  } else {
    if (!opts.model) {
      throw new Error('Specify --model <name> or --mock-jsonl <path>');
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
      let semantic = { matched: false, missing: p.expected_primitives ?? [] };
      let retriesUsed = 0;

      for (let attempt = 0; attempt <= opts.maxRetries; attempt += 1) {
        const reply = await chatCompletion(opts.baseUrl, apiKey, opts.model, messages);
        dsl = extractFigraDsl(reply);
        audit = auditDsl(cliBin, dsl);
        const qualityOk = isQualityPassed(audit);
        semantic = checkExpectedPrimitives(audit, p.expected_primitives);
        const allOk = qualityOk && semantic.matched;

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
        if (!semantic.matched) {
          parts.push(
            `Missing required mathematical primitives for this prompt: ${semantic.missing.join(', ')}.`,
          );
        }
        messages.push({ role: 'assistant', content: reply });
        messages.push({
          role: 'user',
          content: `${parts.join('\n')}\n\nReturn ONLY the corrected \`\`\`figra ... \`\`\` block.`,
        });
      }

      results.push({
        id: p.id,
        category: p.category,
        pass1_compile: pass1Compile,
        pass1_quality: pass1Quality,
        pass1_semantic: pass1Semantic,
        final_pass: isQualityPassed(audit) && semantic.matched,
        missing_primitives: semantic.missing,
        retries_used: retriesUsed,
        quality_status: audit?.quality_status ?? null,
        dsl,
      });
    }
  }

  const total = results.length;
  const p1Compile = results.filter((r) => r.pass1_compile).length;
  const p1Quality = results.filter((r) => r.pass1_quality).length;
  const p1Semantic = results.filter((r) => r.pass1_semantic).length;
  const finalPass = results.filter((r) => r.final_pass).length;
  const avgRetries =
    results.reduce((acc, r) => acc + r.retries_used, 0) / Math.max(total, 1);

  if (opts.out) {
    fs.writeFileSync(
      opts.out,
      results.map((r) => JSON.stringify(r)).join('\n') + '\n',
      'utf8',
    );
  }

  const pct = (n) => `${((n / Math.max(total, 1)) * 100).toFixed(1)}%`;
  console.log(
    '| Model | Total | Pass@1 Compile | Pass@1 Quality | Pass@1 Semantic | Self-Healed Pass | Avg Retries |',
  );
  console.log('| --- | ---: | ---: | ---: | ---: | ---: | ---: |');
  console.log(
    `| ${modelLabel} | ${total} | ${p1Compile}/${total} (${pct(p1Compile)}) | ${p1Quality}/${total} (${pct(p1Quality)}) | ${p1Semantic}/${total} (${pct(p1Semantic)}) | ${finalPass}/${total} (${pct(finalPass)}) | ${avgRetries.toFixed(2)} |`,
  );

  if (finalPass < total && opts.mockJsonl) {
    process.exitCode = 1;
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
