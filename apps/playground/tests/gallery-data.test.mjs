import assert from 'node:assert/strict';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const playgroundRoot = path.resolve(__dirname, '..');

async function loadGalleryDataModule() {
  const server = await createServer({
    root: playgroundRoot,
    server: { middlewareMode: true },
    appType: 'custom',
    logLevel: 'silent',
  });
  const mod = await server.ssrLoadModule('/src/gallery-data.ts');
  return { mod, close: () => server.close() };
}

test('buildGalleryDataset defers auditDsl until a JSONL group opens and caches results', async () => {
  const { mod, close } = await loadGalleryDataModule();
  try {
    let auditCalls = 0;
    const mockRuntime = {
      wasm: {
        auditDsl(dsl) {
          auditCalls += 1;
          return {
            compile: {
              ok: true,
              scene: {
                version: 1,
                nodes: [],
              },
            },
            quality: {
              status: 'pass',
            },
            dsl,
          };
        },
      },
    };

    const dataset = mod.buildGalleryDataset(mockRuntime);

    // Zero WASM audits on startup; presets are still populated from raw JSONL metadata.
    assert.equal(auditCalls, 0);
    assert.equal(dataset.presets.length, 64);
    assert.equal(dataset.presets[0].id, 'step_tangent_demo');
    assert.equal(dataset.presets[1].id, 'calc_15_damped_sine_area');
    assert.equal(dataset.presets[1].featured, true);
    assert.deepEqual(dataset.presets[1].featuredLabel, {
      en: '2D Calculus',
      zh: '2D 微积分',
    });

    // Static groups never invoke auditDsl.
    for (const staticKey of ['calculus', 'subjects', 'interactive', 'golden']) {
      const cards = dataset.getGroup(staticKey);
      assert.ok(cards.length > 0, `expected non-empty static group ${staticKey}`);
      assert.equal(auditCalls, 0, `expected 0 auditDsl calls for static group ${staticKey}`);
    }

    // First access to stemShowcase8 audits exactly its 12 rows (8 + 4).
    const stemFirst = dataset.getGroup('stemShowcase8');
    assert.equal(auditCalls, 12);
    assert.equal(stemFirst.length, 12);
    assert.equal(stemFirst[0].qualityStatus, 'pass');

    // Cached repeat access to stemShowcase8 makes 0 additional auditDsl calls.
    const stemRepeat = dataset.getGroup('stemShowcase8');
    assert.equal(auditCalls, 12);
    assert.strictEqual(stemRepeat, stemFirst);
  } finally {
    await close();
  }
});

test('getGroup skips JSONL rows whose auditDsl compilation fails', async () => {
  const { mod, close } = await loadGalleryDataModule();
  try {
    let auditCalls = 0;
    const mockRuntime = {
      wasm: {
        auditDsl() {
          auditCalls += 1;
          if (auditCalls === 1) {
            return {
              compile: { ok: false, scene: null },
            };
          }
          return {
            compile: {
              ok: true,
              scene: { version: 1, nodes: [] },
            },
            quality: { status: 'pass' },
          };
        },
      },
    };

    const dataset = mod.buildGalleryDataset(mockRuntime);
    assert.equal(auditCalls, 0);

    const cards = dataset.getGroup('stemShowcase8');
    assert.equal(auditCalls, 12);
    assert.equal(cards.length, 11);
  } finally {
    await close();
  }
});
